//! Small procedural VFX (hit sparks, death bursts). No external assets.

use bevy::prelude::*;

use super::GameEntity;

#[derive(Component)]
pub struct Vfx {
    pub life: f32,
    pub max_life: f32,
    pub velocity: Vec3,
}

pub fn spawn_death_burst(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
    color: Color,
) {
    // A few small emissive shards; deterministic-ish directions from index.
    for i in 0..6 {
        let a = (i as f32) * std::f32::consts::TAU / 6.0;
        let vel = Vec3::new(a.cos() * 2.5, 2.0 + (i % 2) as f32, a.sin() * 2.5);
        commands.spawn((
            GameEntity,
            Vfx {
                life: 0.7,
                max_life: 0.7,
                velocity: vel,
            },
            Mesh3d(meshes.add(Cuboid::new(0.35, 0.35, 0.35))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                emissive: color.to_linear() * 2.0,
                unlit: true,
                ..default()
            })),
            Transform::from_translation(pos + Vec3::Y * 0.5),
        ));
    }
}

pub fn tick_vfx(
    time: Res<Time>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut Vfx, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (entity, mut vfx, mut tf) in &mut q {
        vfx.life -= dt;
        if vfx.life <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        tf.translation += vfx.velocity * dt;
        vfx.velocity.y -= 5.0 * dt; // simple gravity
        let t = (vfx.life / vfx.max_life).clamp(0.0, 1.0);
        tf.scale = Vec3::splat(t.max(0.05));
    }
}
