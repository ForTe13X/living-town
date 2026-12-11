//! Public-room casework and wall groups on the existing floor and stock plan.

use super::*;
use inhabited::stock::{SHELF_DECKS, room_fixture_role};
use surfaces::Surface;
use worldgen::{
    PropSlot,
    design::DesignSchool,
    furnishing::{
        civic_wall::{self, WallBay},
        dressing::{DressingMount, RoomDressing},
    },
    regional::CIVIC_INTERIOR_REGION_GENERATOR_VERSION,
};

#[derive(Clone, Copy)]
struct Finish {
    timber: [f32; 3],
    enamel: [f32; 3],
    paper: [f32; 3],
}

impl Finish {
    fn new(school: Option<DesignSchool>) -> Self {
        let (timber, enamel, paper) = match school {
            Some(DesignSchool::ArtsAndCrafts) | None => {
                ([0.62, 0.45, 0.28], [0.20, 0.34, 0.29], [0.87, 0.80, 0.63])
            }
            Some(DesignSchool::ArtDeco) => {
                ([0.53, 0.36, 0.24], [0.29, 0.27, 0.39], [0.89, 0.82, 0.64])
            }
            Some(DesignSchool::Bauhaus) => {
                ([0.75, 0.62, 0.42], [0.22, 0.34, 0.46], [0.89, 0.88, 0.76])
            }
        };
        Self {
            timber,
            enamel,
            paper,
        }
    }
}

pub(super) fn enabled(version: u32) -> bool {
    version >= CIVIC_INTERIOR_REGION_GENERATOR_VERSION
}

fn table_in(floor: &FloorPlan, room: RoomKind) -> Option<&PropSlot> {
    floor.props.iter().find(|slot| {
        slot.role == PropRole::Table && floor.cell(slot.point) == Some(FloorCellKind::Room(room))
    })
}

pub(super) fn meeting_textile(
    mesh: &mut Batch,
    floor: &FloorPlan,
    origin: Vec3,
    elevation: f32,
    school: Option<DesignSchool>,
) {
    let Some(table) = table_in(floor, RoomKind::Meeting) else {
        return;
    };
    let (dx, dz) = SIDES[usize::from(table.facing)];
    let back = Point::new(table.point.x - dx, table.point.y - dz);
    let wide = [table.point, back].into_iter().all(|center| {
        [-1, 0, 1].into_iter().all(|across| {
            let point = Point::new(center.x - across * dz, center.y + across * dx);
            let forward = Point::new(point.x + dx, point.y + dz);
            floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Meeting))
                && floor.edge_between(center, point).is_none()
                && (center != back || floor.edge_between(point, forward).is_none())
        })
    });
    let crosswise = dx == 0;
    let size = match (wide, crosswise) {
        (true, true) => Vec2::new(2.82, 1.76),
        (true, false) => Vec2::new(1.76, 2.82),
        _ => Vec2::splat(0.96),
    };
    let center = if wide {
        (ground(table.point) - origin + ground(back) - origin) * 0.5
    } else {
        ground(table.point) - origin
    } + Vec3::Y * (elevation + room_floors::FINISH_HEIGHT + 0.004);
    let finish = Finish::new(school);
    mesh.surface_top(
        center,
        size,
        color(finish.enamel, 1.76),
        Surface::BankCarpet,
    );
    let braid = color(finish.paper, 0.67);
    for sign in [-1., 1.] {
        mesh.horizontal(
            center + Vec3::new(sign * (size.x * 0.5 - 0.070), 0.002, 0.),
            Vec2::new(0.022, size.y - 0.12),
            braid,
        );
        mesh.horizontal(
            center + Vec3::new(0., 0.002, sign * (size.y * 0.5 - 0.070)),
            Vec2::new(size.x - 0.12, 0.022),
            braid,
        );
    }
}

