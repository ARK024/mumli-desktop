# AGENTS.md

Offline Arabic+English STT desktop app written in **pure zero-dependency Rust**
using `tinyasr` (`engine/tinyasr.dll` / `engine/libtinyasr.so`) with native
`GDI+` UI on Windows and `PangoCairo` PNG rendering on Linux. Portable Windows
binary (`~1.56 MB` app update zip on `v3.0.0` CI), GPL-3.0-or-later, remote
`ARK024/mumli-desktop`.

- Legacy Python version is archived in git history at tag `v1.1.0`. Do not
  reintroduce Python app code.
- **The user writes in Egyptian Arabic; reply in Arabic** (GitHub-flavored
  Markdown). Commit messages here are Arabic too.
- **The user's internet data is nearly exhausted.** Keep `Cargo.toml`
  zero-dependency (always build with `--offline`). Ask before triggering any
  large download (`scripts/fetch_models.py` ~85MB, CI artifacts).

### Architecture & key modules (`src/`)

- `main.rs`: unified event loop, CLI (`--transcribe`, `--batch`, `--selftest`,
  `--check-mic`, `--denoise`, `--format txt|srt|vtt`, `--out`, `--version`,
  `--screenshot-ui`), background model loading, explicit `StartRecording` /
  `StopRecording` (with `650ms` post-stop cooldown & tray `Start`/`Stop`).
- `ui/` (`mod.rs`, `win_gdiplus.rs`, `cairo_backend.rs`): 4 RTL tabs (`Live`,
  `File`, `Settings`, `Guide`), Dark/Light themes, on-screen `▲/▼` scroll
  buttons for Guide & History, compact draggable floating overlay (`236×34`,
  `WS_EX_NOACTIVATE`, saves `overlay_x`/`overlay_y`), Mouse Grid & UI Hints
  layered overlays.
- `win32.rs`: raw Win32 FFI (`waveIn` mic, `SendInput`, focus PID tracking,
  3-state Tray with anti-phantom-right-click guard, global hotkey, autostart,
  UTF-16 clipboard get/set, native Arabic edit dialog with `التقط زر` key
  capture).
- `dsp.rs`: real-time zero-dep noise suppression (85 Hz high-pass biquad,
  adaptive noise floor, soft-knee gate with 180 ms hangover, soft limiter).
- `ui_hints.rs`: click any on-screen button/link by number or name via
  Microsoft UI Automation (`IUIAutomation`, fallback `EnumChildWindows`).
- `catalog.rs`: searchable catalog of 303+ commands + `command_overrides.json`
  edit/disable/add overrides with top priority in `router.rs`.
- `router.rs`, `commands.rs`, `grammar.rs`, `formatters.rs`, `spacing.rs`,
  `talon_rules.rs`, `user_commands.rs`, `mouse_grid.rs`: bilingual Arabic+
  English Talon-style commands, rules, chains, and smart spacing.
- `asr.rs`, `audio.rs`, `mf_audio.rs`, `storage.rs`, `config.rs`, `json.rs`:
  `tinyasr` loader, pure-Rust WAV + Windows Media Foundation decoder (no
  `ffmpeg`), atomic JSON storage, and `mumli.log` diagnostics.

### Verify changes

```bash
cargo test --offline
cargo build --release --offline
cargo build --release --offline --target x86_64-pc-windows-gnu
./target/release/mumli --selftest --models models --lib engine/libtinyasr.so
./target/release/mumli --screenshot-ui docs/screenshots
diff ci/windows.yml .github/workflows/windows.yml
```

- When modifying `src/ui/`, inspect the generated screenshots in
  `docs/screenshots/` before finishing.
- Keep `ci/windows.yml` and `.github/workflows/windows.yml` byte-identical:
  `diff ci/windows.yml .github/workflows/windows.yml` must be empty.
- Workflow `concurrency` MUST stay keyed by `${{ github.ref }}` so pushing
  `main` and a `v*` tag together never cancels the tag's Draft Release build.
- Bump version in `Cargo.toml`, `assets/mumli.rc`, and `README.md` together
  when tagging a release.
- `models/` and `engine-src/` are **gitignored**; `engine/tinyasr.dll` **is**
  tracked and CI throws if it's missing.
