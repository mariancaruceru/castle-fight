# Architecture

## Layering

```
crates/castle-fight  (app bootstrap, states, camera, gameplay systems, UI)
        │
        ├── benilla-world   (WorldPlugins: lighting/sky/terrain/model rendering, rig pose & palette)
        ├── benilla-assets  (mpq:// AssetSource, BLP/M2/WMO/ADT/WDT loaders, WGSL materials)
        └── benilla-formats (install discovery, MPQ patch chain, DBC catalogs)
```

`vendor/benilla/` holds those three crates plus their format-parser dependencies, copied under
`MIT OR Apache-2.0` from `azeroth-survivors-re` with attribution in `vendor/benilla/ATTRIBUTION.md`.
`benilla-app` (login/realm/FrameXML/Lua/audio client) is deliberately **not** used.

## Bootstrap ordering (load-bearing)

1. Resolve `--data` / `$WOW_DATA` into the environment before any `benilla-formats` call.
2. Insert `WorldLive(true)` and `CameraConfig` before plugins.
3. `benilla_assets::register_mpq_source(&mut app, &data_dir)` **before** `DefaultPlugins`.
4. `benilla_world::boot::tuned_default_plugins(window)` — disables Gltf/AntiAlias/Gilrs, tunes task pools.
5. `benilla_world::world_plugins::WorldPlugins` — registers embedded WGSL, materials, schedule sets,
   and `AssetSet::Open` startup (which opens the MPQ chain into `WorldAssets`).
6. `spawn_camera.after(AssetSet::Open)`, camera controller in `WorldStage::Input`, game plugins.
7. `benilla_assets::register_asset_loaders(&mut app)` **after** `AssetPlugin` exists.

When no WoW `Data` directory is found, `mpq://` is not registered and `WorldAssets` is absent;
`WorldPlugins` handles that cleanly, and our placeholder module supplies procedural geometry.

## Camera

`CameraConfig` is a resource driving a single `WorldCamera` entity (the marker `benilla-world`
systems filter on). Projection matches the reference survivors rig: 45° vertical FOV, near `0.1`,
far `3000`; default strategy framing is 58° elevation at 95 yd with a 25–180 yd zoom range, pan
clamped to an 80×80 yd arena. All values are configurable, including pitch/yaw limits, pan speed,
zoom step, pivot height and ground clearance. See `docs/MILESTONE1-REFERENCE-REPORT.md` for the
exact reference rig this was derived from.

## Milestone plan

| # | Scope | Status |
|---|---|---|
| 1 | Reference investigation + technical report | Done |
| 2 | Rendering PoC: vendored world engine, configurable camera, placeholder arena/units, `mpq://` probe | Done — builds clean (`cargo build`, `cargo fmt --check`, `cargo clippy -p castle-fight --no-deps -- -D warnings`), runs on Vulkan with no panics; verified rendered frame |
| 3 | Basic gameplay: two factions, bases, construction zones, economy, automatic production, lanes, targeting/combat, base-destruction victory | Done (data-driven RON match def, economy/production, spatial-hash combat, projectiles, keep-destruction victory, restart; verified 45s no-panic run) |
| 4 | Expanded data-driven units/buildings/upgrades/abilities, extensible faction definitions, basic AI, performance pass | Done (baseline: upgrades + War Cry ability in data, player 3/4/5/F, AI upgrade/ability use, damage/HP/speed multipliers, HUD; verified 60s no-panic run) |
| 5 | Visual integration: WoW M2 displays/animations, effects, lighting, HUD and polish; preserve no-install mode | Baseline (data schema accepts optional per-unit/building m2_path; procedural VFX: death bursts/impact flashes; HUD polish; placeholder mode preserved). Full M2 display/animation swap needs verification against a real 1.12.1 Data dir. |

## Gameplay design (Milestones 3–5)

- **Data-driven definitions**: RON/TOML tables for factions, unit types, building types, upgrades,
  abilities, and map layout, loaded at startup; adding a unit or faction is a data edit, not code.
- **Economy & production**: resource income ticks, construction-zone placement, automatic building
  queues with configurable production intervals and population caps.
- **Autonomous units**: flat ECS components (`Unit`, `Faction`, `Health`, `Target`, `Motion`),
  spatial-hash target search, lane waypoints, attack ranges/cooldowns, projectile or melee damage,
  death/cleanup.
- **Victory**: destruction of the opposing main base; defeat on losing ours; pause/restart flow.
- **AI**: simple build-order and production choices with reaction to lane pressure.
- **Performance**: shared handles per visual type, bounded per-frame spawning/pathing budgets,
  off-screen rig animation parking (`AnimParked`), spatial cache expiry, no per-unit heap bloat.
