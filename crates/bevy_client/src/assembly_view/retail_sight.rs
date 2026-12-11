//! A street-side observer can see sales-floor cells through the clear part of a
//! real bay. The camera peels the roof above those sight lines, using the same
//! fixtures, positions and saved item quantities as the occupied floor.
use super::*;
use std::collections::BTreeSet;
use worldgen::storeys::FloorEdgeKind;

#[derive(Component)]
pub(crate) struct Roof {
    origin: Point,
    original: Vec<([u32; 3], Point)>,
    revision: u64,
}

impl Roof {
    pub(in crate::assembly_view) fn new(origin: Point) -> Self {
        Self {
            origin,
            original: Vec::new(),
            revision: 0,
        }
    }

    pub(in crate::assembly_view) fn update(&mut self, mesh: &mut Mesh, cut: &BTreeSet<Point>) {
        if self.original.is_empty() {
            let Some(vertices) = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|v| v.as_float3())
            else {
                return;
            };
            let Some(indices) = mesh.indices() else {
                return;
            };
            let mut iter = indices.iter();
            while let (Some(a), Some(b), Some(c)) = (iter.next(), iter.next(), iter.next()) {
                let [x, _, z] =
                    ((Vec3::from(vertices[a]) + Vec3::from(vertices[b]) + Vec3::from(vertices[c]))
                        / 3.)
                        .to_array();
                self.original.push((
                    [a as u32, b as u32, c as u32],
                    Point::new(
                        self.origin.x + x.round() as i32,
                        self.origin.y + z.round() as i32,
                    ),
                ));
            }
        }
        let indices = self
            .original
            .iter()
            .filter(|(_, p)| !cut.contains(p))
            .flat_map(|(tri, _)| *tri)
            .collect();
        mesh.insert_indices(Indices::U32(indices));
    }
}

impl Front {
    fn offsets(&self, p: Point) -> (i32, i32) {
        let (dx, dy) = SIDES[self.side];
        let (x, y) = (p.x - self.entrance.x, p.y - self.entrance.y);
        (-x * dy + y * dx, x * dx + y * dy)
    }

    fn point(&self, across: i32, outward: i32) -> Point {
        let (dx, dy) = SIDES[self.side];
        Point::new(
            self.entrance.x + dx * outward - dy * across,
            self.entrance.y + dy * outward + dx * across,
        )
    }

    fn near(&self, eye: Point) -> bool {
        let (x, z) = self.offsets(eye);
        (1..=5).contains(&z) && (self.first - 2..=self.last + 2).contains(&x)
    }

