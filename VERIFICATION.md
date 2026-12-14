# Play/picker UX, instances, personalization · working notes (2026-12-14)

- Phase 1 instance management (ops `instance_reset`/`instance_repair`, commands `instance`/`open_instance`) and Phase 2 personalization (wallpaper data-URL flow with magic-byte validation, accent pairs as inline `--accent`, grouped Settings, wider layout) were verified with tree-sitter syntax checks, tag-balance checks and static HTML renders in `review/inst-*.png` and `review/ph2-*.png`; CI runs 49155454862 and 49306800337 passed and produced the portable ZIP. The first personalization build failed because a misplaced `#[component]` annotated the accent helper instead of `Settings`; fixed in `84540bb`.
- Phase 3: picker grouped from one memo (Installed first, then Releases, Snapshots, Old Beta, Old Alpha, unknown kinds last) with an arrow-key/Enter cursor that clamps and scrolls into view; the primary button renders live download percent; Cancel sets `CANCEL_JOB`, which `game::batch` checks between files (current file finishes, rest stop) and `work()` clears per job. Verified statically (tree-sitter, tag balance) plus renders `review/ph3-*.png`. Not run here: a live cancel on Windows and a real keyboard pass — both still need Windows QA.

# Sign-in options and offline library · working notes

- Made in an environment without a Rust toolchain and without Windows: `cargo check` / `cargo test` were NOT run for these changes. The diff was reviewed manually; treat compilation and tests as pending until the normal checks below pass on a dev machine.
- Design verified through static HTML renders of the shipped `style.css` (Settings in four account states, light and dark) captured under `review/signin-*.png`. The renders mirror the markup structure but are not the compiled Leptos UI and not a running Tauri window.
- Ely.by behaviour follows the published launcher protocol (authserver.ely.by authenticate/refresh, optional `password:token` two-factor). Live sign-in, token rotation and an actual game session on Ely.by servers were not exercised. The pinned authlib-injector URL and SHA-256 come from the upstream GitHub release asset digest (v1.2.8).
- Offline-library behaviour (manifest refresh on start, Reconnect, download on first local play, offline gate via the `ready` marker) is code-reviewed only; no install or offline launch was run here.
- Old-version compatibility (2026-12-13): Alpha v1.2.3 crashed with `StackOverflowError at cx.c(SourceFile:380)` — the game's own leaf-decay infinite loop (same trace in public reports since 2010; Alpha 1.2.3_01 fixed it), not a Vale launch problem. The `-XX:HeapDumpPath=MojangTricks…` and `-XX:StackShadowPages=32` flags in that report come from Mojang's own version JSON and are passed by the official launcher too. Added `-Djava.util.Arrays.useLegacyMergeSort=true` for `javaVersion <= 8` — the standard community fix (Betacraft applies it automatically) for old builds' `Comparison method violates its general contract!` crashes on Java 7+. Sounds and skins in pre-1.1.2 / pre-1.7 builds are era limitations of the game itself; the Betacraft proxy can restore them but is not bundled. Not verified: a full session on other alpha/beta builds.

# Vale 0.1.2 · Local player preview

- Cross-built Windows x64 portable release from Linux. Matched embedded files against Trunk production output; cargo check passed on wasm32. GNU cross-link needed mixed-case aliases for the MinGW system import libraries Userenv, Advapi32, Kernel32; no non-system libraries added to the ZIP for this workaround.
- 12 native tests passed, 1 network test deliberately skipped. New tests exercise nickname validation, stable local identity, saving, loading, leaving without a Microsoft account, offline-only action filtering, incomplete installation detection and rejection of uninstalled versions.
- Chromium renderer QA using separate simulated IPC profile data: invalid nick disabled Continue; valid nick and Enter selected the local player. Reload retained selection, upload and reconnect were unavailable, switching names worked, empty library disabled play, leaving returned to sign-in. Screenshots are of this renderer test, not a game launch.
- Windows not available. NOT verified: authentic WebView2 IPC, Java/graphics compatibility, actual game session and save/load. Check on Windows with an installed game before relying on it. Previous reports below cover older revisions.

---
# Vale 0.1.1 · Windows x64 preview

- Cross-built with Tauri custom protocol and release Trunk output. Verified production CSS/WASM dependencies and both Windows memory functions in PE imports. WASM cargo check passed. No Windows host available.
- Eight native unit tests passed on Linux, including memory limits, unusable readings, rejected excessive requests, and explicit offline preference requirements and removal. Network integration test not repeated for this revision.
- Chromium renderer QA used a separate UI build with synthetic IPC responses for an 8 GiB PC, a cached Preview profile and one installed snapshot. A stale 64 GiB setting was clamped to 8; End and ArrowRight did not exceed 8. Offline switched to the installed version, displayed the badge, blocked skin upload and exposed Reconnect. No synthetic data is in the shipped application.
- Both directions of theme switching tested. Initial frame review caught a hidden icon beneath the old layer. After correction, designer approved the new frame sheet. Contact sheet captured by seeking actual CSS animations, keeping the inert layer mounted longer only for the captures. The normal 500ms transition in idle headless Chromium measured 16.66ms median DrawFrame intervals in each direction, 31 draws per trace. Reduced motion skipped the circular wipe. This does not guarantee Windows frame rate.
- Still needed on Windows: compare the displayed memory with actual installed RAM; sign in once with an approved app and licensed account, install a version, select Sign in offline, restart disconnected, launch a world, reconnect and sign out. Real Credential Manager, Microsoft sign-in and game launches remain unverified. Previous build notes follow for context.

