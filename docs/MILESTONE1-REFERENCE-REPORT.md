# Milestone 1 — Reference Investigation Report

Reference: `C:\Users\Marian\Documents\azeroth-survivors-re` (read-only; untouched).
Target: a separate, independently playable 3D Castle Fight-inspired game in `C:\Users\Marian\Documents\castle-fight`, Rust + Bevy, using the player's WoW 1.12.1 assets at runtime and shipping no Blizzard content.

## 1. Reference architecture at a glance

The reference is a dual-license (`MIT OR Apache-2.0`, Copyright (c) 2026 Sam) Bevy 0.18.1 workspace (`resolver = "2"`, `edition = "2021"`, `version = "0.2.0"`) with a clean engine/game split:

| Layer | Crates | Role |
|---|---|---|
| Format parsers | `benilla-bytes`, `benilla-mpq`, `benilla-blp`, `benilla-dbc`, `benilla-m2`, `benilla-wmo`, `benilla-adt`, `benilla-wdt`, `benilla-formats` | Pure WoW 1.12.1 (build 5875) binary readers; `benilla-formats` also provides the MPQ patch chain (`Chain`), DBC catalogs, and install discovery |
| Bevy asset bridge | `benilla-assets` | `mpq://` Bevy `AssetSource`, loaders for BLP/M2/WMO/ADT/WDT, embedded WGSL materials, coordinate conversion (`wow_to_bevy`), `WorldAssets` dedup caches |
| Game-independent 3D world | `benilla-world` | `WorldPlugins`: terrain streaming, lighting/sky/clouds/weather/water, M2/WMO rendering, rig pose & palette, particles/ribbons, culling, `WorldCamera`, `WorldUnit` |
| Full client + game mode | `benilla-app`, `benilla-ui`, `benilla-protocol`, `benilla-srp`, `warcraft-survivors`, `benilla`, `wenilla`, `wenilla-host` | 1.12.1 client (network/login/FrameXML/Lua/kira audio) and the server-less `warcraft-survivors` mode on top of it |

`warcraft-survivors` is a thin launcher (`crates/warcraft-survivors/src/main.rs`) calling `benilla_app::run_survivors`; the actual mode lives in `benilla-app/src/survivors/` and boots the *whole* client in server-less mode (`CaptureMode`, `ClientState::InWorld`, `set_start_map(1)`). It fakes `ObjectStore`/`Guid`/`NetEntity` records so `benilla-app`'s existing unit-attach and animation systems dress local entities. **Castle Fight should not take this dependency**: pulling `benilla-app` means compiling the login/realm/FrameXML/Lua/audio client. `benilla-world::worldview::run` proves the engine alone is standalone.

### Bevy configuration (exact)

`Cargo.toml:23-32`: `bevy = "0.18.1"`, `default-features = false`, features `default_app`, `default_platform`, `2d_bevy_render`, `3d_bevy_render`, `ui_api`, `ui_bevy_render`, `scene`, `picking`; `wgpu = "27"`. Bevy's `bevy_audio` is deliberately off (audio uses patched `kira`). `rust-toolchain.toml`: Rust 1.98.1 with `clippy` and `rustfmt`. `[profile.dev.package."*"] opt-level = 3` and `[profile.dev] opt-level = 1` because collision code at opt-level 0 is <1 fps.

`benilla-world/src/boot.rs:11-92` (`tuned_default_plugins`): `DefaultPlugins` with `WindowPlugin`, custom `LogPlugin` (`wgpu=error,naga=warn`), `TaskPoolPlugin` (IO 2–8 threads, 50%, user-initiated QoS; compute user-interactive), `GltfPlugin`/`AntiAliasPlugin`/`GilrsPlugin` disabled, and no `AssetPlugin::file_path` (all shaders use `embedded://`). Native target only is required for Castle Fight (no WASM/HTTP host needed).

## 2. Camera configuration (documented before designing our own)

There are two distinct camera rigs in the reference; the **top-down survivors rig** is the relevant one for Castle Fight.

### 2.1 `warcraft-survivors` / Azeroth Survivors top-down camera (`benilla-app/src/survivors/hero.rs`)

