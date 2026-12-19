mod ocr;
use serde::{Deserialize, Serialize};
mod stream;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
pub use stream::ScanCache;
use stream::{transfer, Stamp};
type R<T> = Result<T, &'static str>;
#[derive(Serialize, Deserialize, Clone)]
pub struct Job {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub action: String,
    pub trigger: String,
    pub history: Vec<serde_json::Value>,
}
const LIMIT: u64 = 32 * 1024 * 1024;
impl Job {
    pub fn validate(&self) -> R<()> {
        if !matches!(self.trigger.as_str(), "manual" | "arrival" | "timer")
            || !matches!(self.action.as_str(), "ocr" | "copy")
        {
            return Err("config");
        }
        for p in [&self.source, &self.dest] {
            if !p.is_dir() || dunce::canonicalize(p).map_err(|_| "missing")? != *p {
                return Err("missing");
            }
        }
        if self.source.starts_with(&self.dest) || self.dest.starts_with(&self.source) {
            return Err("overlap");
        }
        Ok(())
    }
    pub fn process(&self, execute: bool, stop: &AtomicBool) -> R<Vec<String>> {
        self.scan(execute, stop, None)
    }
    pub fn run_scheduled(&self, stop: &AtomicBool, cache: &mut ScanCache) -> R<Vec<String>> {
        if self.trigger == "manual" {
            return Err("config");
        }
        self.scan(true, stop, Some(cache))
    }
    fn scan(
        &self,
        execute: bool,
        stop: &AtomicBool,
        mut cache: Option<&mut ScanCache>,
    ) -> R<Vec<String>> {
        if stop.load(Ordering::Relaxed) {
            return Err("cancelled");
        }
        self.validate()?;
        let mut block = Vec::new();
        let mut files = vec![];
        let mut seen = 0;
        for entry in fs::read_dir(&self.source).map_err(|_| "missing")? {
            if stop.load(Ordering::Relaxed) {
                return Err("cancelled");
            }
            let entry = entry.map_err(|_| "read")?;
            if !entry.file_type().map_err(|_| "read")?.is_file() {
                continue;
            }
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name.starts_with('~') {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let image = matches!(ext.as_str(), "jpg" | "jpeg" | "png");
            if !image
                && !(self.action == "copy" && matches!(ext.as_str(), "txt" | "md" | "pdf" | "csv"))
            {
                continue;
            }
            let meta = entry.metadata().map_err(|_| "read")?;
            if meta.len() == 0 || meta.len() > LIMIT {
                continue;
            }
            seen += 1;
            if seen > 500 {
                return Err("limit");
            }
            if self.trigger == "arrival"
                && meta
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|v| v.as_secs() < 3)
            {
                continue;
            }
            let mut source = fs::File::open(&path).map_err(|_| "read")?;
            let stamp = Stamp::read(&source)?;
            if !stamp.consistent(&meta) {
                continue;
            }
            let cached = cache.as_ref().and_then(|c| c.recent(&path, &stamp));
            let hash = if let Some(hash) = cached {
                hash
            } else {
                let Some(hash) = transfer(&mut source, meta.len(), None, stop, &mut block)? else {
                    continue;
                };
                if !stamp.still_current(&source, &path) {
                    continue;
                }
                if let Some(c) = cache.as_mut() {
                    c.record(&path, &stamp, hash);
                }
                hash
            };
            let stem = path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .chars()
                .take(50)
                .collect::<String>();
            let suffix = if self.action == "ocr" {
                "ocr.txt"
            } else {
                &ext
            };
            // Keep existing output filenames and compare all 32 bytes when writing.
            let prefix = u64::from_be_bytes(hash[..8].try_into().unwrap());
            let out = format!("{stem}-{prefix:016x}.{suffix}");
            let dest = self.dest.join(&out);
            if dest.try_exists().map_err(|_| "write")? {
                continue;
            }
            if execute {
                let mut file = tempfile::NamedTempFile::new_in(&self.dest).map_err(|_| "write")?;
                if self.action == "ocr" {
                    let result = ocr::extract(&path, false, stop);
                    if stop.load(Ordering::Relaxed) {
                        return Err("cancelled");
                    }
                    let lines = result.map_err(|_| "ocrError")?.join("\n");
                    if lines.trim().is_empty() {
                        return Err("ocrError");
                    }
                    file.write_all(lines.as_bytes()).map_err(|_| "write")?;
                } else if transfer(&mut source, meta.len(), Some(&mut file), stop, &mut block)?
                    != Some(hash)
                {
                    if let Some(c) = cache.as_mut() {
                        c.clear();
                    }
                    continue;
                }
                if stop.load(Ordering::Relaxed) {
                    return Err("cancelled");
                }
                if !stamp.still_current(&source, &path) {
                    continue;
                }
                file.persist_noclobber(dest).map_err(|_| "write")?;
            }
            files.push(format!("{name}  →  {out}"))
        }
        files.sort();
        Ok(files)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_batch() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut j = Job {
            source: dunce::canonicalize(a.path()).unwrap(),
            dest: dunce::canonicalize(b.path()).unwrap(),
            action: "copy".into(),
            trigger: "manual".into(),
            history: vec![],
        };
        let src = j.source.join("笔记.txt");
        assert_eq!(j.process(true, &AtomicBool::new(true)), Err("cancelled"));
        fs::write(&src, "one").unwrap();
        fs::write(j.source.join(".env"), "skip").unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(
            j.process(false, &stop).unwrap(),
            ["笔记.txt  →  笔记-7692c3ad3540bb80.txt"]
        );
        assert_eq!(fs::read_dir(&j.dest).unwrap().count(), 0);
        assert_eq!(j.process(true, &stop).unwrap().len(), 1);
        assert!(j.process(true, &stop).unwrap().is_empty());
        assert_eq!(fs::read_to_string(&src).unwrap(), "one");
        fs::write(src, "two").unwrap();
        assert_eq!(j.process(true, &stop).unwrap().len(), 1);
        assert_eq!(fs::read_dir(&j.dest).unwrap().count(), 2);
        assert!(j.process(true, &AtomicBool::new(true)).is_err());
        j.dest = j.source.clone();
        assert_eq!(j.validate(), Err("overlap"))
    }

    #[test]
    fn scheduled_copy_rechecks_changed_input_and_removed_output() {
        let root = tempfile::tempdir().unwrap();
        let dir = dunce::canonicalize(root.path()).unwrap();
        let mut job = Job {
            source: dir.join("in"),
            dest: dir.join("out"),
            trigger: "timer".into(),
            action: "copy".into(),
            history: vec![],
        };
        fs::create_dir(&job.source).unwrap();
        fs::create_dir(&job.dest).unwrap();
        let path = job.source.join("测试.txt");
        fs::write(&path, "one").unwrap();
        let stop = AtomicBool::new(false);
        let mut cache = ScanCache::default();
        assert_eq!(job.run_scheduled(&stop, &mut cache).unwrap().len(), 1);
        assert!(job.run_scheduled(&stop, &mut cache).unwrap().is_empty());
        let out = fs::read_dir(&job.dest)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::remove_file(&out).unwrap();
        assert_eq!(job.run_scheduled(&stop, &mut cache).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&out).unwrap(), "one");
        let previous = fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        fs::write(&path, "two").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(previous)
            .unwrap();
        assert_eq!(job.run_scheduled(&stop, &mut cache).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&out).unwrap(), "one");
        assert_eq!(fs::read_dir(&job.dest).unwrap().count(), 2);
        job.trigger = "manual".into();
        assert_eq!(job.run_scheduled(&stop, &mut cache), Err("config"));
    }
}
