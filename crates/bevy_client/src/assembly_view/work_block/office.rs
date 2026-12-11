//! Original fittings for the programmed records office. Local -Z is the working side.
use super::*;
use worldgen::PropSlot;
use worldgen::regional::OfficeStation;

#[path = "office/furniture.rs"]
mod furniture;
#[path = "office/paperwork.rs"]
mod paperwork;

pub(in crate::assembly_view) struct Light {
    pub position: Vec3,
    pub lumens: f32,
    pub range: f32,
}

impl Light {
    pub(super) fn ceiling(at: Vec3, room: RoomKind, programmed: bool) -> Self {
        let lumens = if programmed {
            match room {
                RoomKind::Reading => 179_000.,
                RoomKind::Service | RoomKind::Staff => 164_000.,
                RoomKind::Storage => 103_000.,
                _ => 340_000.,
            }
        } else {
            340_000.
        };
        Self {
            position: at + Vec3::Y * 2.75,
            lumens,
            range: 7.,
        }
    }
}

pub(in crate::assembly_view) struct Fixture<'a> {
    pub(in crate::assembly_view) mesh: &'a mut Batch,
    pub(in crate::assembly_view) at: Vec3,
    pub(in crate::assembly_view) turn: Quat,
}

type Paint = [f32; 3];
const WALNUT: Paint = [0.45, 0.275, 0.164];
const OAK: Paint = [0.76, 0.50, 0.29];
const GRAPHITE: Paint = [0.115, 0.145, 0.153];
const STEEL: Paint = [0.43, 0.49, 0.48];
const ALMOND: Paint = [0.86, 0.82, 0.69];
const CREME: Paint = [0.96, 0.91, 0.76];
const TEAL: Paint = [0.252, 0.435, 0.418];
const OCHRE: Paint = [0.77, 0.493, 0.239];

impl Fixture<'_> {
    pub(in crate::assembly_view) fn block(&mut self, at: [f32; 3], size: [f32; 3], paint: Paint) {
        self.tilt(at, size, Quat::IDENTITY, paint);
    }
    pub(in crate::assembly_view) fn tilt(
        &mut self,
        at: [f32; 3],
        size: [f32; 3],
        tilt: Quat,
        paint: Paint,
    ) {
        self.mesh.oriented_box(
            self.at + self.turn * Vec3::from_array(at),
            Vec3::from_array(size),
            self.turn * tilt,
            color(paint, 1.),
        );
    }
    pub(in crate::assembly_view) fn bar(
        &mut self,
        a: [f32; 3],
        b: [f32; 3],
        width: f32,
        paint: Paint,
    ) {
        let (a, b) = (Vec3::from_array(a), Vec3::from_array(b));
        let d = b - a;
        self.tilt(
            ((a + b) * 0.5).to_array(),
            [width, d.length(), width],
            Quat::from_rotation_arc(Vec3::Y, d.normalize()),
            paint,
        );
    }
    // Soft rolled upholstery, bottle or monitor surrounds use a real section, including end caps.
    pub(in crate::assembly_view) fn rings(
        &mut self,
        at: [f32; 3],
        turn: Quat,
        rings: &[[f32; 3]],
        paint: Paint,
    ) {
        let vertices = |v: [f32; 3]| {
            std::array::from_fn::<_, 12, _>(|i| {
                let t = i as f32 * std::f32::consts::TAU / 12.;
                self.at
                    + self.turn
                        * (Vec3::from_array(at)
                            + turn * Vec3::new(t.cos() * v[1], v[0], t.sin() * v[2]))
            })
        };
        let tint = color(paint, 1.);
        let mut a = vertices(rings[0]);
        for r in &rings[1..] {
            let b = vertices(*r);
            for i in 0..12 {
                let j = (i + 1) % 12;
                self.mesh.face([a[i], b[i], b[j], a[j]], tint);
            }
            a = b;
        }
        let top = a;
        let bottom = vertices(rings[0]);
        for i in 1..11 {
            self.mesh.face([top[0], top[i + 1], top[i], top[0]], tint);
            self.mesh
                .face([bottom[0], bottom[i], bottom[i + 1], bottom[0]], tint);
        }
    }
}

pub(super) fn station(
    tenant: WorksTenant,
    room: Option<FloorCellKind>,
    role: PropRole,
) -> Option<OfficeStation> {
    let Some(FloorCellKind::Room(room)) = room else {
        return None;
    };
    tenant.office_station(room, role)
}

pub(in crate::assembly_view) fn tray(station: OfficeStation) -> Option<(Vec3, Vec2)> {
    use OfficeStation::*;
    let (p, dims) = match station {
        ReceptionDesk => ([-0.265, 1.052, -0.245], [0.33, 0.295]),
        ClerkDesk => ([-0.322, 0.805, -0.077], [0.245, 0.324]),
        ArchiveFiles => ([0., 1.393, -0.06], [0.57, 0.37]),
        Copier => ([-0.32, 0.817, -0.085], [0.216, 0.39]),
        Refreshments => ([-0.26, 0.839, -0.04], [0.334, 0.34]),
        VisitorSeat | DeskChair | BreakSeat => return None,
    };
    Some((Vec3::from_array(p), Vec2::from_array(dims)))
}

