mod ocr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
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
        self.validate()?;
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
            let mut bytes = vec![];
            fs::File::open(&path)
                .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
                .map_err(|_| "read")?;
            if bytes.len() as u64 != meta.len() {
                continue;
            }
            let hash = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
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
            let out = format!("{stem}-{}.{suffix}", &hash[..16]);
            let dest = self.dest.join(&out);
            if dest.try_exists().map_err(|_| "write")? {
                continue;
            }
            if execute {
                let mut file = tempfile::NamedTempFile::new_in(&self.dest).map_err(|_| "write")?;
                if self.action == "ocr" {
                    let lines = ocr::extract(&path, false, stop)
                        .map_err(|_| "ocrError")?
                        .join("\n");
                    if lines.trim().is_empty() {
                        return Err("ocrError");
                    }
                    if fs::metadata(&path).and_then(|x| x.modified()).ok() != meta.modified().ok() {
                        continue;
                    }
                    bytes = lines.into_bytes()
                }
                if stop.load(Ordering::Relaxed) {
                    return Err("cancelled");
                }
                file.write_all(&bytes).map_err(|_| "write")?;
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
        fs::write(&src, "one").unwrap();
        fs::write(j.source.join(".env"), "skip").unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(j.process(false, &stop).unwrap().len(), 1);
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
}
