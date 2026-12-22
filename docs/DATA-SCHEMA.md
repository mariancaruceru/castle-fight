# Data-driven gameplay schema (implemented baseline)

All gameplay content lives in `crates/castle-fight/assets/data/game.ron` (original names/numbers; no
Blizzard identifiers or copied stats). The game loads `assets/data/game.ron` at runtime when present,
otherwise falls back to the embedded copy of the same file (`include_str!`), so it runs from any working
directory.

Rust defines the schema and systems; adding a faction, unit, building, upgrade, or tuning values is a data
edit. The current implemented schema (Milestones 3-4) is a single RON document:

- `arena`: `half_width`, `half_length`, `lanes: [f32]`
- `factions[]`: `name`, `color (r,g,b)`, `keep_z`, `build_slots [(x,z)]`, `gold`, `lumber`, `gold_rate`,
  `lumber_rate`, `ai: bool` (extensible: add more factions/slots)
- `buildings[]`: `id`, `hp`, `size (w,h,d)`, `cost (gold,lumber)`, `build_time`, `produces[]` of
  `{ unit: <units index>, interval, cap }` (`id == "keep"` is the main base / victory target)
- `units[]`: `id`, `shape` (`capsule|cone|box` placeholder), `height`, `radius`, `hp`, `damage`, `range`,
  `attack_interval`, `speed`, `sight`, `cost (gold,lumber)`, `ranged`
- `upgrades[]`: `id`, `name`, `cost (gold,lumber)`, `effect` (`damage|hp|speed`), `amount` (additive bonus,
  e.g. `0.15` = +15%; damage bonus also multiplies with active ability)
- `ability`: `id`, `name`, `cooldown`, `duration`, `damage_mult` (faction War Cry, activated by player key `F`;
  AI uses opportunistically)
- `ai`: `think_interval`, `build_order [building indices]`, `upgrade_order [upgrade indices]`

Notes:
- Fixed-size numeric tuples use RON tuple syntax `(a, b, c)`.
- Production/spawn applies upgrade HP multipliers; combat applies speed/damage multipliers and ability damage.
- Milestone 5 will add optional per-unit/building visual model references (`mpq://...`) while keeping
  placeholder shapes as the no-install fallback.