//! Data-driven match definitions. Loaded from `assets/data/game.ron` at runtime, with an embedded
//! copy of the same file as a fallback so the binary works from any working directory. Adding a
//! faction, building, unit or AI order is a data edit; no Rust changes are needed.

use serde::Deserialize;

const EMBEDDED_DEFAULTS: &str = include_str!("../../assets/data/game.ron");

#[derive(Deserialize, Clone, Debug)]
pub struct GameData {
    pub arena: ArenaDef,
    pub factions: Vec<FactionDef>,
    pub buildings: Vec<BuildingDef>,
    pub units: Vec<UnitDef>,
    pub upgrades: Vec<UpgradeDef>,
    pub ability: AbilityDef,
    pub ai: AiDef,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ArenaDef {
    pub half_width: f32,
    pub half_length: f32,
    pub lanes: Vec<f32>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct FactionDef {
    pub name: String,
    pub color: [f32; 3],
    pub keep_z: f32,
    pub build_slots: Vec<[f32; 2]>,
    pub gold: f32,
    pub lumber: f32,
    pub gold_rate: f32,
    pub lumber_rate: f32,
    pub ai: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct BuildingDef {
    pub id: String,
    pub hp: f32,
    /// Full extents in yards: `[width, height, depth]`.
    pub size: [f32; 3],
    /// `[gold, lumber]`.
    pub cost: [f32; 2],
    pub build_time: f32,
    pub produces: Vec<ProductionDef>,
    /// Optional runtime M2 path from the user's local WoW install (e.g. "World\\...\\Foo.m2").
    /// Never bundled; ignored when no WoW data is configured.
    #[serde(default)]
    #[allow(dead_code)]
    pub m2_path: Option<String>,
    /// Optional per-faction M2 paths (indexed by faction order). Overrides `m2_path`.
    #[serde(default)]
    pub m2_paths: Option<Vec<Option<String>>>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ProductionDef {
    /// Index into [`GameData::units`].
    pub unit: u16,
    pub interval: f32,
    /// Maximum simultaneous living units of this type per faction.
    pub cap: u16,
}

#[derive(Deserialize, Clone, Debug)]
pub struct UnitDef {
    pub id: String,
    /// `"capsule"`, `"cone"` or `"box"` placeholder geometry (no Blizzard assets).
    pub shape: String,
    pub height: f32,
    pub radius: f32,
    pub hp: f32,
    pub damage: f32,
    pub range: f32,
    pub attack_interval: f32,
    pub speed: f32,
    pub sight: f32,
    /// `[gold, lumber]`.
    pub cost: [f32; 2],
    pub ranged: bool,
    /// Optional runtime M2 path from the user's local WoW install. Never bundled.
    #[serde(default)]
    #[allow(dead_code)]
    pub m2_path: Option<String>,
    /// Optional per-faction M2 paths (indexed by faction order). Overrides `m2_path`.
    #[serde(default)]
    pub m2_paths: Option<Vec<Option<String>>>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct UpgradeDef {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    /// `[gold, lumber]`.
    pub cost: [f32; 2],
    /// "damage", "hp", or "speed" multiplier bonus applied to newly spawned units.
    pub effect: String,
    /// Bonus amount, e.g. 0.15 for +15%.
    pub amount: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AbilityDef {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub cooldown: f32,
    pub duration: f32,
    /// Damage multiplier while active (1.25 = +25%).
    pub damage_mult: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AiDef {
    pub think_interval: f32,
    /// Indices into [`GameData::buildings`], cycled by the AI.
    pub build_order: Vec<u16>,
    /// Indices into [`GameData::upgrades`], purchased in order when affordable.
    pub upgrade_order: Vec<u16>,
}

impl GameData {
    /// Try `assets/data/game.ron` first for easy modding; otherwise use the embedded default.
    /// Any parse error is a hard startup error so broken edits are visible immediately.
    pub fn load() -> Self {
        let text = match std::fs::read_to_string("assets/data/game.ron") {
            Ok(text) => text,
            Err(_) => EMBEDDED_DEFAULTS.to_string(),
        };
        ron::from_str(&text).expect("valid assets/data/game.ron")
    }

    pub fn keep_index(&self) -> u16 {
        self.buildings
            .iter()
            .position(|b| b.id == "keep")
            .expect("data must define a keep building") as u16
    }
}
