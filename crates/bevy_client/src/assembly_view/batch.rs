//! Mesh batching and colour helpers for chunk and building assemblies.
use super::*;
mod clip;

pub(in crate::assembly_view) type Tint = [f32; 4];

pub(in crate::assembly_view) fn color(rgb: [f32; 3], level: f32) -> Tint {
    let c = Color::srgb(rgb[0], rgb[1], rgb[2]).to_linear();
    [c.red * level, c.green * level, c.blue * level, 1.0]
}

pub(in crate::assembly_view) fn mix_color(a: [f32; 3], b: [f32; 3], weight: f32) -> Tint {
    let a = color(a, 1.0);
    let b = color(b, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight)
}

pub(in crate::assembly_view) fn unit(sample: u64) -> f32 {
    (sample & 255) as f32 / 255.0
}

pub(in crate::assembly_view) use worldgen::windows::facade_sample as visual_sample;

#[derive(Default)]
pub(in crate::assembly_view) struct Batch {
    pub(in crate::assembly_view) upper_drapes: Vec<super::upper_windows::StreetDrapes>,
    pub(in crate::assembly_view) facade_fittings: Vec<super::highstreet_facade::Mount>,
    pub(in crate::assembly_view) imported_fittings: Vec<ImportedFixture>,
    pub(in crate::assembly_view) diegetic_signs: Vec<super::signage::DiegeticSign>,
    pub(in crate::assembly_view) exterior_details: std::collections::BTreeMap<usize, Batch>,
    pub(in crate::assembly_view) surface_quads: Vec<(usize, Surface)>,
    pub(in crate::assembly_view) surface_projections:
        std::collections::BTreeMap<usize, super::surfaces::SurfaceProjection>,
    pub(in crate::assembly_view) positions: Vec<[f32; 3]>,
    pub(in crate::assembly_view) normals: Vec<[f32; 3]>,
    pub(in crate::assembly_view) colors: Vec<Tint>,
    pub(in crate::assembly_view) indices: Vec<u32>,
    pub(in crate::assembly_view) prebuilt: Option<(Mesh, Option<Aabb>)>,
    pub(in crate::assembly_view) prebuilt_surfaces:
        Option<Vec<(Option<Surface>, Mesh, Option<Aabb>)>>,
}

impl Batch {
    pub(super) fn grade(&mut self, surface: &TerrainSurface, first: usize) {
        for (position, normal) in self.positions[first..]
            .iter_mut()
            .zip(&mut self.normals[first..])
        {
            let [x, y, z] = *position;
            let height = super::terrain_surface_y(surface, x, z);
            let along_x = surface.height(x + 0.5, z) - surface.height(x - 0.5, z);
            let along_z = surface.height(x, z + 0.5) - surface.height(x, z - 0.5);
            *position = [x, y + height, z];
            if along_x != 0.0 || along_z != 0.0 {
                let [nx, ny, nz] = *normal;
                *normal = Vec3::new(nx - along_x * ny, ny, nz - along_z * ny)
                    .normalize_or_zero()
                    .to_array();
            }
        }
    }

    pub(super) fn ground_patch(&mut self, center: Vec3, tints: [Tint; 9]) {
        let i = self.positions.len() as u32;
        for z in [-0.5, 0.0, 0.5] {
            for x in [-0.5, 0.0, 0.5] {
                self.positions
                    .push((center + Vec3::new(x, 0.0, z)).to_array());
            }
        }
        self.normals.extend([[0.0, 1.0, 0.0]; 9]);
        self.colors.extend(tints);
        for cell in [i, i + 1, i + 3, i + 4] {
            self.indices
                .extend([cell, cell + 3, cell + 4, cell, cell + 4, cell + 1]);
        }
    }

    pub(super) fn face(&mut self, corners: [Vec3; 4], tint: Tint) {
        self.face_colors(corners, [tint; 4]);
    }

