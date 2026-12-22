# Castle Fight (3D, Bevy)

An independently playable 3D Castle Fight-inspired strategy game written in Rust with Bevy 0.18.1.
It reads the player's **WoW 1.12.1 (build 5875)** assets at runtime and ships **no Blizzard-owned
content**. Without a WoW install it runs with original procedural placeholders so a full match is
still playable.

## Legal notice

This repository contains **no** Blizzard textures, models, sounds, maps, MPQs, FrameXML, or
extracted game files. The `vendor/benilla/` engine crates are permissively licensed
(`MIT OR Apache-2.0`, Copyright (c) 2026 Sam) and are attributed in
`vendor/benilla/ATTRIBUTION.md`. Any client assets are loaded only from a directory the player
provides.

## Requirements

- Rust 1.98.1 (`rust-toolchain.toml`) with a working C linker: on Windows this setup uses the
  `x86_64-pc-windows-gnu` toolchain with MSYS2's `mingw-w64-x86_64-gcc` on `PATH`
  (`C:\msys64\mingw64\bin`); Visual Studio Build Tools (MSVC) also works if preferred.
- Optional: a WoW 1.12.1 client `Data` directory containing `*.MPQ` archives.

## Run

```bash
cargo run -p castle-fight
```

Or point at a client explicitly:

```bash
cargo run -p castle-fight -- --data "D:\Games\World of Warcraft\Data"
# equivalently:
WOW_DATA="D:\Games\World of Warcraft\Data" cargo run -p castle-fight
```

`--no-data` forces placeholder mode even if an install is discoverable. When no `Data` directory is
found, the game prints the paths it searched and starts in placeholder mode.

Dev builds set `debug = 0` so the GNU-toolchain executable stays below Windows' 2 GiB PE limit;
use `cargo build --release` when you want debug symbols or a smaller, faster binary.

In placeholder mode `benilla-world` logs a few harmless
`Asset Source 'AssetSourceId::Name(mpq)' does not exist` errors from its eager weather/terrain
loads; gameplay and rendering continue normally.

### Data discovery order (`benilla-formats`)

1. `$WOW_DATA` (setting it to an empty string explicitly disables the search)
2. `<project folder>/WoW/Data` (dev builds only)
3. `<executable directory>/Data`
4. `<executable directory>/WoW/Data`

The patch chain mounts `dbc.MPQ`, `speech.MPQ`, `fonts.MPQ`, `interface.MPQ`, `misc.MPQ`,
`sound.MPQ`, `wmo.MPQ`, `terrain.MPQ`, `texture.MPQ`, `model.MPQ`, then `patch.MPQ`,
`patch-?.MPQ`, and `speech2.MPQ` (later archives win).

## Controls (Milestone 2 camera)

| Input | Action |
|---|---|
| WASD / Arrow keys | Pan the battlefield (camera-relative) |
| Q / E | Rotate yaw |
| Right mouse drag | Orbit yaw and pitch |
| Mouse wheel | Zoom in/out (multiplicative) |

All camera parameters (FOV, near/far, pitch/yaw, distance limits, pan and zoom speeds) live in
`CameraConfig` in `crates/castle-fight/src/camera.rs`.

## Project layout

- `docs/MILESTONE1-REFERENCE-REPORT.md` — reference investigation, exact camera settings, asset/render pipeline, licensing audit.
- `docs/ARCHITECTURE.md` — architecture and milestone plan.
- `vendor/benilla/` — vendored MIT/Apache-2.0 format/asset/world engine crates (no game logic).
- `crates/castle-fight/` — game binary: bootstrap, camera, placeholder presentation.
