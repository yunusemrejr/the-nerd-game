//! Unpacks the curriculum that `build.rs` packed into the binary.
//!
//! The content is text that repeats itself, and most of the WebAssembly file
//! would be made of it. `build.rs` strips the indentation and packs all files
//! into one block; this is the other half, small enough to be worth it. The
//! build unpacks its own result and compares, so what loads is what was written.
//!
//! The format is the LZ4 block layout. A token holds two lengths in its nibbles:
//! literal bytes to copy, then a match (4 bytes and up) at a two-byte distance
//! back in the output. A nibble of 15 goes on in the bytes that follow.

/// The bytes of a packed block, or `None` when it is cut short or damaged.
/// `size` is the length of the result, known from the build.
pub fn unpack(packed: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    let mut rest = packed;
    while !rest.is_empty() {
        let token = usize::from(take(&mut rest, 1)?[0]);
        let literals = length(token >> 4, &mut rest)?;
        out.extend_from_slice(take(&mut rest, literals)?);
        if rest.is_empty() {
            break; // the last run has no match after it
        }
        let back = take(&mut rest, 2)?;
        let back = usize::from(back[0]) | usize::from(back[1]) << 8;
        let copy = length(token & 15, &mut rest)? + 4;
        let start = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + copy > size {
            return None;
        }
        // The match may run into the bytes it is writing: that is how runs are stored.
        for at in start..start + copy {
            out.push(out[at]);
        }
    }
    (out.len() == size).then_some(out)
}

fn take<'a>(rest: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (head, tail) = rest.split_at_checked(count)?;
    *rest = tail;
    Some(head)
}

fn length(nibble: usize, rest: &mut &[u8]) -> Option<usize> {
    let mut total = nibble;
    if nibble == 15 {
        loop {
            let more = take(rest, 1)?[0];
            total = total.checked_add(usize::from(more))?;
            if more != 255 {
                break;
            }
        }
    }
    Some(total)
}

/// Splits the unpacked text into `(path, document)` pairs: each file is a line
/// with its path and length, then the document itself.
pub fn files(text: &str) -> Option<Vec<(&str, &str)>> {
    let mut files = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (head, tail) = rest.split_once('\n')?;
        let (path, size) = head.split_once(' ')?;
        let (document, next) = tail.split_at_checked(size.parse().ok()?)?;
        files.push((path, document));
        rest = next;
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_matches_and_runs() {
        // "abcd", then 4 bytes from 4 back, then a run of one byte 20 long, then "e".
        let mut block = vec![0x40, b'a', b'b', b'c', b'd', 4, 0];
        block.extend([0x1F, b'x', 1, 0, 0]);
        block.extend([0x10, b'e']);
        let want = format!("abcdabcdx{}e", "x".repeat(19));
        assert_eq!(unpack(&block, want.len()).unwrap(), want.as_bytes());
    }

    #[test]
    fn long_lengths_go_on_in_the_next_bytes() {
        let text = vec![b'q'; 15 + 255 + 3];
        let mut block = vec![0xF0, 255, 3];
        block.extend(&text);
        assert_eq!(unpack(&block, text.len()).unwrap(), text);
    }

    #[test]
    fn damaged_blocks_are_refused() {
        for (block, size) in [
            (&[0x40u8, b'a'][..], 4),        // literals cut short
            (&[0x10, b'a', 9, 0], 5),        // points before the start
            (&[0x10, b'a', 0, 0], 5),        // points at itself
            (&[0x10, b'a', 1], 5),           // half a distance
            (&[0x1F, b'a', 1, 0, 255], 300), // length never ends
            (&[0x1F, b'a', 1, 0, 200], 6),   // longer than promised
            (&[0x10, b'a'], 2),              // shorter than promised
            (&[], 1),
        ] {
            assert_eq!(unpack(block, size), None, "{block:?}");
        }
    }

    #[test]
    fn files_split_by_their_header() {
        assert_eq!(
            files("a/b.json 3\n[1]c.json 4\né é"),
            None,
            "a length inside a letter or past the end"
        );
        assert_eq!(
            files("a/b.json 3\n[1]c.json 5\né é"),
            Some(vec![("a/b.json", "[1]"), ("c.json", "é é")])
        );
        assert_eq!(files("no header"), None);
    }
}
