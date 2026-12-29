# PolyPack for macOS

Native macOS client for PolyPack, written in Swift 5.9 with SwiftUI + AppKit
(macOS 13+, Xcode 15). It drives the `polypack` CLI sidecar over its JSON Lines
event stream — no shell is ever involved.

> Status: P1 scaffold — source, resources and the 15-file XCTest suite are
> written, but this project was authored on a Linux host without a Swift/Xcode
> toolchain. It has **not** been compiled or executed on macOS, and no app
> bundle / signing / notarization is included; expect to fix issues on first
> `swift build` / `swift test`.

## Layout

```
apps/macos/
  Package.swift                     SwiftPM manifest (macOS 13, Swift 5.9)
  Sources/
    CSpawn/                         POSIX spawn shim (pp_spawn / pp_kill_group)
    PolyPack/
      App/                          @main app, AppModel (+Data/+Tasks/+Dev/+Diagnostics),
                                    Localizer, TaskCenter, menus, AppDelegate
      Services/                     Sidecar, Settings, Keychain, Credentials,
                                    CredentialProfiles, Project, CommandArgs,
                                    ToolArgs, BridgeArgs, ToolboxArgs, ToolEnv,
                                    BuildState, VerifyState, History, Platform,
                                    TargetsCatalog, DoctorReport, Parser,
                                    ErrorCodes, Redact, JSONValue, ...
      UI/                           SwiftUI + AppKit views: MainWindow navigation
                                    split (15 pages), Onboarding, sheets, command
                                    palette, shared components
      Resources/                    ui-strings.json, Localizable.xcstrings,
                                    error-codes.json
  Tests/PolyPackTests/              XCTest suite (15 files)
  Support/Info.plist                Bundle template (com.polypack.app, 13.0+)
```

## Build and test

```sh
cd apps/macos
swift build
swift test
```

- Tests read JSONL fixtures from `apps/shared/fixtures/*.jsonl` and the shared
  string table through paths relative to `#filePath`, so run them from a full
  repository checkout.
- Unit tests never touch the login Keychain: credential tests use
  `MemoryKeychain`.
- In DEBUG builds the app and tests can locate the sidecar at
  `target/debug/polypack` in the repository (`cargo build -p polypack-cli`).
- Resources under `Sources/PolyPack/Resources/` are committed from the shared
  source. If `apps/shared/ui-strings.json` changes, run
  `node tools/gen-ui-strings.mjs <out-dir>` at the repository root and copy
  `<out-dir>/macos/Localizable.xcstrings` over
  `Sources/PolyPack/Resources/Localizable.xcstrings`.

## App bundle layout

Assemble a `.app` from the SwiftPM products:

```
PolyPack.app/
  Contents/
    Info.plist                      (copy of Support/Info.plist)
    MacOS/PolyPack                  (swift build product)
    Helpers/polypack                (release CLI binary)
    Resources/PolyPack_PolyPack.bundle   (SwiftPM resource bundle from .build)
```

## Sidecar discovery

`Sidecar.locate()` checks, in order:

1. `POLYPACK_BIN` — if set and non-empty it must point to an executable
   (tilde-expanded); otherwise locating fails without falling through.
2. `Contents/Helpers/polypack` inside the app bundle.
3. `../Helpers/polypack` relative to the running executable.
4. DEBUG builds only: `target/debug/polypack` walking up from the current
   directory (up to 8 levels) and from the repository root.

The sidecar runs with an argv array, a validated working directory, an explicit
environment and its own process group:

- Baseline env is allowlisted (`PATH`, `HOME`, `USER`, `LOGNAME`, `TMPDIR`,
  `TMP`, `TEMP`, `LANG`, `LC_*`, `__CF_USER_TEXT_ENCODING`, `XDG_*`); everything
  else is dropped.
- Extra PATH entries from settings are prepended; tool env overrides must use
  non-secret, allowed keys and tool path values are tilde-expanded.
- Task env for credential injection accepts valid non-dangerous keys (secret
  values such as `POLYPACK_WECHAT_CRED` are allowed) and blocks loader/function
  variables (`LD_*`, `DYLD_*`, `BASH_FUNC_*`).
- stdout is parsed as JSONL (16 MiB stream / one-shot caps), stderr is kept as a
  64 KiB tail, and cancel signals the whole process group via `CSpawn`.

Only one foreground sidecar task runs at a time (build, verify, dev preview,
farm worker, and the compact-page runner share the task center).

## Settings, secrets and credentials

- Settings file: `~/Library/Application Support/com.polypack.app/settings.json`
  (written atomically with mode 0600). It never stores secrets: secret-like env
  keys are rejected, as are dangerous loader keys.
- Credentials live only in the macOS Keychain under service `polypack`, with
  the profile name as account (`polypack-probe` is the availability probe,
  `vault-token` stores the Vault token). File fields are base64-encoded inside
  the validated JSON payload (`CredentialPayload`); values are redacted in
  diagnostics and logs (`Redact.scrubSecrets`).
- Apple notarization credentials (`apple-codesign`) are guidance only and are
  never stored; the UI shows the `notarytool` command to run manually.
- History artifacts are shown relative to the project root; paths outside the
  root (or absolute paths with `..`, symlink escapes) are redacted and cannot
  be revealed in Finder.

## UI notes

- Language follows the system (`zh` / `en`); changing it in Settings
  republishes the model and retranslates every view. Shared `ui-strings.json`
  wording that mentions Linux is overridden with macOS wording, and macOS-only
  section headings resolve through the same lookup.
- P1 pages (Home/Onboarding, Project, Build, Verify, Bridge, Signing, Publish,
  Release, Deploy, Plugins, Targets, Farm, Toolbox, History, Settings) are
  wired to the sidecar; features without a sidecar command surface an
  explanatory placeholder instead of a dead control.

## Known placeholders

- Project: config is read-only; form editing and write-back are not implemented.
- Publish: the metadata editor / warnings panel shows a placeholder; receipts
  are not browsable here — use the CLI or edit metadata files.
- Release: no version copies, published listings, rollback, or `--since`
  incremental release.
- Plugins: grant editing (read/write/net) and writing grants back to the config
  are not implemented; enabling / removing a plugin in the project is not
  implemented.
- Deploy: no separate graphical step list; Console steps appear in the deploy
  event output.

## Tests

`Tests/PolyPackTests` covers fixture-driven build/verify state machines,
argument builders (command, tool, plugin, farm, bridge, toolbox), config/doctor/
targets/history/error-code parsers, settings sanitization, credential payload
validation and Keychain-backed profile status, workspace member containment,
secret redaction, platform/target query helpers, and i18n key coverage
(including a static scan of single-argument `t("…")` keys).

## Not yet automated

- No app-bundle assembly, codesign or notarization script is included; build
  the Rust CLI with Cargo and copy the products into the layout above.
- Swift compilation and the XCTest suite have not been run in this environment.
