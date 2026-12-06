//! Loopback HTTP server: embedded assets on `/`, save slots on `/_save/`.
//!
//! Security stance: IPv4 loopback only, every request must carry our exact
//! Host (DNS-rebinding defence), assets are table lookups (no filesystem path
//! traversal), saves require `X-Nerd: 1`, and every response is served with a
//! restrictive CSP and `nosniff`.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::assets::{self, Bytes, Source};
use crate::paths;
use crate::savestore::{SaveStore, MAX_SAVE_BYTES};

pub const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; worker-src 'self' blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

const MAX_HEAD_BYTES: usize = 32 * 1024;
const DEFAULT_PORT_START: u16 = 47821;
const DEFAULT_PORT_END: u16 = 47840;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CONNECTIONS: usize = 64;
#[cfg(not(test))]
const CONNECTION_DEADLINE: Duration = Duration::from_secs(10);
#[cfg(test)]
const CONNECTION_DEADLINE: Duration = Duration::from_secs(1);
static PORT_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct ConnectionGuard(Arc<AtomicUsize>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

struct DeadlineStream {
    stream: TcpStream,
    deadline: Instant,
}

impl DeadlineStream {
    fn remaining(&self) -> io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|duration| !duration.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "connection deadline exceeded"))
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.remaining()?))?;
        self.stream.read(buf)
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(Some(self.remaining()?))?;
        self.stream.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.remaining()?;
        self.stream.flush()
    }
}

pub struct Server {
    port: u16,
}

