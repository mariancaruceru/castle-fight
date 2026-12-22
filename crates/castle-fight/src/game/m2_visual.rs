use benilla_assets::materials::{WowModelExt, WowModelMaterial};
use benilla_assets::{m2_url, submesh_to_static_mesh, wmo_url, M2Model, WmoModel, WorldAssets};
use benilla_formats::ModelBlend;
use bevy::prelude::*;

use super::{Building, GameEntity, MatchData, Team, Unit};

/// A WoW model visual (M2 or WMO) being loaded from user-supplied MPQs.
#[derive(Component)]
pub struct ModelVisual {
    pub handle: ModelHandle,
    pub source_path: String,
    pub spawned: bool,
}

#[derive(Clone)]
pub enum ModelHandle {
    M2(Handle<M2Model>),
    Wmo(Handle<WmoModel>),
}

#[derive(Component)]
pub struct ModelChild;

type UnvisualizedBuildings<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Team, &'static Building),
    (Without<ModelVisual>, Without<Unit>),
>;
type PendingVisual<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static mut ModelVisual,
        Option<&'static Unit>,
        Option<&'static Building>,
    ),
>;

fn model_handle_for(path: &str, server: &AssetServer) -> ModelHandle {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".wmo") {
        ModelHandle::Wmo(server.load(wmo_url(path)))
    } else {
        ModelHandle::M2(server.load(m2_url(path)))
    }
}

fn pick_model_path<'a>(
    m2_paths: &'a Option<Vec<Option<String>>>,
    m2_path: &'a Option<String>,
    team: Team,
) -> Option<&'a str> {
    if let Some(v) = m2_paths.as_ref() {
        if let Some(Some(p)) = v.get(team.index()) {
            return Some(p.as_str());
        }
    }
    m2_path.as_deref()
}

/// Start loading WoW models for entities whose data def specifies an `m2_path`/`m2_paths`.
pub fn attach_model_visuals(
    mut commands: Commands,
    assets: Option<Res<WorldAssets>>,
    server: Res<AssetServer>,
    data: Res<MatchData>,
    units: Query<(Entity, &Team, &Unit), Without<ModelVisual>>,
    buildings: UnvisualizedBuildings,
) {
    if assets.is_none() {
        return;
    }
    for (entity, &team, unit) in &units {
        let def = &data.units[unit.def as usize];
        let Some(path) = pick_model_path(&def.m2_paths, &def.m2_path, team) else {
            continue;
        };
        commands.entity(entity).insert(ModelVisual {
            handle: model_handle_for(path, &server),
            source_path: path.to_string(),
            spawned: false,
        });
    }
    for (entity, &team, building) in &buildings {
        let def = &data.buildings[building.def as usize];
        let Some(path) = pick_model_path(&def.m2_paths, &def.m2_path, team) else {
            continue;
        };
        commands.entity(entity).insert(ModelVisual {
            handle: model_handle_for(path, &server),
            source_path: path.to_string(),
            spawned: false,
        });
    }
}

fn resolve_skin_fallback(
    sub: &benilla_assets::ModelSubmesh,
    source_path: &str,
    world: &WorldAssets,
    server: &AssetServer,
) -> Option<Handle<Image>> {
    if sub.texture.is_some() {
        return sub.texture.clone();
    }
    let slot = sub.skin_slot?;
    let norm = source_path.replace('/', "\\");
    let (dir, stem) = norm
        .rsplit_once('\\')
        .map(|(d, f)| {
            (
                d.to_string(),
                f.rsplit_once('.')
                    .map(|(s, _)| s.to_string())
                    .unwrap_or_else(|| f.to_string()),
            )
        })
        .unwrap_or_else(|| ("".into(), norm.clone()));
    let candidates = [
        format!("{dir}\\{stem}Skin00_0{slot}.blp"),
        format!("{dir}\\{stem}Skin00_00.blp"),
        format!("{dir}\\{stem}SkinNormal.blp"),
        format!("{dir}\\{stem}Skin.blp"),
        format!("{dir}\\{stem}00.blp"),
        format!("{dir}\\{stem}.blp"),
    ];
    for c in &candidates {
        let norm = c.replace('/', "\\");
        let lower = norm.to_ascii_lowercase();
        if world.read_file_or_loose(&norm).is_some() || world.read_file_or_loose(&lower).is_some() {
            return Some(server.load(benilla_assets::texture_url(
                c,
                (sub.geometry.wrap_x, sub.geometry.wrap_y),
            )));
        }
    }
    // Best-effort: load the most common convention even if the existence check missed.
    let fallback = format!("{dir}\\{stem}.blp");
    Some(server.load(benilla_assets::texture_url(
        &fallback,
        (sub.geometry.wrap_x, sub.geometry.wrap_y),
    )))
}