| Parameter | Exact value | Source |
|---|---|---|
| Projection | `PerspectiveProjection`, vertical FOV 45° (`CAM_FOVY = FRAC_PI_4`), `near = 0.1` (`NEARCLIP_DEFAULT`), `far = 3000.0` (`CAM_FAR`); `Hdr`, `Tonemapping::None` | `benilla-world/src/view.rs:246,316,340`; `benilla-app/src/player/setup.rs:93-115` |
| Camera marker | `benilla_world::view::WorldCamera` (not `Camera3d`, since portrait booths are also `Camera3d`) | `benilla-world/src/view.rs:287-290` |
| Default mode | `CamMode::Fixed`, locked top-down; `C` toggles `CamMode::Orbit` and snaps yaw/pitch back on re-lock | `hero.rs:44-74,349-358` |
| Fixed pitch | `61°` above horizon (`FIXED_PITCH = 61 * PI / 180`), yaw `0` | `hero.rs:38,64-73` |
| Default distance | `30.0` yd from the look pivot (hero + `Vec3::Y * 1.4`); menu orbit phase starts at `0.6` rad | `hero.rs:64-74,370-393` |
| Zoom range | `ZOOM_MIN = 1.5`, `ZOOM_MAX = 70.0` yd; multiplicative wheel (`1 - 0.12 * notches`, clamped `0.5..1.5`), `Pixel` notches = `y * 0.02` | `hero.rs:40-41,363-369` |
| Orbit drag | Either mouse button; `ORBIT_RATE = 0.008` rad/raw unit; pitch clamped `PITCH_MIN = 0.18` (~10°) to `PITCH_MAX = 1.45` (~83°) | `hero.rs:32-36,379-383` |
| Placement | `look = focus + Y*1.4`; `eye = look + (cos(p)*sin(y), sin(p), cos(p)*cos(y)) * dist`, then `eye.y = max(eye.y, terrain_height + 0.6)`; `Transform::looking_at(look, Y)` | `hero.rs:384-397` |
| Menu camera | Slow orbit at radius `7.0`, height `+2.4`, looking at `focus + Y*1.1`, `0.2` rad/s | `hero.rs:370-376` |
| Controls summary | WASD/arrows world-relative in Fixed mode, camera-relative in Orbit; Space hop (`JUMP_SPEED 7.9555`, `GRAVITY 19.2911`); mouse wheel zoom; `C` unlock; `Esc` pause; `G` polish toggle; 1/2/3 level-up cards | `CONTROLS.md`, `hero.rs:210-295` |

`ViewDistance` (`benilla-world/src/view.rs:64-86,255-270`): `farclip = 350.0` yd by default (settable `177..=777`, `$WOW_FARCLIP`), `nearclip = 0.1` (range `0.01..=0.33`), stamped on the camera projection every frame; `farclip` also bounds CPU culling and terrain residency, `within_farclip` performs the CPU sphere test. `MsaaSetting` defaults to 1 (off), `$WOW_MSAA` overrides. `WorldPlugins` registers `ViewPlugin` and `CameraPoseSet` so camera `Transform` is copied to `GlobalTransform` early in `Update` (avoiding a one-frame teleport lag).

### 2.2 Third-person MMO camera (`benilla-app/src/player/camera*.rs`, for context)

`CAM_DIST_DEFAULT = 15.0` yd (client default 5.55), `CAM_DIST_MIN = 0.0`, `CAM_DIST_MAX = 50.0`, `cameraDistanceMax = 15.0 * cameraDistanceMaxFactor = 1.0` clamped `[0,50]`, wheel step `1.0` yd/notch, glide `8.33` yd/s; `LOOK_SENSITIVITY = 0.003` rad/unit with `mousespeed` 0.5–1.5; pitch limit `±89°`; pivot height `5/6..15` yd (fallback `1.8`), smooth speed `1.2`; smart pivot/terrain tilt/collision-swept boom/self-fade. Not applicable to Castle Fight directly.

### 2.3 What our camera should do

