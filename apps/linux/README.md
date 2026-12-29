# PolyPack for Linux

Native Linux client for PolyPack, written in Rust (edition 2024) with GTK4 and
libadwaita. It drives the `polypack` CLI sidecar over its JSONL event stream —
no WebView and no shell are involved.

> Status: complete from source — 15 pages, onboarding, task dock, command
> palette and comment-preserving config editing; 310 tests, `clippy` and the
> secret scan pass in this repository. It is **not yet included in release
> installers** (deb / rpm / AppImage); build and run from source as below.
> Full guide: [docs/GUI.md](../../docs/GUI.md).

## Prerequisites

- Rust 1.99+ (edition 2024) and `pkg-config`
- GTK >= 4.18 and libadwaita >= 1.5 development packages (crate features
  `gtk4/v4_18` and `libadwaita/v1_5`), e.g. `gtk4-devel libadwaita-devel` on
  Fedora or `gtk4 libadwaita` on Arch; Debian / Ubuntu need a release shipping
  GTK 4.18 and libadwaita 1.5

## Build, test, run

```bash
cargo build --release --manifest-path apps/linux/Cargo.toml
cargo test --manifest-path apps/linux/Cargo.toml   # 310 tests
POLYPACK_BIN=/path/to/polypack ./apps/linux/target/release/polypack-gui-gtk
```

`apps/linux` is a standalone Cargo workspace (package `polypack-gui-gtk`). The
service layer does not need a display server, so tests run headless.

## Sidecar discovery

`POLYPACK_BIN` wins when set and non-empty (otherwise locating fails without
falling through). Built layouts are checked next: `$APPDIR/usr/lib/polypack/polypack`
(AppImage), `/usr/lib/polypack/polypack`, `../lib/polypack/polypack` relative to
the executable, and `/opt/polypack/bin/polypack`. Only debug builds fall back to
the repository's `target/debug/polypack`.

## Settings and logs

- Settings: `${XDG_CONFIG_HOME:-~/.config}/polypack-app/settings.json`
  (atomic write, mode 0600, non-secret fields only).
- Logs: `${XDG_STATE_HOME:-~/.local/state}/polypack-app/logs/app.log`
  (mode 0600, rotates to `.1` at 1 MiB, paths and secrets redacted).
- Credentials live only in the OS keyring (Secret Service) under service
  `polypack`.

## Pages

Home, Project, Build, Verify & SBOM, Bridge, Signing & credentials, Store
submit, Repo & OTA, Deploy (LINE LIFF), Plugins, Targets, Farm, Toolbox,
History, Settings — plus first-run onboarding, new-project wizard, bottom task
dock, command palette (`Ctrl+K`), shortcut sheet and a global single-task gate.

## Verification status

Unit and integration tests cover the service layer, argument builders, event
state machines, config editing, credential payloads, publish / receipts, OTA
rollback, task gate and stale-result guards. There are no headless GTK
interactive click tests; only a short X11 smoke exists, so per-page interaction
in a real desktop session still needs manual confirmation.
