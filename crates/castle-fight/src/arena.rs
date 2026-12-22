use benilla_assets::{AssetSet, M2Model, WorldAssets};
use bevy::prelude::*;

use crate::game::{MatchData, Team};

/// A known 1.12.1 M2 path used only to verify runtime `mpq://` resolution when data is present.
const SAMPLE_M2: &str = "World\\Azeroth\\Elwynn\\PassiveDoodads\\Campfire\\ElwynnCampfire.m2";

/// Ground texture selected for the arena (for diagnostics).
#[derive(Resource, Clone)]
pub struct GroundTextureDiag {
    pub requested_path: &'static str,
    pub handle: Option<Handle<Image>>,
    pub logged: bool,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup_arena.after(AssetSet::Open))
        .add_systems(Startup, probe_wow_model.after(AssetSet::Open))
        .add_systems(Update, (report_probe, diagnose_ground_texture));
}

pub fn setup_arena(
    mut commands: Commands,
    data: Res<MatchData>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    world_assets: Option<Res<WorldAssets>>,
) {
    // Daylight for the procedural placeholder materials. `benilla-world` lights its own shaders
    // from Light.dbc when a WoW install is present.
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(40.0, 90.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let ground_path: &'static str = "Tileset\\Elwynn\\ElwynnFlowerBase.blp";
    let ground_tex: Option<Handle<Image>> = if world_assets.is_some() {
        let h = asset_server.load(benilla_assets::texture_url(ground_path, (true, true)));
        info!("castle-fight[diag]: ground texture requested path='{ground_path}' url='{}'", benilla_assets::texture_url(ground_path, (true, true)));
        Some(h)
    } else {
        info!("castle-fight[diag]: no WorldAssets present, ground using procedural placeholder");
        None
    };
    commands.insert_resource(GroundTextureDiag {
        requested_path: ground_path,
        handle: ground_tex.clone(),
        logged: false,
    });

    // Large ground so camera zoom-out never reveals the void.
    let ground_mesh = Mesh::from(Plane3d::new(Vec3::Y, Vec2::new(260.0, 260.0)));
    log_mesh_uvs("ground_plane(260x260 half)", &ground_mesh);
    let ground = meshes.add(ground_mesh);
    let ground_base_color = if ground_tex.is_some() {
        Color::WHITE
    } else {
        Color::srgb(0.85, 0.95, 0.75)
    };
    let ground_mat = materials.add(StandardMaterial {
        base_color_texture: ground_tex.clone(),
        base_color: ground_base_color,
        perceptual_roughness: 1.0,
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(18.0)),
        ..default()
    });
    info!(
        "castle-fight[diag]: ground material base_color={:?} roughness=1.0 uv_scale=18.0 alpha_mode={:?} unlit=false textured={}",
        ground_base_color,
        AlphaMode::Opaque,
        ground_tex.is_some()
    );
    commands.spawn((
        Mesh3d(ground),
        MeshMaterial3d(ground_mat),
        Transform::from_xyz(0.0, -0.02, 0.0),
    ));

    // Arena playfield.
    let field_mesh = Mesh::from(Plane3d::new(
        Vec3::Y,
        Vec2::new(data.arena.half_width, data.arena.half_length),
    ));
    log_mesh_uvs("field_plane(arena half)", &field_mesh);
    let field = meshes.add(field_mesh);
    let field_base_color = if ground_tex.is_some() {
        Color::WHITE
    } else {
        Color::srgb(0.90, 1.0, 0.80)
    };
    let field_mat = materials.add(StandardMaterial {
        base_color_texture: ground_tex.clone(),
        base_color: field_base_color,
        perceptual_roughness: 1.0,
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(8.0)),
        ..default()
    });
    info!(
        "castle-fight[diag]: field material base_color={:?} roughness=1.0 uv_scale=8.0 alpha_mode={:?} unlit=false textured={}",
        field_base_color,
        AlphaMode::Opaque,
        ground_tex.is_some()
    );
    commands.spawn((
        Mesh3d(field),
        MeshMaterial3d(field_mat),
        Transform::from_translation(Vec3::ZERO),
    ));

    let lane = meshes.add(Mesh::from(Cuboid::new(
        6.0,
        0.08,
        data.arena.half_length * 2.0,
    )));
    let lane_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.44, 0.40, 0.32),
        perceptual_roughness: 1.0,
        ..default()
    });
    for &x in &data.arena.lanes {
        commands.spawn((
            Mesh3d(lane.clone()),
            MeshMaterial3d(lane_mat.clone()),
            Transform::from_xyz(x, 0.04, 0.0),
        ));
    }

    // Construction-zone pads, tinted by faction.
    let pad = meshes.add(Mesh::from(Cuboid::new(9.0, 0.12, 7.0)));
    for team in Team::ALL {
        let c = team.color(&data);
        let mat = materials.add(StandardMaterial {
            base_color: c,
            emissive: c.to_linear() * 0.12,
            ..default()
        });
        for &[x, z] in &data.factions[team.index()].build_slots {
            commands.spawn((
                Mesh3d(pad.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(x, 0.06, z),
            ));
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
            "castle-fight: M2 loaded � {} submeshes, {} sequences, {} joints",
            model.submeshes.len(),
            model.sequences.len(),
            model.skeleton.joints.len()
        );
    }
}
fn log_mesh_uvs(label: &str, mesh: &Mesh) {
    let Some(uvs) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        info!("castle-fight[diag]: mesh '{label}' has NO UV_0 attribute");
        return;
    };
    let vals: Vec<[f32; 2]> = match uvs {
        bevy::mesh::VertexAttributeValues::Float32x2(v) => v.clone(),
        _ => {
            info!("castle-fight[diag]: mesh '{label}' UV_0 has unexpected type");
            return;
        }
    };
    if vals.is_empty() {
        info!("castle-fight[diag]: mesh '{label}' UV_0 empty");
        return;
    }
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for uv in &vals {
        for i in 0..2 {
            min[i] = min[i].min(uv[i]);
            max[i] = max[i].max(uv[i]);
        }
    }
    info!(
        "castle-fight[diag]: mesh '{label}' uv_count={} uv_min=({:.4},{:.4}) uv_max=({:.4},{:.4}) first3={:?}",
        vals.len(),
        min[0], min[1], max[0], max[1],
        &vals[..vals.len().min(3)]
    );
}

