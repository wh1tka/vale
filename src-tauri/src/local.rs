//! A local profile is not a Microsoft identity. It has no keyring entry,
//! bearer token, refresh credential or authority to install or upload.
use super::*;
use md5::{Digest, Md5};
const FILE: &str = "local-player.txt";
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub name: String,
    pub id: String,
}
impl Player {
    pub fn parse(raw: &str) -> Result<Self> {
        let name = raw.trim();
        ensure!(
            (3..=16).contains(&name.len())
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Use 3–16 letters (A–Z), numbers or underscores."
        );
        // Name-based UUID for the local player data, matching Java nameUUIDFromBytes.
        let mut id = Md5::digest(format!("OfflinePlayer:{name}").as_bytes());
        id[6] = (id[6] & 15) | 48;
        id[8] = (id[8] & 63) | 128;
        Ok(Self {
            name: name.to_owned(),
            id: format!("{id:x}"),
        })
    }
    pub fn select(root: &Path, name: &str) -> Result<()> {
        let p = Self::parse(name)?;
        game::write(&root.join(FILE), p.name.as_bytes())?;
        Ok(())
    }
    pub fn load(root: &Path) -> Result<Option<Self>> {
        match fs::read_to_string(root.join(FILE)) {
            Ok(n) => Ok(Some(Self::parse(&n)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    pub fn leave(root: &Path) -> Result<()> {
        match fs::remove_file(root.join(FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}
pub fn installed(root: &Path, id: &str) -> bool {
    if id.contains('/') || game::safe(id).is_err() {
        return false;
    }
    let dir = root.join("versions").join(id);
    ["ready", "version.json", "client.jar"]
        .iter()
        .all(|f| dir.join(f).is_file())
}
fn perform(c: &Client, root: &Path, op: &str, d: &V, player: Player) -> Result<String> {
    match op {
        "start" => {
            // Refresh the cached library when it exists (or when the last
            // check said we were online), but never block startup on the
            // network: a first offline run loads versions through Reconnect.
            if root.join("manifest.json").is_file() || !OFFLINE.load(Ordering::Acquire) {
                let _ = index(c, root);
            }
        }
        "offline" => OFFLINE.store(true, Ordering::Release),
        "sync" => {
            index(c, root)?;
            ensure!(
                !OFFLINE.load(Ordering::Acquire),
                "Still offline. Check your connection, then try again."
            );
        }
        "leave_local" => Player::leave(root)?,
        "play" => {
            let id = text(&d["id"])?;
            let rows: V = serde_json::from_slice(
                &fs::read(root.join("manifest.json"))
                    .context("Connect to load the version library, then choose Reconnect.")?,
            )?;
            let row = rows["versions"]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["id"] == id))
                .context("Choose a listed version.")?;
            let ram = memory::checked(d["ram"].as_u64().unwrap_or_default(), memory::installed())?;
            // While connected, missing files download and verify like any
            // other install; offline launches need a completed installation.
            game::launch(c, root, row, game::Identity::Local(&player), ram)?;
        }
        "login" | "login_ely" => bail!("Leave the local profile first to sign in."),
        _ => bail!("Not available in local mode. Leave the local profile first."),
    }
    Ok(String::new())
}
// Dispatch before reading any credential, refreshing a library, or calling an API.
pub fn dispatch(c: &Client, root: &Path, op: &str, d: &V) -> Result<Option<String>> {
    if op == "local_login" {
        Player::select(root, d["nickname"].as_str().unwrap_or_default())?;
        return Ok(Some(String::new()));
    }
    if op == "leave_local" && root.join(FILE).is_file() {
        Player::leave(root)?;
        return Ok(Some(String::new()));
    }
    Player::load(root)?
        .map(|p| perform(c, root, op, d, p))
        .transpose()
}
#[cfg(windows)]
pub fn run(
    java: &Path,
    dir: &Path,
    instance: &Path,
    lib: &Path,
    assets: &Path,
    args: &[String],
) -> Result<()> {
    use sandboxrs_windows::{BackendPreference, Sandbox, Stdio};
    let runtime = java
        .parent()
        .and_then(Path::parent)
        .context("Missing local Java folder.")?;
    let tmp = instance.join("tmp");
    fs::create_dir_all(&tmp)?;
    note("Starting isolated single-player mode…");
    // Require the AppContainer backend (zero network capabilities). No unrestricted fallback.
    let sandbox = Sandbox::builder(instance)
        .preferred_backend(BackendPreference::AppContainer)
        .read_only(runtime)
        .read_only(dir)
        .read_only(lib)
        .read_only(assets)
        .build()
        .context(
            "Windows could not isolate the game. Local launch stopped; no networked fallback.",
        )?;
    let mut child = sandbox
        .command(java)
        .current_dir(instance)
        .args(args)
        .env("APPDATA", instance)
        .env("LOCALAPPDATA", instance)
        .env("TEMP", &tmp)
        .env("TMP", &tmp)
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Unable to start Java in Windows AppContainer.")?;
    note("Minecraft is running · Local only");
    let status = child.wait()?;
    ensure!(
        status.success(),
        "Local game exited with {status}. See {} for logs.",
        instance.display()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn root(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vale-local-{}-{label}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn validate_name() {
        for bad in [
            "",
            "xy",
            "00000000000000000",
            "a/b",
            "a b",
            "a.b",
            "-XX",
            "Алекс",
        ] {
            assert!(Player::parse(bad).is_err());
        }
        assert_eq!(Player::parse("  Alex_90 ").unwrap().name, "Alex_90");
    }
    #[test]
    fn stable_separate_identity() {
        assert_eq!(
            Player::parse("Steve").unwrap().id,
            "5627dd98e6be3c21b8a8e92344183641"
        );
        assert_ne!(
            Player::parse("Alex").unwrap().id,
            Player::parse("alex").unwrap().id
        );
    }
    #[test]
    fn no_account_no_network() -> Result<()> {
        let r = root("new");
        let c = Client::new();
        let v = json!({"nickname":"Test_01"});
        assert!(dispatch(&c, &r, "local_login", &v)?.is_some());
        assert_eq!(Player::load(&r)?.unwrap(), Player::parse("Test_01")?);
        assert!(dispatch(&c, &r, "start", &V::Null)?.is_some());
        for op in [
            "login",
            "login_ely",
            "upload",
            "logout",
            "offline_login",
            "install",
        ] {
            assert!(dispatch(&c, &r, op, &v).is_err());
        }
        assert!(dispatch(&c, &r, "play", &json!({"id":"1.0"})).is_err());
        assert!(dispatch(&c, &r, "leave_local", &v)?.is_some());
        assert!(Player::load(&r)?.is_none());
        fs::remove_dir_all(r)?;
        Ok(())
    }
    #[test]
    fn installed_only() -> Result<()> {
        let r = root("cache");
        let p = r.join("versions/test");
        game::write(&p.join("ready"), b"verified")?;
        assert!(!installed(&r, "test"));
        game::write(&p.join("version.json"), b"{}")?;
        game::write(&p.join("client.jar"), b"test")?;
        assert!(installed(&r, "test"));
        assert!(!installed(&r, "../test"));
        fs::remove_dir_all(r)?;
        Ok(())
    }
}
