//! Autonomous unit movement, spatial-hash targeting, melee/ranged attacks, projectiles, death and
//! base-destruction victory. Split into chained phases so each system's queries stay disjoint and
//! targeting stays O(n) instead of O(n²) for large armies.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use super::progression::Progression;
use super::vfx;
use super::visual::VisualCache;
use super::{Building, GameEntity, Health, MatchData, MatchState, Projectile, Team, Unit};

const CELL: f32 = 8.0;

#[derive(Resource, Default)]
pub struct CombatGrid {
    cells: HashMap<(i32, i32), Vec<Entity>>,
}

impl CombatGrid {
    pub fn clear(&mut self) {
        // Keep bucket allocations for the next frame (perf: large armies).
        for bucket in self.cells.values_mut() {
            bucket.clear();
        }
    }

    fn insert(&mut self, pos: Vec3, entity: Entity) {
        self.cells.entry(cell_of(pos)).or_default().push(entity);
    }

    fn nearby(&self, pos: Vec3, radius: f32, out: &mut Vec<Entity>) {
        out.clear();
        let (cx, cz) = cell_of(pos);
        let reach = (radius / CELL).ceil() as i32;
        let mut seen = HashSet::new();
        for x in (cx - reach)..=(cx + reach) {
            for z in (cz - reach)..=(cz + reach) {
                if let Some(bucket) = self.cells.get(&(x, z)) {
                    for &e in bucket {
                        if seen.insert(e) {
                            out.push(e);
                        }
                    }
                }
            }
        }
    }
}

fn cell_of(pos: Vec3) -> (i32, i32) {
    ((pos.x / CELL).floor() as i32, (pos.z / CELL).floor() as i32)
}

fn flat_dist(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt()
}

struct Decision {
    entity: Entity,
    team: Team,
    dir: Vec2,
    attack: Option<(Entity, f32, bool, Vec3)>, // target, damage, ranged, origin
}

/// Decision buffer handed from the read-only targeting phase to the mutation phase.
#[derive(Resource, Default)]
pub struct Decisions(Vec<Decision>);

type UnitRead<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static Unit,
        &'static Transform,
        &'static Health,
    ),
>;
type BuildingRead<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static Building,
        &'static Transform,
        &'static Health,
    ),
>;
type DeathCheck<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static Health,
        Option<&'static Unit>,
        Option<&'static Building>,
    ),
>;

/// Phase A: build the spatial hash and choose movement/attack targets from immutable state.
pub fn combat_decide(
    data: Res<MatchData>,
    mut grid: ResMut<CombatGrid>,
    mut decisions: ResMut<Decisions>,
    units: UnitRead,
    buildings: BuildingRead,
) {
    decisions.0.clear();
    grid.clear();
    for (entity, _, _, tf, _) in &units {
        grid.insert(tf.translation, entity);
    }

    let mut nearby = Vec::new();
    let mut allies = Vec::new();
    for (entity, &team, &unit, tf, _) in &units {
        let def = &data.units[unit.def as usize];
        let pos = tf.translation;

        // Nearest enemy unit in sight.
        grid.nearby(pos, def.sight, &mut nearby);
        let mut target: Option<(Entity, Vec3, f32)> = None;
        for &candidate in &nearby {
            if let Ok((_, &t, _, ctf, chp)) = units.get(candidate) {
                if t == team || chp.current <= 0.0 {
                    continue;
                }
                let d = flat_dist(pos, ctf.translation);
                if d <= def.sight && target.is_none_or(|(_, _, best)| d < best) {
                    target = Some((candidate, ctf.translation, d));
                }
            }
        }

        // Otherwise pick the nearest complete enemy building (the keep is the last stand).
        if target.is_none() {
            for (e, &t, b, btf, bhp) in &buildings {
                if t == team || !b.complete || bhp.current <= 0.0 {
                    continue;
                }
                let d = flat_dist(pos, btf.translation);
                if d <= def.sight && target.is_none_or(|(_, _, best)| d < best) {
                    target = Some((e, btf.translation, d));
                }
            }
        }

        let mut dir = Vec2::ZERO;
        let mut attack = None;
        if let Some((target_e, target_pos, d)) = target {
            if d <= def.range && unit.attack_cd <= 0.0 {
                attack = Some((
                    target_e,
                    def.damage,
                    def.ranged,
                    pos + Vec3::Y * def.height * 0.6,
                ));
            }
            if d > def.range * 0.8 {
                dir = (target_pos - pos).xz().normalize_or_zero();
            }
        } else {
            // March down a lane toward the opposing keep while keeping formation.
            let forward = if team == Team::Azure { 1.0 } else { -1.0 };
            dir = Vec2::new((unit.lane_x - pos.x) * 0.18, forward);
            grid.nearby(pos, 3.0, &mut allies);
            let mut sep = Vec2::ZERO;
            for &other in &allies {
                if other == entity {
                    continue;
                }
                if let Ok((_, _, _, otf, _)) = units.get(other) {
                    let delta = pos - otf.translation;
                    let d = delta.xz().length();
                    if d > 0.001 && d < 2.4 {
                        sep += delta.xz() / (d * d);
                    }
                }
            }
            dir += sep * 0.7;
        }
        decisions.0.push(Decision {
            entity,
            team,
            dir: dir.normalize_or_zero(),
            attack,
        });
    }
}

type UnitWrite<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Unit,
        &'static mut Transform,
        &'static mut Health,
    ),
    (With<Unit>, Without<Building>, Without<Projectile>),
>;
type BuildingHealth<'w, 's> =
    Query<'w, 's, &'static mut Health, (With<Building>, Without<Unit>, Without<Projectile>)>;

