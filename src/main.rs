mod scene;
mod skin;
use base64::{engine::general_purpose::STANDARD, Engine};
use gloo_timers::future::TimeoutFuture;
use leptos::{prelude::*, task::spawn_local};
use serde_json::{json, Value as V};
use wasm_bindgen::prelude::*;
use web_sys::HtmlElement;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_namespace=["window","__TAURI__","core"])]
    async fn invoke(name: &str, args: JsValue) -> Result<JsValue, JsValue>;
}
async fn rpc(name: &str, payload: V) -> Result<V, String> {
    let args = json!({"payload":payload})
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let raw = invoke(name, args).await.map_err(|x| {
        x.as_string()
            .unwrap_or_else(|| "Open Vale in the desktop app.".into())
    })?;
    serde_wasm_bindgen::from_value(raw).map_err(|e| e.to_string())
}
use serde::Serialize;
fn pref(k: &str) -> String {
    window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(k).ok().flatten())
        .unwrap_or_default()
}
fn save(k: &str, v: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.set_item(k, v);
    }
}
fn matches(query: &str) -> bool {
    window()
        .match_media(query)
        .ok()
        .flatten()
        .is_some_and(|q| q.matches())
}
fn swap(dark: RwSignal<bool>) {
    let doc = document();
    if doc.get_element_by_id("previous").is_some() {
        return;
    }
    if !matches("(prefers-reduced-motion: reduce)") {
        let r = doc
            .get_element_by_id("glyph")
            .unwrap()
            .get_bounding_client_rect();
        let (x, y) = (r.x() + r.width() / 2., r.y() + r.height() / 2.);
        let root = doc.get_element_by_id("app").unwrap();
        let radius = x
            .max(root.client_width() as f64 - x)
            .hypot(y.max(root.client_height() as f64 - y))
            + 1.;
        if let Ok(node) = root.clone_node_with_deep(true) {
            let prev: HtmlElement = node.unchecked_into();
            prev.set_id("previous");
            // SVG fragment identifiers are document-wide; the old layer must
            // keep its own sky, glow and water gradients during the wipe.
            if let Ok(Some(land)) = prev.query_selector(".land") {
                let mut markup = land.inner_html();
                for id in ["sky", "lake", "glow", "fir"] {
                    markup = markup
                        .replace(&format!("id=\"{id}\""), &format!("id=\"old-{id}\""))
                        .replace(&format!("#{id}"), &format!("#old-{id}"));
                }
                land.set_inner_html(&markup);
            }
            prev.set_attribute("inert", "").unwrap();
            prev.set_attribute("style", &format!("--cx:{x}px;--cy:{y}px;--r:{radius}px"))
                .unwrap();
            doc.body().unwrap().append_child(&prev).unwrap();
            spawn_local(async move {
                TimeoutFuture::new(510).await;
                prev.remove();
            });
        }
    }
    dark.update(|d| *d = !*d);
    save(
        "theme",
        if dark.get_untracked() {
            "dark"
        } else {
            "light"
        },
    );
}
#[derive(Clone, Copy)]
struct Ui {
    state: RwSignal<V>,
    page: RwSignal<u8>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
    progress: RwSignal<V>,
    inst: RwSignal<V>,
    dark: RwSignal<bool>,
    wall: RwSignal<String>,
    bg: RwSignal<String>,
    accent: RwSignal<String>,
    client: RwSignal<String>,
    nickname: RwSignal<String>,
    ram: RwSignal<u32>,
    skin: RwSignal<String>,
    slim: RwSignal<bool>,
    editing: RwSignal<bool>,
    ely_form: RwSignal<bool>,
    ely_user: RwSignal<String>,
    ely_pass: RwSignal<String>,
    ely_otp: RwSignal<String>,
}
impl Ui {
    fn local(self) -> bool {
        self.state.with(|s| s["local"] == true)
    }
    fn provider(self) -> String {
        self.state
            .with(|s| s["provider"].as_str().unwrap_or_default().into())
    }
    fn has_account(self) -> bool {
        self.state.with(|s| s["hasAccount"] == true)
    }
    fn library_empty(self) -> bool {
        self.state
            .with(|s| s["versions"].as_array().is_none_or(|v| v.is_empty()))
    }
    fn valid_ely(self) -> bool {
        self.ely_user.with(|u| !u.trim().is_empty()) && self.ely_pass.with(|p| !p.is_empty())
    }
    fn valid_nick(self) -> bool {
        self.nickname.with(|name| {
            let name = name.trim();
            (3..=16).contains(&name.len())
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    }
    fn val(self, k: &str) -> String {
        self.state
            .with(|v| v[k].as_str().unwrap_or_default().into())
    }
    fn offline(self) -> bool {
        self.state.with(|v| v["offline"] == true)
    }
    fn max_ram(self) -> u32 {
        self.state.with(|v| {
            v["ramMax"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0)
        })
    }
    fn installed(self) -> bool {
        self.state.with(|v| {
            v["installed"]
                .as_array()
                .is_some_and(|a| a.contains(&json!(self.selected.get())))
        })
    }
    fn run(self, op: &'static str) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set(String::new());
        self.progress.set(json!({"label":"Checking…"}));
        let data = json!({"op":op,"nickname":self.nickname.get_untracked(),"id":self.selected.get_untracked(),"ram":self.ram.get_untracked(),"client":self.client.get_untracked(),"slim":self.slim.get_untracked(),"skin":if op=="upload"{self.skin.get_untracked()}else{String::new()},"username":self.ely_user.get_untracked(),"password":self.ely_pass.get_untracked(),"otp":self.ely_otp.get_untracked()});
        // Credentials exist only inside this request.
        self.ely_pass.set(String::new());
        self.ely_otp.set(String::new());
        spawn_local(async move {
            while self.busy.get_untracked() {
                TimeoutFuture::new(180).await;
                if !self.busy.get_untracked() {
                    break;
                }
                if let Ok(p) = rpc("status", V::Null).await {
                    self.progress.set(p);
                }
            }
        });
        spawn_local(async move {
            match rpc("action", data).await {
                Ok(v) => {
                    if op == "login_ely" {
                        self.ely_form.set(false);
                        self.ely_user.set(String::new());
                    }
                    self.accept(v);
                }
                Err(e) => {
                    self.error.set(e);
                    if let Ok(v) = rpc("snapshot", V::Null).await {
                        self.accept(v);
                    }
                }
            }
            self.busy.set(false);
            self.progress.set(V::Null);
        });
    }
    fn accept(self, v: V) {
        let id = self.selected.get_untracked();
        let max = v["ramMax"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
        if max > 0 {
            let ram = self.ram.get_untracked().clamp(1, max);
            self.ram.set(ram);
            save("ram", &ram.to_string());
        }
        let fallback = if v["offline"] == true && !v["name"].is_null() {
            v["installed"]
                .as_array()
                .filter(|a| !a.contains(&json!(id)))
                .and_then(|a| a.first())
                .and_then(V::as_str)
        } else {
            None
        };
        if let Some(local) = fallback {
            self.selected.set(local.into());
        } else if !v["versions"]
            .as_array()
            .is_some_and(|a| a.iter().any(|i| i[0] == id))
        {
            self.selected
                .set(v["latest"].as_str().unwrap_or_default().into());
        }
        if v["local"] == true {
            self.nickname
                .set(v["name"].as_str().unwrap_or_default().into());
        }
        self.state.set(v);
    }
}
fn short_path(p: &str) -> String {
    let parts: Vec<&str> = p.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    let take = parts.len().min(3);
    parts[parts.len() - take..].join("\\")
}
fn size_label(bytes: u64) -> String {
    let b = bytes as f64;
    if bytes >= 1 << 30 {
        format!("{:.1} GB", b / 1024.0f64.powi(3))
    } else if bytes >= 1 << 20 {
        format!("{:.0} MB", b / 1024.0f64.powi(2))
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}
fn open_folder(u: Ui, target: &str) {
    let id = u.selected.get_untracked();
    let target = target.to_string();
    spawn_local(async move {
        if let Err(e) = rpc("open_instance", json!({ "id": id, "target": target })).await {
            u.error.set(e);
        }
    });
}
#[component]
fn Play(u: Ui) -> impl IntoView {
    let picker = RwSignal::new(false);
    let login = move || {
        if u.valid_nick() && !u.busy.get() {
            u.editing.set(false);
            u.run("local_login");
        }
    };
    let filter = RwSignal::new(String::new());
    let cursor = RwSignal::new(0usize);
    let reset_arm = RwSignal::new(false);
    // Never keep a stale "Confirm delete" armed across another operation.
    create_effect(move |_| {
        if u.busy.get() {
            reset_arm.set(false);
        }
    });
    let choose = move || {
        picker.set(false);
        filter.set(String::new());
        cursor.set(0);
    };
    // Flat filtered list: an Installed group first, then kind groups in a
    // familiar order. Headers carry (Some(title), "", ""), rows carry ids.
    let visible = Memo::new(move |_| {
        let f = filter.get();
        u.state.with(|s| {
            let rows: Vec<(String, String)> = s["versions"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|r| {
                            Some((r[0].as_str()?.to_string(), r[1].as_str()?.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let has = |id: &str| {
                s["installed"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id)))
            };
            let keep = |id: &str, kind: &str, inst: bool| {
                let disp = kind.replace('_', " ");
                format!("{id} {disp}{}", if inst { " installed" } else { "" })
                    .to_lowercase()
                    .contains(&f)
            };
            let mut out: Vec<(Option<String>, String, String)> = Vec::new();
            let mut head = false;
            for (id, kind) in &rows {
                if has(id) && keep(id, kind, true) {
                    if !head {
                        out.push((Some("Installed".into()), String::new(), String::new()));
                        head = true;
                    }
                    out.push((None, id.clone(), kind.replace('_', " ")));
                }
            }
            for (key, title) in [
                ("release", "Releases"),
                ("snapshot", "Snapshots"),
                ("old_beta", "Old Beta"),
                ("old_alpha", "Old Alpha"),
            ] {
                let mut head = false;
                for (id, kind) in &rows {
                    if kind == key && !has(id) && keep(id, kind, false) {
                        if !head {
                            out.push((Some(title.into()), String::new(), String::new()));
                            head = true;
                        }
                        out.push((None, id.clone(), kind.replace('_', " ")));
                    }
                }
            }
            // Anything the manifest invents later still shows up, grouped.
            let known = ["release", "snapshot", "old_beta", "old_alpha"];
            let mut extra: Vec<String> = Vec::new();
            for (id, kind) in &rows {
                if !known.contains(&kind.as_str())
                    && !has(id)
                    && keep(id, kind, false)
                    && !extra.contains(kind)
                {
                    extra.push(kind.clone());
                }
            }
            for kind in extra {
                let title = kind.replace('_', " ");
                let mut head = false;
                for (id, k) in &rows {
                    if k == &kind && !has(id) && keep(id, k, false) {
                        if !head {
                            out.push((Some(title.clone()), String::new(), String::new()));
                            head = true;
                        }
                        out.push((None, id.clone(), title.clone()));
                    }
                }
            }
            out
        })
    });
    // Keep the cursor inside the visible rows and bring it into view.
    create_effect(move |_| {
        let n = visible.get().iter().filter(|e| e.0.is_none()).count();
        let c = cursor.get();
        if c >= n && c != n.saturating_sub(1) {
            cursor.set(n.saturating_sub(1));
        }
    });
    create_effect(move |_| {
        let c = cursor.get();
        let _ = visible.get();
        if picker.get() {
            if let Ok(Some(el)) = document().query_selector(&format!(".rows [data-row='{c}']")) {
                el.scroll_into_view();
            }
        }
    });
    let label = move || {
        if u.busy.get() {
            let (done, total) = u.progress.with(|p| {
                (
                    p["done"].as_u64().unwrap_or(0),
                    p["total"].as_u64().unwrap_or(0),
                )
            });
            if total > 0 {
                // A batch is running: show live download progress.
                format!("Installing… {}%", done * 100 / total)
            } else if u.progress.with(|p| {
                p["label"]
                    .as_str()
                    .is_some_and(|l| l.contains("is running"))
            }) {
                "Running".to_string()
            } else {
                "Working…".to_string()
            }
        } else if u.val("name").is_empty() {
            if u.client.get().is_empty() {
                "Set up Microsoft sign-in".to_string()
            } else {
                "Sign in with Microsoft".to_string()
            }
        } else if u.offline() {
            "Play offline".to_string()
        } else if u.installed() {
            "Play".to_string()
        } else {
            "Install & play".to_string()
        }
    };
    view! {

    <section class="card launch" class:editing=move ||u.editing.get()>
    <Show when=move ||u.editing.get()>
    <div class="line"><h1>"Local profile"</h1><button class="cancel" on:click=move |_|u.editing.set(false)>"Cancel"</button></div>
    <label for="nickname">"Player name"</label>
    <input id="nickname" type="text" maxlength="16" placeholder="Your nickname" autofocus autocomplete="off" spellcheck="false" prop:value=move ||u.nickname.get() on:input=move |e|u.nickname.set(event_target_value(&e)) on:keydown=move |e|match e.key().as_str(){"Enter"=>login(),"Escape"=>u.editing.set(false),_=>()}/>
    <small class="guide">"3–16 letters (A–Z), numbers or underscores."</small>
    <div class="hint">"Offline identity — no account required. Versions download on first play while connected. Worlds are saved separately for each name."</div>
    <button class="primary" disabled=move ||!u.valid_nick()||u.busy.get() on:click=move |_|login()>"Continue offline"</button>
    </Show>
    <Show when=move ||!u.editing.get()>
    <div class="line"><h1>"Minecraft"</h1><span class="edition">"Java Edition"</span></div>
    <button class="version" disabled=move ||u.busy.get()||u.selected.get().is_empty() on:click=move |_|picker.set(true)>
    <span>{move ||if u.selected.get().is_empty(){"Version library".to_string()}else{u.selected.get()}}</span>
    <small>{move ||u.state.with(|s|s["versions"].as_array().and_then(|v|v.iter().find(|r|r[0]==u.selected.get())).and_then(|r|r[1].as_str()).unwrap_or_default().replace('_'," "))}{move ||if u.installed(){" · Installed"}else{""}}</small>
    <svg width="16" height="16" viewBox="0 0 16 16"><path d="m3 6 5 5 5-5"/></svg></button>
    <Show when=move ||!u.busy.get()&&u.inst.with(|i|i["exists"]==true)>
    <div class="inst">
    <div class="line"><span class="where" title=move ||u.inst.with(|i|i["path"].as_str().unwrap_or_default().to_string())>{move ||short_path(&u.inst.with(|i|i["path"].as_str().unwrap_or_default().to_string()))}</span><span class="meta">{move ||size_label(u.inst.with(|i|i["size"].as_u64().unwrap_or(0)))}{move ||match u.inst.with(|i|i["worldCount"].as_u64().unwrap_or(0)){0=>String::new(),n=>format!(" · {n} worlds")}}</span></div>
    <div class="inst-actions">
    <button on:click=move |_|open_folder(u,"root")>"Open folder"</button>
    <Show when=move ||u.inst.with(|i|i["worlds"].is_string())><button on:click=move |_|open_folder(u,"worlds")>"Worlds"</button></Show>
    <button on:click=move |_|u.run("instance_repair")>"Reinstall"</button>
    <button class="danger" class:armed=move ||reset_arm.get() on:click=move |_|{if reset_arm.get(){reset_arm.set(false);u.run("instance_reset");}else{reset_arm.set(true);}}>{move ||if reset_arm.get(){"Confirm delete"}else{"Reset…"}}</button>
    </div></div></Show>
    <button class="primary" disabled=move ||u.busy.get()||(u.offline()&&u.val("name").is_empty())||(!u.val("name").is_empty()&&(u.max_ram()==0||u.selected.get().is_empty()||u.offline()&&!u.installed())) on:click=move |_|{
    if u.val("name").is_empty(){if u.client.get().is_empty(){u.page.set(2);}else{u.run("login");}}else{u.run("play");}}>{label}</button>
    <div class="account">{move ||if u.busy.get(){String::new()}else if u.val("name").is_empty(){if u.offline(){"Use a local profile to play offline".into()}else{"Choose how to play in Settings".into()}}else if u.max_ram()==0{"Cannot read physical RAM. Restart Vale.".into()}else if u.offline()&&!u.installed(){"Offline · Connect to install this version".into()}else if u.local()&&!u.installed(){format!("{} · Not installed",u.val("name"))}else{format!("{}   ·   {} GB RAM",u.val("name"),u.ram.get())}}</div>
    <Show when=move ||!u.busy.get()>
    <Show when=move ||u.local()><div class="local-controls"><button on:click=move |_|u.editing.set(true)>"Switch name"</button><button on:click=move |_|u.run("leave_local")>"Leave profile"</button></div></Show>
    <Show when=move ||!u.local()><button class="mode" on:click=move |_|{u.error.set(String::new());u.editing.set(true);}>"Local profile · No Microsoft account"</button></Show>
    </Show>
    <Show when=move ||!u.busy.get()&&(u.offline()||u.library_empty()||(!u.val("name").is_empty()&&!u.local()&&u.provider()=="msa"))>
    <button class="mode" on:click=move |_|u.run(if u.offline()||u.library_empty(){"sync"}else{"offline_login"})>
    <svg viewBox="0 0 20 20" width="17" height="17" aria-hidden="true"><path d="M2 7Q10 0 18 7M5 10Q10 5 15 10M8 13Q10 11 12 13M10 16h.1"/><path d=move ||if u.offline(){""}else{"M2 2 18 18"}/></svg>
    {move ||if u.offline(){"Reconnect"}else if u.library_empty(){"Refresh library"}else{"Use cached Microsoft profile"}}</button></Show>
    </Show>
    </section>
    <Show when=move ||picker.get()>
    <div class="veil" on:keydown=move |e|if e.key()=="Escape"{choose()}><section class="card picker" role="dialog" aria-label="Versions">
    <div class="line"><h2>"Game version"</h2><button on:click=move |_|choose()>"Close"</button></div>
    <input autofocus type="search" aria-label="Filter versions" placeholder="Search releases, snapshots, old alpha…" on:input=move |e|filter.set(event_target_value(&e).to_lowercase()) on:keydown=move |e|match e.key().as_str(){
    "ArrowDown"=>{e.prevent_default();let n=visible.get().iter().filter(|x|x.0.is_none()).count();cursor.update(|c|*c=(*c+1).min(n.saturating_sub(1)));}
    "ArrowUp"=>{e.prevent_default();cursor.update(|c|*c=c.saturating_sub(1));}
    "Enter"=>{if let Some(id)=visible.get().iter().filter(|x|x.0.is_none()).map(|x|x.1.clone()).nth(cursor.get()){save("version",&id);u.selected.set(id);choose();}}
    _=>{}}/>
    <div class="rows">{move ||{
    let mut row=0usize;
    visible.get().into_iter().map(|(head,id,kind)|{
        if let Some(title)=head{
            view!{<div class="grp">{title}</div>}.into_any()
        }else{
            let i=row;row+=1;
            let key=id.clone();
            view!{<button class="line" class:selected=move ||cursor.get()==i data-row=i on:click=move |_|{save("version",&key);u.selected.set(key.clone());choose();}>{id}<small>{kind}</small></button>}.into_any()
        }
    }).collect_view()
    }}</div>
    </section></div></Show>
    }
}
#[component]
fn Wardrobe(u: Ui) -> impl IntoView {
    let yaw = RwSignal::new(-26);
    let name = RwSignal::new(String::new());
    let load = move |e| {
        let input = event_target::<web_sys::HtmlInputElement>(&e);
        let Some(f) = input.files().and_then(|a| a.get(0)) else {
            return;
        };
        spawn_local(async move {
            u.error.set(String::new());
            u.skin.set(String::new());
            name.set(String::new());
            if f.size() <= 1048576. {
                if let Ok(b) = wasm_bindgen_futures::JsFuture::from(f.array_buffer()).await {
                    let bytes = js_sys::Uint8Array::new(&b).to_vec();
                    if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                        && bytes.get(16..24) == Some(&[0, 0, 0, 64, 0, 0, 0, 64][..])
                    {
                        name.set(f.name());
                        u.skin.set(STANDARD.encode(bytes));
                        return;
                    }
                }
            }
            u.error
                .set("Choose a 64 × 64 PNG smaller than 1 MB.".into());
        });
    };
    view! {<section class="card wardrobe"><div class="preview">
        <div class="stage"><div class="doll" class:dressed=move ||!u.skin.get().is_empty() style=move ||format!("transform:rotateX(-10deg) rotateY({}deg);--file:url(data:image/png;base64,{})",yaw.get(),u.skin.get()) inner_html=move ||skin::model(u.slim.get())></div></div>
        <input type="range" min="-180" max="180" value="-26" aria-label="Rotate preview" on:input=move |e|yaw.set(event_target_value(&e).parse().unwrap_or_default())/></div>
        <div class="tools"><h1>"Wardrobe"</h1><p>"Choose a 64 × 64 PNG to preview your skin."</p><label class="field">"Choose PNG"<input type="file" accept="image/png" on:change=load/></label><small>{move ||name.get()}</small>
        <div class="segment"><button class:active=move ||!u.slim.get() on:click=move |_|u.slim.set(false)>"Classic"</button><button class:active=move ||u.slim.get() on:click=move |_|u.slim.set(true)>"Slim"</button></div>
        <div class="hint">{move ||if u.local(){"Local profile · Preview only"}else if u.provider()=="ely"{"Ely.by · Preview only"}else if u.offline(){"Offline · Preview only"}else if u.val("name").is_empty(){"Sign in to upload a skin"}else{"Applies to your Java Edition profile"}}</div>
        <button class="primary" disabled=move ||u.busy.get()||u.skin.get().is_empty()||u.offline()||u.local()||u.val("name").is_empty()||u.provider()!="msa" on:click=move |_|u.run("upload")>"Upload skin"</button>
    </div></section>}
}
/// Accent presets as (light, dark) pairs; "forest" falls back to the tokens.
fn accent_style(key: &str, dark: bool) -> String {
    let hex = match (key, dark) {
        ("ocean", false) => "#2b5fa5",
        ("ocean", true) => "#7fb0e8",
        ("violet", false) => "#6b4fa5",
        ("violet", true) => "#b79ae8",
        ("rose", false) => "#a54f6b",
        ("rose", true) => "#e89ab0",
        ("amber", false) => "#8a651f",
        ("amber", true) => "#e8c76a",
        ("slate", false) => "#3d5a66",
        ("slate", true) => "#9fc4d1",
        _ => return String::new(),
    };
    format!("--accent:{hex}")
}
fn swatch_light(key: &str) -> &'static str {
    match key {
        "ocean" => "#2b5fa5",
        "violet" => "#6b4fa5",
        "rose" => "#a54f6b",
        "amber" => "#8a651f",
        "slate" => "#3d5a66",
        _ => "#296b50",
    }
}
#[component]
fn Settings(u: Ui) -> impl IntoView {
    view! {<section class="card settings"><h1>"Settings"</h1>
    <div class="s-group">
    <h2><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="8.7" cy="10.2" r="1.1"/><circle cx="12" cy="7.6" r="1.1"/><circle cx="15.3" cy="10.2" r="1.1"/></svg>"Appearance"</h2>
    <div class="line"><span class="lbl">"Theme"</span>
    <div class="seg2">
    <button class:active=move ||!u.dark.get() on:click=move |_|if u.dark.get(){swap(u.dark)}>"Light"</button>
    <button class:active=move ||u.dark.get() on:click=move |_|if !u.dark.get(){swap(u.dark)}>"Dark"</button>
    </div></div>
    <div class="line"><span class="lbl">"Background"</span>
    <div class="seg2">
    <button class:active=move ||u.bg.get()=="scene" on:click=move |_|{save("bg","scene");u.bg.set("scene".into());}>"Landscape"</button>
    <button class:active=move ||u.bg.get()=="wallpaper" on:click=move |_|{save("bg","wallpaper");u.bg.set("wallpaper".into());}>"Wallpaper"</button>
    </div></div>
    <div class="line"><span class="lbl">"Custom image"</span>
    <span class="row-btns">
    <label class="field">"Choose image"<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" on:change=move |e|{
        let input=event_target::<web_sys::HtmlInputElement>(&e);
        let Some(f)=input.files().and_then(|a|a.get(0))else{return;};
        let ext=match f.name().rsplit('.').next().unwrap_or("").to_lowercase().as_str(){"jpeg"=>"jpg",other=>other}.to_string();
        spawn_local(async move{
            u.error.set(String::new());
            if f.size()>12_000_000.||!["png","jpg","webp","gif"].contains(&ext.as_str()){
                u.error.set("Choose a PNG, JPEG, WebP or GIF under 12 MB.".into());return;
            }
            let Ok(b)=wasm_bindgen_futures::JsFuture::from(f.array_buffer()).await else{
                u.error.set("That image could not be read.".into());return;
            };
            let data=STANDARD.encode(js_sys::Uint8Array::new(&b).to_vec());
            match rpc("set_wallpaper",json!({"data":data,"ext":ext})).await{
                Ok(v)=>if let Some(s)=v.as_str(){
                    u.wall.set(s.to_string());save("bg","wallpaper");u.bg.set("wallpaper".into());
                },
                Err(e)=>u.error.set(e),
            }
        });
        input.set_value("");
    }/></label>
    <Show when=move ||!u.wall.get().is_empty()>
    <button on:click=move |_|spawn_local(async move{
        if let Err(e)=rpc("remove_wallpaper",V::Null).await{u.error.set(e);}
        else{u.wall.set(String::new());if u.bg.get_untracked()=="wallpaper"{save("bg","scene");u.bg.set("scene".into());}}
    })>"Remove"</button>
    </Show>
    </span></div>
    <Show when=move ||u.bg.get()=="wallpaper"&&u.wall.get().is_empty()><small>"No image chosen yet — pick one and it becomes the background."</small></Show>
    <div class="line"><span class="lbl">"Accent"</span>
    <div class="swatches">
    {["forest","ocean","violet","rose","amber","slate"].into_iter().map(|k|view!{
    <button class:selected=move ||u.accent.get()==k aria-label=k title=k on:click=move |_|{save("accent",k);u.accent.set(k.to_string());}><i style=format!("background:{}",swatch_light(k))></i></button>}).collect_view()}
    </div></div>
    <small>"Backgrounds and accents stay on this computer — nothing is uploaded."</small>
    </div>
    <div class="s-group">
    <h2><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="7" y="7" width="10" height="10" rx="1.5"/><path d="M10 4v3M14 4v3M10 17v3M14 17v3M4 10h3M4 14h3M17 10h3M17 14h3"/></svg>"Game memory"</h2>
    <div class="line"><span class="lbl">"Heap limit"</span><strong>{move ||if u.max_ram()==0{"—".into()}else{format!("{} GB",u.ram.get())}}</strong></div>
    <input type="range" min="1" max=move ||u.max_ram().max(1) disabled=move ||u.max_ram()<=1 prop:value=move ||u.ram.get().min(u.max_ram().max(1)) aria-label="RAM in GB" on:input=move |e|{
        let ram=event_target_value(&e).parse::<u32>().unwrap_or(1).clamp(1,u.max_ram().max(1));
        save("ram",&ram.to_string());u.ram.set(ram);
    }/>
    <small class="ram-info">{move ||match u.max_ram(){0 if u.busy.get()=>"Reading physical memory…".into(),0=>"Unable to read physical RAM. Restart Vale to continue.".into(),max if u.ram.get()==max=>format!("Limit: {max} GB · Leave some memory for Windows to avoid slowdowns."),max=>format!("Limit: {max} GB of physical RAM · Leave some memory for Windows.")}}</small>
    </div>
    <div class="s-group">
    <h2><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="8" r="3.5"/><path d="M5 19c1.5-3.5 4-5 7-5s5.5 1.5 7 5"/></svg>{move ||if u.val("name").is_empty(){"How to play".to_string()}else{u.val("name")}}</h2>
    <div class="line">
    <Show when=move ||u.local()><button disabled=move ||u.busy.get() on:click=move |_|u.run("leave_local")>"Leave profile"</button></Show>
    <Show when=move ||!u.local()&&!u.val("name").is_empty()><button disabled=move ||u.busy.get() on:click=move |_|u.run("sync")>{move ||if u.offline(){"Reconnect"}else{"Refresh library"}}</button></Show></div>
    <Show when=move ||u.local()><small>"Local profile · Offline identity; licensed servers require a Microsoft account. Versions download while connected."</small></Show>
    <Show when=move ||!u.local()&&!u.val("name").is_empty()>
    <small>{move ||if u.provider()=="ely"{"Ely.by account · Session tokens are kept in Windows Credential Manager."}else{"Microsoft account · Refresh credentials are kept in Windows Credential Manager."}}</small>
    <div class="line">
    <Show when=move ||u.provider()=="msa"><button disabled=move ||u.busy.get()||u.offline() on:click=move |_|u.run("offline_login")>"Sign in offline"</button></Show>
    <button disabled=move ||u.busy.get() on:click=move |_|u.run("logout")>"Sign out"</button></div></Show>
    <Show when=move ||!u.local()>
    <button class="signin" disabled=move ||u.busy.get() on:click=move |_|{u.page.set(0);u.editing.set(true);}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="9.5" cy="8" r="3.5"/><path d="M3.5 19.5c.7-3.5 3.2-5.4 6-5.4s5.3 1.9 6 5.4"/><path d="M18.5 6.5v6M15.5 9.5h6"/></svg>
    <span><b>"Create offline account"</b><small>"Play under your own nickname · no account required"</small></span></button></Show>
    <Show when=move ||!u.has_account()>
    <button class="signin" disabled=move ||u.busy.get() on:click=move |_|u.ely_form.update(|f|*f=!*f)>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M17 6.5H8.75M17 12H9.75M17 17.5H8.75M8.75 6.5v11"/></svg>
    <span><b>"Login via Ely.by"</b><small>"Ely.by network · servers and skins through ely.by"</small></span></button>
    <Show when=move ||u.ely_form.get()>
    <div class="ely-form">
    <label>"Ely.by login"<input type="text" maxlength="64" placeholder="Nickname or e-mail" autocomplete="username" prop:value=move ||u.ely_user.get() on:input=move |e|u.ely_user.set(event_target_value(&e)) on:keydown=move |e|if e.key()=="Enter"&&u.valid_ely(){u.run("login_ely")}/></label>
    <label>"Password"<input type="password" maxlength="128" autocomplete="current-password" prop:value=move ||u.ely_pass.get() on:input=move |e|u.ely_pass.set(event_target_value(&e)) on:keydown=move |e|if e.key()=="Enter"&&u.valid_ely(){u.run("login_ely")}/></label>
    <label>"Two-factor code · optional"<input type="text" inputmode="numeric" maxlength="8" autocomplete="one-time-code" prop:value=move ||u.ely_otp.get() on:input=move |e|u.ely_otp.set(event_target_value(&e)) on:keydown=move |e|if e.key()=="Enter"&&u.valid_ely(){u.run("login_ely")}/></label>
    <div class="line"><button class="cancel" on:click=move |_|{u.ely_form.set(false);u.ely_pass.set(String::new());u.ely_otp.set(String::new());}>"Cancel"</button>
    <button class="secondary" disabled=move ||u.busy.get()||!u.valid_ely() on:click=move |_|u.run("login_ely")>"Sign in"</button></div>
    <small>"The password goes straight to Ely.by and is never stored. Need an account? Create one at " <a href="https://ely.by" target="_blank" rel="noreferrer">"Ely.by"</a>"."</small>
    </div></Show>
    <button class="signin" disabled=move ||u.busy.get() on:click=move |_|{
        if u.client.get().trim().is_empty(){
            u.error.set("Enter your Microsoft Entra application (client) ID below.".into());
            if let Some(el)=document().get_element_by_id("client-id"){let el:HtmlElement=el.unchecked_into();let _=el.focus();}
        }else{u.run("login");}
    }>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path class="fill-mark" d="M4.5 4.5h6.2v6.2H4.5zM13.3 4.5h6.2v6.2h-6.2zM4.5 13.3h6.2v6.2H4.5zM13.3 13.3h6.2v6.2h-6.2z"/></svg>
    <span><b>"Login Via Microsoft"</b><small>"Official Minecraft Java Edition account"</small></span></button>
    <label>"Public application ID"<input id="client-id" type="text" placeholder="Microsoft Entra client ID" prop:value=move ||u.client.get() on:input=move |e|{let v=event_target_value(&e).trim().to_string();save("client",&v);u.client.set(v);}/></label>
    <small>"Requires an approved Minecraft Services app with public client flows enabled. Never enter a secret."</small>
    </Show>
    </div>
    <div class="s-group">
    <h2><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/></svg>"About"</h2>
    <small>"Vale · Independent launcher. Not affiliated with Mojang or Microsoft."</small></div></section>}
}
#[component]
fn App() -> impl IntoView {
    let u = Ui {
        state: RwSignal::new(V::Null),
        page: RwSignal::new(0),
        selected: RwSignal::new(pref("version")),
        busy: RwSignal::new(false),
        error: RwSignal::new(String::new()),
        progress: RwSignal::new(V::Null),
        inst: RwSignal::new(V::Null),
        dark: RwSignal::new(match pref("theme").as_str() {
            "dark" => true,
            "light" => false,
            _ => matches("(prefers-color-scheme: dark)"),
        }),
        wall: RwSignal::new(String::new()),
        bg: RwSignal::new(match pref("bg").as_str() {
            "wallpaper" => "wallpaper".to_string(),
            _ => "scene".to_string(),
        }),
        accent: RwSignal::new(match pref("accent").as_str() {
            "" | "forest" => "forest".to_string(),
            s => s.to_string(),
        }),
        client: RwSignal::new(match pref("client") {
            s if s.is_empty() => option_env!("VALE_CLIENT_ID")
                .unwrap_or_default()
                .to_string(),
            s => s,
        }),
        nickname: RwSignal::new(String::new()),
        ram: RwSignal::new(pref("ram").parse::<u32>().unwrap_or(4).max(1)),
        skin: RwSignal::new(String::new()),
        slim: RwSignal::new(false),
        editing: RwSignal::new(false),
        ely_form: RwSignal::new(false),
        ely_user: RwSignal::new(String::new()),
        ely_pass: RwSignal::new(String::new()),
        ely_otp: RwSignal::new(String::new()),
    };
    let offline = window_event_listener(leptos::ev::offline, move |_| {
        if !u.busy.get_untracked() {
            u.run("offline");
        }
    });
    on_cleanup(move || offline.remove());
    u.run("start");
    // The chosen wallpaper, if any, arrives as a data URL and stays in RAM.
    spawn_local(async move {
        if let Ok(v) = rpc("wallpaper", V::Null).await {
            if let Some(s) = v.as_str() {
                u.wall.set(s.to_string());
            }
        }
    });
    // Instance facts for the chosen version: cheap local query, refetched
    // whenever the selection or the account state changes.
    create_effect(move |_| {
        let id = u.selected.get();
        u.state.get();
        if id.is_empty() {
            u.inst.set(V::Null);
            return;
        }
        spawn_local(async move {
            let payload = json!({ "id": id.clone() });
            if let Ok(v) = rpc("instance", payload).await {
                if u.selected.get_untracked() == id {
                    u.inst.set(v);
                }
            }
        });
    });
    view! {<div id="app" class:dark=move ||u.dark.get() style=move ||accent_style(&u.accent.get(),u.dark.get())>
    <header><div class="brand"><svg width="32" height="32" viewBox="0 0 32 32"><path fill="currentColor" d="M1 24 10 7l10 17zM16 14l5-6 10 16H23z"/></svg>"Vale"</div>
    <nav class="segment">{["Play","Wardrobe","Settings"].into_iter().enumerate().map(|(i,t)|view!{<button class:active=move ||u.page.get()==i as u8 on:click=move |_|u.page.set(i as u8)>{t}</button>}).collect_view()}</nav>
    <div class="right"><Show when=move ||u.offline()||u.local()><span class="badge">{move ||if u.local(){if u.offline(){"Local · Offline"}else{"Local"}}else{"Offline"}}</span></Show><button id="theme" aria-label="Switch theme" on:click=move |_|swap(u.dark)><span id="glyph" aria-hidden="true"><span class="sun"><i></i></span><span class="moon"><i></i></span></span></button></div></header>
    <main><div class="land" class:quiet=move ||u.page.get()!=0 class:hide=move ||u.bg.get()=="wallpaper"&&!u.wall.get().is_empty() aria-hidden="true" inner_html=scene::landscape()></div>
    <Show when=move ||u.bg.get()=="wallpaper"&&!u.wall.get().is_empty()>
    <div class="wall" class:quiet=move ||u.page.get()!=0 aria-hidden="true" style=move ||format!("background-image:url(\"{}\")",u.wall.get())></div>
    </Show>
    {move ||match u.page.get(){1=>view!{<Wardrobe u/>}.into_any(),2=>view!{<Settings u/>}.into_any(),_=>view!{<Play u/>}.into_any()}}</main>
    <Show when=move ||u.busy.get()><div class="notice" role="status"><strong>{move ||u.progress.with(|v|v["label"].as_str().unwrap_or("Checking…").to_string())}</strong>
    <Show when=move ||u.progress.with(|v|v["signing"]==true||v["total"].as_u64().unwrap_or(0)>0)>
    <button on:click=move |_|{
        let op=if u.progress.with(|v|v["signing"]==true){"cancel_signin"}else{"cancel_job"};
        spawn_local(async move {if let Err(e)=rpc(op,V::Null).await{u.error.set(e);}});
    }>"Cancel"</button>
    </Show>
    <Show when=move ||u.progress.with(|v|v["total"].as_u64().unwrap_or_default()>0)><progress max=move ||u.progress.get()["total"].to_string() value=move ||u.progress.get()["done"].to_string()></progress></Show></div></Show>
    <Show when=move ||!u.error.get().is_empty()><div class="notice error" role="alert">{move ||u.error.get()}<button on:click=move |_|u.error.set(String::new())>"Dismiss"</button></div></Show>
    <Show when=move ||!u.busy.get()&&u.error.get().is_empty()&&!u.val("message").is_empty()><div class="notice">{move ||u.val("message")}<button on:click=move |_|u.state.update(|s|s["message"]=json!(""))>"OK"</button></div></Show>
    </div>}
}
fn main() {
    leptos::mount::mount_to_body(App);
}
