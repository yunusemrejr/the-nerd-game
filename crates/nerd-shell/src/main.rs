#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The Nerd Game native shell: a system webview over an embedded, loopback-only
//! HTTP server.

mod assets;
mod cli;
mod mime;
mod paths;
mod savestore;
mod server;
mod window;

use std::path::Path;

fn main() {
    if let Err(message) = run() {
        eprintln!("the-nerd-game: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "command line arguments must be valid UTF-8".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    match cli::parse(args)? {
        cli::Command::Help => {
            print!("{}", cli::USAGE);
            Ok(())
        }
        cli::Command::Version => {
            println!("the-nerd-game {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        cli::Command::Selftest => server::run_selftest(),
        cli::Command::Run(options) => run_app(options),
    }
}

fn run_app(options: cli::Options) -> Result<(), String> {
    let safe_gpu =
        options.safe_gpu || std::env::var("NERD_SAFE_GPU").is_ok_and(|value| value == "1");
    if safe_gpu {
        apply_safe_gpu();
    }

    let data_dir = paths::data_dir()?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|err| format!("cannot create {}: {err}", data_dir.display()))?;
    let webview_dir = paths::webview_dir(&data_dir);
    std::fs::create_dir_all(&webview_dir)
        .map_err(|err| format!("cannot create {}: {err}", webview_dir.display()))?;
    let saves = savestore::SaveStore::new(paths::saves_dir(&data_dir))
        .map_err(|err| format!("cannot create the saves directory: {err}"))?;

    let source = match &options.dev {
        Some(dir) => assets::Source::Dev(canonical_dev_dir(dir)?),
        None => assets::Source::Embedded,
    };

    let server = server::Server::start(source, saves, &data_dir, options.port)
        .map_err(|err| format!("cannot start the loopback server: {err}"))?;
    window::run(server.port(), &webview_dir)
}

fn canonical_dev_dir(dir: &Path) -> Result<std::path::PathBuf, String> {
    let canonical = dir
        .canonicalize()
        .map_err(|err| format!("--dev {}: {err}", dir.display()))?;
    if !canonical.is_dir() {
        return Err(format!("--dev {}: not a directory", dir.display()));
    }
    Ok(canonical)
}

#[cfg(target_os = "linux")]
fn apply_safe_gpu() {
    // Known WebKitGTK workaround for broken DMA-BUF renderers.
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
}

#[cfg(not(target_os = "linux"))]
fn apply_safe_gpu() {}