pub(super) fn fixture(
    mesh: &mut Batch,
    floor: &FloorPlan,
    slot: &PropSlot,
    at: Vec3,
    furnishings: Furnishings<'_>,
) -> bool {
    let Some(FloorCellKind::Room(room @ (RoomKind::Meeting | RoomKind::Reading))) =
        floor.cell(slot.point)
    else {
        return false;
    };
    if !matches!(slot.role, PropRole::Table | PropRole::Shelf)
        || furnishings
            .dressing
            .is_some_and(|dressing| dressing.bookcase(slot.point))
    {
        return false;
    }
    let style = furnishings
        .kit
        .style(room_fixture_role(room, slot.role, furnishings.kit));
    let [w, h, d] = style.size;
    if style.model.is_some() || w > 1.0 || d > 1.0 {
        return false;
    }
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    let finish = Finish::new(furnishings.school);
    let frame = color(finish.timber, 0.88);
    let joinery = color(finish.timber, 1.14);
    let enamel = color(finish.enamel, 1.12);
    let wood = if room == RoomKind::Reading {
        Surface::LibraryReadingOak
    } else {
        Surface::Oak
    };
    let mut block = |p, size, tint| {
        let scale = Vec3::new(w, h, d);
        mesh.oriented_box(
            at + turn * (Vec3::from_array(p) * scale),
            Vec3::from_array(size) * scale,
            turn,
            tint,
        );
    };
    let decks: &[f32] = if slot.role == PropRole::Shelf {
        &SHELF_DECKS
    } else {
        &[1.0]
    };
    if slot.role == PropRole::Shelf {
        for x in [-0.462, 0.462] {
            block([x, 0.480, 0.], [0.077, 0.96, 0.98], frame);
        }
        // Rear rails brace the case below each deck so the stock stays visible
        // from the cutaway camera on either side of the shelf.
        for &deck in &SHELF_DECKS {
            block([0., deck - 0.075, 0.480], [0.86, 0.056, 0.036], frame);
        }
        block([0., 0.158, 0.], [0.85, 0.27, 0.9], enamel);
        block([0., 0.031, 0.], [0.89, 0.062, 0.91], frame);
        for x in [-0.22, 0.22] {
            block([x, 0.17, -0.456], [0.416, 0.238, 0.03], joinery);
            block(
                [x, 0.208, -0.474],
                [0.128, 0.035, 0.006],
                color(finish.paper, 0.92),
            );
            block([x, 0.154, -0.480], [0.106, 0.018, 0.018], enamel);
        }
    } else {
        for x in [-0.418, 0.418] {
            for z in [-0.36, 0.36] {
                block([x, 0.475, z], [0.095, 0.95, 0.112], frame);
                block([x, 0.048, z], [0.102, 0.096, 0.12], enamel);
            }
            block([x, 0.32, 0.], [0.072, 0.08, 0.76], frame);
        }
        block([0., 0.32, 0.], [0.90, 0.062, 0.074], frame);
        for z in [-0.39, 0.39] {
            block([0., 0.860, z], [0.865, 0.174, 0.082], frame);
            block([0., 0.826, z * 1.117], [0.785, 0.045, 0.014], enamel);
        }
    }
    for &height in decks {
        block([0., height - 0.037, 0.], [0.995, 0.074, 0.993], joinery);
    }
    for &height in decks {
        let top = at + Vec3::Y * (h * height + 0.001);
        let corners = [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)]
            .map(|(x, z)| top + turn * Vec3::new(x * w * 0.494, 0., z * d * 0.492));
        mesh.surface_face(corners, color(finish.timber, 1.45), wood);
    }
    true
}

pub(super) fn wall_bays(floor: &FloorPlan) -> [Option<(RoomKind, WallBay)>; 2] {
    [RoomKind::Meeting, RoomKind::Reading].map(|room| {
        let point = table_in(floor, room)?.point;
        Some((room, civic_wall::fit(floor, room, point)?))
    })
}

pub(super) fn covers_wall(
    floor: &FloorPlan,
    bays: &[Option<(RoomKind, WallBay)>; 2],
    mark: &RoomDressing,
) -> bool {
    let (dx, dz) = SIDES[usize::from(mark.facing)];
    mark.mount == DressingMount::Wall
        && bays.iter().flatten().any(|(room, bay)| {
            // The generic picture retains the whole backing run, including
            // neighboring bays. Replace that treatment on the shared plane.
            floor.cell(mark.anchor) == Some(FloorCellKind::Room(*room))
                && side(bay) == usize::from(mark.facing)
                && (mark.anchor.x - bay.room_cell.x) * dx + (mark.anchor.y - bay.room_cell.y) * dz
                    == 0
        })
}

