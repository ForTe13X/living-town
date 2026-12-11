//! Street-facing employers and the public and receiving paths that actually serve them.
use super::*;
use std::collections::HashMap;
use worldgen::regional::{WorksAddress, WorksSurface, WorksTenant, WorksTenantKind};

#[path = "work_block/cart.rs"]
pub(crate) mod cart;
#[path = "work_block/envelope.rs"]
mod envelope;
#[path = "work_block/fence.rs"]
pub(super) mod fence;
#[path = "work_block/floor_zones.rs"]
mod floor_zones;
#[path = "work_block/lettering.rs"]
pub(super) mod lettering;
#[path = "work_block/loading.rs"]
pub(super) mod loading;
#[path = "work_block/office.rs"]
pub(super) mod office;
#[path = "work_block/passage.rs"]
mod passage;
#[path = "work_block/samples.rs"]
pub(super) mod samples;
#[path = "work_block/waiting.rs"]
pub(super) mod waiting;

fn coordinates(t: WorksTenant, p: Point) -> (i32, i32) {
    let x = p.x - t.door.x;
    let z = p.y - t.door.y;
    let [f, g] = t.inward;
    (x * g - z * f, x * f + z * g)
}

/// Regional indexing supplies only real paved cells in this streamed chunk.
pub(super) fn surfaces(world: &Sandbox, coord: ChunkCoord) -> HashMap<Point, WorksSurface> {
    match world.worldgen() {
        WorldSource::Region(region) => region.works_surfaces_in_chunk(coord).collect(),
        WorldSource::Expedition(_) => HashMap::new(),
    }
}

pub(super) fn address(world: &Sandbox, door: Point) -> Option<&WorksAddress> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region
        .works_tenant_at(door)
        .filter(|site| site.tenant.door == door)
}

pub(super) fn paving(
    geom: &mut ChunkGeometry,
    world: &Sandbox,
    role: WorksSurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let sample = visual_sample(0x5bf428, point);
    let (surface, tint) = match role {
        WorksSurface::GravelShoulder => (Surface::Gravel, [0.67, 0.62, 0.54]),
        WorksSurface::Footway => (Surface::Concrete, [0.68, 0.64, 0.57]),
        WorksSurface::PedestrianPassage => (Surface::Concrete, [0.63, 0.61, 0.56]),
        WorksSurface::ServiceLane => (Surface::Asphalt, [0.43, 0.42, 0.4]),
        WorksSurface::Hardstand => (Surface::ShopConcrete, [0.275, 0.305, 0.348]),
    };
    let batch = if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    };
    batch.horizontal(at, Vec2::ONE, color(tint, 0.93 + 0.08 * unit(sample)));
    if lod == Lod::Far {
        return;
    }
    match role {
        WorksSurface::GravelShoulder | WorksSurface::ServiceLane => {}
        WorksSurface::PedestrianPassage => {
            if let WorldSource::Region(region) = world.worldgen()
                && let Some(layout) = region.works_passage_at(point)
            {
                passage::detail(
                    geom,
                    layout,
                    point,
                    at,
                    lod,
                    sample,
                    world.generation_version()
                        >= worldgen::regional::SURFACE_EDGE_REGION_GENERATOR_VERSION,
                );
            }
        }
        WorksSurface::Footway | WorksSurface::Hardstand => {
            let period = if role == WorksSurface::Footway { 2 } else { 5 };
            let seam = color(tint, 0.68);
            if point.x.rem_euclid(period) == 0 {
                geom.decor.horizontal(
                    at + Vec3::new(-0.487, 0.003, 0.),
                    Vec2::new(0.024, 1.),
                    seam,
                );
            }
            if point.y.rem_euclid(period) == 0 {
                geom.decor.horizontal(
                    at + Vec3::new(0., 0.003, -0.487),
                    Vec2::new(1., 0.024),
                    seam,
                );
            }
        }
    }
}

