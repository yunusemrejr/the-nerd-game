//! Outbound UI message queue. Buffers are recycled, so steady-state messaging allocates nothing.

use nerd_json::JsonWriter;
use std::collections::VecDeque;

const MAX_QUEUED: usize = 64;

/// Queue of JSON messages for the page; the head is exposed through `poll` and `msg_ptr`.
#[derive(Default)]
pub struct UiBridge {
    queue: VecDeque<Vec<u8>>,
    pool: Vec<Vec<u8>>,
    current: Vec<u8>,
    writer: JsonWriter,
}

impl UiBridge {
    /// Build one message with `f` and queue it. The oldest message is dropped when the page falls far behind.
    pub fn send(&mut self, f: impl FnOnce(&mut JsonWriter)) {
        self.writer.clear();
        f(&mut self.writer);
        let mut buf = self.pool.pop().unwrap_or_default();
        buf.clear();
        buf.extend_from_slice(self.writer.as_bytes());
        if self.queue.len() >= MAX_QUEUED {
            if let Some(old) = self.queue.pop_front() {
                self.pool.push(old);
            }
        }
        self.queue.push_back(buf);
    }

    /// Queue `{"t":"toast","text":..}` or `{"t":"error","message":..}` (field names per docs/BRIDGE.md).
    /// The text is cleaned at this boundary, so no control character or brace reaches the page.
    pub fn send_text(&mut self, kind: &str, text: &str) {
        let field = if kind == "error" { "message" } else { "text" };
        let text = crate::bridge::clean_text(text);
        self.send(|w| {
            w.begin_object()
                .key("t")
                .str(kind)
                .key(field)
                .str(&text)
                .end_object();
        });
    }

    /// Move the next message into the current slot and return its length (0 when empty).
    pub fn poll(&mut self) -> u32 {
        let old = std::mem::take(&mut self.current);
        if old.capacity() > 0 {
            self.pool.push(old);
        }
        match self.queue.pop_front() {
            Some(m) => {
                self.current = m;
                self.current.len() as u32
            }
            None => 0,
        }
    }

    /// Address of the current message bytes.
    pub fn msg_ptr(&self) -> u32 {
        self.current.as_ptr() as usize as u32
    }

    /// The message returned by the last `poll`, for in-crate tests.
    pub fn current_bytes(&self) -> &[u8] {
        &self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_poll_and_recycling() {
        let mut u = UiBridge::default();
        assert_eq!(u.poll(), 0);
        u.send_text("toast", "a");
        u.send_text("toast", "b");
        assert_eq!(u.poll() as usize, u.current.len());
        assert_eq!(
            std::str::from_utf8(&u.current).unwrap(),
            r#"{"t":"toast","text":"a"}"#
        );
        u.poll();
        assert!(std::str::from_utf8(&u.current).unwrap().contains("\"b\""));
        assert_eq!(u.poll(), 0);
    }

    #[test]
    fn queue_is_bounded_dropping_oldest() {
        let mut u = UiBridge::default();
        for i in 0..200 {
            u.send(|w| {
                w.begin_object().key("n").i64(i).end_object();
            });
        }
        let mut n = 0;
        while u.poll() > 0 {
            n += 1;
        }
        assert_eq!(n, MAX_QUEUED);
    }
}