fn submesh_material(
    sub: &benilla_assets::ModelSubmesh,
    _team_color: Color,
    materials: &mut Assets<WowModelMaterial>,
    texture: Option<Handle<Image>>,
    is_wmo: bool,
    shared_light: &bevy::render::render_resource::Buffer,
) -> Handle<WowModelMaterial> {
    let alpha_mode = match sub.blend {
        ModelBlend::Opaque => AlphaMode::Opaque,
        ModelBlend::AlphaTest => AlphaMode::Mask(benilla_assets::materials::VANILLA_ALPHA_KEY_REF),
        ModelBlend::Blend | ModelBlend::Mod | ModelBlend::Mod2x => AlphaMode::Blend,
    };
    let cull_mode = if sub.two_sided {
        None
    } else {
        Some(bevy::render::render_resource::Face::Back)
    };
    // Preserve WMO batch/lighting hints where available.
    // This app does not populate the benilla-world scene lighting buffer, so force fullbright
    // to avoid zero-light (black) renders while keeping the WoW texture/material path.
    let model_flags = Vec4::new(
        if is_wmo { 1.0 } else { 0.0 },
        0.0,
        if sub.interior { 1.0 } else { 0.0 },
        1.0,
    );
    let wmo_batch = sub.wmo_batch.map(|b| b as u8 as f32).unwrap_or(0.0);
    info!(
        "castle-fight[diag]:   material tex_present={} base_color=WHITE alpha_mode={:?} unlit/emissive={} double_sided={} cull_mode={:?} is_wmo={} interior={} wmo_batch={} wrap=({},{})",
        texture.is_some(),
        alpha_mode,
        sub.emissive,
        sub.two_sided,
        cull_mode,
        is_wmo,
        sub.interior,
        wmo_batch,
        sub.geometry.wrap_x,
        sub.geometry.wrap_y,
    );
    materials.add(WowModelMaterial {
        base: StandardMaterial {
            base_color_texture: texture,
            base_color: Color::WHITE,
            alpha_mode,
            double_sided: sub.two_sided,
            cull_mode,
            ..default()
        },
        extension: WowModelExt {
            clutter_fade: Vec4::ZERO,
            model_flags,
            sun_scale: Vec4::new(1.0, wmo_batch, 0.0, 0.0),
            tint: Vec4::ONE,
            sidn: Vec4::ZERO,
            anim_slots: Vec4::ZERO,
            light_buf: shared_light.clone(),
        },
    })
}

