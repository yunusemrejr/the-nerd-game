//! Save slots on disk, written atomically and independently of webview storage.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

pub const MAX_SAVE_BYTES: usize = 2 * 1024 * 1024;
const MAX_SLOT_LEN: usize = 32;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Slot names are `[a-z0-9_-]{1,32}`: no separators, no case tricks, no dots.
pub fn valid_slot(slot: &str) -> bool {
    !slot.is_empty()
        && slot.len() <= MAX_SLOT_LEN
        && slot.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

#[derive(Debug, Clone)]
pub struct SaveStore {
    root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveInfo {
    pub slot: String,
    pub modified_ms: u64,
}

impl SaveStore {
    pub fn new(root: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn path(&self, slot: &str) -> PathBuf {
        self.root.join(format!("{slot}.json"))
    }

    /// Writes `body` to a unique temp file in the saves directory, then renames
    /// it over the slot so a crash never leaves a half-written save.
    pub fn put(&self, slot: &str, body: &[u8]) -> std::io::Result<()> {
        if !valid_slot(slot) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid save slot",
            ));
        }
        if body.len() > MAX_SAVE_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "save body is larger than 2 MiB",
            ));
        }
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".{slot}.{}.{}.tmp", std::process::id(), id));
        let result = (|| {
            let mut file = fs::File::create(&temp)?;
            file.write_all(body)?;
            file.sync_all()?;
            fs::rename(&temp, self.path(slot))
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    pub fn get(&self, slot: &str) -> std::io::Result<Option<Vec<u8>>> {
        if !valid_slot(slot) {
            return Ok(None);
        }
        match fs::read(self.path(slot)) {
            Ok(data) => Ok(Some(data)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn delete(&self, slot: &str) -> std::io::Result<bool> {
        if !valid_slot(slot) {
            return Ok(false);
        }
        match fs::remove_file(self.path(slot)) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(err),
        }
    }

    pub fn list(&self) -> std::io::Result<Vec<SaveInfo>> {
        let mut saves = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(slot) = name.strip_suffix(".json") else {
                continue;
            };
            if !valid_slot(slot) {
                continue;
            }
            let modified_ms = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as u64)
                .unwrap_or(0);
            saves.push(SaveInfo {
                slot: slot.to_owned(),
                modified_ms,
            });
        }
        saves.sort_by(|a, b| a.slot.cmp(&b.slot));
        Ok(saves)
    }
}

#[cfg(test)]
fn scratch_dir(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("nerd-shell-saves-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    path
}

#[cfg(test)]
mod tests {
    use super::{scratch_dir, valid_slot, SaveStore, MAX_SAVE_BYTES};
    use std::fs;

    #[test]
    fn slot_names_are_restricted() {
        let max_length = "x".repeat(32);
        let too_long = "x".repeat(33);
        for good in ["a", "slot_1", "save-01", max_length.as_str()] {
            assert!(valid_slot(good), "{good:?} should be valid");
        }
        for bad in [
            "",
            "A",
            "with space",
            "../escape",
            "a/b",
            "a\\b",
            "a.json",
            too_long.as_str(),
            "é",
        ] {
            assert!(!valid_slot(bad), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn put_get_list_delete_round_trip() {
        let dir = scratch_dir("roundtrip");
        let store = SaveStore::new(dir.clone()).expect("create store");
        assert_eq!(store.get("slot").expect("get"), None);

        store.put("slot", b"{\"n\":1}").expect("first write");
        store.put("slot", b"{\"n\":2}").expect("overwrite");
        assert_eq!(store.get("slot").expect("get"), Some(b"{\"n\":2}".to_vec()));

        let listed = store.list().expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].slot, "slot");

        assert!(store.delete("slot").expect("delete"));
        assert!(!store.delete("slot").expect("delete missing"));
        assert_eq!(store.get("slot").expect("get"), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_oversize_and_invalid_slots() {
        let dir = scratch_dir("limits");
        let store = SaveStore::new(dir.clone()).expect("create store");
        assert!(store.put("../x", b"{}").is_err());
        assert!(store.put("big", &vec![b'0'; MAX_SAVE_BYTES + 1]).is_err());
        assert!(!store.path("big").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leftover_temp_files_do_not_appear_in_listing() {
        let dir = scratch_dir("temps");
        let store = SaveStore::new(dir.clone()).expect("create store");
        fs::write(dir.join(".slot.1.2.tmp"), b"partial").expect("write temp");
        assert!(store.list().expect("list").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