    // Walk a ray from the eye to a sample on a sale tile in facade-local metres.
    // Both ends of the fitted jamb depth must clear. No ray passes the entry leaf.
    fn sees(
        &self,
        eye: Point,
        target: Point,
        sample: Vec2,
        floor: &FloorPlan,
        outside_clear: &impl Fn(Point) -> bool,
    ) -> bool {
        let (ex, ez) = self.offsets(eye);
        let (tx, tz) = self.offsets(target);
        let from = Vec2::new(ex as f32, ez as f32);
        let to = Vec2::new(tx as f32, tz as f32) + sample;
        let delta = to - from;
        if ez < 1 || to.y >= -0.5 {
            return false;
        }
        let x_at = |z| from.x + delta.x * (z - from.y) / delta.y;
        let bay = x_at(0.451).round() as i32;
        let Some(clear_half) = self.clear_half(bay) else {
            return false;
        };
        let outer = if self.signed_panes.is_some() {
            highstreet_facade::SHOP_FRAME_OUTER_M
        } else {
            0.548
        };
        if [0.400, outer]
            .into_iter()
            .any(|z| (x_at(z) - bay as f32).abs() >= clear_half)
        {
            return false;
        }
        let mut x = ex;
        let mut z = ez;
        let sx = delta.x.signum() as i32;
        let sz = -1;
        let mut t_x = if delta.x == 0. {
            f32::INFINITY
        } else {
            0.5 / delta.x.abs()
        };
        let mut t_z = 0.5 / delta.y.abs();
        let step_x = 1. / delta.x.abs();
        let step_z = 1. / delta.y.abs();
        let pass = |ax, az, bx, bz| {
            let p = self.point(bx, bz);
            if bz > 0 {
                return outside_clear(p);
            }
            if bz == 0 {
                return true;
            } // The thin facade was intersected at its measured depth above.
            floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail))
                && floor
                    .edge_between(self.point(ax, az), p)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Window))
        };
        while (x, z) != (tx, tz) {
            if (t_x - t_z).abs() < 0.000001 {
                if !pass(x, z, x + sx, z)
                    || !pass(x, z, x, z + sz)
                    || !pass(x + sx, z, x + sx, z + sz)
                    || !pass(x, z + sz, x + sx, z + sz)
                {
                    return false;
                }
                x += sx;
                z += sz;
                t_x += step_x;
                t_z += step_z;
            } else if t_x < t_z {
                if !pass(x, z, x + sx, z) {
                    return false;
                }
                x += sx;
                t_x += step_x;
            } else {
                if !pass(x, z, x, z + sz) {
                    return false;
                }
                z += sz;
                t_z += step_z;
            }
        }
        true
    }

    fn cells(
        &self,
        eye: Point,
        floor: &FloorPlan,
        clear: impl Fn(Point) -> bool,
    ) -> BTreeSet<Point> {
        // A partly visible metre-wide fixture can be observed past a pier even
        // when its exact centre falls in the pier's narrow shadow.
        let samples = [
            Vec2::ZERO,
            Vec2::new(-0.32, 0.),
            Vec2::new(0.32, 0.),
            Vec2::new(0., -0.32),
            Vec2::new(0., 0.32),
        ];
        floor
            .cells
            .iter()
            .filter(|c| {
                c.kind == FloorCellKind::Room(RoomKind::Retail)
                    && samples
                        .iter()
                        .any(|&s| self.sees(eye, c.point, s, floor, &clear))
            })
            .map(|c| c.point)
            .collect()
    }
    // Cut one contiguous section over the observed public sales room. End it
    // at the outermost observed bays and deepest observed row. Another sales
    // room across a solid partition retains its roof, even with the same use.
    fn roof_section(&self, floor: &FloorPlan, visible: &BTreeSet<Point>) -> BTreeSet<Point> {
        let mut cut = visible.clone();
        let Some((mut west, mut depth)) = visible.first().map(|&p| self.offsets(p)) else {
            return cut;
        };
        let mut east = west;
        for &p in visible {
            let (x, z) = self.offsets(p);
            west = west.min(x);
            east = east.max(x);
            depth = depth.min(z);
        }
        let mut queue = visible.iter().copied().collect::<Vec<_>>();
        while let Some(p) = queue.pop() {
            for (dx, dy) in SIDES {
                let q = Point::new(p.x + dx, p.y + dy);
                let (x, z) = self.offsets(q);
                if !(west..=east).contains(&x) || !(depth..=0).contains(&z) || cut.contains(&q) {
                    continue;
                }
                if z == 0 && self.bay(q, self.side).is_some() {
                    cut.insert(q);
                } else if floor.cell(q) == Some(FloorCellKind::Room(RoomKind::Retail))
                    && floor
                        .edge_between(p, q)
                        .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Window))
                {
                    cut.insert(q);
                    queue.push(q);
                }
            }
        }
        cut
    }
}

#[derive(Default, Resource)]
pub(crate) struct Sight {
    site: Option<(Entity, BuildingPlan, FloorPlan)>,
    key: Option<(Entity, Point, u64)>,
    preview: Option<Entity>,
    revision: u64,
    cut: BTreeSet<Point>,
}

