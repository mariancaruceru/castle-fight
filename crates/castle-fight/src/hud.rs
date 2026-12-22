//! Minimal HUD: resources, keep health, army sizes, controls, build hotkeys and victory banner.

use bevy::prelude::*;

use crate::game::economy::Economy;
use crate::game::progression::Progression;
use crate::game::{Building, Health, MatchData, MatchState, Team, Unit};

#[derive(Component)]
struct TopBar;

#[derive(Component)]
struct Banner;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup_hud)
        .add_systems(Update, update_hud.after(crate::game::combat::combat_deaths));
}

pub fn setup_hud(mut commands: Commands) {
    commands
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            position_type: PositionType::Absolute,
            ..default()
        })
        .with_children(|parent| {
            parent.spawn((
                TopBar,
                Text::new("Loading match..."),
                TextFont {
                    font_size: 20.0,
                    ..default()
                },
                TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(12.0),
                    left: Val::Px(16.0),
                    ..default()
                },
            ));
            parent.spawn((
                Text::new(
                    "WASD/Arrows: pan   Q/E: rotate   Right-drag: tilt   Wheel: zoom   \
                     1/2: build   3/4/5: upgrades   F: War Cry   R: restart",
                ),
                TextFont {
                    font_size: 15.0,
                    ..default()
                },
                TextColor(Color::srgb(0.85, 0.85, 0.85)),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(12.0),
                    left: Val::Px(16.0),
                    ..default()
                },
            ));
            parent.spawn((
                Banner,
                Text::new(""),
                TextFont {
                    font_size: 46.0,
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.88, 0.35)),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Percent(42.0),
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ));
        });
}

fn update_hud(
    data: Res<MatchData>,
    economy: Res<Economy>,
    state: Res<MatchState>,
    prog: Res<Progression>,
    mut diag_tick: Local<u32>,
    units: Query<&Team, With<Unit>>,
    buildings: Query<(&Team, &Health, &Building), Without<Unit>>,
    mut texts: Query<(&mut Text, Has<TopBar>, Has<Banner>)>,
) {
    let keep_idx = data.keep_index();
    let mut keep_hp = [0.0_f32; 2];
    let mut keep_max = [1.0_f32; 2];
    let mut built = [0_usize; 2];
    for (&team, hp, b) in &buildings {
        if b.complete {
            built[team.index()] += 1;
            if b.def == keep_idx {
                keep_hp[team.index()] = hp.current.max(0.0);
                keep_max[team.index()] = hp.max;
            }
        }
    }
    let mut armies = [0_usize; 2];
    for &team in &units {
        armies[team.index()] += 1;
    }

    let upg = |team: Team| {
        prog.team(team)
            .owned_upgrades
            .iter()
            .filter(|&&v| v)
            .count()
    };
    let ability = |team: Team| {
        let p = prog.team(team);
        if p.ability_active > 0.0 {
            format!("{} ACTIVE {:.0}s", data.ability.name, p.ability_active)
        } else if p.ability_cooldown > 0.0 {
            format!("{} cd {:.0}s", data.ability.name, p.ability_cooldown)
        } else {
            format!("{} READY", data.ability.name)
        }
    };
    let line = format!(
        "{}  Gold {:.0}  Lumber {:.0}  Keep {:.0}/{:.0}  Army {}  Bld {}  Upg {}/{}  {}    |    \
         {}  Keep {:.0}/{:.0}  Army {}  Bld {}  Upg {}/{}    |    {:.0}s",
        data.factions[0].name,
        economy.gold[0],
        economy.lumber[0],
        keep_hp[0],
        keep_max[0],
        armies[0],
        built[0],
        upg(Team::Azure),
        data.upgrades.len(),
        ability(Team::Azure),
        data.factions[1].name,
        keep_hp[1],
        keep_max[1],
        armies[1],
        built[1],
        upg(Team::Crimson),
        data.upgrades.len(),
        state.elapsed,
    );
    let banner_line = match state.winner {
        Some(winner) => format!(
            "{} WINS!   (Press R to play again)",
            data.factions[winner.index()].name
        ),
        None => String::new(),
    };
    // Periodic state snapshot for diagnostic runs (`RUST_LOG=castle_fight=debug`).
    let bucket = (state.elapsed / 10.0) as u32;
    if bucket > *diag_tick {
        *diag_tick = bucket;
        debug!(
            "castle-fight state t={:.0}s: {} keep={:.0}/{:.0} army={} buildings={} upg={} gold={:.0} lumber={:.0} | {} keep={:.0}/{:.0} army={} buildings={} upg={} kills=[{},{}]",
            state.elapsed,
            data.factions[0].name,
            keep_hp[0],
            keep_max[0],
            armies[0],
            built[0],
            upg(Team::Azure),
            economy.gold[0],
            economy.lumber[0],
            data.factions[1].name,
            keep_hp[1],
            keep_max[1],
            armies[1],
            built[1],
            upg(Team::Crimson),
            state.kills[0],
            state.kills[1],
        );
    }

    for (mut text, is_top, is_banner) in &mut texts {
        if is_top && text.0 != line {
            text.0 = line.clone();
        } else if is_banner && text.0 != banner_line {
            text.0 = banner_line.clone();
        }
    }
}
