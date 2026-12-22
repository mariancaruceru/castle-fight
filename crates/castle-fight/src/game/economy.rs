//! Resource income, player construction, basic AI build order, building completion and automatic
//! production queues. Everything is driven by the values in `assets/data/game.ron`.

use bevy::prelude::*;

use super::progression::{self, Progression};
use super::visual::VisualCache;
use super::{Building, GameEntity, Health, MatchData, MatchState, Team, Unit};

const MAX_UNIT_TYPES: usize = 16;
const MAX_UNITS_PER_TEAM: u16 = 90;

#[derive(Resource)]
pub struct Economy {
    pub gold: [f32; 2],
    pub lumber: [f32; 2],
    seed: u64,
}

impl Economy {
    pub fn new(data: &MatchData) -> Self {
        Self {
            gold: [data.factions[0].gold, data.factions[1].gold],
            lumber: [data.factions[0].lumber, data.factions[1].lumber],
            seed: 0x5eed_1234_5678_9abc,
        }
    }

    /// Deterministic xorshift64, used only for small lane-selection jitter.
    fn next_f32(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        (x >> 40) as f32 / (1u32 << 24) as f32
    }

    fn can_afford(&self, team: Team, cost: [f32; 2]) -> bool {
        let i = team.index();
        self.gold[i] >= cost[0] && self.lumber[i] >= cost[1]
    }

    fn pay(&mut self, team: Team, cost: [f32; 2]) {
        let i = team.index();
        self.gold[i] -= cost[0];
        self.lumber[i] -= cost[1];
    }
}

#[derive(Resource, Default)]
pub struct AiState {
    pub timer: f32,
    pub order_index: usize,
}

pub fn income_and_orders(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    data: Res<MatchData>,
    mut state: ResMut<MatchState>,
    mut economy: ResMut<Economy>,
    mut ai: ResMut<AiState>,
    mut prog: ResMut<Progression>,
    visuals: Res<VisualCache>,
    mut commands: Commands,
    buildings: Query<(Entity, &Team, &Building)>,
) {
    if state.is_over() {
        return;
    }
    let dt = time.delta_secs();
    state.elapsed += dt;

    for team in Team::ALL {
        let def = &data.factions[team.index()];
        economy.gold[team.index()] += def.gold_rate * dt;
        economy.lumber[team.index()] += def.lumber_rate * dt;
    }

    // Player construction hotkeys: 1 = first buildable structure, 2 = second, ...
    let buildable: Vec<u16> = (0..data.buildings.len() as u16)
        .filter(|&i| data.buildings[i as usize].id != "keep")
        .collect();
    for (i, &def_idx) in buildable.iter().enumerate() {
        let key = match i {
            0 => KeyCode::Digit1,
            1 => KeyCode::Digit2,
            2 => KeyCode::Digit3,
            _ => continue,
        };
        if keys.just_pressed(key) {
            try_build(
                Team::Azure,
                def_idx,
                &data,
                &mut economy,
                &buildings,
                &visuals,
                &mut commands,
            );
        }
    }

    // Basic AI: every faction flagged `ai: true` follows the fixed build order, then buys
    // upgrades in order. Simple but deterministic and data-driven.
    ai.timer -= dt;
    if ai.timer <= 0.0 {
        ai.timer = data.ai.think_interval;
        for team in Team::ALL {
            if !data.factions[team.index()].ai {
                continue;
            }
            if !data.ai.build_order.is_empty() {
                let def_idx = data.ai.build_order[ai.order_index % data.ai.build_order.len()];
                if try_build(
                    team,
                    def_idx,
                    &data,
                    &mut economy,
                    &buildings,
                    &visuals,
                    &mut commands,
                ) {
                    ai.order_index += 1;
                }
            }
            // Always consider upgrades (independent of build success).
            let order = if data.ai.upgrade_order.is_empty() {
                (0..data.upgrades.len() as u16).collect::<Vec<_>>()
            } else {
                data.ai.upgrade_order.clone()
            };
            for idx in order {
                let Some(up) = data.upgrades.get(idx as usize) else {
                    continue;
                };
                if progression::try_buy_upgrade(
                    team,
                    idx as usize,
                    up.cost,
                    &mut economy,
                    &mut prog,
                ) {
                    info!(
                        "castle-fight: {} researched {}",
                        data.factions[team.index()].name,
                        up.name
                    );
                    break;
                }
            }
            // Fire ability opportunistically when ready.
            let p = prog.team_mut(team);
            if p.ability_cooldown <= 0.0 {
                p.ability_active = data.ability.duration;
                p.ability_cooldown = data.ability.cooldown;
            }
        }
    }
}

