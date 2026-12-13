use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{multipart, RequestBuilder};
use serde::{Deserialize, Serialize};
use std::{thread, time::Instant};
const MS: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const MC: &str = "https://api.minecraftservices.com";
#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub client: String,
    pub xuid: String,
    refresh: String,
}
pub struct Session {
    pub player: Account,
    pub token: String,
}
fn vault() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("app.vale.javalauncher", "account")?)
}
pub fn saved() -> Result<Option<Account>> {
    match vault()?.get_password() {
        Ok(v) => Ok(Some(serde_json::from_str(&v)?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn clear() -> Result<()> {
    match vault()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
fn request(builder: RequestBuilder, step: &str) -> Result<V> {
    let res = builder
        .send()
        .with_context(|| format!("Cannot reach {step}. Check your connection."))?;
    let status = res.status();
    let data = res.json::<V>().unwrap_or(V::Null);
    if !status.is_success() {
        let hint = match data["XErr"].as_u64() {
            Some(2148916233) => "Create an Xbox profile first.",
            Some(2148916238) => "Check Microsoft family permissions.",
            _ => "Check app approval and account access, then sign in again.",
        };
        bail!("{step} returned {status}. {hint}");
    }
    Ok(data)
}
fn device(c: &Client, client: &str) -> Result<V> {
    ensure!(
        regex::Regex::new(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")?
            .is_match(client),
        "Enter the public Entra application ID in Settings."
    );
    let code = request(
        c.post(format!("{MS}/devicecode")).form(&[
            ("client_id", client),
            ("scope", "XboxLive.signin offline_access"),
        ]),
        "Microsoft device sign-in",
    )?;
    let mut interval = code["interval"].as_u64().unwrap_or(5).max(5);
    let start = Instant::now();
    let seconds = code["expires_in"].as_u64().unwrap_or(900);
    let url = match code["verification_uri"].as_str() {
        Some("https://www.microsoft.com/link") => "https://www.microsoft.com/link",
        _ => "https://microsoft.com/devicelogin",
    };
    *PROGRESS.lock().unwrap() = json!({"label":format!("Open {} and enter {}",url,text(&code["user_code"])?),"signing":true});
    let _ = open::that(url);
    while start.elapsed().as_secs() < seconds {
        for _ in 0..interval * 5 {
            thread::sleep(Duration::from_millis(200));
            ensure!(
                !CANCEL_SIGNIN.load(Ordering::Acquire),
                "Microsoft sign-in cancelled."
            );
        }
        let reply = c
            .post(format!("{MS}/token"))
            .form(&[
                ("client_id", client),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", text(&code["device_code"])?),
            ])
            .send()?
            .json::<V>()?;
        ensure!(
            !CANCEL_SIGNIN.load(Ordering::Acquire),
            "Microsoft sign-in cancelled."
        );
        match reply["error"].as_str() {
            Some("authorization_pending") => continue,
            Some("slow_down") => interval += 5,
            Some(_) => bail!("Sign-in expired or was declined. Try again."),
            None => return Ok(reply),
        }
    }
    bail!("Microsoft sign-in expired. Try again.")
}
pub fn online(c: &Client, client: &str, previous: Option<&Account>) -> Result<Session> {
    note("Checking Microsoft account…");
    let ms = if let Some(a) = previous {
        request(
            c.post(format!("{MS}/token")).form(&[
                ("client_id", client),
                ("refresh_token", a.refresh.as_str()),
                ("grant_type", "refresh_token"),
                ("scope", "XboxLive.signin offline_access"),
            ]),
            "Microsoft refresh",
        )?
    } else {
        device(c, client)?
    };
    note("Checking Xbox profile…");
    let xbl=request(c.post("https://user.auth.xboxlive.com/user/authenticate").json(&json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={}",text(&ms["access_token"])?)},"RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"})),"Xbox Live")?;
    let xsts=request(c.post("https://xsts.auth.xboxlive.com/xsts/authorize").json(&json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[text(&xbl["Token"])?]},"RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"})),"Xbox authorization")?;
    let x = &xsts["DisplayClaims"]["xui"][0];
    let login=request(c.post(format!("{MC}/authentication/login_with_xbox")).json(&json!({"identityToken":format!("XBL3.0 x={};{}",text(&x["uhs"])?,text(&xsts["Token"])?) })),"Minecraft sign-in")?;
    let token = text(&login["access_token"])?;
    note("Checking Java Edition ownership…");
    let rights = request(
        c.get(format!("{MC}/entitlements/mcstore"))
            .bearer_auth(token),
        "Minecraft ownership",
    )?;
    if !rights["items"].as_array().is_some_and(|a| {
        a.iter().any(|i| {
            matches!(
                i["name"].as_str(),
                Some("game_minecraft" | "product_minecraft")
            )
        })
    }) {
        clear()?;
        bail!("This account has no verified Java Edition license.");
    }
    let profile = request(
        c.get(format!("{MC}/minecraft/profile")).bearer_auth(token),
        "Java Edition profile",
    )?;
    let player = Account {
        name: text(&profile["name"])?.to_owned(),
        id: text(&profile["id"])?.to_owned(),
        xuid: x["xid"].as_str().unwrap_or("0").into(),
        client: client.into(),
        refresh: ms["refresh_token"]
            .as_str()
            .or_else(|| previous.map(|a| a.refresh.as_str()))
            .context("No refresh permission. Sign in again.")?
            .to_owned(),
    };
    ensure!(
        previous.is_none_or(|a| a.id == player.id),
        "Profile changed. Sign out and reconnect."
    );
    vault()?
        .set_password(&serde_json::to_string(&player)?)
        .context("Cannot save this profile in Windows Credential Manager.")?;
    Ok(Session {
        player,
        token: token.into(),
    })
}
pub fn upload(c: &Client, s: &Session, data: &V) -> Result<()> {
    let bytes = STANDARD.decode(text(&data["skin"])?)?;
    ensure!(bytes.len() <= 1048576, "Skin must be smaller than 1 MB.");
    let mut png = png::Decoder::new(&bytes[..]).read_info()?;
    ensure!(
        (png.info().width, png.info().height) == (64, 64),
        "Choose a 64 × 64 PNG."
    );
    png.next_frame(&mut vec![0; png.output_buffer_size()])?;
    let file = multipart::Part::bytes(bytes)
        .file_name("skin.png")
        .mime_str("image/png")?;
    let form = multipart::Form::new()
        .text(
            "variant",
            if data["slim"] == true {
                "slim"
            } else {
                "classic"
            },
        )
        .part("file", file);
    note("Uploading skin…");
    request(
        c.post(format!("{MC}/minecraft/profile/skins"))
            .bearer_auth(&s.token)
            .multipart(form),
        "Skin upload",
    )?;
    Ok(())
}
