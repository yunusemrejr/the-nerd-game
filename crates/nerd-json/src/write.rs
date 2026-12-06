use std::fmt::Write;

/// Streaming JSON writer into one reusable buffer. Commas and colons are inserted for you.
///
/// Call order is the caller's contract: values inside objects must be preceded by `key`.
/// Non-finite numbers are written as `null` because JSON cannot represent them.
#[derive(Default)]
pub struct JsonWriter {
    buf: String,
    /// One entry per open container: whether it already holds an item.
    stack: Vec<bool>,
    after_key: bool,
}

impl JsonWriter {
    /// Empty writer.
    pub fn new() -> JsonWriter {
        JsonWriter::default()
    }

    /// Empty writer with room for `n` bytes.
    pub fn with_capacity(n: usize) -> JsonWriter {
        JsonWriter {
            buf: String::with_capacity(n),
            stack: Vec::with_capacity(8),
            after_key: false,
        }
    }

    /// Forget the contents but keep the allocations.
    pub fn clear(&mut self) {
        self.buf.clear();
        self.stack.clear();
        self.after_key = false;
    }

    /// Text written so far.
    pub fn as_str(&self) -> &str {
        &self.buf
    }

    /// UTF-8 bytes written so far.
    pub fn as_bytes(&self) -> &[u8] {
        self.buf.as_bytes()
    }

    /// Consume into the text.
    pub fn into_string(self) -> String {
        self.buf
    }

    /// Bytes written.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// True when nothing was written.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Open containers still to close (0 for a complete document).
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    fn sep(&mut self) {
        if self.after_key {
            self.after_key = false;
        } else if let Some(has) = self.stack.last_mut() {
            if *has {
                self.buf.push(',');
            }
            *has = true;
        }
    }

    /// Start `{`.
    pub fn begin_object(&mut self) -> &mut Self {
        self.sep();
        self.buf.push('{');
        self.stack.push(false);
        self
    }

    /// Close `}`.
    pub fn end_object(&mut self) -> &mut Self {
        self.stack.pop();
        self.buf.push('}');
        self
    }

    /// Start `[`.
    pub fn begin_array(&mut self) -> &mut Self {
        self.sep();
        self.buf.push('[');
        self.stack.push(false);
        self
    }

    /// Close `]`.
    pub fn end_array(&mut self) -> &mut Self {
        self.stack.pop();
        self.buf.push(']');
        self
    }

    /// Object key; the next write is its value.
    pub fn key(&mut self, k: &str) -> &mut Self {
        self.sep();
        self.push_escaped(k);
        self.buf.push(':');
        self.after_key = true;
        self
    }

    /// String value.
    pub fn str(&mut self, s: &str) -> &mut Self {
        self.sep();
        self.push_escaped(s);
        self
    }

    /// Floating point value (`null` when NaN or infinite).
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.sep();
        if v.is_finite() {
            // Display of f64 is the shortest text that round-trips and never uses exponent notation.
            let _ = write!(self.buf, "{v}");
        } else {
            self.buf.push_str("null");
        }
        self
    }

    /// f32 value, written with its own shortest round-trip text.
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.sep();
        if v.is_finite() {
            let _ = write!(self.buf, "{v}");
        } else {
            self.buf.push_str("null");
        }
        self
    }

    /// Signed integer value.
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.sep();
        let _ = write!(self.buf, "{v}");
        self
    }

    /// Unsigned integer value.
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.sep();
        let _ = write!(self.buf, "{v}");
        self
    }

    /// Boolean value.
    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.sep();
        self.buf.push_str(if v { "true" } else { "false" });
        self
    }

    /// `null`.
    pub fn null(&mut self) -> &mut Self {
        self.sep();
        self.buf.push_str("null");
        self
    }

    fn push_escaped(&mut self, s: &str) {
        self.buf.push('"');
        let bytes = s.as_bytes();
        let mut run = 0;
        for (i, &b) in bytes.iter().enumerate() {
            let esc: Option<&str> = match b {
                b'"' => Some("\\\""),
                b'\\' => Some("\\\\"),
                b'\n' => Some("\\n"),
                b'\r' => Some("\\r"),
                b'\t' => Some("\\t"),
                0x08 => Some("\\b"),
                0x0C => Some("\\f"),
                0..=0x1F => None,
                _ => continue,
            };
            // Multi-byte UTF-8 never contains bytes below 0x80, so slicing here stays on char boundaries.
            self.buf.push_str(&s[run..i]);
            match esc {
                Some(e) => self.buf.push_str(e),
                None => {
                    let _ = write!(self.buf, "\\u{b:04x}");
                }
            }
            run = i + 1;
        }
        self.buf.push_str(&s[run..]);
        self.buf.push('"');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_nested_document() {
        let mut w = JsonWriter::new();
        w.begin_object();
        w.key("t").str("hud");
        w.key("pos").begin_array().f64(1.5).f64(-2.0).end_array();
        w.key("ok").bool(true);
        w.key("n").null();
        w.key("o").begin_object().key("a").i64(-3).end_object();
        w.end_object();
        assert_eq!(w.depth(), 0);
        assert_eq!(
            w.as_str(),
            r#"{"t":"hud","pos":[1.5,-2],"ok":true,"n":null,"o":{"a":-3}}"#
        );
    }

    #[test]
    fn escapes_and_non_finite() {
        let mut w = JsonWriter::new();
        w.begin_array();
        w.str("a\"b\\c\n\t\u{1}é😀");
        w.f64(f64::NAN).f32(f32::INFINITY).u64(u64::MAX);
        w.end_array();
        assert_eq!(
            w.as_str(),
            "[\"a\\\"b\\\\c\\n\\t\\u0001é😀\",null,null,18446744073709551615]"
        );
    }

    #[test]
    fn clear_reuses_capacity() {
        let mut w = JsonWriter::with_capacity(64);
        w.begin_array().i64(1).end_array();
        let cap = w.buf.capacity();
        w.clear();
        assert!(w.is_empty());
        w.begin_array().i64(2).end_array();
        assert_eq!(w.as_str(), "[2]");
        assert_eq!(w.buf.capacity(), cap);
    }

    #[test]
    fn top_level_scalar_and_empty_containers() {
        let mut w = JsonWriter::new();
        w.begin_object()
            .key("a")
            .begin_array()
            .end_array()
            .end_object();
        assert_eq!(w.as_str(), r#"{"a":[]}"#);
        let mut w = JsonWriter::new();
        w.f32(0.1);
        assert_eq!(w.as_str(), "0.1");
    }
}
