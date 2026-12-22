//! Per-faction upgrades and the timed War Cry ability. Data-driven: upgrade effects and ability
//! parameters come from `assets/data/game.ron`.

use bevy::prelude::*;

use super::{GameData, MatchData, Team};

#[derive(Clone, Debug)]
pub struct FactionProgress {
    /// Bitset-ish flags by upgrade index.
    pub owned_upgrades: Vec<bool>,
    pub ability_cooldown: f32,
    pub ability_active: f32,
}

impl FactionProgress {
    fn new(upgrade_count: usize) -> Self {
        Self {
            owned_upgrades: vec![false; upgrade_count],
            ability_cooldown: 0.0,
            ability_active: 0.0,
        }
    }

    pub fn has_upgrade(&self, index: usize) -> bool {
        self.owned_upgrades.get(index).copied().unwrap_or(false)
    }
}

#[derive(Resource, Clone, Debug)]
pub struct Progression {
    pub teams: [FactionProgress; 2],
}

impl Progression {
    pub fn new(data: &GameData) -> Self {
        let n = data.upgrades.len();
        Self {
            teams: [FactionProgress::new(n), FactionProgress::new(n)],
        }
    }

    pub fn team(&self, team: Team) -> &FactionProgress {
        &self.teams[team.index()]
    }

    pub fn team_mut(&mut self, team: Team) -> &mut FactionProgress {
        &mut self.teams[team.index()]
    }

    /// Multipliers derived from owned upgrades (additive bonuses, base 1.0).
    pub fn multipliers(&self, team: Team, data: &GameData) -> Multipliers {
        let mut m = Multipliers::default();
        let p = self.team(team);
        for (i, owned) in p.owned_upgrades.iter().enumerate() {
            if !*owned {
                continue;
            }
            let Some(def) = data.upgrades.get(i) else {
                continue;
            };
            match def.effect.as_str() {
                "damage" => m.damage += def.amount,
                "hp" => m.hp += def.amount,
                "speed" => m.speed += def.amount,
                _ => {}
            }
        }
        if p.ability_active > 0.0 {
            m.damage *= data.ability.damage_mult;
        }
        m
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Multipliers {
    pub damage: f32,
    pub hp: f32,
    pub speed: f32,
}

impl Default for Multipliers {
    fn default() -> Self {
        Self {
            damage: 1.0,
            hp: 1.0,
            speed: 1.0,
        }
    }
}

pub fn tick_ability(time: Res<Time>, mut prog: ResMut<Progression>) {
    let dt = time.delta_secs();
    for team in &mut prog.teams {
        team.ability_cooldown = (team.ability_cooldown - dt).max(0.0);
        team.ability_active = (team.ability_active - dt).max(0.0);
    }
}

/// Player input: buy upgrades (keys 3/4/5) and trigger War Cry (F).
pub fn player_progression_input(
    keys: Res<ButtonInput<KeyCode>>,
    data: Res<MatchData>,
    mut economy: ResMut<super::economy::Economy>,
    mut prog: ResMut<Progression>,
) {
    let team = Team::Azure;

    // Upgrades: 3,4,5...
    for (i, def) in data.upgrades.iter().enumerate() {
        let key = match i {
            0 => KeyCode::Digit3,
            1 => KeyCode::Digit4,
            2 => KeyCode::Digit5,
            _ => continue,
        };
        if keys.just_pressed(key) {
            try_buy_upgrade(team, i, def.cost, &mut economy, &mut prog);
        }
    }

    if keys.just_pressed(KeyCode::KeyF) {
        let p = prog.team_mut(team);
        if p.ability_cooldown <= 0.0 {
            p.ability_active = data.ability.duration;
            p.ability_cooldown = data.ability.cooldown;
            info!(
                "castle-fight: {} activated {}",
                data.factions[team.index()].name,
                data.ability.name
            );
        }
    }
}

pub fn try_buy_upgrade(
    team: Team,
    upgrade_index: usize,
    cost: [f32; 2],
    economy: &mut super::economy::Economy,
    prog: &mut Progression,
) -> bool {
    if prog.team(team).has_upgrade(upgrade_index) {
        return false;
    }
    let i = team.index();
    if economy.gold[i] < cost[0] || economy.lumber[i] < cost[1] {
        return false;
    }
    economy.gold[i] -= cost[0];
    economy.lumber[i] -= cost[1];
    prog.team_mut(team).owned_upgrades[upgrade_index] = true;
    true
}
