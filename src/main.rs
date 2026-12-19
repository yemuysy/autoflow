#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
mod settings_menu;
mod versions;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
type R<T> = Result<T, &'static str>;
fn cmd(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
fn folder() -> R<PathBuf> {
    let p = dirs::data_local_dir().ok_or("config")?.join("AutoFlow");
    fs::create_dir_all(&p).map_err(|_| "config")?;
    Ok(p)
}
fn save<T: serde::Serialize>(items: &T) -> R<()> {
    let dir = folder()?;
    let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|_| "config")?;
    serde_json::to_writer(&mut file, items).map_err(|_| "config")?;
    file.persist(dir.join("settings.json"))
        .map_err(|_| "config")?;
    Ok(())
}
fn load<T: serde::de::DeserializeOwned + Default>() -> R<T> {
    let f = folder()?.join("settings.json");
    if !f.exists() {
        return Ok(T::default());
    }
    serde_json::from_slice(&fs::read(f).map_err(|_| "config")?).map_err(|_| "config")
}
fn id(v: &Value) -> R<usize> {
    v["id"].as_u64().map(|i| i as usize).ok_or("missing")
}
fn open_path(path: &str) -> R<Value> {
    #[cfg(windows)]
    let mut c = cmd("explorer.exe");
    #[cfg(target_os = "linux")]
    let mut c = cmd("xdg-open");
    #[cfg(target_os = "macos")]
    let mut c = cmd("open");
    c.arg(path).spawn().map_err(|_| "openError")?;
    Ok(Value::Null)
}
// Register the cancellation flag before queueing work. A cancellation during
// configuration loading must survive until the first read of the input folder.
struct Request(Arc<AtomicBool>);
static ACTIVE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
impl Request {
    fn begin() -> R<Self> {
        let mut active = ACTIVE.lock().map_err(|_| "busy")?;
        if active.is_some() {
            return Err("busy");
        }
        let stop = Arc::new(AtomicBool::new(false));
        *active = Some(Arc::clone(&stop));
        Ok(Self(stop))
    }
    fn cancel() -> R<()> {
        if let Some(stop) = ACTIVE.lock().map_err(|_| "busy")?.as_ref() {
            stop.store(true, Ordering::Release);
        }
        Ok(())
    }
}
impl Drop for Request {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
        }
    }
}

#[tauri::command]
async fn call(op: String, data: Value) -> R<Value> {
    if op == "cancel" {
        Request::cancel()?;
        return Ok(Value::Null);
    }
    let request = Request::begin()?;
    tauri::async_runtime::spawn_blocking(move || dispatch(&op, &data, &request.0))
        .await
        .map_err(|_| "failed")?
}
fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .setup(|app| {
            settings_menu::install(app)?;
            Ok(())
        })
        .on_window_event(settings_menu::cleanup);
    builder
        .invoke_handler(tauri::generate_handler![
            #[cfg(target_os = "macos")]
            settings_menu::settings_language,
            #[cfg(target_os = "macos")]
            settings_menu::dismiss_settings,
            versions::release_info,
            versions::release_task,
            call
        ])
        .run(tauri::generate_context!())
        .expect("AutoFlow failed to start / 启动失败")
}
use autoflow::Job;
use std::sync::atomic::{AtomicBool, Ordering};
fn pick() -> R<Option<PathBuf>> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| dunce::canonicalize(p).map_err(|_| "missing"))
        .transpose()
}
fn dispatch(op: &str, data: &Value, stop: &AtomicBool) -> R<Value> {
    static CACHE: Mutex<autoflow::ScanCache> = Mutex::new(autoflow::ScanCache::new());
    let mut jobs: Vec<Job> = load()?;
    match op {
        "list" => (),
        "add" => {
            let Some(source) = pick()? else {
                return Ok(Value::Null);
            };
            let Some(dest) = pick()? else {
                return Ok(Value::Null);
            };
            let job = Job {
                source,
                dest,
                action: data["action"].as_str().ok_or("config")?.into(),
                trigger: data["trigger"].as_str().ok_or("config")?.into(),
                history: vec![],
            };
            job.validate()?;
            jobs.push(job);
            save(&jobs)?
        }
        "forget" => {
            let i = id(data)?;
            if i >= jobs.len() {
                return Err("missing");
            }
            jobs.remove(i);
            CACHE.lock().map_err(|_| "busy")?.clear();
            save(&jobs)?;
        }
        "preview" | "run" | "open" => {
            let j = jobs.get_mut(id(data)?).ok_or("missing")?;
            if op == "open" {
                return open_path(j.dest.to_str().ok_or("missing")?);
            }
            let scheduled = op == "run" && data["auto"].as_bool() == Some(true);
            let result = if scheduled {
                let mut cache = CACHE.lock().map_err(|_| "busy")?;
                j.run_scheduled(stop, &mut cache)
            } else {
                CACHE.lock().map_err(|_| "busy")?.clear();
                j.process(op == "run", stop)
            };
            if op == "run"
                && (!data["auto"].as_bool().unwrap_or(false)
                    || !matches!(&result,Ok(v) if v.is_empty()))
            {
                j.history.insert(0,json!({"time":chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),"count":result.as_ref().map(|v|v.len()).ok(),"error":result.as_ref().err()}));
                j.history.truncate(30);
                save(&jobs)?;
            }
            return Ok(json!(result?));
        }
        _ => return Err("failed"),
    }
    Ok(json!(jobs.iter().enumerate().map(|(id,j)|json!({"id":id,"name":j.source.file_name().unwrap_or_default().to_string_lossy(),"source":j.source,"dest":j.dest,"action":j.action,"trigger":j.trigger,"history":j.history})).collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_before_dispatch_is_scoped_to_one_request() {
        let pending = Request::begin().unwrap();
        assert!(matches!(Request::begin(), Err("busy")));
        Request::cancel().unwrap();
        assert!(pending.0.load(Ordering::Acquire));
        drop(pending);
        Request::cancel().unwrap();
        let next = Request::begin().unwrap();
        assert!(!next.0.load(Ordering::Acquire));
    }
}