/// Phase B: apply movement, attack cooldowns, melee damage and projectile spawns.
pub fn combat_apply(
    time: Res<Time>,
    data: Res<MatchData>,
    prog: Res<Progression>,
    decisions: Res<Decisions>,
    visuals: Res<VisualCache>,
    mut commands: Commands,
    mut units: UnitWrite,
    mut building_health: BuildingHealth,
) {
    let dt = time.delta_secs();
    let mut new_projectiles: Vec<(Vec3, Projectile, Team)> = Vec::new();
    let mut damage: Vec<(Entity, f32)> = Vec::new();

    for d in &decisions.0 {
        let Ok((mut unit, mut tf, _)) = units.get_mut(d.entity) else {
            continue;
        };
        let def = &data.units[unit.def as usize];
        let mult = prog.multipliers(d.team, &data);
        tf.translation.x += d.dir.x * def.speed * mult.speed * dt;
        tf.translation.z += d.dir.y * def.speed * mult.speed * dt;
        tf.translation.x = tf
            .translation
            .x
            .clamp(-data.arena.half_width, data.arena.half_width);
        tf.translation.z = tf
            .translation
            .z
            .clamp(-data.arena.half_length, data.arena.half_length);
        if d.dir != Vec2::ZERO {
            tf.rotation = Quat::from_rotation_y(d.dir.x.atan2(d.dir.y));
        }
        unit.attack_cd = (unit.attack_cd - dt).max(0.0);
        unit.flash = (unit.flash - dt).max(0.0);
        tf.scale = Vec3::splat(1.0 + unit.flash * 1.6);

        if let Some((target, amount, ranged, origin)) = d.attack {
            unit.attack_cd = def.attack_interval;
            unit.flash = 0.08;
            let scaled = amount * mult.damage;
            if ranged {
                new_projectiles.push((
                    origin,
                    Projectile {
                        target,
                        damage: scaled,
                        speed: 34.0,
                    },
                    d.team,
                ));
            } else {
                damage.push((target, scaled));
            }
        }
    }

    // Apply melee/projectile damage to whichever health pool owns the target.
    apply_damage(&damage, &mut units, &mut building_health);

    for (origin, proj, team) in new_projectiles {
        commands.spawn((
            GameEntity,
            team,
            proj,
            Mesh3d(visuals.projectile_mesh.clone()),
            MeshMaterial3d(visuals.projectile_materials[team.index()].clone()),
            Transform::from_translation(origin),
        ));
    }
}

type ProjectileMut<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Projectile, &'static mut Transform),
    (With<Projectile>, Without<Unit>, Without<Building>),
>;
type BuildingPos<'w, 's> =
    Query<'w, 's, &'static Transform, (With<Building>, Without<Unit>, Without<Projectile>)>;

/// Phase C: move projectiles and resolve impacts.
pub fn combat_projectiles(
    time: Res<Time>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut projectiles: ProjectileMut,
    building_pos: BuildingPos,
    mut units: UnitWrite,
    mut building_health: BuildingHealth,
) {
    let dt = time.delta_secs();
    let mut expired = Vec::new();
    let mut damage = Vec::new();

    for (entity, proj, mut tf) in &mut projectiles {
        let target_pos = units
            .get(proj.target)
            .ok()
            .map(|(_, t, _)| t.translation)
            .or_else(|| building_pos.get(proj.target).ok().map(|t| t.translation));
        let Some(target_pos) = target_pos else {
            expired.push(entity);
            continue;
        };
        let delta = target_pos - tf.translation;
        let dist = delta.length();
        let step = proj.speed * dt;
        if dist <= step + 0.8 {
            damage.push((proj.target, proj.damage));
            expired.push(entity);
            // Tiny impact flash (procedural).
            let flash = Color::srgb(1.0, 0.9, 0.6);
            commands.spawn((
                GameEntity,
                vfx::Vfx {
                    life: 0.12,
                    max_life: 0.12,
                    velocity: Vec3::Y * 0.5,
                },
                Mesh3d(meshes.add(Sphere::new(0.35))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: flash,
                    emissive: flash.to_linear() * 4.0,
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(target_pos),
            ));
        } else {
            tf.translation += delta.normalize() * step;
        }
    }

    apply_damage(&damage, &mut units, &mut building_health);
    for entity in expired {
        commands.entity(entity).despawn();
    }
}

fn apply_damage(
    damage: &[(Entity, f32)],
    units: &mut UnitWrite,
    building_health: &mut BuildingHealth,
) {
    for (target, amount) in damage {
        if let Ok((mut unit, _, mut hp)) = units.get_mut(*target) {
            hp.current -= amount;
            unit.flash = 0.14;
        } else if let Ok(mut hp) = building_health.get_mut(*target) {
            hp.current -= amount;
        }
    }
}

/// Phase D: despawn the dead and declare victory when a keep falls.
pub fn combat_deaths(
    data: Res<MatchData>,
    mut state: ResMut<MatchState>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    dead_check: DeathCheck,
    transforms: Query<&Transform>,
) {
    if state.is_over() {
        return;
    }
    let keep_idx = data.keep_index();
    for (entity, &team, hp, unit, building) in &dead_check {
        if hp.current > 0.0 {
            continue;
        }
        if let Ok(tf) = transforms.get(entity) {
            let color = team.color(&data);
            let pos = tf.translation + Vec3::Y * 1.0;
            // Small procedural burst (no external assets).
            vfx::spawn_death_burst(&mut commands, &mut meshes, &mut materials, pos, color);
        }
        if building.is_some_and(|b| b.def == keep_idx) {
            state.winner = Some(team.enemy());
        } else {
            if unit.is_some() {
                state.kills[team.enemy().index()] += 1;
            }
            commands.entity(entity).despawn();
        }
    }
}