Use a **configurable perspective top-down strategy camera** (RTS/Castle Fight framing), inspired by the survivors rig but with strategy controls: pan across the battlefield (WASD/arrows, edge-scroll or middle-drag), optional follow/center on selected base or unit, yaw rotation (Q/E or right-drag) and pitch tilt, wheel zoom over a wide range (e.g. 20–120 yd, defaults around 45–60 yd at ~50–60° elevation), terrain-height clamping, and a `CameraConfig` resource keeping FOV, near/far, pitch/yaw, distance bounds, zoom speed, and pan speed tunable. Keep `WorldCamera` on the camera entity if reusing `benilla-world`, since its systems filter on that marker, and keep `ViewDistance::farclip` in sync with the arena size.

## 3. Asset pipeline and runtime WoW data discovery

- **Install discovery** (`benilla-formats/src/install.rs`): `wow_data()` returns the first existing directory from `$WOW_DATA` (set and empty = explicit "no install", short-circuiting the search), then `<project folder>/WoW/Data` (dev builds only), then `<exe dir>/Data`, `<exe dir>/WoW/Data`. The reference's `--data` flag in README belongs to `wenilla-host`'s HTTP `/data` route, not the native client; native uses `WOW_DATA` or a folder beside the binary. `set_project_folder` seeds the dev path from the launcher's build stamp.
- **Patch chain** (`benilla-formats/src/chain.rs`, `lib.rs:340-355`): `Chain::open` mounts ten base MPQs in ascending priority (`dbc.MPQ`, `speech.MPQ`, `fonts.MPQ`, `interface.MPQ`, `misc.MPQ`, `sound.MPQ`, `wmo.MPQ`, `terrain.MPQ`, `texture.MPQ`, `model.MPQ`), then `patch.MPQ`, then every `patch-?.MPQ` (single wildcard char, case-folded sort), then `speech2.MPQ`. `base.MPQ` is excluded. Reads resolve highest-priority-first by hash (base MPQs carry no `(listfile)`), with delete markers acting as tombstones. `contains` excludes tombstones. A corrupt archive is a hard error in `Chain::open` (deliberate deviation from 1.12.1), so startup should catch it and fall back to placeholders.
- **`mpq://` Bevy source** (`benilla-assets/src/lib.rs`): `register_mpq_source(app, data_dir)` **before** `DefaultPlugins`; `register_asset_loaders(app)` **after** `AssetPlugin`. `MpqAssetReader` shares one `Arc<Chain>`, strips optional sampler markers before chain lookup, returns `AssetReaderError::NotFound` for missing paths, and returns `NotFound` for `.meta`/directory reads. Loaders: `BlpImageLoader`, `M2ModelLoader`, `WmoModelLoader`, `AdtLoader`, `WdtIndexLoader`; `materials::register_shaders` registers four embedded WGSL shaders. URL helpers: `m2_url` (`.mdx`/`.mdl` → lowercase `mpq://…m2`), `wmo_url`, `texture_url` (encodes wrap mode as `@rc`/`@cr`/`@cc` before the extension), `skin_url`.
- **Caching** (`benilla-assets/src/world_assets/mod.rs`, `spatial_cache.rs`): `WorldAssets` holds one `Arc<Mutex<Chain>>`, decoded `Image` handles keyed by `(normalized path, wrap_u, wrap_v)`, deduped `WowModelMaterial` handles, and negative-cached UI sprite misses. `SpatialCache<K,V>` is a dedup map with distance+dwell expiry (`MIN_DWELL_SECS = 30.0`) for art residency. `benilla-world/src/model_forms.rs` builds `Mesh` forms lazily with per-frame budgets (`MESH_BUDGET = 96` submeshes, `VERT_BUDGET = 16_384` vertices), one entry per loaded M2/WMO.
- **Graceful missing assets**: without an install `wow_data()` is `None`, `mpq://` is not registered, and reference loads fail cleanly. Castle Fight must additionally generate **procedural placeholder meshes/materials** (colored primitives, simple terrain plane, UI) so a full match is playable with no WoW files, and report the searched paths clearly.
- **Legal data setup**: no Blizzard content is committed. A user-supplied WoW 1.12.1 `Data` directory (or `scripts/fetch-data.sh`-style optional helper pointing at archive.org's `1.12.1-5875_enUS.zip`, extracted `Data/*.MPQ` only) is read at runtime. Nothing is extracted into the repository.

## 4. Rendering and animation pipeline

- **Coordinates**: `benilla_assets::coords::wow_to_bevy` converts WoW's right-handed Z-up yard space to Bevy's Y-up.
- **Materials** (`benilla-assets/src/materials.rs`, `benilla-world/src/model_render.rs`): `WowModelMaterial` is an `ExtendedMaterial<StandardMaterial, WowModelExt>` with custom `wow_model.wgsl`; `MatKey` dedups instances sharing texture, blend, alpha-test key, wrap mode, fog policy, UV/RGB animation, batch order, and light buffer so shared looks become one draw. Terrain uses `TerrainMaterial` (`terrain.wgsl`) with splat/alpha and a `farclip` per-pixel wall; there are also WDL and liquid shaders. Lighting comes from `Light.dbc` into a shared GPU buffer (no Bevy ambient/fog/clustered lights by default).
- **M2 assets** (`benilla-assets/src/m2.rs`, `model.rs`): M2 loaders decode render submeshes, skeleton, animation sequences, attachments, billboards, particle emitters, ribbons, lights, and bounds into `M2Model` + `ModelAnimations`/`ModelSubmesh`, *without* creating `Mesh`es (deferred to `ModelForms`).
- **Rig animation** (`benilla-world/src/rig_anim/`, `rig_palette.rs`): pose evaluation mirrors `bevy_animation` 0.18.1's `animate_targets` on `RigPose` (`locals` + `model` affines, billboard/parent-arm handling), `finalize_rig_worlds` composes per-bone world matrices into a GPU palette buffer, and `wow_model.wgsl` skins vertices in-shader from that palette instead of using Bevy's `SkinnedMesh`. `AnimParked` lets the game pause bone evaluation for off-screen rigs; global sequence channels drive looping effects.
- **World plugins** (`benilla-world/src/world_plugins.rs`): load-bearing order — materials → `WorldFoundation` (gravity `19.291_105`, `SubstepCount(1)`, `ViewDistance`, `MsaaSetting`, `StaticTransformOptimizations::enabled()`, `NoIndirectDrawing` by default) → `SchedulePlugin` (`Input → Stream → Present`) → pose/palette → `model_render` → `AssetPlugin` (`AssetSet::Open`) → map/lighting/sky/weather → `ViewPlugin` → `exterior_cull`, `doodad_anim`, `terrain_stream`. Avian3d is trimmed to static colliders + shape casts (contact/dynamics/solver plugins disabled).
- **Standalone proof** (`benilla-world/src/worldview.rs`): to run `WorldPlugins` with no client, the game only needs to insert `WorldLive(true)`, spawn a `WorldCamera` after `AssetSet::Open`, and provide a camera controller. `WorldUnit` on units supplies wading/scale/height/bound facts to the engine.

## 5. Gameplay patterns and many-unit performance lessons

`warcraft-survivors` demonstrates a data-driven ECS style worth learning from (without copying its client coupling): `data.rs` static `ClassDef`/`AbilityDef`/`EnemyDef` tables with `Kind` (bolt/strike/melee/nova/cone/ground/chain/dot/aura/shield) and `Effect` enums; `units.rs` spawns bodies with a `Transform` + `MovementState` + `Visibility`; `enemies.rs` handles ring spawning, chase, contact damage, status timers, and corpse cleanup; `mod.rs` chains systems in `WorldStage::Input` then game logic `.after(WorldStage::Input)`.

Performance-relevant choices from the reference: `Update`/`PostUpdate`/`ExtractSchedule` single-threaded executors (measured faster than MT dispatch), `StaticTransformOptimizations::enabled()`, `NoIndirectDrawing` on cameras, paced mesh-form and collider construction with per-frame budgets, `AnimParked` rig LOD, `SpatialCache` distance expiry, negative-cached asset misses, and deduped materials. `docs/PERFORMANCE.md` emphasizes bounding per-frame work (16 pending sound loads, 64 MiB PCM cache, 2 ms collider budget) and measuring p50/p95/p99 before claiming gains. For Castle Fight's potentially hundreds of simultaneous units, use archetype-friendly flat components (no per-unit `Vec` bloat), spatial hashing for targeting, shared mesh/material handles per unit type, and rig-animation LOD/parking.

## 6. Licensing and dependency constraints

- The reference's own engine code is dual-licensed **MIT OR Apache-2.0** (`LICENSE-MIT`, `LICENSE-APACHE`, Copyright (c) 2026 Sam; workspace `Cargo.toml:6-9`, every `benilla-*` crate via `license.workspace = true`). MIT requires preserving the copyright and license notice in copies/substantial portions; Apache-2.0 adds patent grant and NOTICE requirements. We may depend on or adapt these crates under either license, with attribution and license files shipped, but **never any Blizzard asset or format-derived copyrighted data** (art, models, sounds, maps, MPQs, DBC values from Blizzard files, FrameXML).
- All three `third_party/` forks are wired via `[patch.crates-io]` in the reference root `Cargo.toml:40-46`, but **none are needed by our candidate crates**:
  - `third_party/lua-src` 550.0.0 — MIT (© 2020 Aleksandr Orlenko; Lua © 1994–2017 Lua.org/PUC-Rio, MIT text); Lua 5.1.5 grammar patched to match 1.12.1's Lua 5.0 grammar. Pulled in only by `mlua-sys` → `mlua` → `benilla-ui` → `benilla-app`.
  - `third_party/mlua-sys` 0.10.0 — MIT; one-line wasm `lua_Integer = i64` fix. Same chain.
  - `third_party/kira` 0.12.4 — MIT OR Apache-2.0 (MIT © 2021 Andrew Minnich); spatial gain/volume tween interpolation and streaming decoder fix. Used only by `benilla-app:70`.

### Dependency audit of the reusable crates

Direct dependencies (all `benilla-*` crates inherit `MIT OR Apache-2.0`):

| Crate | Direct deps |
|---|---|
| `benilla-bytes`, `benilla-wdt` | none |
| `benilla-m2`, `benilla-wmo`, `benilla-adt`, `benilla-dbc` | `benilla-bytes` |
| `benilla-mpq` | `benilla-bytes`, `flate2 = "1.1"` |
| `benilla-blp` | `benilla-bytes`, `texpresso = "2"` (MIT) |
| `benilla-formats` | `anyhow`, `clap`, `benilla-adt/-bytes/-dbc/-m2/-mpq/-blp/-wdt/-wmo`, `image = "0.25"` (png only); wasm32 `wasm-bindgen`, `web-sys`, `serde_json`, `js-sys`; default feature `dev` |
| `benilla-assets` | `anyhow`, `bevy 0.18.1`, `benilla-formats` (`default-features = false`), `image`, `serde`; wasm32 bindings |
| `benilla-world` | `avian3d = "0.6"`, `benilla-assets`, `benilla-formats`, `benilla-wmo`, `bevy`, `bytemuck = "1"`, `image`; macOS `objc2*` |

- **No GPL-only or LGPL dependency** in the reference's `Cargo.lock`. Non-MIT/Apache items found there: `symphonia 0.6.1` and `symphonia-*` (MPL-2.0), `triple_buffer 9.0.0` (MPL-2.0, via `kira`), `clipboard-win 5.4.1` / `error-code 3.3.2` (BSL-1.0, via `arboard`/`benilla-app`), `self_cell 1.2.2` (`Apache-2.0 OR GPL-2.0-only`, Apache option available), `assert_no_alloc 1.1.2` (BSD-1-Clause), plus permissive Zlib/BSD/ISC/Unlicense/CC0/Unicode-3.0 crates. Those MPL/BSL/BSD items enter through `benilla-app`/`kira`, which we avoid; our own lockfile should be re-checked after resolution.
- **No build-time Blizzard data**: the only `build.rs` files in the reference workspace are in the three launcher shims (`benilla`, `wenilla`, `warcraft-survivors`) and just emit a git build stamp. The reusable crates embed only their own WGSL shaders; Blizzard files are read at runtime from the user's `Data` directory.
- **Clean separation confirmed**: `benilla-world`, `benilla-assets`, and `benilla-formats` have no dependency on `benilla-protocol`, `benilla-ui`, or `wenilla*` (only comments/JS global reads mention the web host).
- **Feature hygiene**: pass `default-features = false` when depending on `benilla-formats` so its `dev` feature (which bakes the source-tree path into `project_folder()`) does not leak into a player build.

## 7. Reuse decision and proposed new project structure

**Reuse (as path or git dependencies, dual MIT/Apache-2.0):**
`benilla-bytes`, `benilla-mpq`, `benilla-blp`, `benilla-dbc`, `benilla-m2`, `benilla-wmo`, `benilla-adt`, `benilla-wdt`, `benilla-formats` (with `default-features = false` to avoid the `dev` path leak), `benilla-assets`, and `benilla-world`.

**Do not depend on:** `benilla-app`, `benilla-ui`, `benilla-protocol`, `benilla-srp`, `wenilla*`, and the `third_party` Lua/kira patches (our game needs none of the login/addon/audio machinery initially).

**Adapt / build from scratch:**
- App bootstrap: copy the *pattern* of `benilla-world::worldview::run` (MPQ source before `DefaultPlugins`, loaders after, `WorldLive(true)`, `WorldCamera`, `WorldPlugins`), not `benilla-app::launch`.
- Unit attachment and animation driver: `benilla-world` does not include `benilla-app`'s ~200 KB `entities/attach` + `creature_anim` glue. Write a compact `unit_visual` module that loads an M2 display handle, builds/uses `ModelForms`, spawns `Mesh` entities with `WowModelMaterial`, attaches `RigPose` + `AnimationPlayer`, and selects idle/walk/attack/death clips from M2 sequence names or indices; procedural fallback meshes when no data.
- Camera/controls, gameplay, AI, economy, HUD, data files, victory/defeat flow — all new.

Proposed layout (single Cargo workspace, `castle-fight`):

```
Cargo.toml                      # bevy 0.18.1 (same feature set), benilla-* path deps, dev opt-level tuning
README.md                       # setup, WOW_DATA, legal notice, controls
docs/
  MILESTONE1-REFERENCE-REPORT.md
  ARCHITECTURE.md               # ECS schedules, data schemas, extensibility
crates/
  castle-fight/                 # launcher + App bootstrap + state machine (Menu/Playing/Paused/GameOver)
  cf-data/                      # RON/TOML-driven definitions: Factions, Units, Buildings, Upgrades, Abilities, Maps
  cf-assets/                    # WOW_DATA discovery, mpq:// registration, fallback procedural assets, display-id resolution
  cf-render/                    # WorldPlugins wrapper, camera rig (CameraConfig), unit_visual (M2 attach + clips), VFX
  cf-game/                      # ECS gameplay: bases, construction zones, economy, production queues, pathing, targeting, combat, projectiles, upgrades, victory
  cf-ai/                        # basic faction AI: build order, production choices, lane focus
  cf-ui/                        # HUD, build/production panels, minimap, menus
```

Milestone sequence: (2) rendering PoC with `benilla-world` + configurable camera + one M2 unit and fallback primitive; (3) basic two-faction match with economy, production, lanes, combat, base destruction; (4) expanded data-driven units/buildings/upgrades/abilities + AI + performance pass; (5) visual polish (WoW displays, particles, lighting, HUD) while keeping the no-WoW placeholder mode working.

## 8. Local environment status (checked during investigation)

- `rustc`/`cargo` are **not currently installed or on PATH** (nor in `~/.cargo/bin` or standard Program Files locations). Installing Rust via `rustup` (toolchain `1.98.1`, matching `rust-toolchain.toml`) is a prerequisite before Milestone 2's build/run step.
- No WoW 1.12.1 install found (`WOW_DATA` unset; no `WoW/Data` in the project folder). Milestone 2 therefore must exercise the no-install placeholder path first, with `WOW_DATA` support validated whenever a user supplies a `Data` directory.
