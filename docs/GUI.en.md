# PolyPack native desktop apps

> Status: the Linux GTK4 client is delivered from source; macOS SwiftUI is a P1 scaffold (not compiled or verified in this environment); the Windows native client has not started. See [plans/2026-12-29-polypack-desktop-app-design.md](../plans/2026-12-29-polypack-desktop-app-design.md) for the full design.
> The legacy read-only Tauri console (`app/`) remains temporarily but is deprecated and planned for removal in P6; this document has been rewritten as the native desktop app guide.

## 1. Overview

PolyPack desktop uses a **native three-platform architecture**: SwiftUI + AppKit on macOS, WinUI 3 (C# / .NET 8) on Windows, and a Rust GTK4 (4.18+) + libadwaita (1.5+) client on Linux. None of the clients embeds a WebView or uses Electron / Tauri / Flutter / Qt or any other cross-platform UI framework.

What the three clients share is the engine contract, copy and test fixtures, not a UI runtime: the shared layer in `apps/shared/` defines the sidecar JSONL protocol, stable error codes, 306 zh/en UI string entries with a generator, and event stream samples. The UI runs the bundled `polypack` CLI as a sidecar with `--json` and parses events line by line, so behavior stays identical to the CLI.

- **Single source of truth**: `polypack.toml`, the `.polypack/` layout, build-history JSONL, publish receipts and the CLI are shared;
- **Argv arrays never touch a shell**: every sidecar call launches directly with an argument array;
- **Additive only**: `--json` additions made for the GUI (such as `config validate`, `init --name/--version/--target`, `doctor --config`) only add fields and commands and never break the existing CLI contract;
- **Honest state**: skipped, degraded and unimplemented features state reasons or placeholders explicitly; failures are never shown as success.

## 2. Implementation status

| Client | Stack | Current status |
| --- | --- | --- |
| Linux (`apps/linux`) | Rust edition 2024 + GTK4 v4_18 + libadwaita v1_5 | Complete: 15 pages plus onboarding / new-project wizard / task dock / command palette / comment-preserving config editing; 310 tests, clippy and secret scan pass; source-buildable, not yet included in release installers |
| macOS (`apps/macos`) | Swift 5.9 + SwiftUI / AppKit, SwiftPM, macOS 13+ | P1 scaffold: 87 files, 15 XCTest test files and committed shared string resources; this environment has no Swift / Xcode toolchain, so it is **not compiled, not test-run and not packaged** |
| Windows (planned) | C# .NET 8 + WinUI 3 | Not started: design doc only, no source |
| Legacy `app/` | Tauri v2 + static frontend | Deprecated but still present: read-only build-history console; the existing CI gui job still tests it; planned removal in P6 |
| Shared contract (`apps/shared/`) | JSON / JSONL / Markdown | Delivered: sidecar protocol, error codes, 306 string entries plus generator, 8 event fixtures |

## 3. Shared sidecar contract

`apps/shared/` is the machine-readable contract between the three clients and the CLI; the CLI event shapes follow the `crates/` sources:

| File | Purpose |
| --- | --- |
| `sidecar-protocol.md` | Process launch, argument vectors, environment merging, stdout JSONL / stderr tail, exit codes, cancellation and process trees |
| `error-codes.json` | Every stable error code with zh/en titles and the repair-action vocabulary, shared by all three clients |
| `ui-strings.json` | The single source for 306 zh/en UI strings; `tools/gen-ui-strings.mjs` generates per-client resources (macOS `.xcstrings`, Windows `.resw`, Linux `strings.json`) |
| `fixtures/*.jsonl` | Six `BuildEvent` stream samples (success / warning / failure / cancelled / cache hit / skip) plus command event samples `init.jsonl` and `config_validate.jsonl` |

Supporting CLI `--json` additions include `polypack config validate --json`, `init --name/--version/--target`, `doctor --config`, and richer JSON events (`skipped`, `farm-worker`, `preview-plan`, `scan`'s `hook`, `retry` digest, `publish` submission and warnings, `release` `kind`, `update` `versioned_signature`, and optional `BuildEvent` fields `target` / `message` / `branch`).

## 4. Linux client (GTK4 / libadwaita)

### 4.1 Build prerequisites

Requires Rust 1.99+ (edition 2024) and pkg-config; the system must provide development packages for GTK >= 4.18 and libadwaita >= 1.5 (the crates enable `gtk4/v4_18` and `libadwaita/v1_5`). For example on newer distributions like Fedora / Arch: `gtk4-devel libadwaita-devel` (Fedora) or `gtk4 libadwaita` (Arch), plus `pkg-config`; Debian / Ubuntu need a release that ships GTK 4.18 and libadwaita 1.5.

### 4.2 Build and test

```bash
cargo build --release --manifest-path apps/linux/Cargo.toml
cargo test --manifest-path apps/linux/Cargo.toml   # 310 tests
```

`apps/linux` is a standalone Cargo workspace (package `polypack-gui-gtk`) and is not part of the root `crates/*` workspace build; the service layer does not depend on a display server, so tests run on machines without a graphical session.

### 4.3 Run and sidecar discovery

```bash
POLYPACK_BIN=/path/to/polypack ./apps/linux/target/release/polypack-gui-gtk
```

When `POLYPACK_BIN` is set and points to a non-empty file it wins; otherwise lookup follows bundled layouts: AppImage `$APPDIR/usr/lib/polypack/polypack`, `/usr/lib/polypack/polypack`, `../lib/polypack/polypack` relative to the executable, and `/opt/polypack/bin/polypack`. Only debug builds fall back to the repository's `target/debug/polypack`; release builds omit that developer fallback.

### 4.4 Settings and logs

- Settings live at `${XDG_CONFIG_HOME:-~/.config}/polypack-app/settings.json`, written atomically with mode 0600 and holding only non-secret data (language, theme, window geometry, recent projects, PATH additions, tool paths and non-secret env overrides); credentials are never stored there;
- App logs live at `${XDG_STATE_HOME:-~/.local/state}/polypack-app/logs/app.log`, mode 0600, rotating to `.1` past 1 MiB; logs and exported diagnostic bundles strip home / project absolute paths and scrub secret-like values before writing.

### 4.5 Pages and features

| Page | Capabilities and CLI equivalent |
| --- | --- |
| Home | Recent projects, environment health summary, recent builds, onboarding entry (`doctor` / `history`) |
| Project | Form and raw-TOML views; comment-preserving `toml_edit` patches validated through sidecar `config validate` before atomic replace; workspace members and target formats (`polypack.toml`) |
| Build | Target selection, simple / advanced modes, phase progress, event stream, artifact cards, failure diagnostics and standalone re-sign (`build` / `retry --from sign`) |
| Verify & SBOM | One-click verify, reproducible comparison, SBOM generation, skipped-reason display (`verify` / `verify --reproducible` / `verify --sbom`) |
| Bridge | Generate Kotlin / Swift / napi bindings, Android AAR, HarmonyOS NAPI and wasm outlets (`bridge generate\|aar\|ohos\|wasm`) |
| Signing & credentials | 9 built-in signing profiles plus publish profiles, keyring add / test / delete, Vault settings, per-target signing readiness matrix |
| Store submit | Channel and materials, metadata editor and validate-only, dry-run / submit, warnings and receipt history (`publish` / `retry --from publish`) |
| Repo & OTA | Self-hosted repo releases, OTA manifest generate / check, version-copy browsing and atomic rollback (`release` / `update manifest\|check`) |
| Deploy (LINE LIFF) | Validate config and static directory and show manual Console steps (`deploy line-liff`) |
| Plugins | Grant editing, signed index install / search, scaffold / check / digest, enable and disable in project (`plugin new\|check\|digest\|add\|search`) |
| Targets | Full 49-target table filtered by tier / headless / host / readiness (`targets`) |
| Farm | Local worker service and submitting jobs to a farm directory (`farm worker` / `farm submit`) |
| Toolbox | Doctor, secret scan, dev preview, device-preview dry run, clean and storage overview (`doctor` / `scan` / `dev` / `preview` / `clean`) |
| History | Target matrix plus per-target recent-build detail, auto-refresh and filters (`history`) |
| Settings | Theme, language, mode, default profile, window restore, update guidance, env vars / tool paths, diagnostics export and about |

Global pieces include the four-step first-run onboarding, new-project wizard, bottom task dock (cross-page running tasks and recent logs, stop one or all), command palette (`Ctrl+K` jumps to pages and actions) and shortcut cheat sheet (`Ctrl+1..9` page switches, etc.). A global task gate allows only one long task at a time, and stale results are dropped using request sequence numbers and project generations.

## 5. macOS client (SwiftUI P1 scaffold)

### 5.1 Build and resources

On macOS 13+ with a Swift 5.9 / SwiftPM toolchain run `cd apps/macos && swift build` (tests: `swift test`). Resources are committed under `Sources/PolyPack/Resources/` (`Localizable.xcstrings`, `error-codes.json`, `ui-strings.json`); if shared copy changes, run `node tools/gen-ui-strings.mjs <out-dir>` from the repository root and copy the generated `macos/Localizable.xcstrings` to `Sources/PolyPack/Resources/Localizable.xcstrings` before building. **The current repository environment has no Swift / Xcode toolchain, so the project has not been compiled or test-run; the first build may need minor fixes.**

### 5.2 Sidecar discovery and placeholders

The sidecar lookup checks `POLYPACK_BIN`, then `Contents/Helpers/polypack` inside the app bundle, then `../Helpers/polypack` relative to the executable, and in DEBUG builds the repository's `target/debug/polypack`. Settings live at `~/Library/Application Support/com.polypack.app/settings.json` (0600); credentials live only in the system Keychain (service `polypack`).

Known placeholders: project config is read-only with form editing and write-back unimplemented; the Publish metadata editor / warnings panel and receipt browser show explanatory placeholders; Repo & OTA does not manage version copies, published listings or rollback; plugin grant editing and in-project enable / remove are placeholders; Deploy does not render a separate graphical step list — Console steps appear in the runner output events.

## 6. Security model

- **No shell**: the sidecar is `exec`'d directly with an argument array, never a shell string; working directories are validated explicitly;
- **Minimal environment**: the child calls `env_clear()` and receives only a baseline allowlist (`PATH`, `HOME`, `TMPDIR`, `LANG` / `LC_*`, `XDG_*`, display and desktop-session variables, etc.), plus non-secret settings overrides and per-task temporary variables;
- **Secrets only in the OS keyring**: credential values live only in the OS keyring (service `polypack`, account = profile name; Secret Service on Linux); settings files, UI and logs never store or echo them;
- **Publish credentials injected on demand**: `publish` credentials are read from the keyring and injected only as child-process environment variables (e.g. `POLYPACK_WECHAT_CRED`), never in argv;
- **Settings and log filtering**: secret-like env keys and dangerous loader / function keys (`LD_*`, `DYLD_*`, `BASH_FUNC_*`) are rejected by settings validation; logs, diagnostics and errors are scrubbed first;
- **Path redaction**: history artifacts only show relative paths inside the project; outside paths, `..` traversal and symlink escapes become redacted values;
- **Process-group cancellation and close cleanup**: cancel or timeout sends `SIGTERM` to the whole process group then `SIGKILL`, and stray grandchildren are cleaned after the child exits; closing the window with running tasks or unsaved edits asks for confirmation and cancels everything;
- **Atomic writes**: settings, config and receipt updates use a same-directory 0600 temp file → fsync → rename → parent-directory fsync, avoiding truncation and torn writes.

## 7. Credential support matrix

| Credential / profile | GUI can write keyring | Effective source | Notes |
| --- | --- | --- | --- |
| Android keystore (`android-keystore`) | Yes | Keyring (build signing) | Base64 keystore file + store password + alias + key password |
| HarmonyOS (`harmonyos-hap-sign`) | Yes | Keyring (build signing) | Also includes app certificate chain and signed profile file |
| Repo GPG (`linux-repo-gpg` etc.) | Yes | Keyring / env / Vault | `release` and `update` accept all three refs; private key + passphrase + optional fingerprint |
| Plugin trust root (`plugin-trust-root`) | Yes | Keyring / env / Vault | ASCII-armor or binary public key; index and revocation roots must be separate keys |
| Publish (`publish-wechat` / `publish-alipay` / `publish-douyin`) | Yes | Keyring → child env | UI shows only the reference name; injected into sidecar env at submit time |
| Vault (`vault-token`) | Yes (dedicated setting) | Keyring → child env | `VAULT_ADDR` / `VAULT_CACERT` are non-secret settings; the token stays in the keyring |
| Apple notarization (`apple-codesign`) | No (guidance only) | External CLI credentials | Shows `xcrun notarytool store-credentials` steps only; never stores the Apple ID password |
| Other signing profiles (`windows-authenticode` / `tizen-author`) | Status only | External CLI / platform side | UI shows readiness and ownership notes; no fake switches |

## 8. Known limitations and gaps

- The macOS client is only a P1 scaffold: not compiled, XCTest not run, no app-bundle assembly / signing / notarization, and it contains the placeholders listed above; do not claim the macOS app is shipped or verified;
- The Windows native client has not started; only the design doc exists;
- The Linux client is not yet included in release installers (deb / rpm / AppImage) and can only be built and run from source today; installer packaging, signing and ecosystem integration (native update channels, etc.) are left to later phases;
- The legacy Tauri `app/` still provides the read-only build-history view and is planned for removal in P6 after three-client parity;
- Linux has no headless GTK interactive click tests — only service-layer unit / integration tests and a short X11 smoke; per-page click verification in a real desktop session still needs manual confirmation.

## 9. Testing and verification disclosure

- Linux: 310 tests (service layer, argument builders, event state machines, config editing, credential payloads, publish / receipts, OTA rollback, task gate and stale-result guards), `cargo clippy --all-targets -- -D warnings` and the secret scan all pass in this environment; build and tests do not need a graphical session;
- macOS: 15 XCTest files are written (fixture-driven state machines, argument builders, parsers, settings sanitization, credential payloads, secret redaction, i18n key coverage, etc.), but **this environment has no Swift / Xcode toolchain, so nothing was compiled or run**; expect fixes on the first `swift build` / `swift test`;
- Shared contract: the `apps/shared/` fixtures and strings are covered by `node --test tools/test/*.test.mjs`, and `tools/gen-ui-strings.mjs` output is checked for schema and non-empty zh/en entries;
- CLI: the new `--json` commands and events are covered by the JSON failure and config-validation tests under `crates/polypack-cli/tests/`.

---

© 2026 erik · https://erik.xyz
