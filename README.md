# Vale · Windows x64 preview

Independent launcher for Minecraft: Java Edition. Not an official Minecraft product; not approved by or associated with Mojang or Microsoft. No client, account, skin, or Java distribution is bundled. Do not share game files or credentials.

## Local profile · no Microsoft sign-in (0.1.2)

Extract the portable ZIP including WebView2Loader.dll and open Vale.exe. Choose **Play → Local profile · No Microsoft account**. Enter a nickname (3–16 ASCII letters, digits or underscores) and select **Continue offline**. The profile is remembered locally. You can switch names or leave it without removing worlds or signing out a linked Microsoft account. Saved worlds are separate per case-sensitive name and game version in `%LOCALAPPDATA%\app.vale.javalauncher\local-worlds`. Use the exact same name to return to a world.

A profile can be created on first use without credentials, an app ID or a network connection. While connected, a local profile downloads and verifies any listed version, its assets and its Java runtime directly from Mojang; nothing is imported from `.minecraft` and no account is used for it. Offline, only versions already installed in Vale launch. This ZIP contains no game files. Use only with games you are entitled to use.

Local mode deliberately disables account actions, including changing the remote skin, and its session is not a Microsoft-licensed one: the game runs with an offline identity (legacy user type), so servers that require a Microsoft account reject it — that check lives on Microsoft's servers, not in the launcher. The client launches normally with all of its features; Vale does not sandbox the game process or restrict its network. Windows game compatibility has not been tested on real hardware.

## Three ways to play

Settings lists the available sign-in options, each with its own icon, and hides the ones that no longer apply:

- **Create offline account** — shown until a local profile exists. Opens the nickname form on Play. Offline identity under your own nickname; versions download while connected.
- **Login via Ely.by** — hidden once any account (Ely.by or Microsoft) is saved. Enter your Ely.by login and password, plus an optional two-factor code; the credentials go straight to `authserver.ely.by` over HTTPS and are never stored — only the access and client tokens reach Windows Credential Manager. The first online Ely.by launch downloads a pinned `authlib-injector` jar (SHA-256 verified against the upstream GitHub release) so the game talks to Ely.by for sessions and skins. An Ely.by session has no Microsoft entitlements: skin upload stays Microsoft-only, and Microsoft-licensed services are unavailable.
- **Login Via Microsoft** — hidden once any account is saved. Requires your own Entra application (client) ID as described below; entitlements, cached offline sign-in and skin upload work as before.

Exactly one online account is kept at a time; sign out to switch providers. A local profile and a saved online account can coexist — the local profile is active until you leave it.

## Online account and cached Microsoft profile