fn side(bay: &WallBay) -> usize {
    SIDES
        .iter()
        .position(|&(x, z)| bay.wall_cell == Point::new(bay.room_cell.x + x, bay.room_cell.y + z))
        .expect("civic bays mount on cardinal walls")
}

pub(super) fn wall_groups(
    mesh: &mut Batch,
    floor: &FloorPlan,
    origin: Vec3,
    elevation: f32,
    school: Option<DesignSchool>,
) {
    let finish = Finish::new(school);
    for (room, bay) in wall_bays(floor).into_iter().flatten() {
        let direction = side(&bay);
        let (dx, dz) = SIDES[direction];
        let plane = if floor.cell(bay.wall_cell) == Some(FloorCellKind::Wall) {
            1.0
        } else {
            0.5
        };
        let center = ((ground(bay.room_cell) - origin) + (ground(bay.end_room_cell) - origin))
            * 0.5
            + Vec3::new(dx as f32 * plane, elevation, dz as f32 * plane);
        let face = FacadeFace {
            base: center,
            rotation: Quat::from_rotation_y(FRAC_PI_2 * (2.0 - direction as f32)),
        };
        notice(mesh, face, f32::from(bay.span_cells) - 0.18, room, finish);
    }
}

fn notice(mesh: &mut Batch, face: FacadeFace, width: f32, room: RoomKind, finish: Finish) {
    let frame = color(finish.timber, 0.99);
    let accent = color(finish.enamel, 1.25);
    let plaster = color(finish.paper, 0.77);
    // Retain just the length of backing the display actually needs. Its base
    // sits on the signed partition and the public route remains in front.
    mesh.oriented_box(
        face.base + face.rotation * Vec3::new(0., 0.792, -0.049),
        Vec3::new(width, 1.584, 0.098),
        face.rotation,
        plaster,
    );
    mesh.oriented_box(
        face.base + face.rotation * Vec3::new(0., 0.118, -0.055),
        Vec3::new(width, 0.236, 0.110),
        face.rotation,
        frame,
    );
    let board = width - 0.13;
    let rotation = face.rotation;
    mesh.oriented_box(
        face.base + rotation * Vec3::new(0., 1.046, -0.103),
        Vec3::new(board, 0.855, 0.097),
        rotation,
        frame,
    );
    face.panel(
        mesh,
        Vec3::new(0., 1.045, -0.153),
        Vec2::new(board - 0.075, 0.774),
        accent,
    );
    let label = if room == RoomKind::Meeting {
        "AGENDA"
    } else {
        "READING"
    };
    work_block::lettering::letters(
        mesh,
        &face,
        label,
        Vec3::new(0., 1.315, -0.155),
        (board * 0.14).min(0.145),
        finish.paper,
    );
    // From play zoom the cards read as three distinct document groups first.
    let card = ((board - 0.16) / 3.).min(0.40);
    for (index, (x, y, h)) in [
        (-0.33, 1.004, 0.328),
        (0.0, 0.946, 0.268),
        (0.33, 1.016, 0.304),
    ]
    .into_iter()
    .enumerate()
    {
        let x = x * (board - 0.08);
        face.panel(
            mesh,
            Vec3::new(x, y, -0.158),
            Vec2::new(card, h),
            color(finish.paper, 1.05 - 0.075 * index as f32),
        );
        face.panel(
            mesh,
            Vec3::new(x, y + h * 0.24, -0.160),
            Vec2::new(card * 0.76, 0.034),
            accent,
        );
        for line in 0..3 {
            face.panel(
                mesh,
                Vec3::new(x, y - 0.009 - line as f32 * 0.037, -0.160),
                Vec2::new(card * (0.73 - line as f32 * 0.063), 0.012),
                frame,
            );
        }
    }
}