impl Sight {
    pub(in crate::assembly_view) fn visible_roof_cut(
        &self,
        building: Point,
    ) -> Option<&BTreeSet<Point>> {
        self.site
            .as_ref()
            .filter(|(_, p, _)| p.id == building)
            .map(|_| &self.cut)
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    fronts: Query<(Entity, &Front, &Cutaway)>,
    mut roofs: Query<(&Cutaway, &Mesh3d, &mut Roof)>,
    mut meshes: ResMut<Assets<Mesh>>,
    (assets, server): (Res<ViewAssets>, Res<AssetServer>),
    mut sight: ResMut<Sight>,
) {
    let world = &expedition.world;
    let eye = world.player();
    let selected = (world.player_level() == 0 && world.active_building_plan().is_none())
        .then(|| {
            fronts
                .iter()
                .filter(|(_, front, _)| front.near(eye))
                .min_by_key(|(_, f, _)| {
                    (
                        f.entrance.x.abs_diff(eye.x) + f.entrance.y.abs_diff(eye.y),
                        f.entrance,
                    )
                })
        })
        .flatten();
    let key = selected.map(|(entity, _, _)| (entity, eye, world.stock_revision()));
    if key != sight.key {
        if let Some(id) = sight.preview.take() {
            commands.entity(id).try_despawn();
        }
        sight.cut.clear();
        sight.key = key;
        sight.revision += 1;
        if let Some((entity, front, owner)) = selected {
            if sight.site.as_ref().is_none_or(|(old, _, _)| *old != entity) {
                sight.site = world
                    .worldgen()
                    .buildings_in_chunk(front.entrance.chunk())
                    .into_iter()
                    .find(|p| p.id == owner.building)
                    .and_then(|plan| {
                        let floor = worldgen::storeys::plan_building(&plan)
                            .floors
                            .into_iter()
                            .find(|f| f.level == 0)?;
                        Some((entity, plan, floor))
                    });
            }
            if let Some((_, plan, floor)) = &sight.site {
                let visible = front.cells(eye, floor, |p| {
                    !matches!(
                        world.tile(p).feature,
                        Some(Feature::Wall | Feature::Door | Feature::ParkedVehicle)
                    )
                });
                if !visible.is_empty() {
                    let preview = commands
                        .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(entity)))
                        .id();
                    let origin = front.entrance.chunk().origin();
                    draw(
                        &mut commands,
                        &mut meshes,
                        &assets,
                        world,
                        View {
                            server: &server,
                            plan,
                            floor,
                            visible: &visible,
                            front,
                            origin,
                            parent: preview,
                        },
                    );
                    let cut = front.roof_section(floor, &visible);
                    sight.preview = Some(preview);
                    sight.cut = cut;
                }
            }
        } else {
            sight.site = None;
        }
    }
    let building = selected.map(|(_, _, part)| part.building);
    let empty = BTreeSet::new();
    for (owner, handle, mut roof) in &mut roofs {
        let active = building == Some(owner.building) && !sight.cut.is_empty();
        let revision = if active { sight.revision } else { 0 };
        if roof.revision != revision
            && let Some(mut mesh) = meshes.get_mut(&handle.0)
        {
            roof.update(&mut mesh, if active { &sight.cut } else { &empty });
            roof.revision = revision;
        }
    }
}

