use crate::R;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, Metadata},
    io::{Read, Seek, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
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

type Hash = [u8; 32];

struct Seen {
    stamp: Stamp,
    digest: Hash,
    checked: Instant,
}
/// Process-local metadata for automatic runs only. No file content or settings are stored.
#[derive(Default)]
pub struct ScanCache {
    files: BTreeMap<Arc<Path>, Seen>,
    sizes: BTreeSet<(u64, Arc<Path>)>,
    last_sweep: Option<Instant>,
}
impl ScanCache {
    pub const fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            sizes: BTreeSet::new(),
            last_sweep: None,
        }
    }
    pub fn clear(&mut self) {
        self.files.clear();
        self.sizes.clear();
        self.last_sweep = None;
    }
    pub(super) fn recent(&self, path: &Path, stamp: &Stamp) -> Option<Hash> {
        let saved = self.files.get(path)?;
        (saved.stamp == *stamp && saved.checked.elapsed() < RECHECK).then_some(saved.digest)
    }
    pub(super) fn record(&mut self, path: &Path, stamp: &Stamp, digest: Hash) {
        if stamp.identity.is_none() || stamp.modified.is_none() {
            return;
        }
        // Repeating scans use the same order. A full flush or FIFO can miss
        // on every file in a 2,049-item loop. Favor costly reads, keep ties stable.
        let path = if let Some((key, old)) = self.files.remove_entry(path) {
            self.sizes.remove(&(old.stamp.bytes, Arc::clone(&key)));
            key
        } else {
            if self.files.len() >= MAX_RECORDS {
                if self
                    .last_sweep
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
                {
                    self.last_sweep = Some(Instant::now());
                    self.files.retain(|key, entry| {
                        if entry.checked.elapsed() < RECHECK {
                            return true;
                        }
                        self.sizes.remove(&(entry.stamp.bytes, Arc::clone(key)));
                        false
                    });
                }
                if self.files.len() >= MAX_RECORDS {
                    let Some((min, _)) = self.sizes.first() else {
                        return;
                    };
                    if stamp.bytes <= *min {
                        return;
                    }
                    let Some((_, evicted)) = self.sizes.pop_first() else {
                        return;
                    };
                    self.files.remove(&evicted);
                }
            }
            Arc::from(path)
        };
        self.sizes.insert((stamp.bytes, Arc::clone(&path)));
        self.files.insert(
            path,
            Seen {
                stamp: stamp.clone(),
                digest,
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
    block: &mut Vec<u8>,
) -> R<Option<Hash>> {
    f.rewind().map_err(|_| "read")?;
    pump(f, expected, dst, stop, block)
}
fn pump(
    input: &mut impl Read,
    expected: u64,
    mut dst: Option<&mut dyn Write>,
    stop: &AtomicBool,
    block: &mut Vec<u8>,
) -> R<Option<Hash>> {
    // Allocate lazily and reuse within this scan, including the verification pass.
    if block.is_empty() {
        block.resize(BLOCK, 0);
    }
    let mut digest = Sha256::new();
    let mut size = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("cancelled");
        }
        let n = match input.read(block) {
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
    Ok(Some(digest.finalize().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chunked_hash_rejects_size_changes() {
        let cancel = AtomicBool::new(false);
        let bytes = vec![9u8; 2 * BLOCK + 1];
        for len in [bytes.len() - 1, bytes.len() + 1] {
            assert!(pump(
                &mut bytes.as_slice(),
                len as u64,
                None,
                &cancel,
                &mut Vec::new()
            )
            .unwrap()
            .is_none());
        }
        let mut out = vec![];
        let hash = pump(
            &mut bytes.as_slice(),
            bytes.len() as u64,
            Some(&mut out),
            &cancel,
            &mut Vec::new(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, bytes);
        assert_eq!(hash, <[u8; 32]>::from(Sha256::digest(&bytes)));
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
                &stop,
                &mut Vec::new(),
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
        cache.record(path, &stamp, [0; 32]);
        assert_eq!(cache.recent(path, &stamp), Some([0; 32]));
        cache.files.get_mut(path).unwrap().checked = Instant::now() - RECHECK;
        assert_eq!(cache.recent(path, &stamp), None);
        cache.clear();
        assert!(cache.files.is_empty());
    }

    #[test]
    fn pressure_keeps_larger_entries_and_bounds_indexes() {
        let mut c = ScanCache::new();
        let mut stamp = Stamp {
            bytes: 4096,
            modified: Some(SystemTime::now()),
            identity: Some((1, 2, 3, 4)),
        };
        for n in 0..MAX_RECORDS {
            c.record(Path::new(&format!("key{n}")), &stamp, [1; 32]);
        }
        let stable = Path::new("key0");
        let extra = Path::new("overflow");
        c.record(extra, &stamp, [2; 32]);
        assert_eq!(c.recent(stable, &stamp), Some([1; 32]));
        assert_eq!(c.recent(extra, &stamp), None);
        stamp.bytes += 1;
        c.record(extra, &stamp, [3; 32]);
        assert_eq!(c.recent(extra, &stamp), Some([3; 32]));
        let previous = stamp.clone();
        stamp.identity = Some((1, 2, 3, 5));
        assert!(c.recent(extra, &stamp).is_none());
        stamp.bytes += 1;
        c.record(extra, &stamp, [4; 32]);
        assert!(c.recent(extra, &previous).is_none());
        assert_eq!(c.recent(extra, &stamp), Some([4; 32]));
        assert_eq!(c.files.len(), MAX_RECORDS);
        assert_eq!(c.sizes.len(), MAX_RECORDS);
        assert!(c
            .files
            .iter()
            .all(|(key, s)| c.sizes.contains(&(s.stamp.bytes, Arc::clone(key)))));
        c.files.get_mut(extra).unwrap().checked = Instant::now() - RECHECK;
        c.last_sweep = None;
        stamp.bytes = 1;
        let small = Path::new("new");
        c.record(small, &stamp, [5; 32]);
        assert_eq!(c.recent(small, &stamp), Some([5; 32]));
        assert!(!c.files.contains_key(extra));
        assert_eq!((c.files.len(), c.sizes.len()), (MAX_RECORDS, MAX_RECORDS));
        c.clear();
        assert!(c.files.is_empty() && c.sizes.is_empty() && c.last_sweep.is_none());
    }
}