---
# Vale 0.1.0 · preview verification

## Results

- Release cross-build from Linux: Rust WASM/Trunk frontend and Tauri 2 x86_64-pc-windows-gnu with custom-protocol. Checked the PE architecture and dependency list, and the release dependency file includes the production HTML, CSS, wasm-bindgen JS and WASM. The portable ZIP includes the required x64 Microsoft WebView2Loader.dll. No installer, signing or Windows execution tested.
- Four native Rust tests passed on Linux: Windows rule handling, argument selection, rejection of invalid relative paths, cached checksum acceptance and corruption rejection. Also ran the opt-in live metadata/runtime test separately. WASM cargo check passed.
- Live manifest: 932 entries at test time, including 35 old alpha entries and 767 snapshots. The picker uses live data, not these counts. The following version descriptors and asset indexes were downloaded and checked. The test evaluated Windows rules, parsed arguments, fetched the private Java runtimes, verified file digests and verified offline runtime reuse.

|Version at test time|Windows runtime|Asset index entries|Actual game launch|
|---|---|---:|---|
|rd-132211 (oldest in response)|Java 8, jre-legacy|749|Not run|
|1.12.2|Java 8, jre-legacy|1305|Not run|
|26.4 (latest release in response)|Java 25, java-runtime-epsilon|5404|Not run|

- UI checks: Linux headless Chromium serving the Leptos UI in a separate QA build. For this renderer check only, the initial Tauri sync was replaced with the signed-out data shape from the downloaded official manifest. No fixture or account is embedded in the production release. Checked Play at 1060×720 and 900×640, filtered and selected a release, filtered snapshots and early versions, switched both directions, reloaded to check persistence and checked that reduced motion omitted the overlay. Wardrobe accepted a generated 64×64 PNG and the slim 3D preview exposed 72 faces across two layers. Viewed both palettes in Wardrobe and Settings.
- Animation: the icon's measured rect was (998,19.5,24,24) and the old layer's clip center was (1010,31.5) CSS px at 1060×720. CSS clips an inert copy of the OLD DOM from a covering radius to zero over 500 ms ease-in-out. A separate, live sun/moon glyph morphs through a cutout. This supersedes the initial View Transitions plan. In two idle Chromium traces (no extra style overrides) DrawFrame median was 16.65 ms in each direction; under build load it was 26.47 ms. Not a locked 60 fps guarantee or a Windows WebView2 result.
- Vale Designer: initial system and hierarchy before coding; first screenshot review requested valley depth on secondary pages, a visible disabled reason, better sign-in hierarchy and stronger labels. Second sheet approved for preview after fixes. Final sheet including light utility pages signed off with no visual blockers. Full-size captures included in source under review/.

## Windows acceptance still required

There was no Windows desktop, approved app registration or licensed user session available. No Microsoft, Xbox, ownership, profile upload, Credential Manager or Java game process was exercised end to end. Full client/library/asset installation, extraction, old game compatibility, IPC, in-game memory, native graphics and offline world entry remain unverified. No account data or remote skin was changed.

1. Extract on x64 Windows with Evergreen WebView2. Set up the approved application per README and complete Microsoft sign-in. Confirm a non-owner cannot acquire a cached profile. Record no credentials or codes in reports.
2. Launch the three versions above or the current manifest equivalents. Verify each reaches game UI, opens a fresh world where supported, exits, and reports a useful error if a required file is inaccessible. Verify Java path and heap without copying process command lines. Check saves are isolated.
3. Disconnect and restart. Check the Offline badge, installed-only play, blocked skin upload and missing-file response. Reconnect and check refresh and sign-out. Verify logout removes offline access.
4. With permission, preview and upload a user-owned skin on both models; restore original. Check animation on target hardware at 100/125/150% and reduced motion. Do not treat the web screenshots as proof of Windows integration.
5. Three ways to play (Phases 1–3): create a local profile, sign in with Ely.by (two-factor prompt included; the first online launch must fetch and SHA-256-verify authlib-injector), and switch providers through Sign out. Confirm a saved Microsoft account still resumes afterwards.
6. Instance panel: Open folder, Worlds, Reinstall (shared version files only — worlds stay), and the two-step Reset (instance, worlds and settings gone; an unconfirmed click must not delete). Paths must match the active profile (`instances\<id>` vs `local-worlds\<player>\<id>`).
7. Version picker: group order and sticky headers against the live manifest, type-to-filter, ↑/↓ highlight with auto-scroll, Enter and click both choose. While files download the Play button shows percent; Cancel must stop the batch after the current file, and the next play must start clean.
8. Appearance: theme, landscape vs wallpaper (a file over 12 MB or of the wrong format is refused with a message), Remove, and every accent in light and dark. Restart the app — preferences and wallpaper must persist.
