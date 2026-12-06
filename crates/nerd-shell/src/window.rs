//! Native window and system webview.

use std::path::Path;

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Fullscreen, Icon, Window, WindowBuilder};
use wry::{WebContext, WebViewBuilder};

use crate::assets;

/// Messages the page sends with `window.ipc.postMessage(...)`.
#[derive(Debug)]
enum UserEvent {
    ToggleFullscreen,
    Quit,
    NoWebGl2,
}

/// Opens the window and runs the event loop until the window closes.
pub fn run(port: u16, webview_dir: &Path) -> Result<(), String> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("The Nerd Game")
        .with_inner_size(LogicalSize::new(1280.0, 720.0))
        .with_min_inner_size(LogicalSize::new(960.0, 540.0))
        .with_resizable(true)
        .with_window_icon(load_icon())
        .build(&event_loop)
        .map_err(|err| format!("cannot create the window: {err}"))?;
    center(&window);

    let mut web_context = WebContext::new(Some(webview_dir.to_path_buf()));
    let builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url(format!("http://127.0.0.1:{port}/"))
        .with_transparent(false)
        .with_autoplay(true)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |request| match request.body().as_str() {
            "fullscreen" => {
                let _ = proxy.send_event(UserEvent::ToggleFullscreen);
            }
            "quit" => {
                let _ = proxy.send_event(UserEvent::Quit);
            }
            "nowebgl2" => {
                let _ = proxy.send_event(UserEvent::NoWebGl2);
            }
            _ => {}
        });

    // Tells the page it runs inside the native shell, where the loopback server stores saves.
    let builder = builder.with_initialization_script("window.__NERD_SHELL__ = true;");
    #[cfg(not(debug_assertions))]
    let builder = builder.with_initialization_script(
        "document.addEventListener('contextmenu', function (event) { event.preventDefault(); });",
    );
    #[cfg(target_os = "windows")]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_default_context_menus(cfg!(debug_assertions))
    };

    // On Linux the webview lives in the window's GTK box, which works on X11 and Wayland alike;
    // `build(&window)` only accepts X11 handles there.
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| "the window has no default GTK box".to_string())?;
        builder.build_gtk(vbox)
    }
    .map_err(|err| format!("cannot create the webview: {err}"))?;
    #[cfg(not(target_os = "linux"))]
    let webview = builder
        .build(&window)
        .map_err(|err| format!("cannot create the webview: {err}"))?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::ToggleFullscreen) => {
                if window.fullscreen().is_some() {
                    window.set_fullscreen(None);
                } else {
                    window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                }
            }
            Event::UserEvent(UserEvent::Quit) => *control_flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::NoWebGl2) => {
                eprintln!(
                    "the-nerd-game: the page reported no WebGL2 context. If this machine has a GPU, \
                     try --safe-gpu (sets WEBKIT_DISABLE_DMABUF_RENDERER=1); otherwise check that \
                     GPU acceleration is enabled in your system webview."
                );
            }
            _ => {}
        }
        // The webview and its context must live as long as the event loop.
        let _ = (&webview, &web_context);
    })
}

fn center(window: &Window) {
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return;
    };
    let screen = monitor.size();
    let outer = window.outer_size();
    let origin = monitor.position();
    let x = origin.x as i64 + (screen.width as i64 - outer.width as i64) / 2;
    let y = origin.y as i64 + (screen.height as i64 - outer.height as i64) / 2;
    window.set_outer_position(PhysicalPosition::new(x as i32, y as i32));
}

fn load_icon() -> Option<Icon> {
    let png = assets::ICON_PNG?;
    match png::decode_rgba(png) {
        Ok((rgba, width, height)) => match Icon::from_rgba(rgba, width, height) {
            Ok(icon) => Some(icon),
            Err(err) => {
                eprintln!("the-nerd-game: window icon ignored: {err}");
                None
            }
        },
        Err(err) => {
            eprintln!(
                "the-nerd-game: window icon could not be decoded ({err}); continuing without it"
            );
            None
        }
    }
}

/// Decodes the 8-bit RGB/RGBA PNG the asset lane produces (no image crate is
/// allowed here, so this carries its own inflate and unfilter).
mod png {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

