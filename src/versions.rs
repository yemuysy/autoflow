// Release metadata is user-initiated. The WebView cannot supply a URL or command.
use serde_json::{json, Value};
use std::process::Command;
const REPO: &str = "yemuysy/autoflow";
fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
fn parts(v: &str) -> Option<[u32; 3]> {
    let mut a = v.split('.');
    let mut n = [0; 3];
    for slot in &mut n {
        let x = a.next()?;
        if !x.bytes().all(|c| c.is_ascii_digit()) || x.len() > 8 {
            return None;
        }
        *slot = x.parse().ok()?;
    }
    a.next().is_none().then_some(n)
}
fn inspect() -> Result<Value, ()> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut c = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    let out = c
        .args([
            "-q",
            "-fsS",
            "--proto",
            "=https",
            "--max-time",
            "18",
            "--max-filesize",
            "2000000",
            &url,
        ])
        .output()
        .map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let release: Value = serde_json::from_slice(&out.stdout).map_err(|_| ())?;
    let v = release["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or(())?;
    let newer = parts(v).ok_or(())? > parts(current()).ok_or(())?;
    let name = format!("AutoFlow-v{v}-windows-x64.zip");
    let bytes = release["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|asset| asset["name"] == name))
        .and_then(|a| a["size"].as_u64());
    Ok(
        json!({"latest":v,"newer":newer,"bytes":bytes,"notes":release["body"].as_str().unwrap_or("").chars().take(1400).collect::<String>()}),
    )
}
#[tauri::command]
pub async fn release_info(check: bool) -> Result<Value, ()> {
    if !check {
        return Ok(
            json!({"version":current(),"windows":cfg!(all(windows,target_arch="x86_64")),"repo":REPO}),
        );
    }
    tauri::async_runtime::spawn_blocking(inspect)
        .await
        .map_err(|_| ())?
}
#[tauri::command]
pub fn release_task(rollback: bool, zh: bool, version: String) -> Result<(), ()> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(());
    }
    if !rollback && parts(&version).ok_or(())? <= parts(current()).ok_or(())? {
        return Err(());
    }
    let exe = std::env::current_exe().map_err(|_| ())?;
    let root = exe.parent().ok_or(())?;
    if exe.file_name().and_then(|x| x.to_str()) != Some("AutoFlow.exe") {
        return Err(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(())?)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        Command::new(shell)
            .current_dir(root)
            .creation_flags(0x10)
            .env("SUITE_MODE", if rollback { "rollback" } else { "install" })
            .env("SUITE_LANG", if zh { "zh" } else { "en" })
            .env("SUITE_VERSION", version)
            .args([
                "-NoProfile",
                "-Command",
                include_str!("../Manage-Version.ps1"),
            ])
            .spawn()
            .map_err(|_| ())?;
    }
    let _ = (zh, root);
    Ok(())
}
