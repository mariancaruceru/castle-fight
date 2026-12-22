//! Shared procedural visuals. One mesh and material handle per (unit/building type, team) is
//! created once and cloned onto entities, so hundreds of units add no per-entity asset cost.
//! When a WoW install supplies M2 models, Milestone 5 can swap these handles for M2 render forms.

use bevy::prelude::*;

use super::data::GameData;
use super::Team;

#[derive(Resource)]
pub struct VisualCache {
    /// Indexed `[unit_def][team.index()]`.
    pub units: Vec<[(Handle<Mesh>, Handle<StandardMaterial>); 2]>,
    /// Indexed `[building_def][team.index()]`.
    pub buildings: Vec<[(Handle<Mesh>, Handle<StandardMaterial>); 2]>,
    /// Semi-transparent scaffolding shown while a building is under construction.
    pub sites: Vec<[(Handle<Mesh>, Handle<StandardMaterial>); 2]>,
    pub projectile_mesh: Handle<Mesh>,
    pub projectile_materials: [Handle<StandardMaterial>; 2],
}

impl VisualCache {
    pub fn new(
        data: &GameData,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let team_colors: [Color; 2] = [0, 1].map(|i| {
            let c = data.factions[i].color;
            Color::srgb(c[0], c[1], c[2])
        });

        let units = data
            .units
            .iter()
            .map(|def| {
                let mesh = match def.shape.as_str() {
                    "cone" => Mesh::from(bevy::mesh::primitives::ConeMeshBuilder::new(
                        def.radius, def.height, 12,
                    )),
                    "box" => {
                        Mesh::from(Cuboid::new(def.radius * 2.0, def.height, def.radius * 2.0))
                    }
                    _ => Mesh::from(Capsule3d::new(
                        def.radius,
                        (def.height - 2.0 * def.radius).max(0.1),
                    )),
                };
                let mesh = meshes.add(mesh);
                std::array::from_fn(|t| {
                    let mat = materials.add(StandardMaterial {
                        base_color: team_colors[t],
                        emissive: team_colors[t].to_linear() * 0.22,
                        ..default()
                    });
                    (mesh.clone(), mat)
                })
            })
            .collect();

        let buildings = data
            .buildings
            .iter()
            .map(|def| {
                let mesh = meshes.add(Mesh::from(Cuboid::new(
                    def.size[0],
                    def.size[1],
                    def.size[2],
                )));
                std::array::from_fn(|t| {
                    let mat = materials.add(StandardMaterial {
                        base_color: team_colors[t],
                        emissive: team_colors[t].to_linear() * 0.12,
                        ..default()
                    });
                    (mesh.clone(), mat)
                })
            })
            .collect();

        let sites = data
            .buildings
            .iter()
            .map(|def| {
                let mesh = meshes.add(Mesh::from(Cuboid::new(
                    def.size[0] * 0.8,
                    def.size[1] * 0.35,
                    def.size[2] * 0.8,
                )));
                std::array::from_fn(|t| {
                    let c = data.factions[t].color;
                    let mat = materials.add(StandardMaterial {
                        base_color: Color::srgba(c[0], c[1], c[2], 0.35),
                        alpha_mode: AlphaMode::Blend,
                        ..default()
                    });
                    (mesh.clone(), mat)
                })
            })
            .collect();

        let projectile_mesh = meshes.add(Mesh::from(Sphere::new(0.35)));
        let projectile_materials = team_colors.map(|c| {
            materials.add(StandardMaterial {
                base_color: c,
                emissive: c.to_linear() * 1.5,
                ..default()
            })
        });

        Self {
            units,
            buildings,
            sites,
            projectile_mesh,
            projectile_materials,
        }
    }

    pub fn unit(&self, def: u16, team: Team) -> &(Handle<Mesh>, Handle<StandardMaterial>) {
        &self.units[def as usize][team.index()]
    }

    pub fn building(&self, def: u16, team: Team) -> &(Handle<Mesh>, Handle<StandardMaterial>) {
        &self.buildings[def as usize][team.index()]
    }

    pub fn site(&self, def: u16, team: Team) -> &(Handle<Mesh>, Handle<StandardMaterial>) {
        &self.sites[def as usize][team.index()]
    }
}
