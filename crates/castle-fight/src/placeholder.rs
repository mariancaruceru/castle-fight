//! Milestone 2 placeholder presentation: an untextured 3D arena, two faction bases and moving
//! unit stand-ins, plus a runtime probe that verifies MPQ asset loading when WoW data is present.
//! All of this is original procedural geometry; no Blizzard content is shipped.

use benilla_assets::{AssetSet, M2Model, WorldAssets};
use bevy::prelude::*;

use crate::camera::ARENA_HALF;

/// The two opposing sides; colors are original placeholders, not faction art.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faction {
    Blue,
    Red,
}

impl Faction {
    pub fn color(self) -> Color {
        match self {
            Faction::Blue => Color::srgb(0.18, 0.45, 0.95),
            Faction::Red => Color::srgb(0.92, 0.24, 0.22),
        }
    }
}

/// A stand-in unit travelling down a lane until it reaches the opposing base, then respawning.
#[derive(Component)]
pub struct PlaceholderUnit {
    pub faction: Faction,
    pub speed: f32,
}

/// A known 1.12.1 M2 path used only to verify runtime `mpq://` resolution when data is supplied.
const SAMPLE_M2: &str = "World\\Azeroth\\Elwynn\\PassiveDoodads\\Campfire\\ElwynnCampfire.m2";

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup_arena)
        .add_systems(Startup, probe_wow_model.after(AssetSet::Open))
        .add_systems(Update, (tick_placeholder_units, report_probe));
}

fn setup_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Daylight for the procedural placeholder materials. `benilla-world` lights its own shaders
    // from Light.dbc; this light only affects Bevy's StandardMaterial stand-ins.
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(40.0, 90.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let ground = meshes.add(Mesh::from(Plane3d::new(
        Vec3::Y,
        Vec2::new(ARENA_HALF.x, ARENA_HALF.y),
    )));
    let ground_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.32, 0.22),
        emissive: Color::srgb(0.05, 0.07, 0.05).into(),
        ..default()
    });
    commands.spawn((
        Mesh3d(ground),
        MeshMaterial3d(ground_mat),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));

    // Lane markings and two faction bases.
    let lane = meshes.add(Mesh::from(Cuboid::new(6.0, 0.08, ARENA_HALF.y * 2.0)));
    let lane_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.44, 0.40, 0.32),
        ..default()
    });
    for x in [-18.0, 18.0] {
        commands.spawn((
            Mesh3d(lane.clone()),
            MeshMaterial3d(lane_mat.clone()),
            Transform::from_xyz(x, 0.04, 0.0),
        ));
    }

    let base_mesh = meshes.add(Mesh::from(Cuboid::new(20.0, 8.0, 12.0)));
    let keep_mesh = meshes.add(Mesh::from(Cylinder::new(3.0, 14.0)));
    for (faction, z) in [(Faction::Blue, -58.0), (Faction::Red, 58.0)] {
        let mat = materials.add(StandardMaterial {
            base_color: faction.color(),
            emissive: faction.color().to_linear() * 0.25,
            ..default()
        });
        commands.spawn((
            Mesh3d(base_mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(0.0, 4.0, z),
        ));
        commands.spawn((
            Mesh3d(keep_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.0, 7.0, z * 0.72),
        ));
    }

    // Three stand-in units per side, marching along the central lane.
    let unit_mesh = meshes.add(Mesh::from(Capsule3d::new(0.7, 1.4)));
    for faction in [Faction::Blue, Faction::Red] {
        let mat = materials.add(StandardMaterial {
            base_color: faction.color(),
            emissive: faction.color().to_linear() * 0.3,
            ..default()
        });
        for i in 0..3 {
            let z = -18.0 + i as f32 * 18.0;
            commands.spawn((
                Mesh3d(unit_mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz((i as f32 - 1.0) * 5.0, 1.4, z),
                PlaceholderUnit {
                    faction,
                    speed: 6.0,
                },
            ));
        }
    }
}

fn tick_placeholder_units(time: Res<Time>, mut units: Query<(&mut Transform, &PlaceholderUnit)>) {
    let dt = time.delta_secs();
    for (mut tf, unit) in &mut units {
        let dir = match unit.faction {
            Faction::Blue => 1.0,
            Faction::Red => -1.0,
        };
        tf.translation.z += dir * unit.speed * dt;
        if tf.translation.z > 52.0 {
            tf.translation.z = -52.0;
        } else if tf.translation.z < -52.0 {
            tf.translation.z = 52.0;
        }
    }
}

/// Starts one `mpq://` M2 load when user-supplied client data is present.
fn probe_wow_model(
    assets: Option<Res<WorldAssets>>,
    server: Res<AssetServer>,
    mut requested: Local<bool>,
) {
    if assets.is_none() || *requested {
        return;
    }
    *requested = true;
    let _handle: Handle<M2Model> = server.load(benilla_assets::m2_url(SAMPLE_M2));
    info!("castle-fight: probing sample M2 from mpq:// ({SAMPLE_M2})");
}

/// Logs once the sample M2 resolves, confirming MPQ resolution and decoding.
fn report_probe(models: Res<Assets<M2Model>>, mut reported: Local<bool>) {
    if *reported {
        return;
    }
    if let Some((_, model)) = models.iter().next() {
        *reported = true;
        info!(
            "castle-fight: M2 loaded — {} submeshes, {} sequences, {} joints",
            model.submeshes.len(),
            model.sequences.len(),
            model.skeleton.joints.len()
        );
    }
}
