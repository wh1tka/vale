#![cfg_attr(all(test, not(windows)), allow(dead_code))]
#![windows_subsystem = "windows"]
mod auth;
mod game;
mod local;
mod memory;
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::Client;
use serde_json::{json, Value as V};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock, Mutex,
    },
    time::Duration,
};
#[cfg(windows)]
use tauri::Manager;
const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
static PROGRESS: Mutex<V> = Mutex::new(V::Null);
static STATE: LazyLock<Mutex<V>> = LazyLock::new(|| Mutex::new(json!({"offline":true})));
static CANCEL_SIGNIN: AtomicBool = AtomicBool::new(false);
static CANCEL_JOB: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
#[tauri::command]
fn cancel_signin() {
    CANCEL_SIGNIN.store(true, Ordering::Release);
}
#[cfg(windows)]
#[tauri::command]
fn cancel_job() {
    CANCEL_JOB.store(true, Ordering::Release);
}
static LOCK: Mutex<()> = Mutex::new(());
static OFFLINE: AtomicBool = AtomicBool::new(true);
fn note(msg: &str) {
    *PROGRESS.lock().unwrap() = json!({"label":msg});
}
fn text(v: &V) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.is_empty())
        .context("Incomplete service response. Reconnect and retry.")
}
fn network(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|x| x.downcast_ref::<reqwest::Error>())
        .any(|e| e.is_connect() || e.is_timeout())
}
#[cfg(windows)]
#[tauri::command]
fn status() -> V {
    PROGRESS.lock().unwrap().clone()
}
#[cfg(windows)]
#[tauri::command]
fn snapshot() -> V {
    STATE.lock().unwrap().clone()
}
fn index(c: &Client, root: &Path) -> Result<V> {
    note("Loading Mojang’s version library…");
    let path = root.join("manifest.json");
    let request = (|| -> Result<V> {
        let m = c
            .get(MANIFEST)
            .timeout(Duration::from_secs(12))
            .send()?
            .error_for_status()?
            .json::<V>()?;
        ensure!(
            m["versions"].as_array().is_some_and(|a| !a.is_empty()),
            "Empty Mojang library."
        );
        Ok(m)
    })();
    match request {
        Ok(m) => {
            game::write(&path, &serde_json::to_vec(&m)?)?;
            OFFLINE.store(false, Ordering::Release);
            Ok(m)
        }
        Err(_) => {
            OFFLINE.store(true, Ordering::Release);
            Ok(serde_json::from_slice(&fs::read(path).context(
                "Connect to load the version library, then choose Settings → Reconnect.",
            )?)?)
        }
    }
}
fn enter_offline(root: &Path, verified: bool) -> Result<()> {
    ensure!(
        verified,
        "Sign in online once with a Java Edition account before using offline sign-in."
    );
    ensure!(
        root.join("manifest.json").is_file(),
        "Reconnect to cache the version library first."
    );
    game::write(&root.join("offline-mode"), b"local")?;
    OFFLINE.store(true, Ordering::Release);
    Ok(())
}
fn leave_offline(root: &Path) -> Result<()> {
    match fs::remove_file(root.join("offline-mode")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
/// Where the game folder for `id` lives: per-name for a local profile,
/// per-version otherwise. Mirrors the choice game::launch makes.
fn instance_path(root: &Path, id: &str) -> Result<PathBuf> {
    let id = game::safe(id)?;
    Ok(match local::Player::load(root)? {
        Some(p) => root.join("local-worlds").join(&p.id).join(id),
        None => root.join("instances").join(id),
    })
}
fn dir_size(p: &Path) -> u64 {
    fs::read_dir(p)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| {
                    let path = e.path();
                    if path.is_dir() {
                        dir_size(&path)
                    } else {
                        e.metadata().map(|m| m.len()).unwrap_or(0)
                    }
                })
                .sum()
        })
        .unwrap_or(0)
}
fn instance_op(root: &Path, op: &str, d: &V) -> Result<String> {
    let id = text(&d["id"])?;
    let path = instance_path(root, id)?;
    match op {
        // Worlds and options live here: removing them is the point.
        "instance_reset" => {
            if path.is_dir() {
                fs::remove_dir_all(&path)?;
            }
            Ok(format!(
                "Instance for {id} removed with its worlds and settings."
            ))
        }
        // Only the shared version files: worlds stay, files download again.
        "instance_repair" => {
            let dir = root.join("versions").join(game::safe(id)?);
            if dir.is_dir() {
                fs::remove_dir_all(&dir)?;
            }
            Ok(format!(
                "{id} files removed. They download again on the next play."
            ))
        }
        _ => bail!("Unknown instance action."),
    }
}
fn perform(c: &Client, root: &Path, op: &str, d: &V) -> Result<String> {
    if let Some(message) = local::dispatch(c, root, op, d)? {
        return Ok(message);
    }
    let offline = OFFLINE.load(Ordering::Acquire);
    match op {
        "start" if root.join("offline-mode").is_file() && auth::saved()?.is_some() => {
            OFFLINE.store(true, Ordering::Release);
        }
        "start" if !root.join("manifest.json").is_file() && auth::saved()?.is_none() => {
            // A first-run local profile must not wait on a network connection.
            OFFLINE.store(false, Ordering::Release);
        }
        "start" | "sync" => {
            index(c, root)?;
            if !OFFLINE.load(Ordering::Acquire) {
                leave_offline(root)?;
            } else if op == "sync" {
                bail!("Still offline. Check your connection, then try again.");
            }
        }
        "offline_login" => enter_offline(
            root,
            auth::saved()?.is_some_and(|a| a.provider() == "msa"),
        )?,
        "offline" => OFFLINE.store(true, Ordering::Release),
        "logout" => {
            auth::clear()?;
            leave_offline(root)?;
        }
        "login" => {
            if offline || !root.join("manifest.json").is_file() {
                index(c, root)?;
            }
            ensure!(
                !OFFLINE.load(Ordering::Acquire),
                "Reconnect before signing in."
            );
            auth::online(c, text(&d["client"])?, None)?;
            leave_offline(root)?;
            return Ok("Signed in. Choose Play to launch.".into());
        }
        "login_ely" => {
            auth::ely_login(
                c,
                text(&d["username"])?,
                d["password"].as_str().unwrap_or_default(),
                d["otp"].as_str().unwrap_or_default(),
            )?;
            // Bring the version library up to date when Mojang is reachable;
            // a cached copy stays usable when it is not.
            let _ = index(c, root);
            return Ok("Signed in with Ely.by. Choose Play to launch.".into());
        }
        "play" | "upload" => {
            let requested = d["ram"].as_u64().unwrap_or(0);
            if op == "play" {
                memory::checked(requested, memory::installed())?;
            }
            let a = auth::saved()?.context("Sign in with a licensed Microsoft account first.")?;
            if op == "upload" {
                ensure!(
                    a.provider() == "msa",
                    "Skin upload is available for Microsoft accounts."
                );
            }
            let session = if offline {
                None
            } else {
                match auth::resume(c, &a) {
                    Ok(s) => Some(s),
                    Err(e) if network(&e) => {
                        OFFLINE.store(true, Ordering::Release);
                        None
                    }
                    Err(e) => return Err(e),
                }
            };
            if op == "upload" {
                auth::upload(
                    c,
                    session
                        .as_ref()
                        .context("Offline · Reconnect to upload skins.")?,
                    d,
                )?;
                return Ok("Skin uploaded.".into());
            }
            let offline_auth = session.is_none();
            let s = session.unwrap_or(auth::Session {
                player: a,
                token: "0".into(),
            });
            let list: V = serde_json::from_slice(&fs::read(root.join("manifest.json"))?)?;
            let row = list["versions"]
                .as_array()
                .context("Reconnect to refresh the library.")?
                .iter()
                .find(|x| x["id"] == d["id"])
                .context("Choose a listed version.")?;
            let identity = if s.player.provider() == "ely" {
                game::Identity::Ely(&s)
            } else {
                game::Identity::Microsoft(&s, offline_auth)
            };
            game::launch(c, root, row, identity, requested)?;
        }
        "instance_reset" | "instance_repair" => return instance_op(root, op, d),
        _ => bail!("Unknown action."),
    }
    Ok(String::new())
}
fn publish(root: &Path, message: &str) -> Result<V> {
    let local = local::Player::load(root)?;
    let account = auth::saved()?;
    let name = match &local {
        Some(p) => Some(p.name.clone()),
        None => account.as_ref().map(|p| p.name.clone()),
    };
    let manifest: V = fs::read(root.join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut versions = vec![];
    let mut installed = vec![];
    for v in manifest["versions"].as_array().into_iter().flatten() {
        let id = text(&v["id"])?;
        if local::installed(root, id) {
            installed.push(id);
        }
        // A local profile may install while connected, so the picker lists
        // the whole library; the badge marks what is already on disk.
        versions.push(json!([id, v["type"]]));
    }
    let latest = if local.is_some() {
        installed
            .first()
            .copied()
            .map(|id| json!(id))
            .unwrap_or_else(|| manifest["latest"]["release"].clone())
    } else {
        manifest["latest"]["release"].clone()
    };
    let result = json!({
        "ramMax":memory::installed(),
        "versions":versions,
        "latest":latest,
        "installed":installed,
        "local":local.is_some(),
        "hasAccount":account.is_some(),
        "provider":account.as_ref().map(|a| a.provider()).unwrap_or_default(),
        "offline":OFFLINE.load(Ordering::Acquire),
        "name":name,
        "message":message
    });
    *STATE.lock().unwrap() = result.clone();
    Ok(result)
}
fn work(root: PathBuf, d: V) -> Result<V> {
    let _guard = LOCK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Another operation is still active."))?;
    fs::create_dir_all(&root)?;
    let file_lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("job.lock"))?;
    file_lock
        .try_lock()
        .context("Close the other running copy of Vale before continuing.")?;
    CANCEL_SIGNIN.store(false, Ordering::Release);
    CANCEL_JOB.store(false, Ordering::Release);
    let c = Client::builder()
        .user_agent("Vale/0.1.2 (Windows)")
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(240))
        .build()?;
    let result = perform(&c, &root, text(&d["op"])?, &d);
    if result.as_ref().is_err_and(network) {
        OFFLINE.store(true, Ordering::Release);
    }
    let state = publish(&root, result.as_deref().unwrap_or_default())?;
    result?;
    Ok(state)
}
#[cfg(windows)]
#[tauri::command]
async fn action(app: tauri::AppHandle, payload: V) -> Result<V, String> {
    let root = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || work(root, payload))
        .await
        .map_err(|_| "Launcher task stopped. Restart Vale.".to_string())?
        .map_err(|e| format!("{e:#}"))
}
#[cfg(windows)]
#[tauri::command]
fn instance(app: tauri::AppHandle, id: String) -> Result<V, String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let path = instance_path(&root, &id).map_err(|e| format!("{e:#}"))?;
    let worlds = ["saves", ".minecraft/saves"]
        .iter()
        .map(|s| path.join(s))
        .find(|p| p.is_dir());
    let world_count = worlds
        .as_ref()
        .map(|w| {
            fs::read_dir(w)
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .count()
                })
                .unwrap_or(0)
        })
        .unwrap_or(0);
    Ok(json!({
        "path": path.display().to_string(),
        "size": dir_size(&path),
        "exists": path.is_dir(),
        "worlds": worlds.map(|w| w.display().to_string()),
        "worldCount": world_count,
    }))
}
#[cfg(windows)]
#[tauri::command]
fn open_instance(app: tauri::AppHandle, id: String, target: String) -> Result<(), String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let base = instance_path(&root, &id).map_err(|e| format!("{e:#}"))?;
    let path = match target.as_str() {
        "root" => base,
        "worlds" => ["saves", ".minecraft/saves"]
            .iter()
            .map(|s| base.join(s))
            .find(|p| p.is_dir())
            .context("No worlds folder yet.")
            .map_err(|e| e.to_string())?,
        _ => return Err("Unknown folder.".into()),
    };
    if !path.is_dir() {
        return Err("This folder does not exist yet.".into());
    }
    open::that(&path).map_err(|e| format!("Cannot open the folder: {e}"))
}
/// Wallpaper images live next to the other app data as `wallpaper.<ext>`;
/// the renderer only ever receives a data URL, so no file: or asset: URLs
/// and no extra CSP surface. Kept fully local: nothing is uploaded.
const WALLPAPER_LIMIT: u64 = 12_000_000;
fn mime_for(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}
fn wallpaper_file(root: &Path) -> Option<(PathBuf, &'static str)> {
    let rd = fs::read_dir(root).ok()?;
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if let Some(ext) = name.strip_prefix("wallpaper.") {
            if e.path().is_file() {
                if let Some(mime) = mime_for(ext) {
                    return Some((e.path(), mime));
                }
            }
        }
    }
    None
}
fn wallpaper_data(path: &Path, mime: &str) -> Result<String> {
    let bytes = fs::read(path)?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}