    pub fn decode_rgba(data: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
        if data.len() < 8 || &data[..8] != SIGNATURE {
            return Err("not a PNG file".to_string());
        }
        let mut pos = 8;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut depth = 0u8;
        let mut color_type = 0u8;
        let mut interlace = 0u8;
        let mut saw_header = false;
        let mut idat = Vec::new();

        while pos + 8 <= data.len() {
            let length =
                u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                    as usize;
            let kind = &data[pos + 4..pos + 8];
            let start = pos + 8;
            let end = start.checked_add(length).ok_or("corrupt PNG length")?;
            if end + 4 > data.len() {
                return Err("truncated PNG chunk".to_string());
            }
            let chunk = &data[start..end];
            match kind {
                b"IHDR" => {
                    if chunk.len() != 13 {
                        return Err("malformed IHDR chunk".to_string());
                    }
                    width = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    height = u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                    depth = chunk[8];
                    color_type = chunk[9];
                    if chunk[10] != 0 || chunk[11] != 0 {
                        return Err("unsupported PNG compression or filter method".to_string());
                    }
                    interlace = chunk[12];
                    saw_header = true;
                }
                b"IDAT" => idat.extend_from_slice(chunk),
                b"IEND" => break,
                _ => {}
            }
            pos = end + 4;
        }

        if !saw_header || width == 0 || height == 0 {
            return Err("PNG has no usable header".to_string());
        }
        if depth != 8 {
            return Err(format!("unsupported PNG bit depth {depth}"));
        }
        if interlace != 0 {
            return Err("interlaced PNGs are not supported".to_string());
        }
        let channels = match color_type {
            2 => 3,
            6 => 4,
            other => return Err(format!("unsupported PNG colour type {other}")),
        };
        let row = width as usize * channels;
        let expected = height as usize * (row + 1);
        let raw = zlib_decompress(&idat, expected)?;
        if raw.len() != expected {
            return Err("PNG image data is the wrong size".to_string());
        }

        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        let mut previous = vec![0u8; row];
        let mut current = vec![0u8; row];
        for y in 0..height as usize {
            let base = y * (row + 1);
            let filter = raw[base];
            current.copy_from_slice(&raw[base + 1..base + 1 + row]);
            unfilter(filter, &mut current, &previous, channels)?;
            for x in 0..width as usize {
                let pixel = &current[x * channels..x * channels + channels];
                rgba.extend_from_slice(&pixel[..3]);
                rgba.push(if channels == 4 { pixel[3] } else { 255 });
            }
            std::mem::swap(&mut previous, &mut current);
        }
        Ok((rgba, width, height))
    }

    fn unfilter(filter: u8, line: &mut [u8], previous: &[u8], bpp: usize) -> Result<(), String> {
        match filter {
            0 => {}
            1 => {
                for i in bpp..line.len() {
                    line[i] = line[i].wrapping_add(line[i - bpp]);
                }
            }
            2 => {
                for i in 0..line.len() {
                    line[i] = line[i].wrapping_add(previous[i]);
                }
            }
            3 => {
                for i in 0..line.len() {
                    let left = if i >= bpp { line[i - bpp] as u16 } else { 0 };
                    line[i] = line[i].wrapping_add(((left + previous[i] as u16) / 2) as u8);
                }
            }
            4 => {
                for i in 0..line.len() {
                    let left = if i >= bpp { line[i - bpp] } else { 0 };
                    let up = previous[i];
                    let up_left = if i >= bpp { previous[i - bpp] } else { 0 };
                    line[i] = line[i].wrapping_add(paeth(left, up, up_left));
                }
            }
            other => return Err(format!("unsupported PNG filter {other}")),
        }
        Ok(())
    }

    fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
        let estimate = left as i16 + up as i16 - up_left as i16;
        let dist_left = (estimate - left as i16).abs();
        let dist_up = (estimate - up as i16).abs();
        let dist_up_left = (estimate - up_left as i16).abs();
        if dist_left <= dist_up && dist_left <= dist_up_left {
            left
        } else if dist_up <= dist_up_left {
            up
        } else {
            up_left
        }
    }

    fn zlib_decompress(data: &[u8], max_out: usize) -> Result<Vec<u8>, String> {
        if data.len() < 6 {
            return Err("zlib stream is too short".to_string());
        }
        let (cmf, flg) = (data[0], data[1]);
        if cmf & 0x0f != 8 {
            return Err("unsupported zlib compression method".to_string());
        }
        if !(cmf as u16 * 256 + flg as u16).is_multiple_of(31) {
            return Err("bad zlib header check".to_string());
        }
        if flg & 0x20 != 0 {
            return Err("zlib preset dictionaries are not supported".to_string());
        }

        let mut bits = BitReader::new(&data[2..]);
        let mut out = Vec::new();
        loop {
            let last = bits.read(1)? == 1;
            match bits.read(2)? {
                0 => {
                    bits.align();
                    let length = bits.read(16)? as usize;
                    let inverse = bits.read(16)? as usize;
                    if length != (!inverse & 0xffff) {
                        return Err("bad stored deflate block length".to_string());
                    }
                    for _ in 0..length {
                        out.push(bits.read(8)? as u8);
                    }
                }
                1 => {
                    let (literals, distances) = fixed_tables();
                    inflate_block(&mut bits, &mut out, &literals, &distances, max_out)?;
                }
                2 => {
                    let (literals, distances) = dynamic_tables(&mut bits)?;
                    inflate_block(&mut bits, &mut out, &literals, &distances, max_out)?;
                }
                _ => return Err("invalid deflate block type".to_string()),
            }
            if out.len() > max_out {
                return Err("decompressed image is larger than expected".to_string());
            }
            if last {
                break;
            }
        }
        bits.align();
        let checksum_bytes = [
            bits.read(8)? as u8,
            bits.read(8)? as u8,
            bits.read(8)? as u8,
            bits.read(8)? as u8,
        ];
        if adler32(&out) != u32::from_be_bytes(checksum_bytes) {
            return Err("zlib checksum mismatch".to_string());
        }
        Ok(out)
    }

    fn adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in data {
            a = (a + *byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    struct BitReader<'a> {
        data: &'a [u8],
        bit: usize,
    }

    impl<'a> BitReader<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self { data, bit: 0 }
        }

        fn read(&mut self, count: u32) -> Result<u32, String> {
            let mut value = 0u32;
            for shift in 0..count {
                let index = self.bit;
                let byte = *self
                    .data
                    .get(index / 8)
                    .ok_or("unexpected end of deflate stream")?;
                value |= (((byte >> (index % 8)) & 1) as u32) << shift;
                self.bit += 1;
            }
            Ok(value)
        }

        fn align(&mut self) {
            self.bit = (self.bit + 7) & !7;
        }
    }

    struct Huffman {
        counts: [u16; 16],
        symbols: Vec<u16>,
    }

    impl Huffman {
        fn new(lengths: &[u8]) -> Result<Self, String> {
            let mut counts = [0u16; 16];
            for length in lengths {
                if *length > 15 {
                    return Err("invalid Huffman code length".to_string());
                }
                counts[*length as usize] += 1;
            }
            counts[0] = 0;
            let mut offsets = [0u16; 16];
            for length in 1..16 {
                offsets[length] = offsets[length - 1] + counts[length - 1];
            }
            let mut symbols = vec![0u16; lengths.len()];
            for (symbol, length) in lengths.iter().enumerate() {
                if *length != 0 {
                    symbols[offsets[*length as usize] as usize] = symbol as u16;
                    offsets[*length as usize] += 1;
                }
            }
            Ok(Self { counts, symbols })
        }

        fn decode(&self, bits: &mut BitReader) -> Result<u16, String> {
            let mut code = 0u32;
            let mut first = 0u32;
            let mut index = 0u32;
            for length in 1..=15 {
                code |= bits.read(1)?;
                let count = self.counts[length] as u32;
                if code < first + count {
                    return Ok(self.symbols[(index + code - first) as usize]);
                }
                index += count;
                first = (first + count) << 1;
                code <<= 1;
            }
            Err("invalid Huffman code".to_string())
        }
    }

    fn fixed_tables() -> (Huffman, Huffman) {
        let mut literal_lengths = [0u8; 288];
        for (symbol, length) in literal_lengths.iter_mut().enumerate() {
            *length = match symbol {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }
        let Ok(literals) = Huffman::new(&literal_lengths) else {
            unreachable!("fixed literal table is valid");
        };
        let Ok(distances) = Huffman::new(&[5u8; 32]) else {
            unreachable!("fixed distance table is valid");
        };
        (literals, distances)
    }

    fn dynamic_tables(bits: &mut BitReader) -> Result<(Huffman, Huffman), String> {
        let literal_count = bits.read(5)? as usize + 257;
        let distance_count = bits.read(5)? as usize + 1;
        let code_length_count = bits.read(4)? as usize + 4;
        let order = [
            16usize, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        let mut code_lengths = [0u8; 19];
        for index in 0..code_length_count {
            code_lengths[order[index]] = bits.read(3)? as u8;
        }
        let code_length_table = Huffman::new(&code_lengths)?;

        let total = literal_count + distance_count;
        let mut lengths = Vec::with_capacity(total);
        while lengths.len() < total {
            match code_length_table.decode(bits)? {
                symbol @ 0..=15 => lengths.push(symbol as u8),
                16 => {
                    let previous = *lengths
                        .last()
                        .ok_or("code length repeat with no previous")?;
                    let repeat = 3 + bits.read(2)? as usize;
                    lengths.extend(std::iter::repeat_n(previous, repeat));
                }
                17 => {
                    let repeat = 3 + bits.read(3)? as usize;
                    lengths.extend(std::iter::repeat_n(0, repeat));
                }
                18 => {
                    let repeat = 11 + bits.read(7)? as usize;
                    lengths.extend(std::iter::repeat_n(0, repeat));
                }
                _ => return Err("bad code length symbol".to_string()),
            }
            if lengths.len() > total {
                return Err("code length repeat overruns the table".to_string());
            }
        }
        let literals = Huffman::new(&lengths[..literal_count])?;
        let distances = Huffman::new(&lengths[literal_count..])?;
        Ok((literals, distances))
    }

    fn inflate_block(
        bits: &mut BitReader,
        out: &mut Vec<u8>,
        literals: &Huffman,
        distances: &Huffman,
        max_out: usize,
    ) -> Result<(), String> {
        const LENGTH_BASE: [u16; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const LENGTH_EXTRA: [u8; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        const DISTANCE_BASE: [u16; 30] = [
            1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
            1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
        ];
        const DISTANCE_EXTRA: [u8; 30] = [
            0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
            12, 13, 13,
        ];

        loop {
            let symbol = literals.decode(bits)?;
            match symbol {
                0..=255 => out.push(symbol as u8),
                256 => return Ok(()),
                257..=285 => {
                    let index = (symbol - 257) as usize;
                    let length = LENGTH_BASE[index] as usize
                        + bits.read(LENGTH_EXTRA[index] as u32)? as usize;
                    let distance_symbol = distances.decode(bits)? as usize;
                    if distance_symbol >= DISTANCE_BASE.len() {
                        return Err("invalid deflate distance code".to_string());
                    }
                    let distance = DISTANCE_BASE[distance_symbol] as usize
                        + bits.read(DISTANCE_EXTRA[distance_symbol] as u32)? as usize;
                    if distance == 0 || distance > out.len() {
                        return Err("deflate distance points before the output".to_string());
                    }
                    for _ in 0..length {
                        let byte = out[out.len() - distance];
                        out.push(byte);
                    }
                }
                _ => return Err("invalid literal/length symbol".to_string()),
            }
            if out.len() > max_out {
                return Err("decompressed image is larger than expected".to_string());
            }
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn decodes_the_embedded_icon_when_present() {
            let Some(icon) = crate::assets::ICON_PNG else {
                return;
            };
            let (rgba, width, height) = super::decode_rgba(icon).expect("icon should decode");
            assert_eq!(width, 256);
            assert_eq!(height, 256);
            assert_eq!(rgba.len(), (width * height * 4) as usize);
            assert!(rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
        }
    }
}