impl Server {
    /// Binds the listener, stores the chosen port and serves on a background
    /// thread. `explicit_port = Some(0)` asks the OS for any free port.
    pub fn start(
        source: Source,
        saves: SaveStore,
        data_dir: &Path,
        explicit_port: Option<u16>,
    ) -> io::Result<Self> {
        let (listener, port) = bind_listener(data_dir, explicit_port)?;
        write_port_file(data_dir, port)?;
        let source = Arc::new(source);
        thread::Builder::new()
            .name("nerd-http".to_string())
            .spawn(move || accept_loop(listener, source, saves, port))?;
        Ok(Self { port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

fn bind_listener(data_dir: &Path, explicit_port: Option<u16>) -> io::Result<(TcpListener, u16)> {
    if let Some(port) = explicit_port {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|err| {
            io::Error::new(
                err.kind(),
                format!("cannot listen on 127.0.0.1:{port}: {err}"),
            )
        })?;
        let bound = listener.local_addr()?.port();
        return Ok((listener, bound));
    }

    let stored = fs::read_to_string(paths::port_file(data_dir))
        .ok()
        .and_then(|text| text.trim().parse::<u16>().ok())
        .filter(|port| *port != 0);
    if let Some(port) = stored {
        if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            return Ok((listener, port));
        }
    }
    for port in DEFAULT_PORT_START..=DEFAULT_PORT_END {
        if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            return Ok((listener, port));
        }
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

fn write_port_file(data_dir: &Path, port: u16) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let target = paths::port_file(data_dir);
    let id = PORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = data_dir.join(format!(".port.{port}.{}.{}.tmp", std::process::id(), id));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        writeln!(file, "{port}")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Claims one of the `MAX_CONNECTIONS` slots; false when all are in use.
fn try_reserve_connection(active: &AtomicUsize) -> bool {
    let mut current = active.load(Ordering::Relaxed);
    loop {
        if current >= MAX_CONNECTIONS {
            return false;
        }
        match active.compare_exchange_weak(
            current,
            current + 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(seen) => current = seen,
        }
    }
}

fn accept_loop(listener: TcpListener, source: Arc<Source>, saves: SaveStore, port: u16) {
    let active = Arc::new(AtomicUsize::new(0));
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let deadline = Instant::now() + CONNECTION_DEADLINE;
                if !try_reserve_connection(&active) {
                    continue;
                }
                let guard = ConnectionGuard(Arc::clone(&active));
                let source = Arc::clone(&source);
                let saves = saves.clone();
                let spawned = thread::Builder::new()
                    .name("nerd-http-conn".to_string())
                    .spawn(move || {
                        let _guard = guard;
                        handle_connection(stream, &source, &saves, port, deadline)
                    });
                if let Err(err) = spawned {
                    eprintln!("the-nerd-game: cannot start a connection thread: {err}");
                }
            }
            Err(err) => {
                eprintln!("the-nerd-game: accept failed: {err}");
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn handle_connection(
    stream: TcpStream,
    source: &Source,
    saves: &SaveStore,
    port: u16,
    deadline: Instant,
) {
    let peer = stream
        .peer_addr()
        .map(|addr| addr.to_string())
        .unwrap_or_else(|_| "unknown peer".to_string());
    let mut reader = BufReader::new(DeadlineStream { stream, deadline });
    let response = match serve(&mut reader, source, saves, port) {
        Ok(response) => response,
        Err(reject) => reject.into_response(),
    };
    if let Err(err) = write_response(reader.get_mut(), &response) {
        if !is_disconnect(&err) {
            eprintln!("the-nerd-game: cannot answer {peer}: {err}");
        }
        return;
    }
    close_gracefully(reader);
}

/// Closing a socket that still holds unread request bytes makes the OS send a reset, which can
/// destroy a rejection the client has not read yet. Finish the reply, then drain a bounded amount.
fn close_gracefully(mut reader: BufReader<DeadlineStream>) {
    const DRAIN_LIMIT: usize = 256 * 1024;
    let _ = reader.get_mut().stream.shutdown(std::net::Shutdown::Write);
    reader.get_mut().deadline = reader
        .get_ref()
        .deadline
        .min(Instant::now() + Duration::from_millis(200));
    let mut sink = [0u8; 8192];
    let mut drained = 0;
    while drained < DRAIN_LIMIT {
        match reader.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
}

fn is_disconnect(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::UnexpectedEof
            | io::ErrorKind::TimedOut
    )
}

#[derive(Debug, PartialEq, Eq)]
struct RequestHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl RequestHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn header_count(&self, name: &str) -> usize {
        self.headers
            .iter()
            .filter(|(header, _)| header.eq_ignore_ascii_case(name))
            .count()
    }
}

#[derive(Debug)]
struct Reject {
    status: u16,
    message: &'static str,
    allow: Option<&'static str>,
}

impl Reject {
    fn new(status: u16, message: &'static str) -> Self {
        Self {
            status,
            message,
            allow: None,
        }
    }

    fn bad(message: &'static str) -> Self {
        Self::new(400, message)
    }

    fn not_found() -> Self {
        Self::new(404, "not found")
    }

    fn into_response(self) -> Response {
        Response {
            status: self.status,
            content_type: "text/plain; charset=utf-8",
            cache: "no-store",
            body: Bytes::Owned(format!("{}\n", self.message).into_bytes()),
            allow: self.allow,
            head_only: false,
        }
    }
}

struct Response {
    status: u16,
    content_type: &'static str,
    cache: &'static str,
    body: Bytes,
    allow: Option<&'static str>,
    head_only: bool,
}

fn serve(
    reader: &mut BufReader<DeadlineStream>,
    source: &Source,
    saves: &SaveStore,
    port: u16,
) -> Result<Response, Reject> {
    let head = read_head(reader)?;

    let host_ok = head
        .header("host")
        .is_some_and(|host| host_allowed(host, port));
    if !host_ok {
        return Err(Reject::new(421, "unexpected Host header"));
    }
    if head.header_count("content-length") > 1 {
        return Err(Reject::bad("duplicate Content-Length"));
    }

    let path = decode_target(&head.target)?;
    if path
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return Err(Reject::not_found());
    }

    if path == "/_save" || path.starts_with("/_save/") {
        return serve_save(reader, &head, saves, &path);
    }

    if head.method != "GET" && head.method != "HEAD" {
        return Err(Reject {
            status: 405,
            message: "method not allowed",
            allow: Some("GET, HEAD"),
        });
    }

    // "/" is index.html; anything else is a table lookup, so no path can escape.
    let asset_path = if path == "/" {
        "index.html"
    } else {
        path.strip_prefix('/').unwrap_or(&path)
    };
    match source.get(asset_path) {
        Ok(Some(hit)) => Ok(Response {
            status: 200,
            content_type: hit.mime,
            cache: cache_control(asset_path, source.is_dev()),
            body: hit.data,
            allow: None,
            head_only: head.method == "HEAD",
        }),
        Ok(None) => Err(Reject::not_found()),
        Err(detail) => {
            eprintln!("the-nerd-game: {detail}");
            Err(Reject::new(500, "cannot read the requested file"))
        }
    }
}

fn serve_save(
    reader: &mut BufReader<DeadlineStream>,
    head: &RequestHead,
    saves: &SaveStore,
    path: &str,
) -> Result<Response, Reject> {
    let trusted = head
        .header("x-nerd")
        .is_some_and(|value| value.trim() == "1");
    if !trusted {
        return Err(Reject::new(403, "missing X-Nerd: 1"));
    }

    let rest = path.strip_prefix("/_save").unwrap_or("");
    let slot = rest.strip_prefix('/').unwrap_or("");
    if slot.is_empty() {
        return match head.method.as_str() {
            "GET" => list_saves(saves),
            _ => Err(Reject {
                status: 405,
                message: "method not allowed",
                allow: Some("GET"),
            }),
        };
    }
    if slot.contains('/') || !crate::savestore::valid_slot(slot) {
        return Err(Reject::bad("save slots are [a-z0-9_-]{1,32}"));
    }

    match head.method.as_str() {
        "GET" => match saves.get(slot) {
            Ok(Some(data)) => Ok(Response {
                status: 200,
                content_type: "application/json; charset=utf-8",
                cache: "no-store",
                body: Bytes::Owned(data),
                allow: None,
                head_only: false,
            }),
            Ok(None) => Err(Reject::not_found()),
            Err(err) => {
                eprintln!("the-nerd-game: cannot read save {slot}: {err}");
                Err(Reject::new(500, "cannot read the save"))
            }
        },
        "PUT" => {
            if head.header("transfer-encoding").is_some() {
                return Err(Reject::new(411, "chunked request bodies are not supported"));
            }
            let Some(length) = head.header("content-length") else {
                return Err(Reject::new(411, "Content-Length required"));
            };
            let length: usize = length
                .parse()
                .map_err(|_| Reject::bad("invalid Content-Length"))?;
            if length > MAX_SAVE_BYTES {
                return Err(Reject::new(413, "save body is larger than 2 MiB"));
            }
            let mut body = vec![0u8; length];
            reader
                .read_exact(&mut body)
                .map_err(|_| Reject::bad("request body is incomplete"))?;
            if let Err(err) = saves.put(slot, &body) {
                eprintln!("the-nerd-game: cannot write save {slot}: {err}");
                return Err(Reject::new(500, "cannot write the save"));
            }
            Ok(no_content())
        }
        "DELETE" => match saves.delete(slot) {
            Ok(true) => Ok(no_content()),
            Ok(false) => Err(Reject::not_found()),
            Err(err) => {
                eprintln!("the-nerd-game: cannot delete save {slot}: {err}");
                Err(Reject::new(500, "cannot delete the save"))
            }
        },
        _ => Err(Reject {
            status: 405,
            message: "method not allowed",
            allow: Some("GET, PUT, DELETE"),
        }),
    }
}

fn list_saves(saves: &SaveStore) -> Result<Response, Reject> {
    let saves = saves.list().map_err(|err| {
        eprintln!("the-nerd-game: cannot list saves: {err}");
        Reject::new(500, "cannot list the saves")
    })?;
    let mut body = String::from("[");
    for (index, save) in saves.iter().enumerate() {
        if index > 0 {
            body.push(',');
        }
        body.push_str(&format!(
            "{{\"slot\":\"{}\",\"modified\":{}}}",
            save.slot, save.modified_ms
        ));
    }
    body.push(']');
    Ok(Response {
        status: 200,
        content_type: "application/json; charset=utf-8",
        cache: "no-store",
        body: Bytes::Owned(body.into_bytes()),
        allow: None,
        head_only: false,
    })
}

fn no_content() -> Response {
    Response {
        status: 204,
        content_type: "text/plain; charset=utf-8",
        cache: "no-store",
        body: Bytes::Owned(Vec::new()),
        allow: None,
        head_only: false,
    }
}

fn read_head<R: BufRead>(reader: &mut R) -> Result<RequestHead, Reject> {
    let mut raw = Vec::new();
    loop {
        let mut line = Vec::new();
        read_http_line(reader, &mut line, MAX_HEAD_BYTES - raw.len())?;
        let blank = line == b"\r\n" || line == b"\n";
        raw.extend_from_slice(&line);
        if blank {
            break;
        }
        if raw.len() > MAX_HEAD_BYTES {
            return Err(Reject::new(431, "request headers are too large"));
        }
    }
    let text = std::str::from_utf8(&raw).map_err(|_| Reject::bad("headers are not valid UTF-8"))?;
    parse_head(text)
}

fn read_http_line<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
    budget: usize,
) -> Result<(), Reject> {
    loop {
        let available = reader
            .fill_buf()
            .map_err(|_| Reject::bad("cannot read the request"))?;
        if available.is_empty() {
            return Err(Reject::bad(
                "connection closed before the request was complete",
            ));
        }
        if let Some(end) = available.iter().position(|byte| *byte == b'\n') {
            let take = end + 1;
            if out.len() + take > budget {
                return Err(Reject::new(431, "request headers are too large"));
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(());
        }
        let take = available.len();
        if out.len() + take > budget {
            return Err(Reject::new(431, "request headers are too large"));
        }
        out.extend_from_slice(available);
        reader.consume(take);
    }
}

fn parse_head(text: &str) -> Result<RequestHead, Reject> {
    let mut lines = text.lines();
    let request_line = lines.next().ok_or_else(|| Reject::bad("empty request"))?;
    let parts = request_line.split_ascii_whitespace().collect::<Vec<_>>();
    let [method, target, version] = parts.as_slice() else {
        return Err(Reject::bad("malformed request line"));
    };
    if method.is_empty()
        || method.len() > 16
        || !method.bytes().all(|byte| byte.is_ascii_uppercase())
    {
        return Err(Reject::bad("malformed method"));
    }
    if !version.starts_with("HTTP/1.") {
        return Err(Reject::bad("unsupported HTTP version"));
    }

    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Reject::bad("malformed header line"));
        };
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(valid_header_name_byte) {
            return Err(Reject::bad("malformed header name"));
        }
        let value = value.trim();
        if value
            .bytes()
            .any(|byte| byte == 0 || (byte < 0x20 && byte != b'\t'))
        {
            return Err(Reject::bad("malformed header value"));
        }
        headers.push((name.to_string(), value.to_string()));
    }

    Ok(RequestHead {
        method: method.to_string(),
        target: target.to_string(),
        headers,
    })
}