struct View<'a> {
    server: &'a AssetServer,
    plan: &'a BuildingPlan,
    floor: &'a FloorPlan,
    visible: &'a BTreeSet<Point>,
    front: &'a Front,
    origin: Point,
    parent: Entity,
}
fn draw(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    world: &Sandbox,
    view: View<'_>,
) {
    let View {
        server,
        plan,
        floor,
        visible,
        front,
        origin,
        parent,
    } = view;
    let Some(live) = &assets.live else { return };
    let base = |p| ground(p) - ground(origin) + Vec3::Y * FLOOR;
    let mut floors = surfaces::SurfaceBatches::default();
    room_floors::draw(
        &mut floors,
        plan,
        floor,
        origin,
        FLOOR,
        assets.furnishings(world, plan).dressing,
        |p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail)),
    );
    // A covered sales room still has a continuous floor. Attenuate the
    // unobserved run behind a closed leaf or pier, interpolated on the
    // existing half-metre finish so an empty bright aisle cannot imply sight.
    let finish = floors.with(Surface::Terrazzo);
    for (v, color) in finish.positions.iter().zip(&mut finish.colors) {
        let (ix, iz) = (v[0].floor(), v[2].floor());
        let (fx, fz) = (v[0] - ix, v[2] - iz);
        let mut lit = 0.;
        let mut total = 0.;
        for (x, z, w) in [
            (0, 0, (1. - fx) * (1. - fz)),
            (0, 1, (1. - fx) * fz),
            (1, 0, fx * (1. - fz)),
            (1, 1, fx * fz),
        ] {
            let cell = Point::new(origin.x + ix as i32 + x, origin.y + iz as i32 + z);
            if floor.cell(cell) == Some(FloorCellKind::Room(RoomKind::Retail)) {
                total += w;
                if visible.contains(&cell) {
                    lit += w;
                }
            }
        }
        let shade = 0.065 + 0.935 * lit / total.max(1e-6_f32);
        for c in &mut color[..3] {
            *c *= shade;
        }
    }
    // The normal regional shell faces the street. Its room-side skin must
    // return into the identical opening when the public windows face away
    // from the camera, otherwise the street door appears to stand by itself.
    let mut reveal = Batch::default();
    let (nx, nz) = SIDES[front.side];
    let normal = Vec3::new(nx as f32, 0., nz as f32);
    let inward = Quat::from_rotation_y(-FRAC_PI_2 * ((front.side + 2) % 4) as f32);
    let height = storey_elevation(plan.kind, 1);
    let plaster = color([0.71, 0.67, 0.53], 1.);
    let frame = color([0.53, 0.45, 0.33], 1.);
    let glass = color([0.25, 0.37, 0.39], 1.);
    for n in front.first..=front.last {
        let p = front.point(n, 0);
        let face = FacadeFace {
            base: base(p) + normal * 0.90,
            rotation: inward,
        };
        if n == 0 {
            face.wall_finish(&mut reveal, 2.04, height, plaster, Surface::Concrete);
        } else {
            let opening = Opening::retail(0.);
            opening.wall(&mut reveal, &face, 0., height, plaster, Surface::Concrete);
            opening.fit(&mut reveal, &face, p, Lod::Near, frame, glass);
        }
    }
    reveal
        .extract_surfaces()
        .spawn(commands, meshes, assets, parent, origin, |_, _, _| {});
    reveal.spawn(commands, meshes, assets, parent);
    // A wall tile's grade finish ends half a metre behind its centre.
    // The room-side glass sits 0.40 m in front. Continue the public finish
    // to that physical lining and close the two short side-wall returns.
    let along = Vec3::new(-normal.z, 0., normal.x);
    let floor_band = floors.with(Surface::Terrazzo);
    for n in front.first..=front.last {
        let center = base(front.point(n, 0));
        for x in [-0.25, 0.25] {
            for z in [-0.275, 0.175] {
                let piece = center + along * x + normal * z + Vec3::Y * 0.023;
                let size = if normal.x == 0. {
                    Vec2::new(0.495, 0.445)
                } else {
                    Vec2::new(0.445, 0.495)
                };
                floor_band.horizontal(piece, size, color([0.67, 0.63, 0.54], 0.82));
            }
        }
    }
    let mut fixtures = Batch::default();
    for (n, sign) in [(front.first, -1.), (front.last, 1.)] {
        let end = base(front.point(n, 0)) + along * (0.498 * sign) - normal * 0.05;
        fixtures.oriented_box(
            end + Vec3::Y * (height * 0.5),
            Vec3::new(0.055, height, 0.90),
            inward,
            plaster,
        );
    }

    for cell in floor
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Retail))
    {
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let next = Point::new(cell.point.x + dx, cell.point.y + dy);
            if !matches!(
                floor.cell(next),
                Some(FloorCellKind::Wall | FloorCellKind::Door)
            ) || front.bay(next, front.side).is_some()
            {
                continue;
            }
            let normal = Vec3::new(dx as f32, 0., dy as f32);
            let at = base(cell.point) + normal * 0.498;
            let r = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let door = floor.cell(next) == Some(FloorCellKind::Door);
            let paint = if door {
                [0.35, 0.27, 0.19]
            } else {
                [0.71, 0.67, 0.53]
            };
            let h = storey_elevation(plan.kind, 1);
            fixtures.oriented_box(
                at + Vec3::Y * h * 0.5,
                Vec3::new(1., h, 0.055),
                r,
                color(paint, 1.),
            );
            fixtures.oriented_box(
                at + Vec3::Y * 0.095 - normal * 0.032,
                Vec3::new(1., 0.19, 0.058),
                r,
                color([0.39, 0.29, 0.19], 1.),
            );
            fixtures.oriented_box(
                at + Vec3::Y * 1.02 - normal * 0.032,
                Vec3::new(1., 0.055, 0.058),
                r,
                color([0.50, 0.41, 0.30], 1.),
            );
        }
    }
    floors.spawn(commands, meshes, assets, parent, origin, |_, _, _| {});
    if let Some(shop) = pottery::shop(world, plan) {
        fixtures.spawn(commands, meshes, assets, parent);
        let kit = live
            .pottery_fittings
            .get_or_init(|| pottery::Models::load(server));
        let mut items = Vec::new();
        let mut machines = Vec::new();
        kit.place(
            commands,
            shop,
            &mut pottery::View {
                front: Some(front),
                root: parent,
                origin,
                plan,
                level: 0,
                items: &mut items,
                machines: &mut machines,
            },
        );
        for (p, e) in items {
            if visible.contains(&p) {
                commands.entity(e).insert(Visibility::Inherited);
            }
        }
        let mut trays = Vec::new();
        pottery::stock_trays(world.seed(), shop, 0, &mut trays);
        for bin in world.retail_stock_in_view(plan, floor, visible) {
            let Some((_, inhabited::stock::FittedTop::Pottery(surface))) =
                trays.iter().find(|(p, _)| *p == bin.at.point)
            else {
                continue;
            };
            let at = Transform::from_translation(base(bin.at.point))
                .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(bin.facing)));
            let socket = commands
                .spawn((at, Visibility::Inherited, ChildOf(parent)))
                .id();
            pottery::goods(
                commands,
                kit.catalog(),
                &bin,
                *surface,
                socket,
                assets,
                meshes,
            );
        }
        return;
    }
    let mut models = Vec::new();
    let trade = front.display_bay().is_some();
    let grocery = compound_grocery::fit(world, plan);
    let grocery_at = |point| {
        grocery
            .as_ref()
            .is_some_and(|fit| compound_grocery::replaces(fit, point))
    };
    if trade {
        let mut fittings = Vec::new();
        tract_trade::fixtures(&mut fittings, world, plan.id, floor, origin, |point| {
            visible.contains(&point) && !grocery_at(point)
        });
        for fit in fittings {
            fit.spawn(commands, assets, parent);
        }
    }
    let furniture = assets.furnishings(world, plan);
    let sales = super::retail_sales::fit(world, plan, floor, &assets.kit);
    let mut imports = Vec::new();
    if let Some(fit) = &grocery {
        imports.extend(compound_grocery::fixtures(fit, origin, |point| {
            visible.contains(&point)
        }));
    }
    for slot in floor
        .props
        .iter()
        .filter(|slot| visible.contains(&slot.point))
    {
        if grocery_at(slot.point) || trade && tract_trade::replaces(world, plan.id, floor, slot) {
            continue;
        }
        if let Some(display) = sales
            .as_ref()
            .and_then(|fit| super::retail_sales::placement(fit, slot, base(slot.point)))
        {
            imports.push(display);
            continue;
        }
        if !furniture.place(
            &mut fixtures,
            &mut models,
            floor.cell(slot.point),
            slot,
            base(slot.point),
        ) {
            models.push(ModelPlacement {
                role: fixture_role(slot.role),
                origin: base(slot.point),
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
                scale: 1.,
            });
        }
    }
    attach_imports(commands, parent, imports);
    fixtures.spawn(commands, meshes, assets, parent);
    for placement in models {
        spawn_fixture(commands, meshes, assets, parent, placement, Lod::Near);
    }
    let bins = world.retail_stock_in_view(plan, floor, visible);
    debug!(target:"retail_sight","street={:?} door={:?} sales={:?} stock={:?}",world.player(),plan.door,visible,bins);
    for bin in bins {
        let grocery_top = grocery
            .as_ref()
            .and_then(|fit| compound_grocery::stock_top(fit, &bin));
        let (items, cloth, _) = if trade || grocery_top.is_some() {
            inhabited::stock::display_with_tray(
                &bin,
                &assets.kit,
                None,
                false,
                front.goods == ShopGoods::Groceries,
                None,
                grocery_top.or_else(|| tract_trade::stock_top(world, plan.id, &bin)),
            )
        } else {
            inhabited::stock::display_with_tray(
                &bin,
                &assets.kit,
                None,
                false,
                ShopGoods::at(world.seed(), plan.id) == ShopGoods::Groceries,
                None,
                sales.as_ref().and_then(|fit| {
                    fit.slots
                        .iter()
                        .any(|slot| slot.point == bin.at.point)
                        .then_some(inhabited::stock::FittedTop::RetailSalesShelf)
                }),
            )
        };
        let transform = Transform::from_translation(base(bin.at.point))
            .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(bin.facing)));
        let id = commands
            .spawn((
                Mesh3d(meshes.add(items.into_mesh())),
                MeshMaterial3d(assets.material.clone()),
                transform,
                ChildOf(parent),
            ))
            .id();
        if !cloth.positions.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(inhabited::linen_mesh(cloth))),
                MeshMaterial3d(live.linen.clone()),
                ChildOf(id),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_entry_masks_the_axis_but_the_real_bookstore_bays_reveal_only_sale_cells() {
        let door = Point::new(114631, 84423);
        let region = worldgen::regional::RegionalWorld::with_version(17, 46).unwrap();
        let plan = region.neighborhood_shops().find(|p| p.id == door).unwrap();
        let front = Front::fit(plan, 17, false).unwrap();
        let stack = worldgen::storeys::plan_building(plan);
        let floor = stack.floor(0).unwrap();
        let threshold = front.point(0, 1);
        let sight = front.cells(threshold, floor, |_| true);
        let cut = front.roof_section(floor, &sight);
        assert!(sight.is_subset(&cut));
        assert!(cut.iter().all(|&p| front.bay(p, front.side).is_some()
            || floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail))));
        assert!(!cut.contains(&Point::new(114626, 84419)));
        assert!(!sight.contains(&front.point(0, -2)));
        assert!(sight.contains(&Point::new(114626, 84420)));
        assert!(sight.contains(&Point::new(114626, 84421)));
        assert!(
            sight
                .iter()
                .all(|&p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail)))
        );
        assert!(front.cells(front.point(0, -7), floor, |_| true).is_empty());
        let outside = front.point(1, 3);
        assert!(front.cells(outside, floor, |_| false).is_empty());
        assert!(!front.near(front.point(0, -7)));
        assert!(front.near(front.point(0, 2)));
    }

    #[test]
    fn signed_compound_windows_reveal_their_live_displays_from_the_public_side() {
        use worldgen::regional::{
            HIGHSTREET_FACADE_REGION_GENERATOR_VERSION, HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION,
            RegionalWorld, ShopDisplayKind,
        };

        for (version, seed, address) in [
            (
                HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION,
                42,
                Point::new(63109, -212306),
            ),
            (
                HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION,
                731,
                Point::new(54080, -206321),
            ),
            (
                HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
                42,
                Point::new(63109, -212306),
            ),
            (
                HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
                731,
                Point::new(54080, -206321),
            ),
        ] {
            let region = RegionalWorld::with_version(seed, version).unwrap();
            let site = region
                .highstreet_compounds()
                .find(|site| site.id == address)
                .unwrap();
            let windows: Vec<_> = site
                .shop_windows
                .iter()
                .map(|&window| {
                    let display = *site
                        .displays
                        .iter()
                        .find(|d| {
                            d.shop == window.shop
                                && matches!(
                                    d.kind,
                                    ShopDisplayKind::MarketStall | ShopDisplayKind::WritingCabinet
                                )
                        })
                        .unwrap();
                    let [dx, dy] = window.inward;
                    let stand = [2, 1, 3, 4, 5]
                        .into_iter()
                        .map(|n| Point::new(window.wall.x - n * dx, window.wall.y - n * dy))
                        .find(|&p| {
                            let tile = region.tile(p);
                            tile.walkable()
                                && tile.feature.is_none()
                                && region.building_id_at(p).is_none()
                        })
                        .expect("signed pane has an outdoor preview position");
                    let plan = region
                        .buildings_in_chunk(window.shop.chunk())
                        .into_iter()
                        .find(|p| p.id == window.shop)
                        .unwrap();
                    (window, display, stand, plan)
                })
                .collect();
            assert_eq!(windows.len(), 2);
            let world = Sandbox::from_region_at(region, windows[0].2).unwrap();
            for (window, display, stand, plan) in windows {
                assert!(world.tile(stand).walkable());
                let front = Front::for_world(&plan, &world).unwrap();
                assert_eq!(
                    front.signed_panes.is_some(),
                    version == HIGHSTREET_FACADE_REGION_GENERATOR_VERSION
                );
                assert_eq!(front.display_bay(), front.bay(window.wall, front.side));
                assert!(front.display_bay().is_some());
                let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
                let visible = front.cells(stand, floor, |point| {
                    !matches!(
                        world.tile(point).feature,
                        Some(Feature::Wall | Feature::Door | Feature::ParkedVehicle)
                    )
                });
                assert!(visible.contains(&display.point));
                let stock = world.retail_stock_in_view(&plan, floor, &visible);
                let bin = stock
                    .iter()
                    .find(|bin| bin.at.point == display.point)
                    .unwrap();
                assert!(bin.stacks.len() >= 3);
                assert!(
                    matches!(tract_trade::stock_top(&world, plan.id, bin), Some(inhabited::stock::FittedTop::ShopDisplay(kind)) if kind == display.kind)
                );
                assert!(front.roof_section(floor, &visible).contains(&window.wall));
                let behind = Point::new(
                    window.wall.x + 2 * window.inward[0],
                    window.wall.y + 2 * window.inward[1],
                );
                assert!(front.cells(behind, floor, |_| true).is_empty());
            }
        }
    }

    #[test]
    fn roof_index_mask_restores_an_adjacent_chunk_without_rebuilding_vertices() {
        let origin = Point::new(-32, 96);
        let mut batch = Batch::default();
        for x in [0., 1.] {
            batch.horizontal(Vec3::new(x, 3., 0.), Vec2::ONE, [1.; 4]);
        }
        let mut mesh = batch.into_mesh();
        let before: Vec<_> = mesh.indices().unwrap().iter().collect();
        let mut roof = Roof::new(origin);
        roof.update(&mut mesh, &[origin].into_iter().collect());
        assert_eq!(mesh.indices().unwrap().len(), 6);
        assert!(mesh.indices().unwrap().iter().all(|i| i >= 4));
        roof.update(&mut mesh, &BTreeSet::new());
        assert_eq!(mesh.indices().unwrap().iter().collect::<Vec<_>>(), before);
    }
}
