# AGENTS.md

Offline Arabic+English STT desktop app written in **pure zero-dependency Rust**
using `tinyasr` (`engine/tinyasr.dll` / `engine/libtinyasr.so`) with native
`GDI+` UI on Windows and `PangoCairo` PNG rendering on Linux. Portable Windows
binary (`~883 KB` Windows CI), GPL-3.0-or-later, remote `ARK024/mumli-desktop`.

- Legacy Python version is archived in git history at tag `v1.1.0`. Do not
  reintroduce Python app code.
- **The user writes in Egyptian Arabic; reply in Arabic** (GitHub-flavored
  Markdown). Commit messages here are Arabic too.
- **The user's internet data is nearly exhausted.** Keep `Cargo.toml`
  zero-dependency (always build with `--offline`). Ask before triggering any
  large download (`scripts/fetch_models.py` ~85MB, CI artifacts).

### Verify changes

```bash
cargo test --offline
cargo build --release --offline
cargo build --release --offline --target x86_64-pc-windows-gnu
./target/release/mumli --selftest --models models --lib engine/libtinyasr.so
./target/release/mumli --screenshot-ui docs/screenshots
```

- When modifying `src/ui/`, inspect the generated screenshots in
  `docs/screenshots/` before finishing.
- Keep `ci/windows.yml` and `.github/workflows/windows.yml` byte-identical:
  `diff ci/windows.yml .github/workflows/windows.yml` must be empty.
- `models/` and `engine-src/` are **gitignored**; `engine/tinyasr.dll` **is**
  tracked and CI throws if it's missing.
