// Content types for the files the shell serves.
//
// This file is compiled into the binary and also included by `build.rs`
// (which embeds the type of every asset), so it must stay self-contained.

/// Maps a file path to the Content-Type used on the wire.
pub fn mime_for_path(path: &str) -> &'static str {
    let file = path.rsplit('/').next().unwrap_or(path);
    let extension = match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    };
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::mime_for_path;

    #[test]
    fn maps_known_extensions() {
        assert_eq!(mime_for_path("index.html"), "text/html; charset=utf-8");
        assert_eq!(
            mime_for_path("js/main.js"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            mime_for_path("js/main.mjs"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(mime_for_path("css/ui.css"), "text/css; charset=utf-8");
        assert_eq!(
            mime_for_path("manifest.json"),
            "application/json; charset=utf-8"
        );
        assert_eq!(mime_for_path("nerd_game.1a2b3c4d.wasm"), "application/wasm");
        assert_eq!(mime_for_path("favicon.svg"), "image/svg+xml");
        assert_eq!(mime_for_path("a.png"), "image/png");
        assert_eq!(mime_for_path("a.JPG"), "image/jpeg");
        assert_eq!(mime_for_path("a.webp"), "image/webp");
        assert_eq!(mime_for_path("a.ico"), "image/x-icon");
        assert_eq!(mime_for_path("a.txt"), "text/plain; charset=utf-8");
        assert_eq!(mime_for_path("a.woff2"), "font/woff2");
        assert_eq!(mime_for_path("a.mp3"), "audio/mpeg");
        assert_eq!(mime_for_path("a.ogg"), "audio/ogg");
        assert_eq!(mime_for_path("a.wav"), "audio/wav");
    }

    #[test]
    fn falls_back_for_unknown_or_missing_extensions() {
        assert_eq!(mime_for_path("LICENSE"), "application/octet-stream");
        assert_eq!(mime_for_path(".gitignore"), "application/octet-stream");
        assert_eq!(mime_for_path("a.bin"), "application/octet-stream");
    }
}
