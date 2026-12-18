use crate::R;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, Metadata},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

const BLOCK: usize = 128 * 1024;
const MAX_RECORDS: usize = 2048;
const RECHECK: Duration = Duration::from_secs(15 * 60);

#[derive(PartialEq, Eq, Clone)]
pub(super) struct Stamp {
    bytes: u64,
    modified: Option<SystemTime>,
    identity: Option<(u64, u64, i64, i64)>,
}
#[cfg(unix)]
fn identity(_: &File, meta: &Metadata) -> Option<(u64, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()))
}
#[cfg(windows)]
fn identity(file: &File, _: &Metadata) -> Option<(u64, u64, i64, i64)> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let mut basic = FILE_BASIC_INFO::default();
    let mut id = BY_HANDLE_FILE_INFORMATION::default();
    let handle = HANDLE(file.as_raw_handle());
    unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            std::mem::size_of_val(&basic) as u32,
        )
        .ok()?;
        GetFileInformationByHandle(handle, &mut id).ok()?;
    }
    let index = ((id.nFileIndexHigh as u64) << 32) | id.nFileIndexLow as u64;
    (basic.ChangeTime > 0 && index != 0).then_some((
        id.dwVolumeSerialNumber as u64,
        index,
        basic.ChangeTime,
        basic.CreationTime,
    ))
}
#[cfg(not(any(windows, unix)))]
fn identity(_: &File, _: &Metadata) -> Option<(u64, u64, i64, i64)> {
    None
}

impl Stamp {
    pub(super) fn read(f: &File) -> R<Self> {
        let meta = f.metadata().map_err(|_| "read")?;
        if !meta.is_file() {
            return Err("read");
        }
        Ok(Self {
            bytes: meta.len(),
            modified: meta.modified().ok(),
            identity: identity(f, &meta),
        })
    }
    pub(super) fn consistent(&self, meta: &Metadata) -> bool {
        self.bytes == meta.len() && self.modified == meta.modified().ok()
    }
    pub(super) fn still_current(&self, f: &File, path: &Path) -> bool {
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && self.consistent(&m))
        {
            return false;
        }
        Self::read(f).as_ref() == Ok(self)
            && File::open(path)
                .and_then(|cur| {
                    cur.metadata()
                        .map(|m| self.consistent(&m) && identity(&cur, &m) == self.identity)
                })
                .unwrap_or(false)
    }
}

struct Seen {
    stamp: Stamp,
    digest: String,
    checked: Instant,
}
/// Process-local metadata for automatic runs only. No file content or settings are stored.
#[derive(Default)]
pub struct ScanCache {
    files: BTreeMap<PathBuf, Seen>,
}
impl ScanCache {
    pub const fn new() -> Self {
        Self {
            files: BTreeMap::new(),
        }
    }
    pub fn clear(&mut self) {
        self.files.clear()
    }
    pub(super) fn recent(&self, path: &Path, stamp: &Stamp) -> Option<&str> {
        let saved = self.files.get(path)?;
        (saved.stamp == *stamp && saved.checked.elapsed() < RECHECK).then_some(&saved.digest)
    }
    pub(super) fn record(&mut self, path: &Path, stamp: &Stamp, digest: &str) {
        if stamp.identity.is_none() || stamp.modified.is_none() {
            return;
        }
        if self.files.len() >= MAX_RECORDS && !self.files.contains_key(path) {
            // Bound memory without turning a capacity miss into a linear eviction scan.
            self.files.clear();
        }
        self.files.insert(
            path.to_owned(),
            Seen {
                stamp: stamp.clone(),
                digest: digest.to_owned(),
                checked: Instant::now(),
            },
        );
    }
}

/// Hash and optionally write the same bytes. A short read or growth means the file
/// changed during the scan. Never publish such a partial result.
pub(super) fn transfer(
    f: &mut File,
    expected: u64,
    dst: Option<&mut dyn Write>,
    stop: &AtomicBool,
) -> R<Option<String>> {
    f.rewind().map_err(|_| "read")?;
    pump(f, expected, dst, stop)
}
fn pump(
    input: &mut impl Read,
    expected: u64,
    mut dst: Option<&mut dyn Write>,
    stop: &AtomicBool,
) -> R<Option<String>> {
    let mut block = vec![0; BLOCK];
    let mut digest = Sha256::new();
    let mut size = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("cancelled");
        }
        let n = match input.read(&mut block) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err("read"),
        };
        size += n as u64;
        if size > expected {
            return Ok(None);
        }
        digest.update(&block[..n]);
        if let Some(w) = dst.as_deref_mut() {
            w.write_all(&block[..n]).map_err(|_| "write")?;
        }
    }
    if size != expected {
        return Ok(None);
    }
    Ok(Some(
        digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chunked_hash_rejects_size_changes() {
        let cancel = AtomicBool::new(false);
        let bytes = vec![9u8; 2 * BLOCK + 1];
        for len in [bytes.len() - 1, bytes.len() + 1] {
            assert!(pump(&mut bytes.as_slice(), len as u64, None, &cancel)
                .unwrap()
                .is_none());
        }
        let mut out = vec![];
        let hash = pump(
            &mut bytes.as_slice(),
            bytes.len() as u64,
            Some(&mut out),
            &cancel,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, bytes);
        assert_eq!(
            hash,
            Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
    }
    #[test]
    fn cancellation_interrupts_in_the_middle_of_one_file() {
        let stop = AtomicBool::new(false);
        struct StopAfterWrite<'a>(&'a AtomicBool);
        impl Write for StopAfterWrite<'_> {
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.store(true, Ordering::Relaxed);
                Ok(b.len())
            }
        }
        let mut out = StopAfterWrite(&stop);
        assert_eq!(
            pump(
                &mut std::io::repeat(0),
                4 * BLOCK as u64,
                Some(&mut out),
                &stop
            ),
            Err("cancelled")
        );
    }
    #[test]
    fn expiry_does_not_slide_with_repeated_hits() {
        let mut cache = ScanCache::default();
        let path = Path::new("sample");
        let stamp = Stamp {
            bytes: 42,
            modified: Some(SystemTime::now()),
            identity: Some((1, 2, 3, 4)),
        };
        cache.record(path, &stamp, "abcd");
        assert_eq!(cache.recent(path, &stamp), Some("abcd"));
        cache.files.get_mut(path).unwrap().checked = Instant::now() - RECHECK;
        assert_eq!(cache.recent(path, &stamp), None);
        cache.clear();
        assert!(cache.files.is_empty());
    }
}