fn diagnose_ground_texture(
    mut diag: Option<ResMut<GroundTextureDiag>>,
    images: Res<Assets<Image>>,
) {
    let Some(diag) = diag.as_mut() else { return; };
    if diag.logged {
        return;
    }
    let Some(handle) = diag.handle.clone() else {
        diag.logged = true;
        return;
    };
    let Some(image) = images.get(&handle) else {
        return;
    };
    diag.logged = true;
    let size = image.texture_descriptor.size;
    info!(
        "castle-fight[diag]: GROUND TEXTURE LOADED path='{}' size={}x{} format={:?} mip_levels={} data_len={:?} sampler={:?} asset_usage={:?}",
        diag.requested_path,
        size.width,
        size.height,
        image.texture_descriptor.format,
        image.texture_descriptor.mip_level_count,
        image.data.as_ref().map(|d| d.len()),
        image.sampler,
        image.asset_usage,
    );

    if let Some(data) = &image.data {
        if image.texture_descriptor.format == bevy::render::render_resource::TextureFormat::Rgba8Unorm
            || image.texture_descriptor.format == bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb
        {
            let path = std::env::temp_dir().join("castle-fight-ground.ppm");
            if write_ppm(&path, size.width, size.height, data).is_ok() {
                info!("castle-fight[diag]: ground texture dumped to {}", path.display());
            }
        } else {
            info!(
                "castle-fight[diag]: ground texture is GPU-compressed (format={:?}); skipping PPM dump (CPU data is raw BC blocks, not RGBA)",
                image.texture_descriptor.format
            );
        }
    } else {
        info!("castle-fight[diag]: ground texture has no CPU-side data (data=None), likely RenderAssetUsages::RENDER_WORLD only; cannot dump pixels");
    }
}

fn write_ppm(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{} {}\n255\n", width, height)?;
    let pixels = (width as usize) * (height as usize);
    for i in 0..pixels {
        let base = i * 4;
        if base + 2 < rgba.len() {
            f.write_all(&[rgba[base], rgba[base + 1], rgba[base + 2]])?;
        }
    }
    Ok(())
}
