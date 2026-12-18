//! A walkable iron gallery above the existing timber production floor.
use super::*;
use crate::assembly_view::{
    ExteriorDetailFacing, Furnishings, Surface, interior_light, surfaces::SurfaceBatches,
};
use bevy::prelude::*;
use worldgen::regional::MillGallery;

#[path = "mill_furniture.rs"]
mod furniture;
#[path = "mill_steel.rs"]
mod steel;

struct MillScene {
    metal: Batch,
    shadows: Batch,
    plain: Batch,
    surfaces: SurfaceBatches,
    walls: [Batch; 4],
    props: Vec<ModelPlacement>,
}

impl Default for MillScene {
    fn default() -> Self {
        Self {
            metal: Default::default(),
            shadows: Default::default(),
            plain: Default::default(),
            surfaces: Default::default(),
            walls: std::array::from_fn(|_| Batch::default()),
            props: Vec::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    view: &StoreyView,
    site: IndustrialSite,
    gallery: MillGallery,
    world: &sandbox_world::Sandbox,
    assets: &ViewAssets,
    root: Entity,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    let mut scene = MillScene::default();
    let origin = ground(view.building.id);
    if let (Some(grade), Some(deck)) = (view.storeys.floor(0), view.storeys.floor(1)) {
        gallery_bents(&mut scene.metal, grade, deck, gallery, origin);
    }
    let mut top = 0;
    if view.level > 0 {
        if let Some(grade) = view.storeys.floor(0) {
            scene.grade(view, grade, site, assets.furnishings(world, view.building));
            scene.shed(view, grade);
        }
        for level in 1..=view.level {
            let Some(floor) = view.storeys.floor(level) else {
                continue;
            };
            scene.storey(view, floor, site, gallery);
            scene.furnish(view, floor, site, assets.furnishings(world, view.building));
            top = level;
        }
    }
    // The next flight is visible from its lower landing. From the upper floor
    // the full descending flights can be seen through their real stair wells.
    for flight in gallery.stairs() {
        if flight.lower.level <= view.level {
            steel::flight(&mut scene.metal, &flight, origin);
        }
    }
    if top > 0 {
        // The cutaway removes the roof for the observer. The ordinary sun still
        // casts a shadow over the actual workshop footprint beneath that roof.
        if let Some(grade) = view.storeys.floor(0) {
            let mut shadow = std::mem::take(&mut scene.shadows);
            for c in &grade.cells {
                shadow.horizontal(
                    ground(c.point) - origin
                        + Vec3::Y * (FLOOR + 3. * storey_elevation(BuildingKind::Workshop, 1)),
                    Vec2::ONE,
                    [1.; 4],
                );
            }
            if let Some(entity) = shadow.spawn(commands, meshes, assets, root) {
                commands
                    .entity(entity)
                    .insert(interior_light::caster_layer());
            }
        }
        for machine in site.machines() {
            let at = ground(machine.anchor) - origin + Vec3::Y * (FLOOR + 2.89);
            commands.spawn((
                PointLight {
                    intensity: 88_000.,
                    color: Color::srgb(1., 0.86, 0.72),
                    range: 8.0,
                    radius: 0.39,
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::from_translation(at),
                interior_light::light_layers(),
                ChildOf(root),
            ));
        }
    }
    for (side, mut wall) in scene.walls.into_iter().enumerate() {
        let (x, z) = SIDES[side];
        let attach = |commands: &mut Commands, e: Entity, _| {
            commands.entity(e).insert((
                ExteriorDetailFacing(Vec3::new(-x as f32, 0., -z as f32)),
                Visibility::Hidden,
            ));
        };
        if assets.live.is_some() {
            wall.extract_surfaces()
                .spawn(commands, meshes, assets, root, view.building.id, attach);
        }
        if let Some(e) = wall.spawn(commands, meshes, assets, root) {
            attach(commands, e, None);
        }
    }
    scene.surfaces.spawn(
        commands,
        meshes,
        assets,
        root,
        view.building.id,
        |_, _, _| {},
    );
    if !scene.metal.indices.is_empty() {
        let material = assets
            .live
            .as_ref()
            .map_or(&assets.material, |a| &a.mill_steel);
        commands.spawn((
            Mesh3d(meshes.add(scene.metal.into_mesh())),
            MeshMaterial3d(material.clone()),
            ChildOf(root),
        ));
    }
    scene.plain.spawn(commands, meshes, assets, root);
    for p in scene.props {
        spawn_fixture(commands, meshes, assets, root, p, Lod::Near);
    }
}

impl MillScene {
    fn grade(
        &mut self,
        view: &StoreyView,
        floor: &FloorPlan,
        site: IndustrialSite,
        furnishings: Furnishings,
    ) {
        let origin = ground(view.building.id);
        for c in &floor.cells {
            let at = ground(c.point) - origin + Vec3::Y * (FLOOR + 0.023);
            match c.kind {
                FloorCellKind::Room(_) | FloorCellKind::Door => {
                    let t = 0.91 + 0.07 * unit(visual_sample(0x5dc9ac8, c.point));
                    let shade = color([0.83, 0.70, 0.59], t);
                    if furnishings.live {
                        self.surfaces
                            .with(Surface::ShopConcrete)
                            .horizontal(at, Vec2::ONE, shade);
                    } else {
                        self.plain.horizontal(at, Vec2::ONE, shade);
                    }
                }
                FloorCellKind::Wall
                    if SIDES.iter().all(|(x, z)| {
                        floor
                            .cell(Point::new(c.point.x + x, c.point.y + z))
                            .is_some()
                    }) =>
                {
                    let part_tint = color([0.46, 0.41, 0.36], 1.);
                    let poche = color([0.17, 0.18, 0.20], 1.);
                    self.plain
                        .horizontal(at, Vec2::ONE, color([0.39, 0.37, 0.35], 1.));
                    self.plain.surface_box(
                        at + Vec3::Y * 0.23,
                        Vec3::new(0.11, 0.46, 0.11),
                        part_tint,
                        Surface::Concrete,
                    );
                    self.plain.surface_box(
                        at + Vec3::Y * 0.48,
                        Vec3::new(0.124, 0.04, 0.124),
                        poche,
                        Surface::Concrete,
                    );
                    for (x, z) in SIDES {
                        if matches!(
                            floor.cell(Point::new(c.point.x + x, c.point.y + z)),
                            Some(FloorCellKind::Wall | FloorCellKind::Door)
                        ) {
                            let axis = Vec3::new(x as f32, 0., z as f32);
                            let arm_sz = Vec3::new(0.11, 0.46, 0.11) + axis.abs() * 0.39;
                            self.plain.surface_box(
                                at + axis * 0.25 + Vec3::Y * 0.23,
                                arm_sz,
                                part_tint,
                                Surface::Concrete,
                            );
                            self.plain.surface_box(
                                at + axis * 0.25 + Vec3::Y * 0.48,
                                Vec3::new(arm_sz.x + 0.014, 0.04, arm_sz.z + 0.014),
                                poche,
                                Surface::Concrete,
                            );
                        }
                    }
                }
                FloorCellKind::Wall => {
                    // The masonry occupies a full ground cell. The concrete
                    // continues to its inner face, beyond the walkable centres.
                    self.plain
                        .horizontal(at, Vec2::ONE, color([0.39, 0.37, 0.35], 1.));
                }
                _ => {}
            }
        }
        self.furnish(view, floor, site, furnishings);
    }

    fn furnish(
        &mut self,
        view: &StoreyView,
        floor: &FloorPlan,
        site: IndustrialSite,
        furnishings: Furnishings,
    ) {
        let kit = furnishings.kit;
        let floor_furnishings = furnishings.at_floor(floor.level, Lod::Near);
        let shell = IndustrialShell::new(site, view.building, kit);
        let mill = site.mill_gallery().filter(|_| floor.level == 1);
        if let Some(mill) = mill {
            let y = FLOOR + storey_elevation(BuildingKind::Workshop, floor.level);
            let origin = ground(view.building.id);
            for pair in mill.tables() {
                furniture::table(self, pair, origin, y);
            }
            furniture::rack(self, mill.rack(), origin, y);
        }
        for slot in &floor.props {
            let at = ground(slot.point) - ground(view.building.id)
                + Vec3::Y * (FLOOR + storey_elevation(BuildingKind::Workshop, floor.level));
            if let Some(mill) = mill {
                if slot.role == worldgen::PropRole::Chair {
                    furniture::chair(&mut self.plain, at, slot.facing);
                    continue;
                }
                if slot.role == worldgen::PropRole::Shelf && mill.rack().contains(&slot.point)
                    || slot.role == worldgen::PropRole::Table
                        && mill
                            .tables()
                            .into_iter()
                            .any(|span| span.contains(&slot.point))
                {
                    continue;
                }
            }
            // The live machine already has one imported shell and moving feed.
            if floor.level == 0
                && shell.draw_machine(&mut self.plain, slot, at, Lod::Near, furnishings.live)
            {
                continue;
            }
            if floor_furnishings.place(
                &mut self.plain,
                &mut self.props,
                floor.cell(slot.point),
                slot,
                at,
            ) {
                continue;
            }
            self.props.push(ModelPlacement {
                role: fixture_role(slot.role),
                origin: at,
                rotation: Quat::from_rotation_y(
                    -std::f32::consts::FRAC_PI_2 * f32::from(slot.facing),
                ),
                scale: 1.,
            });
        }
    }

    fn shed(&mut self, view: &StoreyView, floor: &FloorPlan) {
        let origin = ground(view.building.id);
        let height = storey_elevation(BuildingKind::Workshop, 1);
        for c in &floor.cells {
            for (i, (dx, dz)) in SIDES.into_iter().enumerate() {
                if floor
                    .cell(Point::new(c.point.x + dx, c.point.y + dz))
                    .is_some()
                {
                    continue;
                }
                let out = Vec3::new(dx as f32, 0., dz as f32);
                let side = Vec3::new(-out.z, 0., out.x);
                let at = ground(c.point) - origin + Vec3::Y * FLOOR - out * 0.43;
                let panel = &mut self.walls[i];
                let door = c.kind == FloorCellKind::Door;
                let axis = if dx == 0 { c.point.x } else { c.point.y };
                let low = if door { 2.36 } else { 0. };
                let mut brick = |x0, x1, bottom, top| {
                    let p = |x, y| at + side * x + Vec3::Y * y;
                    let quad = [p(x0, bottom), p(x1, bottom), p(x1, top), p(x0, top)];
                    panel.surface_face(quad, BRICK_TINT, Surface::MillBrick);
                    // The material stays opaque to daylight on the cutaway face.
                    self.shadows
                        .face([quad[1], quad[0], quad[3], quad[2]], [1.; 4]);
                };
                let rot = Quat::from_rotation_y(out.x.atan2(out.z));
                if let Some(window) = crate::assembly_view::industry::shed_window(1, axis) {
                    let center = height + window.center;
                    let w = window.width * 0.5;
                    let sill = center - window.height * 0.5;
                    let head = center + window.height * 0.5;
                    brick(-0.5, 0.5, low, sill);
                    brick(-0.5, 0.5, head, height * 2.);
                    brick(-0.5, -w, sill, head);
                    brick(w, 0.5, sill, head);
                    let p = at + Vec3::Y * center + out * 0.08;
                    panel.surface_oriented_box(
                        p,
                        Vec3::new(window.width, window.height, 0.025),
                        rot,
                        color([0.21, 0.28, 0.29], 1.),
                        Surface::Concrete,
                    );
                    let iron = color([0.25, 0.23, 0.21], 1.);
                    for x in [-w, 0., w] {
                        panel.surface_oriented_box(
                            p + side * x - out * 0.035,
                            Vec3::new(0.037, window.height, 0.047),
                            rot,
                            iron,
                            Surface::Sheet,
                        );
                    }
                    for y in [-0.5, 0.0, 0.5] {
                        panel.surface_oriented_box(
                            p + Vec3::Y * y * window.height - out * 0.03,
                            Vec3::new(window.width, 0.036, 0.055),
                            rot,
                            iron,
                            Surface::Sheet,
                        );
                    }
                } else {
                    brick(-0.5, 0.5, low, height * 2.);
                }
                if door && let Some(site) = view.industry {
                    let loading = site.is_loading_door(c.point);
                    if !view.industry_doors[usize::from(loading)] {
                        let p = at + Vec3::Y * (low * 0.5);
                        let size = Vec3::new(0.98, low, 0.064);
                        let paint = if loading {
                            [0.35, 0.36, 0.34]
                        } else {
                            [0.39, 0.34, 0.27]
                        };
                        panel.surface_oriented_box(
                            p,
                            size,
                            rot,
                            color(paint, 1.),
                            Surface::Concrete,
                        );
                        self.shadows
                            .surface_oriented_box(p, size, rot, [1.; 4], Surface::Concrete);
                        if loading {
                            for k in 1..12 {
                                let y = k as f32 * 0.19;
                                panel.surface_oriented_box(
                                    at + Vec3::Y * y - out * 0.04,
                                    Vec3::new(0.95, 0.019, 0.03),
                                    rot,
                                    color(paint, 0.78),
                                    Surface::Concrete,
                                );
                            }
                        } else {
                            panel.surface_oriented_box(
                                at + side * 0.32 + Vec3::Y * 1.07 - out * 0.055,
                                Vec3::new(0.13, 0.026, 0.053),
                                rot,
                                color([0.59, 0.57, 0.51], 1.),
                                Surface::Concrete,
                            );
                        }
                    }
                } else if axis.rem_euclid(5) == 4 {
                    steel::post(panel, c.point, at - out * 0.14, out, height * 2.);
                }
            }
        }
    }

    fn storey(
        &mut self,
        view: &StoreyView,
        floor: &FloorPlan,
        site: IndustrialSite,
        gallery: MillGallery,
    ) {
        let origin = ground(view.building.id);
        let f = Vec3::new(site.forward[0] as f32, 0., site.forward[1] as f32);
        let u = Vec3::new(f.z, 0., -f.x);
        let y = FLOOR + storey_elevation(BuildingKind::Workshop, floor.level);
        for c in &floor.cells {
            let pos = StoreyPosition {
                point: c.point,
                level: floor.level,
            };
            for next in gallery.wall_neighbors(pos) {
                let (dx, dz) = (next.x - c.point.x, next.y - c.point.y);
                let index = SIDES.iter().position(|&d| d == (dx, dz)).unwrap();
                let out = Vec3::new(dx as f32, 0., dz as f32);
                let edge = ground(c.point) - origin + out * 0.495 + Vec3::Y * y;
                let axis = if dx == 0 {
                    c.point.x - view.building.id.x
                } else {
                    c.point.y - view.building.id.y
                };
                if floor.level == 1
                    && axis.rem_euclid(3) == 0
                    && view.storeys.floor(0).and_then(|f| f.cell(next)) == Some(FloorCellKind::Wall)
                {
                    let base = ground(next) - origin - out * 0.32 + Vec3::Y * FLOOR;
                    steel::post(&mut self.metal, next, base, out, y - FLOOR);
                }
                masonry(
                    &mut self.walls[index],
                    edge,
                    Vec3::new(-out.z, 0., out.x),
                    0.,
                    storey_elevation(BuildingKind::Workshop, 1),
                );
            }
            if !gallery.supports(pos) {
                continue;
            }
            let at = ground(c.point) - origin + Vec3::Y * y;
            if floor.level == 1 {
                steel::deck(&mut self.metal, c.point, at, u, f);
                let bay = (c.point.x - view.building.id.x) * site.forward[0]
                    + (c.point.y - view.building.id.y) * site.forward[1];
                if bay.rem_euclid(3) == 0 {
                    steel::joist(&mut self.metal, at, u, 1.);
                }
            } else {
                self.plain.surface_box(
                    at - Vec3::Y * 0.087,
                    Vec3::new(1., 0.174, 1.),
                    color([0.38, 0.37, 0.35], 1.),
                    Surface::Concrete,
                );
                self.surfaces.with(Surface::Concrete).horizontal(
                    at + Vec3::Y * 0.004,
                    Vec2::ONE,
                    color([0.55, 0.53, 0.49], 1.),
                );
            }
            for neighbor in gallery.rail_neighbors(pos) {
                steel::guard(
                    &mut self.metal,
                    at,
                    ground(neighbor) - ground(c.point),
                    c.point,
                );
            }
        }
    }
}

/// Two transverse bents run under the first and last full panel bays. Both
/// column bases sit entirely inside existing solid wall cells at grade.
fn gallery_bents(
    mesh: &mut Batch,
    grade: &FloorPlan,
    deck: &FloorPlan,
    gallery: MillGallery,
    origin: Vec3,
) {
    let edge = gallery.overlook().point;
    let saw = gallery.machine_below().anchor;
    let (dx, dz) = (saw.x - edge.x, saw.y - edge.y);
    let step = |p: Point, dir: i32| Point::new(p.x + dir * dx, p.y + dir * dz);
    let normal = Vec3::new(dx as f32, 0., dz as f32);
    let at_deck = |point| gallery.supports(StoreyPosition { point, level: 1 });
    let mut bays: Vec<_> = deck
        .cells
        .iter()
        .map(|c| c.point)
        .filter(|&p| at_deck(p) && !at_deck(step(p, 1)))
        .collect();
    bays.sort_by_key(|p| (p.x - edge.x) * dz - (p.y - edge.y) * dx);
    if bays.len() < 4 {
        return;
    }
    let height = storey_elevation(BuildingKind::Workshop, 1);
    for &p in [&bays[1], &bays[bays.len() - 2]] {
        let bearing = |dir| {
            let mut q = p;
            while let Some(kind) = grade.cell(q) {
                if kind == FloorCellKind::Wall {
                    return Some(q);
                }
                q = step(q, dir);
            }
            None
        };
        let (Some(lo), Some(hi)) = (bearing(-1), bearing(1)) else {
            continue;
        };
        let base = |p| ground(p) - origin + Vec3::Y * FLOOR;
        let a = base(lo) + normal * 0.347;
        let b = base(hi) - normal * 0.347;
        steel::post(mesh, lo, a, normal, height - 0.225);
        steel::post(mesh, hi, b, normal, height - 0.225);
        steel::joist(
            mesh,
            a.midpoint(b) + Vec3::Y * height,
            normal,
            a.distance(b),
        );
    }
}

const BRICK_TINT: [f32; 4] = [0.79, 0.78, 0.74, 1.];

fn masonry(batch: &mut Batch, at: Vec3, side: Vec3, low: f32, high: f32) {
    let p = |s, h| at + side * s + Vec3::Y * h;
    batch.surface_face(
        [p(-0.5, low), p(0.5, low), p(0.5, high), p(-0.5, high)],
        BRICK_TINT,
        Surface::MillBrick,
    );
}
