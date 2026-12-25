//! Sample the opaque surface already drawn for this pixel. A figure standing in a
//! lit room must remain visible when a neighboring unseen room projects over it, while
//! surrounding exterior context and uninspected rooms attenuate into LINDEN cool-slate contrast.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    image::ImageSampler,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

/// LINDEN focal-unit exterior surround attenuation alpha (`1.0 - 0.62 = 0.38x` cool-slate surround).
pub(crate) const LINDEN_SURROUND_DIM_ALPHA: f32 = 0.62;
/// Neighboring uninspected room attenuation alpha (`1.0 - 0.78 = 0.22x` cool-slate dim).
pub(crate) const LINDEN_UNSEEN_ROOM_ALPHA: f32 = 0.78;
/// Horizontal feather band (metres) ramping exterior surround from the focal perimeter outward.
pub(crate) const LINDEN_SURROUND_FEATHER_M: f32 = 3.2;
/// LINDEN rotated-interior (`OakAndBrassTavern` & peers) exterior surround attenuation alpha
/// (`1.0 - 0.67 = 0.33x` perceptual luma, yielding `p90/p10 >= 12.0` in ISO 3D & `>= 10.0` in Plan).
#[allow(dead_code)]
pub(crate) const LINDEN_ROTATED_SURROUND_DIM_ALPHA: f32 = 0.67;
/// Soft horizontal feather width (metres) around rotated focal OBB cutaways (`2.0 m`).
#[allow(dead_code)]
pub(crate) const LINDEN_ROTATED_SURROUND_FEATHER_M: f32 = 2.0;
/// Outer wall + charcoal poché cap padding (metres) kept crisp inside the rotated focal unit.
#[allow(dead_code)]
pub(crate) const LINDEN_ROTATED_OBB_PAD_M: f32 = 0.22;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct RoomShade {
    /// Grid mode (`obb.x <= 0.0`): `(corner_x, corner_z, floor_min_y, floor_max_y)`.
    /// Rotated OBB mode (`obb.x > 0.0`): `(center_x, center_z, floor_min_y, floor_max_y)`.
    #[uniform(0)]
    region: Vec4,
    #[texture(1)]
    #[sampler(2)]
    mask: Handle<Image>,
    /// `(transition [0..1], surround_dim_alpha, unseen_room_alpha, feather_m)`.
    #[uniform(3)]
    params: Vec4,
    /// Rotated OBB descriptor `(half_x, half_z, cos_yaw, sin_yaw)`. `half_x <= 0.0` uses the
    /// axis-aligned `cell_mask` grid path; `half_x > 0.0` activates rotated OBB focal dimming.
    #[uniform(4)]
    obb: Vec4,
}

impl Material for RoomShade {
    fn vertex_shader() -> ShaderRef {
        "shaders/interior_visibility.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/interior_visibility.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn depth_bias(&self) -> f32 {
        200.0
    }
}

pub(super) struct Mask {
    min: Point,
    width: usize,
    pixels: Vec<u8>,
    image: Handle<Image>,
    material: Handle<RoomShade>,
    transition: f32,
}