fn spawn_submeshes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<WowModelMaterial>,
    world: &WorldAssets,
    server: &AssetServer,
    entity: Entity,
    source_path: &str,
    submeshes: &[benilla_assets::ModelSubmesh],
    team_color: Color,
    target_height: f32,
    label: &str,
    is_wmo: bool,
) {
    // Hide placeholder primitive but keep entity (and children) visible.
    commands
        .entity(entity)
        .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();

    // Approximate model height from bounds.
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    let mut total_verts: usize = 0;
    let mut total_tris: usize = 0;
    for sub in submeshes {
        let n = sub.geometry.positions.len();
        total_verts += n;
        total_tris += sub.geometry.indices.len() / 3;
        for p in &sub.geometry.positions {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
            min_z = min_z.min(p[2]);
            max_z = max_z.max(p[2]);
        }
    }
    let model_h = (max_y - min_y).abs().max(0.001);
    let scale = (target_height / model_h).clamp(0.005, 20.0);
    let extent = Vec3::new(max_x - min_x, max_y - min_y, max_z - min_z);

    let mut spawned = 0usize;
    let mut textured = 0usize;
    let mut empty = 0usize;
    for (sub_idx, sub) in submeshes.iter().enumerate() {
        if sub.geometry.positions.is_empty() {
            empty += 1;
            info!(
                "castle-fight[diag]: {label} submesh#{sub_idx} EMPTY source='{}' tex={:?}",
                source_path, sub.geometry.texture
            );
            continue;
        }
        let tex = resolve_skin_fallback(sub, source_path, world, server);
        let has_tex = tex.is_some();
        if has_tex {
            textured += 1;
        }

        // UV range
        let mut uv_min = [f32::INFINITY; 2];
        let mut uv_max = [f32::NEG_INFINITY; 2];
        for uv in &sub.geometry.uvs {
            uv_min[0] = uv_min[0].min(uv[0]);
            uv_min[1] = uv_min[1].min(uv[1]);
            uv_max[0] = uv_max[0].max(uv[0]);
            uv_max[1] = uv_max[1].max(uv[1]);
        }
        let has_normals = sub.geometry.normals.len() == sub.geometry.positions.len();
        let has_vcolors = sub.geometry.vertex_colors.len() == sub.geometry.positions.len();
        let orig_tex = sub.geometry.texture.clone().unwrap_or_else(|| "<none>".to_string());
        let resolved_url = sub
            .geometry
            .texture
            .as_deref()
            .map(|t| format!("mpq://{}", t.replace('\\', "/").to_ascii_lowercase()))
            .unwrap_or_else(|| "<none>".to_string());

        info!(
            "castle-fight[diag]: {label} submesh#{sub_idx} source='{}' orig_tex='{}' resolved='{}' has_tex_handle={} skin_slot={:?} verts={} tris={} uv_min=({:.3},{:.3}) uv_max=({:.3},{:.3}) has_normals={} has_vcolors={} blend={:?} two_sided={} interior={} emissive={} wrap=({},{}) alpha_anim={} uv_anim={} rgb_anim={} wmo_batch={:?}",
            source_path,
            orig_tex,
            resolved_url,
            has_tex,
            sub.skin_slot,
            sub.geometry.positions.len(),
            sub.geometry.indices.len() / 3,
            uv_min[0], uv_min[1], uv_max[0], uv_max[1],
            has_normals,
            has_vcolors,
            sub.blend,
            sub.two_sided,
            sub.interior,
            sub.emissive,
            sub.geometry.wrap_x,
            sub.geometry.wrap_y,
            sub.alpha_anim.is_some(),
            sub.uv_anim.is_some(),
            sub.rgb_anim.is_some(),
            sub.wmo_batch,
        );

        let mesh = meshes.add(submesh_to_static_mesh(&sub.geometry));
        let mat = submesh_material(sub, team_color, materials, tex, is_wmo, &world.shared_light);
        let child = commands
            .spawn((
                GameEntity,
                ModelChild,
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_scale(Vec3::splat(scale)),
            ))
            .id();
        commands.entity(entity).add_child(child);
        spawned += 1;
    }

    info!(
        "castle-fight: {label} visual attached source='{}' ({} submeshes spawned, {} textured, {} empty, {} verts, {} tris, bounds {:.2}x{:.2}x{:.2}, scale {:.4})",
        source_path, spawned, textured, empty, total_verts, total_tris, extent.x, extent.y, extent.z, scale
    );
}

/// When a requested model is loaded, spawn its static submeshes as children and hide the placeholder.
pub fn spawn_loaded_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WowModelMaterial>>,
    world: Option<Res<WorldAssets>>,
    server: Res<AssetServer>,
    m2_models: Res<Assets<M2Model>>,
    wmo_models: Res<Assets<WmoModel>>,
    data: Res<MatchData>,
    mut q: PendingVisual,
) {
    let Some(world) = world else {
        return;
    };
    for (entity, &team, mut vis, unit, building) in &mut q {
        if vis.spawned {
            continue;
        }
        let team_color = team.color(&data);
        let target_height = if let Some(u) = unit {
            data.units[u.def as usize].height
        } else if let Some(b) = building {
            data.buildings[b.def as usize].size[1]
        } else {
            2.0
        };
        match &vis.handle {
            ModelHandle::M2(h) => {
                let Some(model) = m2_models.get(h) else {
                    continue;
                };
                vis.spawned = true;
                spawn_submeshes(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &world,
                    &server,
                    entity,
                    &vis.source_path,
                    &model.submeshes,
                    team_color,
                    target_height,
                    "M2",
                    false,
                );
            }
            ModelHandle::Wmo(h) => {
                let Some(model) = wmo_models.get(h) else {
                    continue;
                };
                vis.spawned = true;
                spawn_submeshes(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &world,
                    &server,
                    entity,
                    &vis.source_path,
                    &model.submeshes,
                    team_color,
                    target_height,
                    "WMO",
                    true,
                );
            }
        }
    }
}
