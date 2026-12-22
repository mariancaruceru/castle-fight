//! Castle Fight — 3D strategy game on Bevy, using user-supplied WoW 1.12.1 assets at runtime
//! with original procedural placeholders when no client install is configured.

mod arena;
mod camera;
mod game;
mod hud;

use benilla_world::schedule::WorldLive;
use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use clap::Parser;

use camera::{drive_camera, spawn_camera, CameraConfig};

/// Where the game looks for the player's WoW 1.12.1 `Data` folder at runtime.
#[derive(Parser, Debug)]
#[command(
    name = "castle-fight",
    about = "3D Castle Fight-inspired strategy game"
)]
struct Args {
    /// Path to a WoW 1.12.1 client's `Data` directory (overrides `$WOW_DATA`).
    #[arg(long)]
    data: Option<String>,
    /// Force placeholder mode even if a WoW install is discoverable.
    #[arg(long, conflicts_with = "data")]
    no_data: bool,
}

fn screenshot_and_exit(
    time: Res<Time>,
    mut commands: Commands,
    mut fired_at: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(path) = std::env::var("CASTLE_FIGHT_SCREENSHOT") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let at = std::env::var("CASTLE_FIGHT_SHOT_AT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12.0);
    match *fired_at {
        None if time.elapsed_secs() >= at => {
            info!("castle-fight: writing screenshot to {path}");
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path));
            *fired_at = Some(time.elapsed_secs());
        }
        Some(t) if time.elapsed_secs() >= t + 2.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

fn main() {
    let args = Args::parse();
    // `benilla-formats` and `benilla-world` both read `$WOW_DATA` uncached. Setting it here makes
    // a CLI override apply to the whole app, including the world renderer's asset startup.
    if args.no_data {
        std::env::set_var("WOW_DATA", "");
    } else if let Some(dir) = &args.data {
        let path = std::path::PathBuf::from(dir);
        if !path.is_dir() {
            eprintln!(
                "castle-fight: --data is not a directory: {}",
                path.display()
            );
            std::process::exit(2);
        }
        std::env::set_var("WOW_DATA", &path);
    }

    let resolved = benilla_formats::wow_data();
    let searched = benilla_formats::candidates();
    match &resolved {
        Some(dir) => println!("castle-fight: using WoW data at {}", dir.display()),
        None => eprintln!(
            "castle-fight: no WoW install found — running with procedural placeholders (looked in {:?})",
            searched
        ),
    }

    let mut app = App::new();
    app.insert_resource(CameraConfig::default())
        .insert_resource(WorldLive(true))
        .insert_resource(bevy::transform::systems::StaticTransformOptimizations::enabled());

    // `mpq://` source must be registered before `AssetPlugin` (inside `DefaultPlugins`) builds.
    if let Some(data_dir) = resolved {
        if let Err(e) = benilla_assets::register_mpq_source(&mut app, &data_dir) {
            eprintln!("castle-fight: mpq:// source unavailable ({e:#}); using placeholders");
        }
    }

    app.insert_resource(ClearColor(Color::srgb(0.45, 0.68, 0.95)))
        .add_plugins(benilla_world::boot::tuned_default_plugins(Window {
            title: "Castle Fight".into(),
            resolution: UVec2::new(1280, 720).into(),
            ..default()
        }))
        // Minimal world-engine subset: MPQ asset opening + schedule sets. We intentionally skip
        // terrain/WDL/sky streaming so the match arena stays clean (no WoW world leaking into view).
        .add_plugins(benilla_world::schedule::SchedulePlugin)
        .add_plugins(MaterialPlugin::<benilla_assets::materials::WowModelMaterial>::default())
        .add_systems(
            Startup,
            (
                open_world_assets.in_set(benilla_assets::AssetSet::Open),
                spawn_camera.after(benilla_assets::AssetSet::Open),
            ),
        )
        .add_systems(
            Update,
            drive_camera.in_set(benilla_world::schedule::WorldStage::Input),
        )
        .add_systems(Update, screenshot_and_exit)
        .add_plugins((arena::plugin, game::plugin, hud::plugin));

    // Asset loaders go into the live `AssetServer`, so they register after `AssetPlugin`.
    benilla_assets::register_asset_loaders(&mut app);

    app.run();
}

/// Open the local WoW MPQ chain (if configured) so `mpq://` assets can load.
/// Kept local to avoid pulling benilla-world's full terrain/art-scope systems.
fn open_world_assets(mut commands: Commands, device: Res<bevy::render::renderer::RenderDevice>) {
    let Some(data) = benilla_formats::wow_data() else {
        return;
    };
    // Must match the wow_model shader's @storage light buffer layout/usage.
    let shared_light = benilla_world::lighting::new_shared_light_buffer(&device);
    let light_buf = shared_light.0.clone();
    match benilla_formats::open_chain(&data) {
        Ok(chain) => {
            commands.insert_resource(benilla_assets::WorldAssets::open(chain, light_buf));
        }
        Err(e) => eprintln!("castle-fight: failed to open client data: {e:#}"),
    }
}