    pub(super) fn face_colors(&mut self, corners: [Vec3; 4], tints: [Tint; 4]) {
        let i = self.positions.len() as u32;
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero();
        self.positions.extend(corners.map(|p| p.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.colors.extend(tints);
        self.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    pub(super) fn triangle_fan_colors(&mut self, verts: &[(Vec3, Tint)], normal: Vec3) {
        if verts.len() < 3 {
            return;
        }
        let base = self.positions.len() as u32;
        let n = normal.to_array();
        for &(pos, tint) in verts {
            self.positions.push(pos.to_array());
            self.normals.push(n);
            self.colors.push(tint);
        }
        for k in 1..(verts.len() as u32 - 1) {
            self.indices.extend([base, base + k, base + k + 1]);
        }
    }

    pub(super) fn horizontal(&mut self, center: Vec3, size: Vec2, tint: Tint) {
        let x = size.x * 0.5;
        let z = size.y * 0.5;
        self.face(
            [
                center + Vec3::new(-x, 0.0, -z),
                center + Vec3::new(-x, 0.0, z),
                center + Vec3::new(x, 0.0, z),
                center + Vec3::new(x, 0.0, -z),
            ],
            tint,
        );
    }

    pub(super) fn box_at(&mut self, center: Vec3, size: Vec3, tint: Tint) {
        self.oriented_box(center, size, Quat::IDENTITY, tint);
    }

    pub(super) fn oriented_box(&mut self, center: Vec3, size: Vec3, rotate: Quat, tint: Tint) {
        let half = size * 0.5;
        let at = |x, y, z| center + rotate * (Vec3::new(x, y, z) * half);
        let lower = [
            at(-1.0, -1.0, -1.0),
            at(-1.0, -1.0, 1.0),
            at(1.0, -1.0, 1.0),
            at(1.0, -1.0, -1.0),
        ];
        let upper = lower.map(|p| p + rotate * Vec3::Y * size.y);
        self.prism(lower, upper, tint);
    }

    pub(super) fn tapered(&mut self, base: Vec3, size: Vec3, top_scale: f32, tint: Tint) {
        let x = 0.5 * size.x;
        let z = 0.5 * size.z;
        let ring = [
            Vec3::new(-x, 0.0, -z),
            Vec3::new(-x, 0.0, z),
            Vec3::new(x, 0.0, z),
            Vec3::new(x, 0.0, -z),
        ];
        self.prism(
            ring.map(|p| base + p),
            ring.map(|p| base + Vec3::Y * size.y + p * top_scale),
            tint,
        );
    }

    pub(super) fn prism(&mut self, lower: [Vec3; 4], upper: [Vec3; 4], tint: Tint) {
        self.face(upper, tint);
        self.face([lower[3], lower[2], lower[1], lower[0]], tint);
        for i in 0..4 {
            let next = (i + 1) % 4;
            self.face([lower[i], lower[next], upper[next], upper[i]], tint);
        }
    }

    pub(super) fn surface_box(&mut self, center: Vec3, size: Vec3, tint: Tint, surface: Surface) {
        self.surface_oriented_box(center, size, Quat::IDENTITY, tint, surface);
    }

    pub(super) fn surface_oriented_box(
        &mut self,
        center: Vec3,
        size: Vec3,
        rotate: Quat,
        tint: Tint,
        surface: Surface,
    ) {
        let half = size * 0.5;
        let at = |x, y, z| center + rotate * (Vec3::new(x, y, z) * half);
        let lower = [
            at(-1.0, -1.0, -1.0),
            at(-1.0, -1.0, 1.0),
            at(1.0, -1.0, 1.0),
            at(1.0, -1.0, -1.0),
        ];
        let upper = lower.map(|p| p + rotate * Vec3::Y * size.y);
        self.surface_prism(lower, upper, tint, surface);
    }

    pub(super) fn surface_prism(
        &mut self,
        lower: [Vec3; 4],
        upper: [Vec3; 4],
        tint: Tint,
        surface: Surface,
    ) {
        self.surface_face(upper, tint, surface);
        self.surface_face([lower[3], lower[2], lower[1], lower[0]], tint, surface);
        for i in 0..4 {
            let next = (i + 1) % 4;
            self.surface_face(
                [lower[i], lower[next], upper[next], upper[i]],
                tint,
                surface,
            );
        }
    }

    pub(super) fn has_geometry(&self) -> bool {
        !self.indices.is_empty()
            || self.prebuilt.is_some()
            || self
                .prebuilt_surfaces
                .as_ref()
                .is_some_and(|v| !v.is_empty())
    }

    pub(super) fn add_sign(&mut self, sign: super::signage::DiegeticSign) {
        self.diegetic_signs.push(sign);
    }

    pub(super) fn has_any_content(&self) -> bool {
        self.has_geometry()
            || !self.exterior_details.is_empty()
            || !self.upper_drapes.is_empty()
            || !self.facade_fittings.is_empty()
            || !self.imported_fittings.is_empty()
            || !self.diegetic_signs.is_empty()
            || self
                .prebuilt_surfaces
                .as_ref()
                .is_some_and(|s| !s.is_empty())
    }

    pub(super) fn bounds(&self) -> Option<Aabb> {
        if let Some((_, bounds)) = &self.prebuilt {
            *bounds
        } else {
            Aabb::enclosing(self.positions.iter().copied().map(Vec3::from_array))
        }
    }

    pub(super) fn prebuild(&mut self, live: bool, origin: Point) {
        if self.prebuilt.is_some() {
            return;
        }
        if live && !self.surface_quads.is_empty() {
            let surfaces = self.extract_surfaces().into_meshes(origin, true);
            self.prebuilt_surfaces = Some(surfaces);
        }
        if !self.indices.is_empty() {
            let bounds = Aabb::enclosing(self.positions.iter().copied().map(Vec3::from_array));
            let positions = std::mem::take(&mut self.positions);
            let normals = std::mem::take(&mut self.normals);
            let colors = std::mem::take(&mut self.colors);
            let indices = std::mem::take(&mut self.indices);
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
            mesh.insert_indices(Indices::U32(indices));
            self.prebuilt = Some((mesh, bounds));
        }
        for sub in self.exterior_details.values_mut() {
            sub.prebuild(live, Point::new(0, 0));
        }
    }

    pub(super) fn spawn(
        mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
    ) -> Option<Entity> {
        let details = std::mem::take(&mut self.exterior_details);
        let drapes = std::mem::take(&mut self.upper_drapes);
        let fittings = std::mem::take(&mut self.facade_fittings);
        let imports = std::mem::take(&mut self.imported_fittings);
        let signs = std::mem::take(&mut self.diegetic_signs);
        let prebuilt_surfaces = self.prebuilt_surfaces.take();
        let entity = if let Some((mesh, _)) = self.prebuilt.take() {
            commands
                .spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(assets.material.clone()),
                    ChildOf(parent),
                ))
                .id()
        } else if !self.indices.is_empty() {
            commands
                .spawn((
                    Mesh3d(meshes.add(self.into_mesh())),
                    MeshMaterial3d(assets.material.clone()),
                    ChildOf(parent),
                ))
                .id()
        } else if prebuilt_surfaces.is_some()
            || !details.is_empty()
            || !drapes.is_empty()
            || !fittings.is_empty()
            || !imports.is_empty()
            || !signs.is_empty()
        {
            commands
                .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(parent)))
                .id()
        } else {
            return None;
        };
        if let Some(prebuilt_surfaces) = prebuilt_surfaces {
            super::surfaces::spawn_prebuilt_meshes(
                prebuilt_surfaces,
                commands,
                meshes,
                assets,
                entity,
                |_, _, _| {},
            );
        }
        for drape in drapes {
            drape.spawn(commands, meshes, assets, entity);
        }
        for fitting in fittings {
            fitting.spawn(commands, assets, entity);
        }
        attach_imports(commands, entity, imports);
        for sign in signs {
            let tf = Transform::from_translation(sign.position).with_rotation(sign.rotation);
            commands.spawn((
                super::signage::PendingDiegeticSign(sign),
                tf,
                Visibility::Inherited,
                ChildOf(entity),
            ));
        }
        for (side, mut sub) in details {
            if !sub.has_any_content() {
                continue;
            }
            let (x, z) = SIDES[side];
            let group = commands
                .spawn((
                    ExteriorDetailFacing(Vec3::new(x as f32, 0., z as f32)),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(entity),
                ))
                .id();
            if let Some(prebuilt_surfaces) = sub.prebuilt_surfaces.take() {
                super::surfaces::spawn_prebuilt_meshes(
                    prebuilt_surfaces,
                    commands,
                    meshes,
                    assets,
                    group,
                    |_, _, _| {},
                );
            } else if assets.live.is_some() {
                // Joinery surfaces follow the same outward visibility as their hardware.
                sub.extract_surfaces().spawn(
                    commands,
                    meshes,
                    assets,
                    group,
                    Point::new(0, 0),
                    |_, _, _| {},
                );
            }
            sub.spawn(commands, meshes, assets, group);
        }
        Some(entity)
    }

    pub(super) fn into_mesh(mut self) -> Mesh {
        if let Some((mesh, _)) = self.prebuilt.take() {
            return mesh;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}