1. On 64-bit Windows 10 or 11, install the Microsoft Edge WebView2 Evergreen Runtime if absent (https://developer.microsoft.com/microsoft-edge/webview2/). Extract the full portable ZIP. Keep WebView2Loader.dll beside Vale.exe. This cross-build is unsigned; no administrator rights or system Java should be needed. For source builds, see below.
2. **Microsoft sign-in prerequisite only:** this preview has no registered Microsoft app ID built in. The operator must supply their own Microsoft Entra application (personal Microsoft accounts, public client flows enabled, Xbox Live sign-in and offline access, approved for Minecraft Java Services). See https://learn.microsoft.com/entra/identity-platform/v2-oauth2-device-code and https://aka.ms/mce-reviewappid . In Settings enter its public Application (client) ID, **not** a password, secret, or token. A personal Minecraft username is not an app registration. A license alone does not provision this application ID. A distributor can set VALE_CLIENT_ID in the build environment before the frontend build.
3. Click Sign in with Microsoft. Complete the device prompt on Microsoft's own site and only use a code you started in this app. Sign-in checks Xbox, Minecraft entitlements and Java profile. Successful sign-in saves the verified account and refresh credential to the Windows user’s Credential Manager. Sign out clears them, including offline eligibility. Access tokens remain on the native side and are passed to the game as required by Mojang's arguments. Avoid sharing process command lines or logs.
4. On Play open the version field. The picker lists Installed versions first, then Releases, Snapshots, Old Beta and Old Alpha as groups; type to filter, use ↑ ↓ to move the highlight and Enter to choose. First launch needs internet and disk space. While files download the Play button shows live percent and the notice offers Cancel, which stops the batch after the current file. Settings limits the Java heap to the installed physical memory in whole GiB (Windows-reported usable physical memory if firmware data is unavailable). Leave memory for Windows and non-heap game allocations. Let the game finish before closing Vale. Each ID has an isolated instance to avoid opening worlds in older clients. The Play page shows that instance's folder, size and world count, with Open folder, Worlds, Reinstall (removes only the shared version files — worlds stay; files download again on the next play) and a two-step Reset (removes the instance including its worlds and settings). Old versions may have obsolete graphics, server or platform assumptions; use isolated worlds, not untrusted servers. Vale runs them on their era Java 8 runtime and adds `-Djava.util.Arrays.useLegacyMergeSort=true` there, because Java 7+ rejects the sorting those builds were written against. Some old builds are broken in themselves: Alpha 1.2.3 has a known leaf-decay infinite loop (fixed in Alpha 1.2.3_01) that no launcher can prevent.
5. Offline: after verified sign-in and a successful installation, disconnect and reopen or choose Play → Sign in offline (also available in Settings). The explicit choice persists across restarts without a network check. Reconnect clears it after successful refresh; Sign out removes the cached profile. Select an installed version. No missing files can be repaired offline. Use Reconnect to refresh the library. Play offline does not guarantee that game code itself will make no network requests.
6. Wardrobe: choose a modern 64×64 PNG up to 1 MiB, rotate the preview, and switch between Classic and Slim. Upload replaces the current profile skin; preview alone does not. The neutral mannequin is not a downloaded profile skin. Upload is disabled offline. Legacy 64×32 PNGs are not accepted.
7. Appearance (Settings): switch between light and dark, choose the background — the built-in landscape or your own image (PNG, JPEG, WebP or GIF up to 12 MB picked from disk; stored as `wallpaper.<ext>` in the app data folder and shown only as a data URL) — and pick one of six accent colors that recolors buttons, links and highlights. Backgrounds and accents stay on this computer; Remove deletes the stored image. The window and the Play card are wider than before.

## Files and recovery

`%LOCALAPPDATA%\app.vale.javalauncher\` holds manifest.json, runtime, versions, assets, libraries and instances. Older clients can use an instance-local `.minecraft` directory. Back up saves before manual cleanup. Settings and appearance preferences use local WebView storage; a chosen wallpaper is a `wallpaper.<ext>` file in the same app data folder. Failed downloads are verified again on next launch. For a damaged runtime package, close the app and remove only its runtime subfolder, then retry online. No update service or system environment changes. This is an early build, not a signed release.

## Build on Windows

Use current stable Rust MSVC (1.90+), Visual Studio C++ Build Tools, Windows SDK, WebView2, and Trunk. From the source directory:

```powershell
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cargo install tauri-cli --version '^2' --locked
cargo tauri build
```

The Tauri hook runs `trunk build --release` in the frontend root. For an unpackaged build run that Trunk command first and then `cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol`. No npm, React, authored JavaScript or game code. Trunk/wasm-bindgen generate the browser bootstrap/interop and Tauri injects its IPC bridge. See DESIGN.md and ARCHITECTURE.md; actual transition uses a temporary inert DOM snapshot with independent SVG IDs, not the browser View Transitions API. Architecture notes document the pre-code plan.

## Checks

```
cargo check --target wasm32-unknown-unknown
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml live_metadata_and_runtimes -- --ignored --nocapture
```

The opt-in test downloads Windows Java runtimes from Mojang to a temporary directory and verifies local reuse; no game process or sign-in is involved. It may use several hundred MB. See VERIFICATION.md for actual results and open checks.