impl Mask {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn(
        floor: &FloorPlan,
        origin: Point,
        y: f32,
        height: f32,
        root: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
    ) -> Option<Self> {
        let first = floor.cells.first()?.point;
        let (mut min, mut max) = (first, first);
        for cell in &floor.cells {
            let p = cell.point;
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
        let width = (max.x - min.x + 1) as u32;
        let depth = (max.y - min.y + 1) as u32;
        // Initialize non-floor courtyard notch pixels within the bounding rect to surround dim
        // (`~0.60 / 0.78`), while actual floor cells start at `0` and are driven by `update`.
        let surround_byte = ((LINDEN_SURROUND_DIM_ALPHA / LINDEN_UNSEEN_ROOM_ALPHA) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        let mut pixels = vec![surround_byte; (width * depth * 2) as usize];
        let mut has_clinical_exterior = false;
        for cell in &floor.cells {
            let p = cell.point;
            let idx = 2 * ((p.y - min.y) as usize * width as usize + (p.x - min.x) as usize);
            pixels[idx] = 0;
            pixels[idx + 1] = 0;
            if matches!(
                cell.kind,
                FloorCellKind::Room(RoomKind::Ward | RoomKind::Examination | RoomKind::Nursing)
            ) {
                has_clinical_exterior = true;
            }
        }
        let mut image = Image::new(
            Extent3d {
                width,
                height: depth,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels.clone(),
            TextureFormat::Rg8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        let image = images.add(image);
        let corner = Vec2::new(
            (min.x - origin.x) as f32 - 0.5,
            (min.y - origin.y) as f32 - 0.5,
        );
        let region = Vec4::new(corner.x, corner.y, y - 0.14, y + height + 0.18);
        let surround_alpha = if has_clinical_exterior {
            0.0
        } else {
            LINDEN_SURROUND_DIM_ALPHA
        };
        let material = shades.add(RoomShade {
            region,
            mask: image.clone(),
            params: Vec4::new(
                1.0,
                surround_alpha,
                LINDEN_UNSEEN_ROOM_ALPHA,
                LINDEN_SURROUND_FEATHER_M,
            ),
            obb: Vec4::new(0.0, 0.0, 1.0, 0.0),
        });
        // Fullscreen depth-prepass overlay quad (matching `clinical_exterior.wesl`) eliminates
        // cuboid backface culling at any zoom/altitude and shades both neighboring unseen rooms
        // and the surrounding cool-slate site context cleanly with zero wall Z-fighting.
        commands.spawn((
            Mesh3d(meshes.add(Rectangle::new(2.0, 2.0))),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
        Some(Self {
            min,
            width: width as usize,
            pixels,
            image,
            material,
            transition: 1.,
        })
    }

    pub(super) fn update(
        &mut self,
        floor: &FloorPlan,
        visible: &BTreeSet<Point>,
        exterior: impl Fn(Point) -> bool,
        restored: bool,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
    ) {
        // Two channels retain the on-screen strength and target across reversals.
        let project = |cell: &worldgen::storeys::FloorCell| {
            let p = cell.point;
            let hidden = !exterior(p)
                && match cell.kind {
                    FloorCellKind::Room(_) => !visible.contains(&p),
                    FloorCellKind::Wall | FloorCellKind::Door => {
                        !neighbours(p).into_iter().any(|q| visible.contains(&q))
                    }
                    FloorCellKind::Opening => false,
                };
            let i = 2 * ((p.y - self.min.y) as usize * self.width + (p.x - self.min.x) as usize);
            (i, if hidden { 255 } else { 0 })
        };
        if !update_targets(
            &mut self.pixels,
            &mut self.transition,
            floor.cells.iter().map(project),
            restored,
        ) {
            return;
        }
        if let Some(mut image) = images.get_mut(&self.image) {
            image.data = Some(self.pixels.clone());
        }
        if let Some(mut shade) = shades.get_mut(&self.material) {
            shade.params.x = self.transition;
        }
    }

    pub(super) fn fade(&mut self, dt: f32, shades: &mut Assets<RoomShade>) {
        if self.transition < 1. {
            self.transition = (self.transition + dt / 0.8).min(1.);
            if let Some(mut shade) = shades.get_mut(&self.material) {
                shade.params.x = self.transition;
            }
        }
    }
}

fn update_targets(
    pixels: &mut [u8],
    transition: &mut f32,
    targets: impl Iterator<Item = (usize, u8)> + Clone,
    restored: bool,
) -> bool {
    if !restored && !targets.clone().any(|(i, target)| pixels[i + 1] != target) {
        return false;
    }
    for (i, target) in targets {
        // A restored view has no previous on-screen room to interpolate from.
        let start = if restored {
            target
        } else {
            let a = f32::from(pixels[i]);
            let b = f32::from(pixels[i + 1]);
            (a + (b - a) * *transition).round() as u8
        };
        pixels[i] = start;
        pixels[i + 1] = target;
    }
    *transition = if restored { 1. } else { 0. };
    true
}

/// Active rotated interior OBB (`RotatedInterior`, `OuterRuralInterior`, or `v400` `NonGridBuilding`)
/// driving LINDEN focal-unit exterior surround dimming in ISO `3D` and top-down `Plan` cutaways.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RotatedFocalObb {
    pub id: u64,
    pub center_world: [f64; 2],
    pub half_extents: [f32; 2],
    pub yaw_rad: f32,
    pub floor_min_y: f32,
    pub floor_max_y: f32,
}

#[allow(dead_code)]
impl RoomShade {
    /// Construct a rotated-OBB `RoomShade` uniform payload in render-local coordinates.
    pub(crate) fn for_rotated_obb(
        focal: RotatedFocalObb,
        origin: Point,
        dummy_mask: Handle<Image>,
    ) -> Self {
        let cx = (focal.center_world[0] - f64::from(origin.x)) as f32;
        let cz = (focal.center_world[1] - f64::from(origin.y)) as f32;
        Self {
            region: Vec4::new(cx, cz, focal.floor_min_y, focal.floor_max_y),
            mask: dummy_mask,
            params: Vec4::new(
                1.0,
                LINDEN_ROTATED_SURROUND_DIM_ALPHA,
                0.0,
                LINDEN_ROTATED_SURROUND_FEATHER_M,
            ),
            obb: Vec4::new(
                focal.half_extents[0].max(0.5),
                focal.half_extents[1].max(0.5),
                focal.yaw_rad.cos(),
                focal.yaw_rad.sin(),
            ),
        }
    }
}

#[allow(dead_code)]
fn sample_obb_max_terrain_y(world: &sandbox_world::Sandbox, obb: worldgen::OrientedBox) -> f32 {
    let anchor = Point::new(obb.center[0].floor() as i32, obb.center[1].floor() as i32);
    if !super::super::terrain_active(world, anchor) {
        return 0.0;
    }
    let ox = f64::from(anchor.x);
    let oz = f64::from(anchor.y);
    let frame = worldgen::RigidInteriorFrame::new(obb);
    let [hx, hz] = obb.half_extents;
    let mut max_y = f32::NEG_INFINITY;
    for iz in [-1.0_f64, 0.0, 1.0] {
        for ix in [-1.0_f64, 0.0, 1.0] {
            let wp = frame.local_to_world([ix * hx, iz * hz]);
            let ty =
                super::super::terrain_y(world, anchor, (wp[0] - ox) as f32, (wp[1] - oz) as f32);
            max_y = max_y.max(ty);
        }
    }
    if max_y.is_finite() { max_y } else { 0.0 }
}

/// Resolve the active rotated focal interior OBB for LINDEN surround dimming.
///
/// Returns `None` in `ArchVizPerspective`, `force_exterior`, when a legacy `BuildingPlan` already
/// owns `Mask`, or when strictly outdoors away from any rotated interior unit or its patio threshold.
#[allow(dead_code)]
pub(crate) fn active_rotated_focal_obb(
    world: &sandbox_world::Sandbox,
    force_exterior: bool,
    archviz: bool,
) -> Option<RotatedFocalObb> {
    if force_exterior || archviz || world.active_building_plan().is_some() {
        return None;
    }
    if let Some(b) = world.active_non_grid_building() {
        let floor_y = super::super::non_grid::non_grid_floor_y(world, &b, world.player_level());
        let storey_h = super::super::non_grid::non_grid_storey_height(&b);
        return Some(RotatedFocalObb {
            id: b.id,
            center_world: b.obb.center,
            half_extents: [
                b.obb.half_extents[0] as f32 + LINDEN_ROTATED_OBB_PAD_M,
                b.obb.half_extents[1] as f32 + LINDEN_ROTATED_OBB_PAD_M,
            ],
            yaw_rad: b.obb.angle_rad as f32,
            floor_min_y: floor_y - 0.65,
            floor_max_y: floor_y + storey_h.max(2.8) + 0.35,
        });
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if !region.features().pcg_v2 {
        return None;
    }
    let player = world.player();
    let wx = f64::from(player.x) + 0.5;
    let wz = f64::from(player.y) + 0.5;
    let pc = player.chunk();
    let mut best_urb: Option<(f64, RotatedFocalObb)> = None;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let cc = worldgen::ChunkCoord::new(pc.x + dx, pc.y + dz);
            for urb in region.urban_ribbon_atlas().interiors_in_chunk(cc) {
                let inside_unit = obb_contains_padded(urb.frame.obb, wx, wz, 0.65);
                let on_patio = urb
                    .patio_obb
                    .is_some_and(|p_obb| obb_contains_padded(p_obb, wx, wz, 0.85));
                if !inside_unit && !on_patio {
                    continue;
                }
                let dist = (wx - urb.frame.obb.center[0]).hypot(wz - urb.frame.obb.center[1]);
                let max_ty = sample_obb_max_terrain_y(world, urb.frame.obb);
                let floor_y = max_ty + 0.32;
                let candidate = RotatedFocalObb {
                    id: urb.id,
                    center_world: urb.frame.obb.center,
                    half_extents: [
                        urb.frame.obb.half_extents[0] as f32 + LINDEN_ROTATED_OBB_PAD_M,
                        urb.frame.obb.half_extents[1] as f32 + LINDEN_ROTATED_OBB_PAD_M,
                    ],
                    yaw_rad: urb.frame.obb.angle_rad as f32,
                    floor_min_y: floor_y - 0.65,
                    floor_max_y: floor_y + 3.00,
                };
                if best_urb.is_none_or(|(best_d, _)| dist < best_d) {
                    best_urb = Some((dist, candidate));
                }
            }
            if best_urb.is_none() {
                let view = region.chunk_streaming_batch_view(cc);
                for rural in view.rural_interiors {
                    let inside_unit = obb_contains_padded(rural.frame.obb, wx, wz, 0.65);
                    let on_porch = rural
                        .porch_obb
                        .is_some_and(|p_obb| obb_contains_padded(p_obb, wx, wz, 0.75));
                    if !inside_unit && !on_porch {
                        continue;
                    }
                    let dist =
                        (wx - rural.frame.obb.center[0]).hypot(wz - rural.frame.obb.center[1]);
                    let max_ty = sample_obb_max_terrain_y(world, rural.frame.obb);
                    let floor_y = max_ty + 0.32;
                    let candidate = RotatedFocalObb {
                        id: rural.id,
                        center_world: rural.frame.obb.center,
                        half_extents: [
                            rural.frame.obb.half_extents[0] as f32 + LINDEN_ROTATED_OBB_PAD_M,
                            rural.frame.obb.half_extents[1] as f32 + LINDEN_ROTATED_OBB_PAD_M,
                        ],
                        yaw_rad: rural.frame.obb.angle_rad as f32,
                        floor_min_y: floor_y - 0.65,
                        floor_max_y: floor_y + 3.20,
                    };
                    if best_urb.is_none_or(|(best_d, _)| dist < best_d) {
                        best_urb = Some((dist, candidate));
                    }
                }
            }
        }
    }
    best_urb.map(|(_, f)| f)
}

/// Zero-leak fullscreen `RoomShade` overlay controller for rotated interiors (`OakAndBrassTavern`
/// & peers) and `v400` non-grid interiors in ISO `3D` and top-down `Plan` cutaways.
#[allow(dead_code)]
#[derive(Default)]
pub(crate) struct RotatedFocalMask {
    last_key: Option<(u64, Point)>,
    entity: Option<Entity>,
    material: Option<Handle<RoomShade>>,
    dummy_mask: Option<Handle<Image>>,
    quad_mesh: Option<Handle<Mesh>>,
}

impl RotatedFocalMask {
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync(
        &mut self,
        expedition: &crate::Expedition,
        legacy_occupied: bool,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
        cameras: &Query<(Entity, Option<&Camera>), With<Camera3d>>,
    ) {
        self.sync_active_cameras(
            expedition,
            legacy_occupied,
            commands,
            meshes,
            images,
            shades,
            cameras
                .iter()
                .filter_map(|(e, cam)| cam.is_none_or(|c| c.is_active).then_some(e)),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_active_cameras(
        &mut self,
        expedition: &crate::Expedition,
        legacy_occupied: bool,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
        active_cameras: impl IntoIterator<Item = Entity>,
    ) {
        let focal = (!legacy_occupied)
            .then(|| {
                active_rotated_focal_obb(
                    &expedition.world,
                    expedition.force_exterior,
                    expedition.is_archviz(),
                )
            })
            .flatten();
        let Some(focal) = focal else {
            if let Some(ent) = self.entity {
                commands.entity(ent).insert(Visibility::Hidden);
            }
            self.last_key = None;
            return;
        };
        let origin = expedition.render_origin;
        let key = (focal.id, origin);
        if self.last_key == Some(key) && self.entity.is_some() {
            return;
        }
        self.last_key = Some(key);

        let dummy_mask = self
            .dummy_mask
            .get_or_insert_with(|| {
                let mut image = Image::new(
                    Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    vec![0, 0],
                    TextureFormat::Rg8Unorm,
                    RenderAssetUsages::default(),
                );
                image.sampler = ImageSampler::linear();
                images.add(image)
            })
            .clone();
        let next_shade = RoomShade::for_rotated_obb(focal, origin, dummy_mask);
        if let Some(mat_handle) = &self.material
            && let Some(mut mat) = shades.get_mut(mat_handle)
        {
            *mat = next_shade;
        } else {
            self.material = Some(shades.add(next_shade));
        }

        if let Some(ent) = self.entity {
            commands.entity(ent).insert(Visibility::Inherited);
        } else if let Some(mat_handle) = self.material.clone() {
            let mesh_handle = self
                .quad_mesh
                .get_or_insert_with(|| meshes.add(Rectangle::new(2.0, 2.0)))
                .clone();
            let ent = commands
                .spawn((
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(mat_handle),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    NoFrustumCulling,
                    bevy::light::NotShadowCaster,
                ))
                .id();
            self.entity = Some(ent);
        }

        for camera_entity in active_cameras {
            commands
                .entity(camera_entity)
                .insert(bevy::core_pipeline::prepass::DepthPrepass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LINDEN_ROTATED_OBB_PAD_M, LINDEN_ROTATED_SURROUND_DIM_ALPHA,
        LINDEN_ROTATED_SURROUND_FEATHER_M, LINDEN_SURROUND_DIM_ALPHA, LINDEN_UNSEEN_ROOM_ALPHA,
        Mask, RoomShade, RotatedFocalMask, active_rotated_focal_obb, update_targets,
    };
    use bevy::prelude::*;
    use worldgen::{
        Point, RoomKind,
        storeys::{FloorCell, FloorCellKind, FloorPlan},
    };

    #[test]
    fn restored_visibility_starts_settled_and_subsequent_door_changes_still_fade() {
        let mut pixels = [0; 4];
        let mut t = 1.;
        let closed = [(0, 0), (2, 255)];
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            true
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 255], 1.));
        assert!(update_targets(
            &mut pixels,
            &mut t,
            [(0, 0), (2, 0)].into_iter(),
            false
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 0], 0.));
        t = 0.5;
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            false
        ));
        assert_eq!((pixels, t), ([0, 0, 128, 255], 0.));
        // An in-place F9 can restore the same tile while its old mask is mid-transition.
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            true
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 255], 1.));
    }

    #[test]
    fn linden_focal_contrast_surround_dim_and_concave_notch_initialize_cleanly() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<RoomShade>>();
        // L-shaped residential floor: `(0,0)`, `(1,0)`, `(0,1)` exist; `(1,1)` is an exterior notch.
        let floor = FloorPlan {
            level: 1,
            cells: vec![
                FloorCell {
                    point: Point::new(0, 0),
                    kind: FloorCellKind::Room(RoomKind::Living),
                },
                FloorCell {
                    point: Point::new(1, 0),
                    kind: FloorCellKind::Room(RoomKind::Kitchen),
                },
                FloorCell {
                    point: Point::new(0, 1),
                    kind: FloorCellKind::Room(RoomKind::Rest),
                },
            ],
            edges: Vec::new(),
            props: Vec::new(),
        };
        let root = app.world_mut().spawn(Transform::IDENTITY).id();
        let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
        let mut images = app.world_mut().remove_resource::<Assets<Image>>().unwrap();
        let mut shades = app
            .world_mut()
            .remove_resource::<Assets<RoomShade>>()
            .unwrap();
        let mask = {
            let mut commands = app.world_mut().commands();
            Mask::spawn(
                &floor,
                Point::new(0, 0),
                2.62,
                2.62,
                root,
                &mut commands,
                &mut meshes,
                &mut images,
                &mut shades,
            )
            .expect("residential mask spawns")
        };
        let shade = shades.get(&mask.material).expect("room shade asset");
        // Verify ~0.38x cool-slate surround brightness (`alpha ≈ 0.62`).
        let surround_transmit = 1.0 - shade.params.y;
        assert!(
            (surround_transmit - 0.38).abs() < 0.03,
            "expected ~0.38x surround brightness, got {surround_transmit:.3}"
        );
        assert_eq!(shade.params.y, LINDEN_SURROUND_DIM_ALPHA);
        assert_eq!(shade.params.z, LINDEN_UNSEEN_ROOM_ALPHA);
        // Occupied cells start clear (`0`), concave exterior notch `(1, 1)` starts dimmed.
        assert_eq!(mask.pixels[0], 0);
        assert_eq!(mask.pixels[2], 0);
        assert_eq!(mask.pixels[4], 0);
        assert!(mask.pixels[6] > 150);
    }

    #[test]
    fn interior_visibility_wesl_parses_cleanly_for_depth_prepass_and_fallback() {
        let src = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/shaders/interior_visibility.wesl"),
        )
        .expect("read interior_visibility.wesl");
        assert!(src.contains("fn vertex("));
        assert!(src.contains("fn fragment("));
        assert!(src.contains("prepass_depth"));
        assert!(src.contains("surround_alpha"));
        assert!(src.contains("var<uniform> obb: vec4<f32>"));
        assert!(src.contains("linden_linear_surround_alpha"));
        // Compile through WESL -> WGSL pipeline without DEPTH_PREPASS (full PBR defs require
        // runtime shader registry, while the fallback path validates all bindings & entrypoints).
        let mut cache: bevy::shader::ShaderCache<String, ()> =
            bevy::shader::ShaderCache::new((), |_, source, _| match source {
                bevy::shader::ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(bevy::shader::ShaderCacheError::CreateShaderModule(
                    "expected wgsl".into(),
                )),
            });
        let id = bevy::asset::AssetId::Uuid {
            uuid: bevy::asset::uuid::Uuid::from_u128(0x64_0000_0042),
        };
        cache.set_shader(
            id,
            bevy::shader::Shader::from_wesl(src, "shaders/interior_visibility.wesl"),
        );
        let wgsl = cache
            .get(0, id, &[])
            .expect("interior_visibility.wesl must compile cleanly");
        assert!(wgsl.contains("fn vertex") && wgsl.contains("fn fragment"));
    }

    #[test]
    fn rotated_interior_obb_focal_mask_initializes_for_tavern_and_bypasses_archviz_and_outdoors() {
        use worldgen::regional::{PCG_V3_REGION_GENERATOR_VERSION, RegionalWorld};
        use worldgen::storeys::StoreyPosition;

        let region = RegionalWorld::with_version(42, PCG_V3_REGION_GENERATOR_VERSION)
            .expect("v400 regional world");
        let patio_pt = Point::new(55358, -270028);
        let tavern = region
            .urban_ribbon_atlas()
            .interiors()
            .iter()
            .filter(|u| u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern)
            .min_by(|a, b| {
                let da = (f64::from(patio_pt.x) - a.frame.obb.center[0])
                    .hypot(f64::from(patio_pt.y) - a.frame.obb.center[1]);
                let db = (f64::from(patio_pt.x) - b.frame.obb.center[0])
                    .hypot(f64::from(patio_pt.y) - b.frame.obb.center[1]);
                da.total_cmp(&db)
            })
            .expect("Seed 42 Plate A OakAndBrassTavern")
            .clone();
        let inside_pt = Point::new(
            tavern.frame.obb.center[0].floor() as i32,
            tavern.frame.obb.center[1].floor() as i32,
        );
        let far_outdoors = region.spawn();

        // 1. Inside tavern (ISO / Plan): activates rotated OBB focal mask with exact center/yaw/extents.
        let mut world = sandbox_world::Sandbox::from_region_at(region, inside_pt).expect("inside");
        let focal_in = active_rotated_focal_obb(&world, false, false)
            .expect("OakAndBrassTavern interior must activate rotated OBB focal mask");
        assert_eq!(focal_in.id, tavern.id);
        assert!(
            (focal_in.half_extents[0]
                - (tavern.frame.obb.half_extents[0] as f32 + LINDEN_ROTATED_OBB_PAD_M))
                .abs()
                < 1e-4
        );
        assert!(
            (focal_in.half_extents[1]
                - (tavern.frame.obb.half_extents[1] as f32 + LINDEN_ROTATED_OBB_PAD_M))
                .abs()
                < 1e-4
        );
        assert!((focal_in.yaw_rad - tavern.frame.obb.angle_rad as f32).abs() < 1e-5);
        // ArchViz eye-level and `force_exterior` must completely bypass focal surround dimming.
        assert!(active_rotated_focal_obb(&world, false, true).is_none());
        assert!(active_rotated_focal_obb(&world, true, false).is_none());

        // 2. Strictly outdoors away from the tavern: zero surround dimming.
        assert!(world.teleport_to_storey(StoreyPosition {
            point: far_outdoors,
            level: 0,
        }));
        assert!(active_rotated_focal_obb(&world, false, false).is_none());

        // 3. Plate A / Plate A Plan showcase vantage right on Oak & Brass Tavern patio threshold
        //    also resolves the tavern interior OBB (not the patio!) as the warmly lit focal unit.
        assert!(world.teleport_to_storey(StoreyPosition {
            point: patio_pt,
            level: 0,
        }));
        let focal_patio = active_rotated_focal_obb(&world, false, false)
            .expect("Plate A tavern patio vantage must activate OakAndBrassTavern OBB focal mask");
        assert_eq!(focal_patio.id, tavern.id);
        assert!(active_rotated_focal_obb(&world, false, true).is_none());

        // 4. Live ECS sync: spawns fullscreen `RoomShade`, attaches `DepthPrepass`, hides in
        //    ArchViz, and re-enables cleanly in ISO/Plan with zero steady-state asset leaks.
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<RoomShade>>()
            .insert_resource(crate::Expedition::test_instance(world))
            .add_systems(
                Update,
                |mut commands: Commands,
                 expedition: Res<crate::Expedition>,
                 mut focal_mask: Local<RotatedFocalMask>,
                 mut meshes: ResMut<Assets<Mesh>>,
                 mut images: ResMut<Assets<Image>>,
                 mut shades: ResMut<Assets<RoomShade>>,
                 cameras: Query<(Entity, Option<&Camera>), With<Camera3d>>| {
                    focal_mask.sync(
                        &expedition,
                        false,
                        &mut commands,
                        &mut meshes,
                        &mut images,
                        &mut shades,
                        &cameras,
                    );
                },
            );
        let cam = app.world_mut().spawn(Camera3d::default()).id();
        app.update();

        assert!(
            app.world()
                .get::<bevy::core_pipeline::prepass::DepthPrepass>(cam)
                .is_some(),
            "rotated focal RoomShade must attach DepthPrepass to active Camera3d"
        );
        let shades_res = app.world().resource::<Assets<RoomShade>>();
        assert_eq!(shades_res.len(), 1);
        let (_, shade) = shades_res.iter().next().unwrap();
        assert!(shade.obb.x > 0.0 && shade.obb.y > 0.0);
        assert!((shade.obb.z - (tavern.frame.obb.angle_rad as f32).cos()).abs() < 1e-4);
        assert!((shade.obb.w - (tavern.frame.obb.angle_rad as f32).sin()).abs() < 1e-4);
        assert_eq!(shade.params.y, LINDEN_ROTATED_SURROUND_DIM_ALPHA);
        assert_eq!(shade.params.w, LINDEN_ROTATED_SURROUND_FEATHER_M);

        let vis_iso: Vec<Visibility> = app
            .world_mut()
            .query_filtered::<&Visibility, With<MeshMaterial3d<RoomShade>>>()
            .iter(app.world())
            .copied()
            .collect();
        assert_eq!(vis_iso, vec![Visibility::Inherited]);

        // Switching to ArchViz hides the focal surround mask cleanly.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .camera_mode = crate::CameraMode::ArchVizPerspective;
        app.update();
        let vis_archviz: Vec<Visibility> = app
            .world_mut()
            .query_filtered::<&Visibility, With<MeshMaterial3d<RoomShade>>>()
            .iter(app.world())
            .copied()
            .collect();
        assert_eq!(vis_archviz, vec![Visibility::Hidden]);

        // Switching back to Orthographic (ISO/Plan) re-enables in-place with zero handle growth.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .camera_mode = crate::CameraMode::Orthographic;
        app.update();
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
        assert_eq!(app.world().resource::<Assets<RoomShade>>().len(), 1);
        let vis_back: Vec<Visibility> = app
            .world_mut()
            .query_filtered::<&Visibility, With<MeshMaterial3d<RoomShade>>>()
            .iter(app.world())
            .copied()
            .collect();
        assert_eq!(vis_back, vec![Visibility::Inherited]);
    }
}
