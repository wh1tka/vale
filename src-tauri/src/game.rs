use super::*;
use rayon::prelude::*;
use sha1::{Digest, Sha1};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    process::{Command, Stdio},
    sync::atomic::AtomicUsize,
};
const JAVA:&str="https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
// authlib-injector redirects the game's authlib to Ely.by. The URL and
// SHA-256 are pinned to the upstream GitHub release asset digest.
const INJECTOR_URL: &str =
    "https://github.com/yushijinhun/authlib-injector/releases/download/v1.2.8/authlib-injector-1.2.8.jar";
const INJECTOR_SHA256: &str =
    "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";
pub fn safe(s: &str) -> Result<&str> {
    ensure!(
        !s.split('/')
            .any(|p| matches!(p, "" | "." | "..") || p.ends_with([' ', '.']))
            && !s.contains(['\\', ':', '\0']),
        "Unexpected path in game metadata: {s}"
    );
    Ok(s)
}
fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
fn temp(p: &Path) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(".vale-part");
    n.into()
}
pub fn write(p: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(p.parent().context("Invalid location")?)?;
    let tmp = temp(p);
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, p)?;
    Ok(())
}
fn read(p: &Path) -> Result<V> {
    Ok(serde_json::from_reader(fs::File::open(p)?)?)
}
fn digest(p: &Path) -> Result<String> {
    let mut h = Sha1::new();
    std::io::copy(&mut fs::File::open(p)?, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
struct Fetch<'a> {
    client: &'a Client,
    offline: bool,
}
impl Fetch<'_> {
    fn get(&self, p: &Path, item: &V) -> Result<()> {
        let sha = text(&item["sha1"])?;
        ensure!(
            sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid checksum in manifest."
        );
        if p.is_file() && digest(p)? == sha {
            return Ok(());
        }
        ensure!(
            !self.offline,
            "Local files missing or damaged. Reconnect to repair {}.",
            p.file_name().unwrap_or_default().to_string_lossy()
        );
        let url = text(&item["url"])?;
        let target = temp(p);
        fs::create_dir_all(p.parent().context("No target folder")?)?;
        let download = || -> Result<()> {
            let mut res = self.client.get(url).send()?.error_for_status()?;
            let mut out = fs::File::create(&target)?;
            std::io::copy(&mut res, &mut out)?;
            out.flush()?;
            drop(out);
            ensure!(
                digest(&target)? == sha,
                "Checksum mismatch. Retry the download."
            );
            fs::rename(&target, p)?;
            Ok(())
        };
        if download().is_err() {
            if let Err(err) = download() {
                let _ = fs::remove_file(&target);
                return Err(err.context(format!("Could not verify {}", p.display())));
            }
        }
        Ok(())
    }
    fn json(&self, p: &Path, item: &V) -> Result<V> {
        self.get(p, item)?;
        read(p)
    }
    fn sha256(p: &Path) -> Result<String> {
        use sha2::{Digest, Sha256};
        let out = Sha256::digest(fs::read(p)?);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = String::with_capacity(64);
        for &byte in out.iter() {
            hex.push(HEX[(byte >> 4) as usize] as char);
            hex.push(HEX[(byte & 15) as usize] as char);
        }
        Ok(hex)
    }
    /// Pinned authlib-injector for Ely.by sessions. Verified against the
    /// upstream release digest before use; offline reuses a verified copy.
    fn injector(&self, root: &Path) -> Result<PathBuf> {
        let dir = root.join("runtime").join("authlib-injector");
        let jar = dir.join("authlib-injector.jar");
        if jar.is_file() && Self::sha256(&jar).is_ok_and(|sum| sum == INJECTOR_SHA256) {
            return Ok(jar);
        }
        ensure!(
            !self.offline,
            "Connect once to download authlib-injector for Ely.by."
        );
        note("Preparing authlib-injector…");
        fs::create_dir_all(&dir)?;
        let target = temp(&jar);
        let download = || -> Result<()> {
            let mut res = self.client.get(INJECTOR_URL).send()?.error_for_status()?;
            let mut out = fs::File::create(&target)?;
            std::io::copy(&mut res, &mut out)?;
            out.flush()?;
            drop(out);
            ensure!(
                Self::sha256(&target)? == INJECTOR_SHA256,
                "Checksum mismatch. Retry the download."
            );
            fs::rename(&target, &jar)?;
            Ok(())
        };
        if download().is_err() {
            if let Err(err) = download() {
                let _ = fs::remove_file(&target);
                return Err(err.context(format!("Could not verify {}", jar.display())));
            }
        }
        Ok(jar)
    }
    fn batch(&self, label: &str, files: BTreeMap<PathBuf, V>) -> Result<()> {
        let total = files.len();
        let count = AtomicUsize::new(0);
        note(label);
        files
            .into_par_iter()
            .try_for_each(|(p, item)| -> Result<()> {
                self.get(&p, &item)?;
                let mut progress = PROGRESS.lock().unwrap();
                let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                *progress =
                    json!({"label":format!("{label} · {n} / {total}"),"done":n,"total":total});
                Ok(())
            })
    }
    fn runtime(&self, root: &Path, version: &V) -> Result<PathBuf> {
        let component = safe(version["component"].as_str().unwrap_or("jre-legacy"))?;
        let major = version["majorVersion"].as_u64().unwrap_or(8);
        let dir = root.join("runtime").join(component);
        let pin = dir.join("package.json");
        note(&format!("Resolving Java {major}…"));
        let descriptor = if pin.is_file() {
            read(&pin)?
        } else {
            ensure!(!self.offline, "Connect to install Java {major}.");
            let list = self
                .client
                .get(JAVA)
                .send()?
                .error_for_status()?
                .json::<V>()?;
            let m = &list["windows-x64"][component][0]["manifest"];
            ensure!(
                m.is_object(),
                "Mojang does not offer {component} for Windows x64."
            );
            write(&pin, &serde_json::to_vec(m)?)?;
            m.clone()
        };
        let info = self.json(&dir.join("runtime.json"), &descriptor)?;
        let mut files = BTreeMap::new();
        for (k, obj) in info["files"].as_object().context("Invalid Java manifest")? {
            let p = dir.join(safe(k)?);
            match text(&obj["type"])? {
                "directory" => fs::create_dir_all(p)?,
                "file" => {
                    files.insert(p, obj["downloads"]["raw"].clone());
                }
                _ => bail!("Unsupported runtime file type: {k}"),
            }
        }
        let java = dir.join("bin/javaw.exe");
        ensure!(files.contains_key(&java), "Java runtime is incomplete.");
        self.batch(&format!("Java {major}"), files)?;
        Ok(java)
    }
    fn assets(&self, root: &Path, instance: &Path, entry: &V) -> Result<(PathBuf, PathBuf)> {
        let id = safe(text(&entry["id"])?)?;
        let base = root.join("assets");
        let virtual_dir = base.join("virtual").join(id);
        let index = self.json(&base.join("indexes").join(format!("{id}.json")), entry)?;
        let mut files = BTreeMap::new();
        let mut copies = vec![];
        for (name, v) in index["objects"]
            .as_object()
            .context("Invalid asset index")?
        {
            let hash = text(&v["hash"])?;
            ensure!(
                hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid object hash"
            );
            let rel = format!("{}/{hash}", &hash[..2]);
            let p = base.join("objects").join(&rel);
            for (flag, folder) in [
                ("virtual", virtual_dir.clone()),
                ("map_to_resources", instance.join("resources")),
            ] {
                if index[flag] == true {
                    copies.push((p.clone(), folder.join(safe(name)?), hash));
                }
            }
            files.insert(p,json!({"url":format!("https://resources.download.minecraft.net/{rel}"),"sha1":hash}));
        }
        self.batch("Game assets", files)?;
        for (p, to, sha) in copies {
            if !to.exists() || digest(&to)? != sha {
                fs::create_dir_all(to.parent().unwrap())?;
                fs::copy(p, to)?;
            }
        }
        Ok((
            base.clone(),
            if index["virtual"] == true {
                virtual_dir
            } else {
                base
            },
        ))
    }
}
fn allowed(row: &V) -> bool {
    let Some(rules) = row["rules"].as_array() else {
        return true;
    };
    let mut yes = false;
    for r in rules {
        let os = &r["os"];
        if os["name"].as_str().is_some_and(|x| x != "windows")
            || os["arch"]
                .as_str()
                .is_some_and(|x| !matches!(x, "x86_64" | "amd64"))
            || os["version"]
                .as_str()
                .is_some_and(|p| !regex::Regex::new(p).is_ok_and(|r| r.is_match("10.0")))
            || r["features"]
                .as_object()
                .is_some_and(|m| m.values().any(|v| v == true))
        {
            continue;
        }
        yes = r["action"] == "allow";
    }
    yes
}
fn args(list: &V) -> Result<Vec<String>> {
    let mut out = vec![];
    for r in list
        .as_array()
        .context("Missing arguments")?
        .iter()
        .filter(|r| allowed(r))
    {
        let value = if r.is_string() { r } else { &r["value"] };
        if let Some(a) = value.as_array() {
            for atom in a {
                out.push(text(atom)?.into());
            }
        } else {
            out.push(text(value)?.into());
        }
    }
    Ok(out)
}
fn unpack(jar: &Path, natives: &Path) -> Result<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(jar)?)?;
    for i in 0..z.len() {
        let mut file = z.by_index(i)?;
        if let Some(p) = file.enclosed_name() {
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")) {
                let mut data = vec![];
                file.read_to_end(&mut data)?;
                write(&natives.join(p.file_name().unwrap()), &data)?;
            }
        }
    }
    Ok(())
}
pub enum Identity<'a> {
    Microsoft(&'a auth::Session, bool),
    Ely(&'a auth::Session),
    Local(&'a local::Player),
}
pub fn launch(c: &Client, root: &Path, row: &V, identity: Identity<'_>, ram: u64) -> Result<()> {
    let ely = matches!(&identity, Identity::Ely(_));
    let local = matches!(&identity, Identity::Local(_));
    // auth_offline shapes the session the game receives; fetch_ok decides
    // whether missing files may download right now.
    let (name, uuid, token, client, xuid, auth_offline, fetch_ok) = match &identity {
        Identity::Microsoft(s, cached) => (
            s.player.name.as_str(),
            s.player.id.as_str(),
            s.token.as_str(),
            s.player.client.as_str(),
            s.player.xuid.as_str(),
            *cached,
            !*cached,
        ),
        Identity::Ely(s) => (
            s.player.name.as_str(),
            s.player.id.as_str(),
            s.token.as_str(),
            "0",
            "0",
            s.token == "0",
            s.token != "0",
        ),
        Identity::Local(p) => (
            p.name.as_str(),
            p.id.as_str(),
            "0",
            "0",
            "0",
            true,
            !OFFLINE.load(Ordering::Acquire),
        ),
    };
    let id = safe(text(&row["id"])?)?;
    let dir = root.join("versions").join(id);
    let game = if local {
        root.join("local-worlds").join(uuid).join(id)
    } else {
        root.join("instances").join(id)
    };
    let natives = dir.join("natives");
    ensure!(
        fetch_ok || dir.join("ready").exists(),
        "Connect to install {id} first."
    );
    fs::create_dir_all(&natives)?;
    fs::create_dir_all(&game)?;
    let f = Fetch {
        client: c,
        offline: !fetch_ok,
    };
    let v = f.json(&dir.join("version.json"), row)?;
    let java = f.runtime(root, &v["javaVersion"])?;
    let lib = root.join("libraries");
    let mut cp = vec![];
    let mut dlls = vec![];
    let mut files = BTreeMap::new();
    for l in v["libraries"]
        .as_array()
        .context("No library metadata")?
        .iter()
        .filter(|l| allowed(l))
    {
        let name = text(&l["name"])?;
        if name.ends_with(":natives-windows-arm64") || name.ends_with(":natives-windows-x86") {
            continue;
        }
        let a = &l["downloads"]["artifact"];
        if a.is_object() {
            let p = lib.join(safe(text(&a["path"])?)?);
            cp.push(p.clone());
            files.insert(p, a.clone());
        }
        if let Some(key) = l["natives"]["windows"].as_str() {
            let native = &l["downloads"]["classifiers"][key.replace("${arch}", "64")];
            let p = lib.join(safe(text(&native["path"])?)?);
            dlls.push(p.clone());
            files.insert(p, native.clone());
        }
    }
    let jar = dir.join("client.jar");
    cp.push(jar.clone());
    files.insert(jar, v["downloads"]["client"].clone());
    f.batch("Client & libraries", files)?;
    for p in dlls {
        unpack(&p, &natives)?;
    }
    let index = &v["assetIndex"];
    let (assets, legacy) = f.assets(root, &game, index)?;
    let mut jvm = if v["arguments"]["jvm"].is_array() {
        args(&v["arguments"]["jvm"])?
    } else {
        vec![
            "-Djava.library.path=${natives_directory}".into(),
            "-cp".into(),
            "${classpath}".into(),
        ]
    };
    let log = &v["logging"]["client"];
    if log.is_object() {
        let config = assets
            .join("log_configs")
            .join(safe(text(&log["file"]["id"])?)?);
        f.get(&config, &log["file"])?;
        jvm.push(text(&log["argument"])?.replace("${path}", &path(&config)));
    }
    let ram = memory::checked(ram, memory::installed())?;
    jvm.extend([
        format!("-Xmx{ram}G"),
        "-Dlog4j2.formatMsgNoLookups=true".into(),
        text(&v["mainClass"])?.into(),
    ]);
    if let Some(legacy_args) = v["minecraftArguments"].as_str() {
        jvm.extend(legacy_args.split_whitespace().map(str::to_owned));
    } else {
        jvm.extend(args(&v["arguments"]["game"])?)
    }
    if local {
        let major = v["javaVersion"]["majorVersion"].as_u64().unwrap_or(8);
        // Newer vanilla clients implement these UI flags. Older clients are
        // still isolated by the required Windows AppContainer, including LAN.
        if major >= 16
            || v["arguments"]["game"]
                .as_array()
                .is_some_and(|a| a.iter().any(|i| i == "--uuid"))
        {
            jvm.extend(["--disableMultiplayer".into(), "--disableChat".into()]);
        }
    }
    if ely {
        let jar = if fetch_ok {
            Some(f.injector(root)?)
        } else {
            // Offline Ely session: launch single-player with a verified copy
            // when we have one, and without the agent when we do not.
            let cached = root
                .join("runtime")
                .join("authlib-injector")
                .join("authlib-injector.jar");
            let verified = cached.is_file()
                && Fetch::sha256(&cached).is_ok_and(|sum| sum == INJECTOR_SHA256);
            verified.then_some(cached)
        };
        if let Some(jar) = jar {
            jvm.insert(0, format!("-javaagent:{}=ely.by", path(&jar)));
        }
    }
    let vars = json!({"natives_directory":path(&natives),"library_directory":path(&lib),"classpath_separator":";","classpath":cp.iter().map(|p|path(p)).collect::<Vec<_>>().join(";"),"launcher_name":"Vale","launcher_version":env!("CARGO_PKG_VERSION"),"auth_player_name":name,"version_name":id,"version_type":v["type"],"auth_uuid":uuid,"auth_access_token":token,"auth_session":if auth_offline{"0".to_string()}else{format!("token:{}:{}",token,uuid)},"clientid":client,"auth_xuid":xuid,"user_type":if local||ely{"legacy"}else{"msa"},"user_properties":"{}","profile_properties":"{}","game_directory":path(&game),"assets_root":path(&assets),"game_assets":path(&legacy),"assets_index_name":index["id"]});
    for value in &mut jvm {
        for (k, replacement) in vars.as_object().unwrap() {
            *value = value.replace(
                &format!("${{{k}}}"),
                replacement.as_str().context("Invalid launch variable")?,
            );
        }
        ensure!(
            !value.contains("${"),
            "Unsupported launch variable for {id}."
        );
    }
    // Every required file is present and verified: mark the version
    // complete so offline launches and the installed badge accept it.
    write(&dir.join("ready"), b"verified")?;
    if local {
        #[cfg(windows)]
        return local::run(&java, &dir, &game, &lib, &assets, &jvm);
        #[cfg(not(windows))]
        bail!("Local play needs Windows AppContainer.");
    }
    note(&format!("Starting {id}…"));
    let mut cmd = Command::new(java);
    cmd.current_dir(&game)
        .args(jvm)
        .env("APPDATA", &game)
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .context("Could not start the local Java runtime.")?;
    note(&format!(
        "Minecraft {id} is running{}",
        if auth_offline && !local { " · Offline" } else { "" }
    ));
    let result = child.wait()?;
    ensure!(
        result.success(),
        "Minecraft exited with {result}. Check {} for game logs.",
        game.display()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert!(allowed(
            &json!({"rules":[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]})
        ));
        assert!(!allowed(
            &json!({"rules":[{"action":"allow","os":{"arch":"x86"}}]})
        ));
    }
    #[test]
    fn paths() {
        for bad in ["../x", "a/../b", "C:/x", "a\\b", "/absolute"] {
            assert!(safe(bad).is_err());
        }
        assert!(safe("bin/javaw.exe").is_ok());
    }
    #[test]
    fn arguments() {
        assert_eq!(args(&json!(["one",{"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},{"value":["two","three"]}])).unwrap(),["one","two","three"]);
    }
}

#[cfg(test)]
mod verification {
    use super::*;
    #[test]
    fn offline_verification_rejects_tampering() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("vale-check-{}", std::process::id()));
        let p = dir.join("test.bin");
        let c = Client::new();
        let local = Fetch {
            client: &c,
            offline: true,
        };
        let entry = json!({"sha1":"a9993e364706816aba3e25717850c26c9cd0d89d"});
        write(&p, b"abc")?;
        local.get(&p, &entry)?;
        write(&p, b"corrupt")?;
        assert!(local.get(&p, &entry).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    #[ignore = "Mojang network test; downloads two Windows runtimes, no game launch"]
    fn live_metadata_and_runtimes() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("vale-live-{}", std::process::id()));
        let c = Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(180))
            .build()?;
        let f = Fetch {
            client: &c,
            offline: false,
        };
        let local = Fetch {
            client: &c,
            offline: true,
        };
        let list = c.get(MANIFEST).send()?.error_for_status()?.json::<V>()?;
        let rows = list["versions"].as_array().unwrap();
        println!("{} official entries", rows.len());
        for id in [
            text(&rows.last().unwrap()["id"])?,
            "1.12.2",
            text(&list["latest"]["release"])?,
        ] {
            let row = rows.iter().find(|x| x["id"] == id).unwrap();
            let p = dir.join(id).join("version.json");
            let v = f.json(&p, row)?;
            assert_eq!(v["id"], id);
            assert_eq!(local.json(&p, row)?, v);
            let java = f.runtime(&dir, &v["javaVersion"])?;
            assert_eq!(local.runtime(&dir, &v["javaVersion"])?, java);
            let assets = f.json(&dir.join(id).join("index.json"), &v["assetIndex"])?;
            let libraries = v["libraries"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| allowed(l))
                .count();
            assert!(libraries > 0);
            if v["arguments"].is_object() {
                assert!(!args(&v["arguments"]["jvm"])?.is_empty());
                assert!(!args(&v["arguments"]["game"])?.is_empty());
            } else {
                assert!(v["minecraftArguments"].is_string());
            }
            println!(
                "{id} · {} · {libraries} applicable libraries · {} assets · {}",
                v["javaVersion"],
                assets["objects"].as_object().unwrap().len(),
                java.display()
            );
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