#[cfg(windows)]
#[tauri::command]
fn wallpaper(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    match wallpaper_file(&root) {
        Some((path, mime)) => wallpaper_data(&path, mime)
            .map(Some)
            .map_err(|e| format!("{e:#}")),
        None => Ok(None),
    }
}
#[cfg(windows)]
#[tauri::command]
fn set_wallpaper(app: tauri::AppHandle, data: String, ext: String) -> Result<String, String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let ext = match ext.to_lowercase().as_str() {
        "jpeg" => "jpg".to_string(),
        other => other.to_string(),
    };
    let mime = mime_for(&ext).ok_or("Choose a PNG, JPEG, WebP or GIF image.")?;
    let bytes = STANDARD
        .decode(data.trim())
        .map_err(|_| "That image could not be decoded.".to_string())?;
    if bytes.len() as u64 > WALLPAPER_LIMIT {
        return Err("That image is too large. Use one under 12 MB.".into());
    }
    let valid = match ext.as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "gif" => bytes.starts_with(b"GIF8"),
        "webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    };
    if !valid {
        return Err("That file is not a valid image of the declared format.".into());
    }
    // One wallpaper at a time: clear any previous image first.
    if let Ok(rd) = fs::read_dir(&root) {
        for e in rd.filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("wallpaper.") && e.path().is_file() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    fs::write(root.join(format!("wallpaper.{ext}")), &bytes).map_err(|e| e.to_string())?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(&bytes)))
}
#[cfg(windows)]
#[tauri::command]
fn remove_wallpaper(app: tauri::AppHandle) -> Result<(), String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    if let Ok(rd) = fs::read_dir(&root) {
        for e in rd.filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("wallpaper.") && e.path().is_file() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    Ok(())
}
#[cfg(windows)]
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            action,
            status,
            snapshot,
            cancel_signin,
            cancel_job,
            instance,
            open_instance,
            wallpaper,
            set_wallpaper,
            remove_wallpaper
        ])
        .run(tauri::generate_context!())
        .expect("Cannot start Vale");
}

#[cfg(test)]
mod offline_tests {
    use super::*;
    #[test]
    fn offline_preference_requires_both_profile_and_library() -> Result<()> {
        let root = std::env::temp_dir().join(format!("vale-offline-test-{}", std::process::id()));
        fs::create_dir_all(&root)?;
        assert!(enter_offline(&root, true).is_err());
        game::write(&root.join("manifest.json"), b"{}")?;
        assert!(enter_offline(&root, false).is_err());
        assert!(!root.join("offline-mode").exists());
        enter_offline(&root, true)?;
        assert!(root.join("offline-mode").exists());
        leave_offline(&root)?;
        leave_offline(&root)?;
        assert!(!root.join("offline-mode").exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
