//! Small on-disk cache with per-entry TTL.
//!
//! Entries are plain files whose modification time is the fetch time. Reads
//! report whether an entry is still fresh, so callers can show stale data
//! immediately and refresh it later instead of blocking on the network.

use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone)]
pub struct Cache {
    dir: PathBuf,
}

/// A cached value and whether it is still within its TTL.
pub struct Entry<T> {
    pub value: T,
    pub fresh: bool,
}

impl Cache {
    pub fn new(dir: &str) -> Self {
        Self {
            dir: PathBuf::from(dir),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, key: &str, ext: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{}.{}", safe, ext))
    }

    fn is_fresh(path: &Path, ttl_hours: u64) -> Option<bool> {
        let modified = std::fs::metadata(path).ok()?.modified().ok()?;
        let age = SystemTime::now()
            .duration_since(modified)
            .unwrap_or(Duration::ZERO);
        Some(age <= Duration::from_secs(ttl_hours.saturating_mul(3600)))
    }

    /// Reads an entry regardless of age.
    pub fn read<T: DeserializeOwned>(&self, key: &str, ttl_hours: u64) -> Option<Entry<T>> {
        let path = self.path(key, "json");
        let fresh = Self::is_fresh(&path, ttl_hours)?;
        let data = std::fs::read(&path).ok()?;
        let value = serde_json::from_slice(&data).ok()?;
        Some(Entry { value, fresh })
    }

    pub fn set<T: Serialize>(&self, key: &str, value: &T) {
        if let Ok(json) = serde_json::to_vec(value) {
            self.write_atomic(&self.path(key, "json"), &json);
        }
    }

    pub fn read_raw(&self, key: &str, ttl_hours: u64) -> Option<Entry<Vec<u8>>> {
        let path = self.path(key, "bin");
        let fresh = Self::is_fresh(&path, ttl_hours)?;
        let value = std::fs::read(&path).ok()?;
        Some(Entry { value, fresh })
    }

    pub fn set_raw(&self, key: &str, data: &[u8]) {
        self.write_atomic(&self.path(key, "bin"), data);
    }

    /// Write to a temporary file and rename, so concurrent readers (several
    /// terminals opening at once) never observe a half-written entry.
    fn write_atomic(&self, path: &Path, data: &[u8]) {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, data).is_ok() && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Takes an advisory lock file; returns `false` if another process holds
    /// a lock younger than `stale_after`.
    pub fn try_lock(&self, name: &str, stale_after: Duration) -> bool {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        let path = self.path(name, "lock");
        for _ in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return true,
                Err(_) => {
                    let age = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok())
                        .unwrap_or(Duration::ZERO);
                    if age < stale_after {
                        return false;
                    }
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        false
    }

    pub fn unlock(&self, name: &str) {
        let _ = std::fs::remove_file(self.path(name, "lock"));
    }

    /// Removes entries whose key starts with `prefix` (used to keep only the
    /// latest pre-rendered avatar).
    pub fn remove_prefix(&self, prefix: &str) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// Removes every cache file ghfetch created. Returns the number removed.
    pub fn clear(&self) -> std::io::Result<usize> {
        let mut removed = 0;
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ours = matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("json" | "bin" | "lock")
            ) || path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.starts_with("tmp"));
            if ours && path.is_file() && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        let _ = std::fs::remove_dir(&self.dir); // only succeeds if now empty
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cache(name: &str) -> Cache {
        let dir =
            std::env::temp_dir().join(format!("ghfetch-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Cache::new(dir.to_str().unwrap())
    }

    #[test]
    fn roundtrip_and_freshness() {
        let c = temp_cache("rt");
        c.set("profile_x", &vec![1u32, 2, 3]);
        assert!(c.read::<Vec<u32>>("profile_x", 1).unwrap().fresh);
        // TTL 0 makes everything stale, but `read` still returns it.
        std::thread::sleep(Duration::from_millis(5));
        let e = c.read::<Vec<u32>>("profile_x", 0).unwrap();
        assert!(!e.fresh);
        assert_eq!(e.value, vec![1, 2, 3]);
        c.set_raw("art_a", b"1");
        c.remove_prefix("art_");
        assert!(c.read_raw("art_a", 1).is_none());
        c.set_raw("img", b"abc");
        assert_eq!(c.read_raw("img", 1).unwrap().value, b"abc");
        assert_eq!(c.clear().unwrap(), 2);
        assert!(!c.dir().exists());
    }

    #[test]
    fn keys_are_sanitized() {
        let c = temp_cache("keys");
        let p = c.path("https://a/b?v=4", "bin");
        assert_eq!(p.file_name().unwrap(), "https___a_b_v_4.bin");
    }

    #[test]
    fn lock_is_exclusive_until_released() {
        let c = temp_cache("lock");
        assert!(c.try_lock("refresh", Duration::from_secs(60)));
        assert!(!c.try_lock("refresh", Duration::from_secs(60)));
        // A stale lock is taken over.
        assert!(c.try_lock("refresh", Duration::ZERO));
        c.unlock("refresh");
        assert!(c.try_lock("refresh", Duration::from_secs(60)));
        let _ = std::fs::remove_dir_all(c.dir());
    }
}
