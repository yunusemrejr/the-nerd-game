//! Command line parsing, hand written so the shell pulls no extra crates.

use std::path::PathBuf;

pub const USAGE: &str = "\
The Nerd Game

USAGE:
    the-nerd-game [OPTIONS]

OPTIONS:
    --dev <DIR>    Serve files from DIR instead of the embedded web/ folder
    --port <N>     Listen on 127.0.0.1:N (default: saved port, then 47821..=47840)
    --safe-gpu     Set WEBKIT_DISABLE_DMABUF_RENDERER=1 (WebKitGTK workaround)
    --selftest     Run the loopback server checks and exit without a window
    --help         Print this help
    --version      Print the version
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub dev: Option<PathBuf>,
    pub port: Option<u16>,
    pub safe_gpu: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Run(Options),
    Selftest,
    Help,
    Version,
}

/// Parses arguments after the binary name.
pub fn parse<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut dev = None;
    let mut port = None;
    let mut safe_gpu = false;
    let mut selftest = false;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dev" => {
                let value = args.next().ok_or("--dev needs a directory: --dev <DIR>")?;
                if value.is_empty() || value.starts_with("--") {
                    return Err(format!("--dev needs a directory, got {value:?}"));
                }
                dev = Some(PathBuf::from(value));
            }
            "--port" => {
                let value = args.next().ok_or("--port needs a number: --port <N>")?;
                let parsed = value.parse::<u16>().map_err(|_| {
                    format!("--port needs a number between 1 and 65535, got {value:?}")
                })?;
                if parsed == 0 {
                    return Err("--port must be between 1 and 65535".to_string());
                }
                port = Some(parsed);
            }
            "--safe-gpu" => safe_gpu = true,
            "--selftest" => selftest = true,
            "--help" | "-h" => return Ok(Command::Help),
            "--version" | "-V" => return Ok(Command::Version),
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other:?}; try --help"));
            }
            other => {
                return Err(format!("unexpected argument {other:?}; try --help"));
            }
        }
    }

    if selftest {
        Ok(Command::Selftest)
    } else {
        Ok(Command::Run(Options {
            dev,
            port,
            safe_gpu,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, Command, Options};
    use std::path::PathBuf;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_run_options() {
        assert_eq!(
            parse(args(&["--dev", "../web", "--port", "47830", "--safe-gpu"])),
            Ok(Command::Run(Options {
                dev: Some(PathBuf::from("../web")),
                port: Some(47830),
                safe_gpu: true,
            }))
        );
        assert_eq!(
            parse(args(&[])),
            Ok(Command::Run(Options {
                dev: None,
                port: None,
                safe_gpu: false,
            }))
        );
    }

    #[test]
    fn parses_selftest_and_help() {
        assert_eq!(parse(args(&["--selftest"])), Ok(Command::Selftest));
        assert_eq!(parse(args(&["--help"])), Ok(Command::Help));
        assert_eq!(parse(args(&["-V"])), Ok(Command::Version));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(args(&["--port"])).is_err());
        assert!(parse(args(&["--port", "0"])).is_err());
        assert!(parse(args(&["--port", "70000"])).is_err());
        assert!(parse(args(&["--dev"])).is_err());
        assert!(parse(args(&["--nope"])).is_err());
        assert!(parse(args(&["stray"])).is_err());
    }
}
