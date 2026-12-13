use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{multipart, RequestBuilder};
use serde::{Deserialize, Serialize};
use std::{thread, time::Instant};
const MS: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const MC: &str = "https://api.minecraftservices.com";
const ELY: &str = "https://authserver.ely.by";
#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub client: String,
    pub xuid: String,
    refresh: String,
    // Empty on entries written by earlier builds: those are Microsoft.
    #[serde(default)]
    provider: String,
}
impl Account {
    pub fn provider(&self) -> &str {
        if self.provider.is_empty() {
            "msa"
        } else {
            &self.provider
        }
    }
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
        provider: "msa".into(),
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
fn ely_request(builder: RequestBuilder, step: &str) -> Result<V> {
    let res = builder
        .send()
        .with_context(|| format!("Cannot reach {step}. Check your connection."))?;
    let status = res.status();
    let data: V = res.json().unwrap_or(V::Null);
    if !status.is_success() {
        let message = data["errorMessage"]
            .as_str()
            .or_else(|| data["error_description"].as_str());
        if status.as_u16() == 401
            && message.is_some_and(|m| m.to_ascii_lowercase().contains("two factor"))
        {
            bail!(
                "This Ely.by account uses two-factor auth. Enter the code from your authenticator."
            );
        }
        bail!(
            "{step} failed. {}",
            message.unwrap_or("Check your Ely.by login and password.")
        );
    }
    Ok(data)
}
// Ely.by's launcher protocol needs a clientToken that stays identical across
// authenticate and refresh. It is a local identifier, not a secret.
fn client_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    format!("vale{nanos:x}{pid:x}")
}
/// Sign in with a password straight at authserver.ely.by. The password is
/// sent once over HTTPS and never stored; only tokens reach Credential
/// Manager. An optional TOTP code is appended as password:code per the
/// documented two-factor convention.
pub fn ely_login(c: &Client, login: &str, password: &str, otp: &str) -> Result<Session> {
    let login = login.trim();
    ensure!(!login.is_empty(), "Enter your Ely.by login.");
    ensure!(!password.is_empty(), "Enter your Ely.by password.");
    let mut secret = password.to_string();
    if !otp.is_empty() {
        secret.push(':');
        secret.push_str(otp.trim());
    }
    let issued = client_token();
    note("Signing in with Ely.by…");
    let data = ely_request(
        c.post(format!("{ELY}/auth/authenticate")).json(&json!({
            "username": login,
            "password": secret,
            "clientToken": issued,
            "requestUser": true,
        })),
        "Ely.by sign-in",
    )?;
    let token = text(&data["accessToken"])?.to_owned();
    let client = text(&data["clientToken"])?.to_owned();
    let profile = &data["selectedProfile"];
    let player = Account {
        id: text(&profile["id"])?.to_owned(),
        name: text(&profile["name"])?.to_owned(),
        client,
        xuid: "0".into(),
        refresh: token.clone(),
        provider: "ely".into(),
    };
    vault()?
        .set_password(&serde_json::to_string(&player)?)
        .context("Cannot save this profile in Windows Credential Manager.")?;
    Ok(Session { player, token })
}
/// Rotate the stored Ely.by accessToken before launch. Connectivity failures
/// reach the caller so play can degrade to an offline session; an expired
/// token asks for a fresh sign-in instead.
fn ely_resume(c: &Client, a: &Account) -> Result<Session> {
    note("Checking Ely.by session…");
    let data = match ely_request(
        c.post(format!("{ELY}/auth/refresh")).json(&json!({
            "accessToken": a.refresh,
            "clientToken": a.client,
            "requestUser": true,
        })),
        "Ely.by refresh",
    ) {
        Ok(data) => data,
        Err(e) if network(&e) => return Err(e),
        Err(_) => bail!(
            "Ely.by session expired. Choose Sign out, then sign in with Ely.by again."
        ),
    };
    let token = text(&data["accessToken"])?.to_owned();
    let mut player = a.clone();
    if let Some(name) = data["selectedProfile"]["name"].as_str() {
        player.name = name.to_owned();
    }
    if let Some(id) = data["selectedProfile"]["id"].as_str() {
        player.id = id.to_owned();
    }
    player.refresh = token.clone();
    vault()?
        .set_password(&serde_json::to_string(&player)?)
        .context("Cannot save this profile in Windows Credential Manager.")?;
    Ok(Session { player, token })
}
/// Refresh whichever provider saved this account.
pub fn resume(c: &Client, a: &Account) -> Result<Session> {
    if a.provider() == "ely" {
        ely_resume(c, a)
    } else {
        online(c, &a.client, Some(a))
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_entries_keep_their_provider() {
        // Written by builds before provider existed: still Microsoft.
        let legacy =
            r#"{"id":"0","name":"Steve","client":"cid","xuid":"0","refresh":"rt"}"#;
        let a: Account = serde_json::from_str(legacy).unwrap();
        assert_eq!(a.provider(), "msa");
        let ely =
            r#"{"id":"1","name":"Steve","client":"ct","xuid":"0","refresh":"at","provider":"ely"}"#;
        let b: Account = serde_json::from_str(ely).unwrap();
        assert_eq!(b.provider(), "ely");
    }
}
