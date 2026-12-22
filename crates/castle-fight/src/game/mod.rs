//! Core match state, flat ECS components, and the gameplay schedule.
//!
//! Systems run in a fixed chain each frame: restart → economy/production → combat → HUD.

pub mod combat;
pub mod data;
pub mod economy;
pub mod m2_visual;
pub mod progression;
pub mod vfx;
pub mod visual;

use bevy::prelude::*;

pub use data::GameData;
use visual::VisualCache;

/// Loaded match definition as a Bevy resource.
#[derive(Resource)]
pub struct MatchData(pub GameData);

impl std::ops::Deref for MatchData {
    type Target = GameData;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Team {
    Azure,
    Crimson,
}

impl Team {
    pub const ALL: [Team; 2] = [Team::Azure, Team::Crimson];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn enemy(self) -> Team {
        match self {
            Team::Azure => Team::Crimson,
            Team::Crimson => Team::Azure,
        }
    }

    pub fn color(self, data: &GameData) -> Color {
        let c = data.factions[self.index()].color;
        Color::srgb(c[0], c[1], c[2])
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Unit {
    /// Index into `GameData::units`.
    pub def: u16,
    /// Preferred lane x-coordinate; units drift back toward it when not fighting.
    pub lane_x: f32,
    pub attack_cd: f32,
    /// Brief scale pulse when hit, for readable combat feedback.
    pub flash: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Building {
    /// Index into `GameData::buildings`.
    pub def: u16,
    /// Index into the owning faction's `build_slots`.
    pub slot: u8,
    pub complete: bool,
    /// Seconds remaining until construction finishes (`0.0` once complete).
    pub build_left: f32,
    pub prod_cd: f32,
    pub prod_index: u8,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Projectile {
    pub target: Entity,
    pub damage: f32,
    pub speed: f32,
}

/// Marks every spawn that belongs to a match, so restart can clear them in one query.
#[derive(Component)]
pub struct GameEntity;

#[derive(Resource, Default, Debug)]
pub struct MatchState {
    pub winner: Option<Team>,
    pub elapsed: f32,
    pub kills: [u32; 2],
    pub restart: bool,
}

impl MatchState {
    pub fn is_over(&self) -> bool {
        self.winner.is_some()
    }
}

pub fn plugin(app: &mut App) {
    let data = GameData::load();
    info!(
        "castle-fight: loaded {} factions, {} buildings, {} unit types, {} upgrades",
        data.factions.len(),
        data.buildings.len(),
        data.units.len(),
        data.upgrades.len()
    );
    debug!(
        "castle-fight: unit ids = {:?}",
        data.units.iter().map(|u| &u.id).collect::<Vec<_>>()
    );
    let economy = economy::Economy::new(&MatchData(data.clone()));
    let prog = progression::Progression::new(&data);
    app.insert_resource(MatchData(data))
        .insert_resource(MatchState::default())
        .insert_resource(economy)
        .insert_resource(prog)
        .init_resource::<economy::AiState>()
        .init_resource::<combat::CombatGrid>()
        .init_resource::<combat::Decisions>()
        .add_systems(
            Startup,
            (init_visuals, spawn_keeps)
                .chain()
                .after(crate::arena::setup_arena),
        )
        .add_systems(
            Update,
            (
                restart_match,
                economy::income_and_orders,
                economy::construction,
                economy::production,
                progression::player_progression_input,
                progression::tick_ability,
                combat::combat_decide,
                combat::combat_apply,
                combat::combat_projectiles,
                combat::combat_deaths,
                vfx::tick_vfx,
                m2_visual::attach_model_visuals,
                m2_visual::spawn_loaded_models,
            )
                .chain(),
        );
}

fn init_visuals(
    data: Res<MatchData>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    commands.insert_resource(VisualCache::new(&data, &mut meshes, &mut materials));
}

/// Spawn (or respawn on restart) the two main keeps from the data file.
pub fn spawn_keeps(mut commands: Commands, data: Res<MatchData>, visuals: Res<VisualCache>) {
    let keep_idx = data.keep_index();
    let def = &data.buildings[keep_idx as usize];
    for team in Team::ALL {
        let (mesh, mat) = visuals.building(keep_idx, team);
        // A keep is wider than it is tall; sit it on the ground plane.
        let pos = Vec3::new(0.0, def.size[1] * 0.5, data.factions[team.index()].keep_z);
        commands.spawn((
            GameEntity,
            team,
            Health {
                current: def.hp,
                max: def.hp,
            },
            Building {
                def: keep_idx,
                slot: u8::MAX,
                complete: true,
                build_left: 0.0,
                prod_cd: def.produces.first().map_or(999.0, |p| p.interval),
                prod_index: 0,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(pos),
        ));
        // Original placeholder banner tower beside each keep (no Blizzard art).
        let banner_mesh = visuals.projectile_mesh.clone();
        let banner_mat = visuals.projectile_materials[team.index()].clone();
        commands.spawn((
            GameEntity,
            team,
            Mesh3d(banner_mesh),
            MeshMaterial3d(banner_mat),
            Transform::from_translation(pos + Vec3::new(0.0, def.size[1] * 0.5 + 1.5, 0.0))
                .with_scale(Vec3::new(3.0, 5.0, 3.0)),
        ));
    }
}

fn restart_match(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<MatchState>,
    mut economy: ResMut<economy::Economy>,
    mut ai: ResMut<economy::AiState>,
    mut grid: ResMut<combat::CombatGrid>,
    mut prog: ResMut<progression::Progression>,
    entities: Query<Entity, With<GameEntity>>,
    data: Res<MatchData>,
    visuals: Res<VisualCache>,
) {
    if !state.restart && !(state.is_over() && keys.just_pressed(KeyCode::KeyR)) {
        return;
    }
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    *economy = economy::Economy::new(&data);
    *ai = economy::AiState::default();
    grid.clear();
    *prog = progression::Progression::new(&data);
    *state = MatchState::default();
    spawn_keeps(commands, data, visuals);
}