fn try_build(
    team: Team,
    def_idx: u16,
    data: &MatchData,
    economy: &mut Economy,
    buildings: &Query<(Entity, &Team, &Building)>,
    visuals: &VisualCache,
    commands: &mut Commands,
) -> bool {
    let Some(def) = data.buildings.get(def_idx as usize) else {
        return false;
    };
    if !economy.can_afford(team, def.cost) {
        return false;
    }
    let slots = &data.factions[team.index()].build_slots;
    let slot = (0..slots.len()).find(|&i| {
        !buildings
            .iter()
            .any(|(_, &t, &b)| t == team && b.slot as usize == i)
    });
    let Some(slot) = slot else {
        return false;
    };

    economy.pay(team, def.cost);
    let (mesh, mat) = visuals.site(def_idx, team);
    commands.spawn((
        GameEntity,
        team,
        Health {
            current: def.hp * 0.25,
            max: def.hp,
        },
        Building {
            def: def_idx,
            slot: slot as u8,
            complete: false,
            build_left: def.build_time,
            prod_cd: 1.0,
            prod_index: 0,
        },
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_xyz(slots[slot][0], def.size[1] * 0.175, slots[slot][1]),
    ));
    true
}

type ConstructionQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Building,
        &'static Team,
        &'static mut Mesh3d,
        &'static mut MeshMaterial3d<StandardMaterial>,
        &'static mut Transform,
        &'static mut Health,
    ),
    Without<Unit>,
>;

pub fn construction(
    time: Res<Time>,
    data: Res<MatchData>,
    visuals: Res<VisualCache>,
    query: ConstructionQuery,
) {
    let dt = time.delta_secs();
    for (mut building, &team, mut mesh, mut mat, mut tf, mut hp) in query {
        if building.complete {
            continue;
        }
        building.build_left -= dt;
        if building.build_left > 0.0 {
            continue;
        }
        building.complete = true;
        building.build_left = 0.0;
        building.prod_cd = 1.0;
        hp.current = hp.max;

        let def = &data.buildings[building.def as usize];
        let (full_mesh, full_mat) = visuals.building(building.def, team);
        mesh.0 = full_mesh.clone();
        mat.0 = full_mat.clone();
        tf.translation.y = def.size[1] * 0.5;
    }
}

pub fn production(
    time: Res<Time>,
    data: Res<MatchData>,
    mut economy: ResMut<Economy>,
    prog: Res<Progression>,
    visuals: Res<VisualCache>,
    mut commands: Commands,
    unit_counts: Query<(&Team, &Unit)>,
    mut buildings: Query<(&mut Building, &Team, &Transform), Without<Unit>>,
) {
    let dt = time.delta_secs();
    let mut counts = [[0u16; MAX_UNIT_TYPES]; 2];
    let mut total = [0u16; 2];
    for (&team, &unit) in &unit_counts {
        if (unit.def as usize) < MAX_UNIT_TYPES {
            counts[team.index()][unit.def as usize] += 1;
        }
        total[team.index()] += 1;
    }

    for (mut building, &team, tf) in &mut buildings {
        if !building.complete {
            continue;
        }
        let def = &data.buildings[building.def as usize];
        if def.produces.is_empty() {
            continue;
        }
        building.prod_cd -= dt;
        if building.prod_cd > 0.0 {
            continue;
        }

        let len = def.produces.len();
        let start = (building.prod_index as usize) % len;
        for offset in 0..len {
            let idx = (start + offset) % len;
            let product = &def.produces[idx];
            let udef = &data.units[product.unit as usize];
            let under_cap = (product.unit as usize) < MAX_UNIT_TYPES
                && counts[team.index()][product.unit as usize] < product.cap
                && total[team.index()] < MAX_UNITS_PER_TEAM;
            if !under_cap || !economy.can_afford(team, udef.cost) {
                continue;
            }

            economy.pay(team, udef.cost);
            counts[team.index()][product.unit as usize] += 1;
            total[team.index()] += 1;
            building.prod_cd = product.interval;
            building.prod_index = ((idx + 1) % len) as u8;

            let forward = if team == Team::Azure { 1.0 } else { -1.0 };
            let lane_x = nearest_lane(&data, tf.translation.x + (economy.next_f32() - 0.5) * 4.0);
            let spawn = Vec3::new(
                tf.translation.x + (economy.next_f32() - 0.5) * 2.0,
                udef.height * 0.5,
                tf.translation.z + forward * (def.size[2] * 0.5 + 1.8),
            );
            let mult = prog.multipliers(team, &data);
            let (mesh, mat) = visuals.unit(product.unit, team);
            commands.spawn((
                GameEntity,
                team,
                Health {
                    current: udef.hp * mult.hp,
                    max: udef.hp * mult.hp,
                },
                Unit {
                    def: product.unit,
                    lane_x,
                    attack_cd: 0.15,
                    flash: 0.0,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(spawn).with_scale(Vec3::splat(1.0)),
            ));
            // Speed multiplier is applied at movement time via progression lookup; HP is baked in.
            let _ = mult.speed;
            break;
        }
        // Nothing producible right now: retry soon without skipping the queued product.
        building.prod_cd = building.prod_cd.max(1.0);
    }
}

fn nearest_lane(data: &MatchData, x: f32) -> f32 {
    data.arena
        .lanes
        .iter()
        .copied()
        .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
        .unwrap_or(0.0)
}