pub(super) fn draw(
    mesh: &mut Batch,
    station: OfficeStation,
    slot: &PropSlot,
    at: Vec3,
    fixtures: &[PropSlot],
    dressed: bool,
) {
    let mut m = Fixture {
        mesh,
        at,
        turn: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
    };
    use OfficeStation::*;
    match station {
        ReceptionDesk => {
            let (dx, dz) = SIDES[(usize::from(slot.facing) + 1) % 4];
            let neighbor = Point::new(slot.point.x + dx, slot.point.y + dz);
            let joined = fixtures.iter().any(|s| {
                s.role == PropRole::Counter && s.point == neighbor && s.facing == slot.facing
            });
            furniture::reception(&mut m, !joined, dressed);
        }
        ClerkDesk => furniture::clerk(&mut m, dressed),
        VisitorSeat | DeskChair | BreakSeat => furniture::chair(&mut m, station),
        ArchiveFiles => paperwork::files(&mut m),
        Copier => paperwork::copier(&mut m),
        Refreshments if dressed => paperwork::refreshment_counter(&mut m),
        Refreshments => paperwork::cooler(&mut m),
    }
}

pub(super) fn desk_light(slot: &PropSlot, at: Vec3) -> Light {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    Light {
        position: at + turn * Vec3::new(0.369, 1.197, 0.0),
        lumens: 5_800.,
        range: 2.1,
    }
}

// Each mounting is selected once from solid wall cells adjoining the relevant room.
// The face is then culled with the same perpendicular wall when the camera rotates.
#[derive(Clone, Copy)]
pub(super) struct Posting {
    pub point: Point,
    pub side: usize,
    clock: bool,
    wide: bool,
}

pub(super) fn postings(
    tenant: WorksTenant,
    floor: &FloorPlan,
    skin: &envelope::Envelope,
    front: usize,
) -> Vec<Posting> {
    if !tenant.fitted_office {
        return vec![];
    }
    let mut result = Vec::new();
    for (room, clock) in [(RoomKind::Reception, true), (RoomKind::Reading, false)] {
        let nearest = floor
            .props
            .iter()
            .filter(|s| floor.cell(s.point) == Some(FloorCellKind::Room(room)))
            .min_by_key(|s| (s.role == PropRole::Chair, s.point))
            .map(|s| s.point)
            .unwrap_or(tenant.door);
        let mut candidates = Vec::new();
        for c in &floor.cells {
            if c.kind != FloorCellKind::Wall {
                continue;
            }
            for (side, &(x, y)) in SIDES.iter().enumerate() {
                let inside = Point::new(c.point.x - x, c.point.y - y);
                if floor.cell(inside) != Some(FloorCellKind::Room(room))
                    || floor
                        .cell(Point::new(c.point.x + x, c.point.y + y))
                        .is_some()
                    || !skin.solid_office_bay(c.point, side, front, room)
                {
                    continue;
                }
                // A back wall of the ordinary three-quarter building cutaway is the preferred spot.
                // Fall back to the opposite wall if the actual back is glazed or unoccupied.
                let d = inside.x.abs_diff(nearest.x) + inside.y.abs_diff(nearest.y);
                let wide = !clock
                    && [-1, 1].into_iter().all(|sign| {
                        let next = Point::new(c.point.x + y * sign, c.point.y - x * sign);
                        floor.cell(next) == Some(FloorCellKind::Wall)
                            && floor.cell(Point::new(next.x - x, next.y - y))
                                == Some(FloorCellKind::Room(room))
                            && floor.cell(Point::new(next.x + x, next.y + y)).is_none()
                            && skin.solid_office_bay(next, side, front, room)
                    });
                candidates.push((!matches!(side, 0 | 3), !wide, d, c.point, side));
            }
        }
        if let Some((_, narrow, _, point, side)) = candidates.into_iter().min() {
            result.push(Posting {
                point,
                side,
                clock,
                wide: !narrow,
            });
        }
    }
    result
}