fn valid_header_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn host_allowed(host: &str, port: u16) -> bool {
    let Some((name, port_text)) = host.trim().rsplit_once(':') else {
        return false;
    };
    let Ok(header_port) = port_text.parse::<u16>() else {
        return false;
    };
    header_port == port
        && (name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost"))
}

fn decode_target(target: &str) -> Result<String, Reject> {
    if !target.starts_with('/') {
        return Err(Reject::bad("request target must start with /"));
    }
    let path = target.split(['?', '#']).next().unwrap_or("");
    let mut decoded = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = bytes
                .next()
                .ok_or_else(|| Reject::bad("truncated percent escape"))?;
            let low = bytes
                .next()
                .ok_or_else(|| Reject::bad("truncated percent escape"))?;
            let value = hex_value(high)? * 16 + hex_value(low)?;
            if value == 0 || value == b'\\' || value < 0x20 {
                return Err(Reject::bad("illegal character in path"));
            }
            decoded.push(value);
        } else if byte == b'\\' || byte < 0x20 {
            return Err(Reject::bad("illegal character in path"));
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).map_err(|_| Reject::bad("path is not valid UTF-8"))
}

fn hex_value(byte: u8) -> Result<u8, Reject> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(Reject::bad("invalid percent escape")),
    }
}