pub(super) fn assemble(
    address: &WorksAddress,
    plan: &BuildingPlan,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    furnishings: Furnishings,
) -> Option<BuildingGeometry> {
    let grade = plan.resolved_storeys.as_deref()?.floor(0)?;
    let tenant = address.tenant;
    let kit = furnishings.kit;
    let origin = ground(coord.origin());
    let front = SIDES
        .iter()
        .position(|s| *s == (-tenant.inward[0], -tenant.inward[1]))?;
    let bays: Vec<_> = address.loading_bays().collect();
    let skin = envelope::Envelope::new(tenant, world.seed(), bays.len());
    let dressings = furnishings
        .dressing
        .map(dressing::Binding::marks)
        .unwrap_or_default();
    let postings = office::postings(tenant, grade, &skin, front);
    let footprint: HashSet<_> = plan.tiles.iter().copied().collect();
    let mut low = RegionalFacade::new(
        plan,
        &footprint,
        kit.style(Role::Wall),
        kit.style(Role::Door),
        world.seed(),
    )?;
    low.skin = skin.body;
    let mut out = BuildingGeometry {
        exterior: ExteriorLevels::new(plan.storeys),
        ..default()
    };
    for c in grade.cells.iter().filter(|c| c.point.chunk() == coord) {
        let at = ground(c.point) - origin + Vec3::Y * FLOOR;
        let exterior = exterior_faces(&footprint, c.point);
        let loading_side = bays
            .iter()
            .find(|bay| bay.leaves.contains(&c.point))
            .and_then(|bay| loading::outward_side(bay.inward));
        skin.roof(out.exterior.at(1), at, c.point, exterior, lod);
        let outer = &mut out.exterior.ground;
        tile_foundation(outer, at, exterior, color(skin.body, 0.69));
        tile_foundation(&mut out.cutaway, at, exterior, color(skin.body, 0.69));
        for (i, present) in exterior.into_iter().enumerate() {
            if !present {
                continue;
            }
            let (dx, dy) = SIDES[i];
            let inside = grade.cell(Point::new(c.point.x - dx, c.point.y - dy));
            let face = FacadeFace {
                base: at,
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * i as f32),
            };
            let public = c.point == tenant.door && i == front;
            let receiving = c.point == tenant.service_door() && i == (front + 2) % 4;
            if loading_side == Some(i) {
                skin.loading_lintel(outer, &face);
                continue;
            }
            skin.interior_face(
                &mut out.room_faces,
                &mut out.cutaway,
                &face,
                c.point,
                i,
                front,
                inside,
                world.door_open(c.point),
                lod,
            );
            if lod != Lod::Far {
                for posting in postings
                    .iter()
                    .filter(|p| p.point == c.point && p.side == i)
                {
                    office::post(&mut out.cutaway, *posting, &face);
                }
            }
            if public || receiving {
                skin.entry(outer, &face, public, world.door_open(c.point), lod);
            } else {
                skin.bay(outer, &face, c.point, i, front, inside, lod);
            }
        }
        match c.kind {
            FloorCellKind::Wall => {
                cutaway_partition(&mut out.cutaway, grade, c.point, at, exterior, &low)
            }
            FloorCellKind::Door => {
                if let Some(side) = loading_side {
                    let edge = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                    let threshold = at + edge * Vec3::new(0.0, 0.012, -0.28);
                    let size = if side.is_multiple_of(2) {
                        Vec2::new(1.0, 0.36)
                    } else {
                        Vec2::new(0.36, 1.0)
                    };
                    for batch in [&mut out.interior, outer] {
                        batch.horizontal(at + Vec3::Y * 0.009, Vec2::ONE, color(skin.body, 0.71));
                        batch.horizontal(threshold, size, color([0.47, 0.45, 0.41], 0.87));
                    }
                    continue;
                }
                if tenant.kind == WorksTenantKind::Retail && c.point == tenant.door {
                    let center = at + Vec3::Y * 0.036;
                    for b in [&mut out.interior, outer] {
                        b.horizontal(center, Vec2::splat(0.84), color([0.23, 0.22, 0.19], 1.));
                        b.horizontal(
                            center + Vec3::Y * 0.002,
                            Vec2::splat(0.76),
                            color([0.32, 0.29, 0.23], 1.),
                        );
                    }
                }
                let side = if c.point == tenant.door {
                    front
                } else if c.point == tenant.service_door() {
                    (front + 2) % 4
                } else {
                    partition_door_face(grade, c.point)
                };
                Entry {
                    base: at,
                    facing: side,
                    exterior: exterior.contains(&true),
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open: world.door_open(c.point),
                }
                .draw_with_skin(&mut out.cutaway, 0.78, lod, color(skin.metal, 1.));
            }
            FloorCellKind::Room(room) => {
                let tint = match room {
                    RoomKind::Workshop | RoomKind::Storage => [0.49, 0.48, 0.45],
                    RoomKind::Retail | RoomKind::Reception => [0.62, 0.58, 0.53],
                    _ => [0.53, 0.50, 0.46],
                };
                out.interior
                    .horizontal(at + Vec3::Y * 0.009, Vec2::ONE, color(tint, 1.));
                if tenant.kind == WorksTenantKind::Retail
                    && room == RoomKind::Retail
                    && !tenant.showroom_entry_tile(c.point)
                {
                    out.room_faces.with(Surface::Carpet).horizontal(
                        at + Vec3::Y * 0.029,
                        Vec2::ONE,
                        color([0.285, 0.336, 0.413], 1.),
                    );
                }
                let (across, depth) = skin.coordinates(c.point);
                if tenant.kind == WorksTenantKind::Office
                    && across.rem_euclid(5) == 0
                    && depth.rem_euclid(5) == 3
                    && room != RoomKind::Bath
                {
                    out.interior_lights.push(office::Light::ceiling(
                        at,
                        room,
                        tenant.fitted_office,
                    ));
                }
                if tenant.fitted_office && room == RoomKind::Reading {
                    let tint = color(
                        [0.214, 0.128, 0.087],
                        0.99 + 0.015 * unit(visual_sample(0x53a1, c.point)),
                    );
                    out.room_faces.with(Surface::Carpet).horizontal(
                        at + Vec3::Y * 0.030,
                        Vec2::ONE,
                        tint,
                    );
                } else if tenant.kind == WorksTenantKind::Office
                    || tenant.showroom_entry_tile(c.point)
                {
                    let base = at + Vec3::Y * 0.028;
                    let sample = visual_sample(0xbff5ad, c.point);
                    let tile = if tenant.fitted_office
                        && matches!(room, RoomKind::Reception | RoomKind::Circulation)
                    {
                        [0.969, 0.963, 0.911]
                    } else if tenant.kind == WorksTenantKind::Office {
                        [0.81, 0.75, 0.61]
                    } else {
                        [0.67, 0.67, 0.61]
                    };
                    out.interior
                        .horizontal(base, Vec2::ONE, color([0.59, 0.53, 0.42], 1.));
                    out.interior.horizontal(
                        base + Vec3::Y * 0.002,
                        Vec2::splat(0.978),
                        color(tile, 0.95 + 0.047 * unit(sample)),
                    );
                    if lod == Lod::Near && sample.is_multiple_of(23) {
                        out.interior.horizontal(
                            base + Vec3::new(0.24, 0.003, 0.12),
                            Vec2::new(0.13, 0.021),
                            color([0.51, 0.47, 0.41], 0.81),
                        );
                    }
                }
                // Window-side fixtures and the surface they stand on remain visible behind real glass.
                let (_, depth) = skin.coordinates(c.point);
                if depth <= 3 {
                    outer.horizontal(at + Vec3::Y * 0.009, Vec2::ONE, color(tint, 0.69));
                }
            }
            FloorCellKind::Opening => {}
        }
    }
    if let Some(layout) = address.warehouse_layout() {
        floor_zones::draw_floor(&mut out, address, layout, grade, coord, lod);
    }
    if lod != Lod::Far {
        let furnishings = furnishings.at_floor(0, lod);
        let racks = if furnishings.live {
            super::industrial_racks::fit(world, plan, grade)
        } else {
            Default::default()
        };
        for slot in grade.props.iter().filter(|s| s.point.chunk() == coord) {
            if let Some(rack) = racks.get(&slot.point) {
                super::industrial_racks::place(&mut out, *rack, origin);
                continue;
            }
            let at = ground(slot.point) - origin + Vec3::Y * FLOOR;
            let booking = dressings.iter().find(|m| m.anchor == slot.point);
            if booking
                .is_some_and(|m| m.kind == worldgen::furnishing::dressing::DressingKind::Bookcase)
            {
                continue;
            }
            let office_station = office::station(tenant, grade.cell(slot.point), slot.role);
            if office_station == Some(worldgen::regional::OfficeStation::ClerkDesk) {
                out.interior_lights.push(office::desk_light(slot, at));
            }
            let place = |batch: &mut Batch, models: &mut Vec<ModelPlacement>| {
                if let Some(station) = office_station {
                    if furnishings.dressing.is_some() {
                        waiting::rug(batch, tenant, grade, slot, at);
                    }
                    office::draw(
                        batch,
                        station,
                        slot,
                        at,
                        &grade.props,
                        furnishings.dressing.is_some(),
                    );
                } else if booking.is_none()
                    && samples::eligible(tenant, slot.point, slot.role, grade.cell(slot.point))
                {
                    samples::draw(batch, tenant, slot, &grade.props, at);
                } else if !furnishings.place(batch, models, grade.cell(slot.point), slot, at) {
                    models.push(ModelPlacement {
                        role: fixture_role(slot.role),
                        origin: at,
                        rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
                        scale: 1.,
                    });
                }
            };
            place(&mut out.interior, &mut out.models);
            let (_, depth) = skin.coordinates(slot.point);
            if depth <= 3
                && matches!(
                    tenant.kind,
                    WorksTenantKind::Office | WorksTenantKind::Retail
                )
            {
                place(&mut out.exterior.ground, &mut out.exterior_models);
            }
        }
    }
    Some(out)
}