pub(super) fn post(b: &mut Batch, p: Posting, face: &FacadeFace) {
    let inside = FacadeFace {
        base: face.base,
        rotation: face.rotation * Quat::from_rotation_y(std::f32::consts::PI),
    };
    let mut m = Fixture {
        mesh: inside.outward_detail(b),
        at: inside.base,
        turn: inside.rotation,
    };
    if p.clock {
        paperwork::clock(&mut m);
    } else {
        paperwork::board(&mut m, p.wide);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::FITTED_OFFICE_REGION_GENERATOR_VERSION;

    #[test]
    fn programmed_station_fits_one_tile_with_its_live_stock_at_every_rotation() {
        use OfficeStation::*;
        for station in [
            ReceptionDesk,
            VisitorSeat,
            ClerkDesk,
            DeskChair,
            ArchiveFiles,
            Copier,
            Refreshments,
            BreakSeat,
        ] {
            for facing in 0..4 {
                let slot = PropSlot {
                    point: Point::new(-15, 12),
                    role: PropRole::Table,
                    facing,
                };
                let mut mesh = Batch::default();
                draw(&mut mesh, station, &slot, Vec3::ZERO, &[slot], false);
                assert!(
                    mesh.positions
                        .iter()
                        .all(|p| p[0].abs() <= 0.5 && p[2].abs() <= 0.5 && p[1] >= 0.0)
                );
                if let Some((top, span)) = tray(station) {
                    assert!(top.x.abs() + span.x * 0.5 < 0.5 && top.z.abs() + span.y * 0.5 < 0.5);
                    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
                    let local_bounds = |verts: &[[f32; 3]]| {
                        verts
                            .iter()
                            .map(|p| turn.inverse() * Vec3::from_array(*p))
                            .fold(
                                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                                |(min, max), p| (min.min(p), max.max(p)),
                            )
                    };
                    assert!(
                        mesh.positions.chunks_exact(4).any(|verts| {
                            let (min, max) = local_bounds(verts);
                            (min.y - max.y).abs() < 0.0001
                                && (min.y - top.y).abs() < 0.033
                                && min.x <= top.x - span.x * 0.5 + 0.002
                                && max.x >= top.x + span.x * 0.5 - 0.002
                                && min.z <= top.z - span.y * 0.5 + 0.002
                                && max.z >= top.z + span.y * 0.5 - 0.002
                        }),
                        "stock tray must physically land on its {station:?} furniture"
                    );
                }
            }
        }
    }

    #[test]
    fn fitted_ceramics_and_live_cups_have_clear_countertop_space() {
        use worldgen::furnishing::dressing::{DressingKind, DressingMount, RoomDressing};
        let slot = PropSlot {
            point: Point::new(0, 0),
            role: PropRole::Counter,
            facing: 0,
        };
        let mark = RoomDressing {
            kind: DressingKind::Earthenware,
            anchor: slot.point,
            facing: 0,
            mount: DressingMount::Furniture {
                lateral: -1,
                depth: -1,
            },
            variant: 0,
        };
        let station = OfficeStation::Refreshments;
        let (tray, size) = crate::assembly_view::dressing::stock_tray(
            false,
            &mark,
            &Kit::default(),
            RoomKind::Staff,
            slot.role,
            Some(station),
        )
        .unwrap();
        let mut mesh = Batch::default();
        draw(&mut mesh, station, &slot, Vec3::ZERO, &[slot], true);
        let mut top_support = false;
        for face in mesh.positions.chunks_exact(4) {
            let (min, max) = face.iter().map(|&v| Vec3::from_array(v)).fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(min, max), p| (min.min(p), max.max(p)),
            );
            if min.y > 0.815 && max.y < 0.821 {
                top_support |= min.x <= tray.x - size.x * 0.5
                    && max.x >= tray.x + size.x * 0.5
                    && min.z <= tray.z - size.y * 0.5
                    && max.z >= tray.z + size.y * 0.5;
            }
            if max.y <= 0.821 {
                continue;
            }
            assert!(
                min.z > tray.z + size.y * 0.5
                    || max.z < tray.z - size.y * 0.5
                    || min.x > tray.x + size.x * 0.5
                    || max.x < tray.x - size.x * 0.5
            );
            // The pottery's shared display socket and bowl fill x -0.24..0.07, z -0.06..0.22.
            assert!(min.x > 0.08 || min.z > 0.22 || max.z < -0.06 || max.x < -0.24);
        }
        assert!(top_support);
    }

    #[test]
    fn postings_are_anchored_to_solid_walls_and_archived_offices_keep_their_art() {
        for inward in [[1, 0], [0, -1], [-1, 0], [0, 1]] {
            let tenant =
                WorksTenant::new(WorksTenantKind::Office, Point::new(-6, 13), inward, 19, 13);
            let plan = tenant.plan();
            let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            let front = SIDES
                .iter()
                .position(|&(x, y)| [x, y] == [-inward[0], -inward[1]])
                .unwrap();
            let skin = envelope::Envelope::new(tenant, 17, 0);
            let posts = postings(tenant, floor, &skin, front);
            assert_eq!(posts.len(), 2);
            for mark in posts {
                let c = mark.point;
                let (x, y) = SIDES[mark.side];
                let room = if mark.clock {
                    RoomKind::Reception
                } else {
                    RoomKind::Reading
                };
                assert_eq!(floor.cell(c), Some(FloorCellKind::Wall));
                assert_eq!(
                    floor.cell(Point::new(c.x - x, c.y - y)),
                    Some(FloorCellKind::Room(room))
                );
                assert_eq!(floor.cell(Point::new(c.x + x, c.y + y)), None);
                assert!(skin.solid_office_bay(c, mark.side, front, room));
            }
            let old = tenant.with_region_version(FITTED_OFFICE_REGION_GENERATOR_VERSION - 1);
            assert!(postings(old, floor, &skin, front).is_empty());
            assert!(
                station(
                    old,
                    Some(FloorCellKind::Room(RoomKind::Reading)),
                    PropRole::Table
                )
                .is_none()
            );
        }
    }
}