fn cache_control(path: &str, dev: bool) -> &'static str {
    if dev {
        return "no-store";
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".html") || name.ends_with(".htm") || name == "manifest.json" {
        "no-store"
    } else if has_content_hash(name) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    }
}

/// True for build-hashed names such as `nerd_game.1a2b3c4d.wasm`.
fn has_content_hash(name: &str) -> bool {
    let bytes = name.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'.' || index == 0 {
            continue;
        }
        let start = index + 1;
        let end = start + 8;
        if end <= bytes.len()
            && bytes[start..end].iter().all(u8::is_ascii_hexdigit)
            && (end == bytes.len() || bytes[end] == b'.')
        {
            return true;
        }
    }
    false
}

fn write_response(stream: &mut DeadlineStream, response: &Response) -> io::Result<()> {
    let mut head = String::with_capacity(320);
    head.push_str(&format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        status_text(response.status)
    ));
    head.push_str(&format!("Content-Type: {}\r\n", response.content_type));
    head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    head.push_str(&format!("Cache-Control: {}\r\n", response.cache));
    head.push_str("X-Content-Type-Options: nosniff\r\n");
    head.push_str(&format!("Content-Security-Policy: {CSP}\r\n"));
    if let Some(allow) = response.allow {
        head.push_str(&format!("Allow: {allow}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    if !response.head_only && response.status != 204 {
        stream.write_all(response.body.as_slice())?;
    }
    stream.flush()
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Payload Too Large",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

/// Runs the loopback server against a throw-away data directory and checks it
/// with real HTTP requests. Prints `selftest ok` and returns.
pub fn run_selftest() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "nerd-shell-selftest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir)
        .map_err(|err| format!("selftest: cannot create {}: {err}", dir.display()))?;
    let result = selftest_in(&dir);
    if let Err(err) = fs::remove_dir_all(&dir) {
        eprintln!(
            "the-nerd-game: selftest: cannot remove {}: {err}",
            dir.display()
        );
    }
    result?;
    println!("selftest ok");
    Ok(())
}

fn selftest_in(dir: &Path) -> Result<(), String> {
    let mut table = assets::FILES.to_vec();
    if !table.iter().any(|asset| asset.path == "index.html") {
        table.push(assets::SELFTEST_INDEX_ASSET);
    }
    if !table.iter().any(|asset| asset.path.ends_with(".wasm")) {
        table.push(assets::SYNTHETIC_WASM_ASSET);
    }
    let source = Source::Table(table);
    let wasm_path = source
        .wasm_path()
        .ok_or("selftest: the test table has no wasm asset")?
        .to_string();

    let saves = SaveStore::new(paths::saves_dir(dir))
        .map_err(|err| format!("selftest: cannot create the saves directory: {err}"))?;
    let server = Server::start(source, saves, dir, Some(0))
        .map_err(|err| format!("selftest: cannot start the server: {err}"))?;
    let port = server.port();
    let host = format!("127.0.0.1:{port}");

    let root = request(port, "GET", "/", &host, &[], b"", None)?;
    ensure(root.status == 200, "GET / did not return 200")?;
    ensure(
        header(&root, "content-type").is_some_and(|value| value.starts_with("text/html")),
        "GET / did not return text/html",
    )?;
    ensure(
        header(&root, "content-security-policy") == Some(CSP),
        "GET / did not carry the expected Content-Security-Policy",
    )?;

    let wasm = request(port, "GET", &format!("/{wasm_path}"), &host, &[], b"", None)?;
    ensure(
        wasm.status == 200,
        "GET of the wasm asset did not return 200",
    )?;
    ensure(
        header(&wasm, "content-type") == Some("application/wasm"),
        "the wasm asset was not served as application/wasm",
    )?;

    let rebound = request(port, "GET", "/", "evil.example", &[], b"", None)?;
    ensure(
        rebound.status == 421,
        "a wrong Host header was not rejected with 421",
    )?;

    let slot = "selftest";
    let save_body = b"{\"selftest\":true}";
    let put = request(
        port,
        "PUT",
        &format!("/_save/{slot}"),
        &host,
        &[("X-Nerd", "1")],
        save_body,
        None,
    )?;
    ensure(
        (200..300).contains(&put.status),
        "PUT of a save slot was rejected",
    )?;
    let got = request(
        port,
        "GET",
        &format!("/_save/{slot}"),
        &host,
        &[("X-Nerd", "1")],
        b"",
        None,
    )?;
    ensure(
        got.status == 200,
        "GET of the saved slot did not return 200",
    )?;
    ensure(got.body == save_body, "the saved slot did not round-trip")?;
    let on_disk = fs::read(paths::saves_dir(dir).join(format!("{slot}.json")))
        .map_err(|err| format!("selftest: cannot read the save file: {err}"))?;
    ensure(on_disk == save_body, "the save file on disk does not match")?;

    let untrusted = request(port, "PUT", "/_save/selftest", &host, &[], b"{}", None)?;
    ensure(
        untrusted.status == 403,
        "a save PUT without X-Nerd was not rejected with 403",
    )?;

    let oversize = request(
        port,
        "PUT",
        "/_save/selftest",
        &host,
        &[("X-Nerd", "1")],
        b"",
        Some(MAX_SAVE_BYTES + 1),
    )?;
    ensure(
        oversize.status == 413,
        "an oversize save body was not rejected with 413",
    )?;

    for target in ["/../Cargo.toml", "/%2e%2e/Cargo.toml", "/..%2fCargo.toml"] {
        let traversal = request(port, "GET", target, &host, &[], b"", None)?;
        ensure(traversal.status == 404, "a traversal path was not a 404")?;
    }

    Ok(())
}

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("selftest: {message}"))
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply
        .headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn request(
    port: u16,
    method: &str,
    target: &str,
    host: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
    declared_length: Option<usize>,
) -> Result<Reply, String> {
    let mut stream = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .map_err(|err| format!("selftest: cannot connect to the server: {err}"))?;
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|err| format!("selftest: cannot set a read timeout: {err}"))?;
    stream
        .set_write_timeout(Some(READ_TIMEOUT))
        .map_err(|err| format!("selftest: cannot set a write timeout: {err}"))?;

    let mut head = format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for (name, value) in extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\n\r\n",
        declared_length.unwrap_or(body.len())
    ));
    stream
        .write_all(head.as_bytes())
        .map_err(|err| format!("selftest: cannot send the request: {err}"))?;
    stream
        .write_all(body)
        .map_err(|err| format!("selftest: cannot send the request body: {err}"))?;
    stream
        .flush()
        .map_err(|err| format!("selftest: cannot flush the request: {err}"))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|err| format!("selftest: cannot read the reply: {err}"))?;
    parse_reply(&raw)
}

fn parse_reply(raw: &[u8]) -> Result<Reply, String> {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("selftest: the reply has no header terminator")?;
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|_| "selftest: the reply headers are not UTF-8".to_string())?;
    let mut lines = head.lines();
    let status_line = lines
        .next()
        .ok_or("selftest: the reply has no status line")?;
    let mut parts = status_line.split_ascii_whitespace();
    let version = parts.next().ok_or("selftest: bad status line")?;
    if !version.starts_with("HTTP/1.") {
        return Err(format!("selftest: unexpected status line {status_line:?}"));
    }
    let status = parts
        .next()
        .ok_or("selftest: bad status line")?
        .parse::<u16>()
        .map_err(|_| format!("selftest: bad status code in {status_line:?}"))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let body = raw[split + 4..].to_vec();
    let reply = Reply {
        status,
        headers,
        body,
    };
    if let Some(length) = header(&reply, "content-length") {
        let length: usize = length
            .parse()
            .map_err(|_| "selftest: bad Content-Length in the reply".to_string())?;
        if length != reply.body.len() {
            return Err(format!(
                "selftest: reply body is {} bytes but Content-Length says {length}",
                reply.body.len()
            ));
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::{
        cache_control, decode_target, has_content_hash, host_allowed, parse_head,
        try_reserve_connection, RequestHead, MAX_CONNECTIONS,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_server(name: &str) -> (super::Server, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("nerd-shell-server-{}-{name}", std::process::id()));
        let saves = super::SaveStore::new(dir.join("saves")).unwrap();
        let server = super::Server::start(
            super::Source::Table(vec![super::assets::SELFTEST_INDEX_ASSET]),
            saves,
            &dir,
            Some(0),
        )
        .unwrap();
        (server, dir)
    }

    #[test]
    fn connection_slots_are_capped_and_reusable() {
        let active = AtomicUsize::new(0);
        for _ in 0..MAX_CONNECTIONS {
            assert!(try_reserve_connection(&active));
        }
        assert!(!try_reserve_connection(&active));
        active.fetch_sub(1, Ordering::Relaxed);
        assert!(try_reserve_connection(&active));
        assert!(!try_reserve_connection(&active));
    }

    #[test]
    fn connection_limit_releases_slots() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::time::Duration;
        let (server, dir) = test_server("limit");
        let address = ("127.0.0.1", server.port());
        let mut held = Vec::new();
        for _ in 0..super::MAX_CONNECTIONS {
            let mut stream = TcpStream::connect(address).unwrap();
            stream.write_all(b"G").unwrap();
            held.push(stream);
        }
        let mut extra = TcpStream::connect(address).unwrap();
        extra
            .set_read_timeout(Some(Duration::from_millis(800)))
            .unwrap();
        let mut buf = [0; 1];
        match extra.read(&mut buf) {
            Ok(0) => {}
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            other => panic!("connection was not refused: {other:?}"),
        }
        drop(held);
        std::thread::sleep(Duration::from_millis(150));
        let reply = super::request(
            server.port(),
            "GET",
            "/",
            &format!("127.0.0.1:{}", server.port()),
            &[],
            b"",
            None,
        )
        .unwrap();
        assert_eq!(reply.status, 200);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn slow_client_hits_absolute_deadline() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::time::{Duration, Instant};
        let (server, dir) = test_server("deadline");
        let mut stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let start = Instant::now();
        for _ in 0..8 {
            if stream.write_all(b"G").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let mut buf = [0; 1];
        let result = stream.read(&mut buf);
        match result {
            Ok(0) => {}
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                ) => {}
            other => panic!("slow connection was not closed: {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn parse(raw: &str) -> Result<RequestHead, super::Reject> {
        parse_head(raw)
    }

    #[test]
    fn parses_a_well_formed_request() {
        let head =
            parse("GET /js/main.js?x=1 HTTP/1.1\r\nHost: 127.0.0.1:47821\r\nX-Nerd: 1\r\n\r\n")
                .expect("request should parse");
        assert_eq!(head.method, "GET");
        assert_eq!(head.target, "/js/main.js?x=1");
        assert_eq!(head.header("host"), Some("127.0.0.1:47821"));
        assert_eq!(head.header("x-nerd"), Some("1"));
        assert_eq!(head.header("missing"), None);
    }

    #[test]
    fn rejects_malformed_requests() {
        assert!(parse("").is_err());
        assert!(parse("GET\r\n\r\n").is_err());
        assert!(parse("get / HTTP/1.1\r\n\r\n").is_err());
        assert!(parse("GET / SPDY/1\r\n\r\n").is_err());
        assert!(parse("GET / HTTP/1.1\r\nbad header\r\n\r\n").is_err());
        assert!(parse("GET / HTTP/1.1\r\nBad Name: x\r\n\r\n").is_err());
    }

    #[test]
    fn host_must_match_our_loopback_origin() {
        assert!(host_allowed("127.0.0.1:47821", 47821));
        assert!(host_allowed("localhost:47821", 47821));
        assert!(host_allowed("LOCALHOST:47821", 47821));
        assert!(!host_allowed("127.0.0.1:47822", 47821));
        assert!(!host_allowed("127.0.0.1", 47821));
        assert!(!host_allowed("evil.example:47821", 47821));
        assert!(!host_allowed("localhost.evil:47821", 47821));
        assert!(!host_allowed("[::1]:47821", 47821));
    }

    #[test]
    fn decodes_percent_escapes_and_rejects_unsafe_paths() {
        assert_eq!(decode_target("/").expect("root"), "/");
        assert_eq!(
            decode_target("/js/ui%2Fui.js?x=1").expect("escaped slash"),
            "/js/ui/ui.js"
        );
        assert!(decode_target("relative").is_err());
        assert!(decode_target("/%00").is_err());
        assert!(decode_target("/%zz").is_err());
        assert!(decode_target("/a%2").is_err());
        assert!(decode_target("/a\\b").is_err());
    }

    #[test]
    fn hashed_names_are_immutable_and_text_is_not() {
        assert!(has_content_hash("nerd_game.1a2b3c4d.wasm"));
        assert!(has_content_hash("ui.0123abcd.js"));
        assert!(!has_content_hash("nerd_game.wasm"));
        assert!(!has_content_hash("index.html"));
        assert!(!has_content_hash("ui.0123abc.js"));
        assert!(!has_content_hash("ui.0123abcde.js"));
        assert!(!has_content_hash(".0123abcd"));
        assert_eq!(
            cache_control("nerd_game.1a2b3c4d.wasm", false),
            "public, max-age=31536000, immutable"
        );
        assert_eq!(cache_control("index.html", false), "no-store");
        assert_eq!(cache_control("manifest.json", false), "no-store");
        assert_eq!(cache_control("js/main.js", false), "no-cache");
        assert_eq!(cache_control("nerd_game.1a2b3c4d.wasm", true), "no-store");
    }
}
