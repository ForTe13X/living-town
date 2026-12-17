//! Numbered upper rooms and a small linen store share the exterior walk.
use super::*;
use worldgen::storeys::FloorPlan;

#[derive(Default)]
struct Bay {
    cells: Vec<Point>,
    interior: Batch,
    props: Vec<ModelPlacement>,
}

fn suite_number(mesh: &mut Batch, at: Vec3, turn: Quat, number: usize, f: Finish) {
    let mut plate = |x, y, z, w, h, d, t| {
        mesh.surface_oriented_box(
            at + turn * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            turn,
            t,
            Surface::Concrete,
        )
    };
    plate(0., 0., 0., 0.30, 0.137, 0.024, f.steel);
    let digits = [
        0b1111110u8,
        0b0110000,
        0b1101101,
        0b1111001,
        0b0110011,
        0b1011011,
        0b1011111,
        0b1110000,
        0b1111111,
        0b1111011,
    ];
    for (index, n) in [number / 100, number / 10 % 10, number % 10]
        .into_iter()
        .enumerate()
    {
        let x = (1. - index as f32) * 0.077;
        for (seg, (dx, dy, ww, hh)) in [
            (0., 0.046, 0.037, 0.010),
            (-0.023, 0.024, 0.009, 0.035),
            (-0.023, -0.024, 0.009, 0.035),
            (0., -0.046, 0.037, 0.010),
            (0.023, -0.024, 0.009, 0.035),
            (0.023, 0.024, 0.009, 0.035),
            (0., 0., 0.037, 0.010),
        ]
        .into_iter()
        .enumerate()
        {
            if digits[n] & (1 << (6 - seg)) != 0 {
                plate(x + dx, dy, -0.017, ww, hh, 0.009, f.trim);
            }
        }
    }
}

fn facade(
    mesh: &mut Batch,
    at: Vec3,
    turn: Quat,
    kind: FloorEdgeKind,
    number: Option<usize>,
    f: Finish,
) {
    let mut panel = |x, y, z, w, h, d, t| {
        mesh.surface_oriented_box(
            at + turn * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            turn,
            t,
            Surface::Concrete,
        )
    };
    match kind {
        FloorEdgeKind::Door { .. } => {
            for x in [-0.458, 0.458] {
                panel(x, 1.049, 0., 0.086, 2.098, 0.117, f.trim);
            }
            panel(0., 2.110, 0., 1., 0.095, 0.12, f.trim);
            panel(0., 2.31, 0., 1., 0.320, 0.099, f.wall);
        }
        FloorEdgeKind::Window => {
            panel(0., 0.404, 0., 1., 0.807, 0.113, f.wall);
            panel(0., 2.288, 0., 1., 0.365, 0.113, f.wall);
            panel(0., 1.452, 0., 1., 1.313, 0.071, f.steel);
            panel(0., 1.457, -0.044, 0.877, 1.147, 0.039, f.glass);
            for side in [-1., 1.] {
                panel(side * 0.353, 1.450, -0.067, 0.132, 1.133, 0.016, f.trim);
                panel(
                    side * 0.349,
                    1.450,
                    -0.078,
                    0.021,
                    1.133,
                    0.011,
                    shade(f.trim, 0.76),
                );
            }
            panel(0., 1.457, -0.079, 0.039, 1.202, 0.032, f.steel);
            panel(0., 0.828, -0.053, 1., 0.075, 0.188, f.trim);
            panel(0., 2.094, -0.049, 1., 0.059, 0.149, f.trim);
        }
        _ => {
            panel(0., 1.223, 0., 1., 2.446, 0.100, f.wall);
            panel(0., 0.232, -0.019, 1., 0.459, 0.099, f.brick);
            for y in [0.139, 0.290, 0.435] {
                panel(0., y, -0.071, 1., 0.014, 0.012, f.trim);
            }
            for (x, y) in [(-0.08, 0.075), (0.22, 0.216), (-0.23, 0.359)] {
                panel(x, y, -0.071, 0.011, 0.130, 0.012, f.trim);
            }
        }
    }
    panel(0., 2.457, -0.066, 1., 0.105, 0.233, f.paint);
    panel(0., 2.526, -0.111, 1., 0.051, 0.303, f.trim);
    if let Some(n) = number {
        suite_number(mesh, at + turn * Vec3::new(0., 2.298, -0.064), turn, n, f);
    }
}

fn entry_leaf(mesh: &mut Batch, at: Vec3, turn: Quat, open: bool, f: Finish) {
    let hinge = at + turn * Vec3::new(-0.411, 0., 0.);
    let leaf = if open {
        turn * Quat::from_rotation_y(-FRAC_PI_2)
    } else {
        turn
    };
    let mut panel = |x, y, z, w, h, d, t| {
        mesh.surface_oriented_box(
            hinge + leaf * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            leaf,
            t,
            Surface::Concrete,
        )
    };
    panel(0.412, 1.025, 0., 0.824, 2.050, 0.062, f.paint);
    for sign in [-1., 1.] {
        for (y, h) in [(0.548, 0.710), (1.477, 0.837)] {
            panel(
                0.413,
                y,
                sign * 0.034,
                0.585,
                h,
                0.022,
                shade(f.paint, 0.79),
            );
            panel(
                0.413,
                y,
                sign * 0.047,
                0.532,
                h - 0.050,
                0.010,
                shade(f.paint, 1.08),
            );
        }
        panel(0.731, 0.990, sign * 0.043, 0.066, 0.165, 0.025, f.steel);
        panel(0.699, 0.975, sign * 0.084, 0.105, 0.040, 0.071, f.trim);
    }
}

pub(super) fn build(
    chunk: &mut Patch,
    world: &Sandbox,
    parcel: &MotelBuilding,
    g: &MotelGallery,
    floor: &FloorPlan,
    coord: ChunkCoord,
    f: Finish,
) {
    let origin = ground(coord.origin());
    let mut bays = BTreeMap::<Point, Bay>::new();
    let provisions = chunk
        .assets
        .furnishings(world, parcel.plan())
        .at_floor(1, Lod::Near);
    for cell in floor.cells.iter().filter(|c| c.point.chunk() == coord) {
        let p = cell.point;
        let Some(owner) = closed_owner(g, p) else {
            continue;
        };
        let bay = bays.entry(owner).or_default();
        bay.cells.push(p);
        let base = ground(p) - origin + Vec3::Y * top();
        let roof = base + Vec3::Y * 2.548;
        let mut lid = Batch::default();
        lid.surface_box(
            roof,
            Vec3::new(1., 0.108, 1.),
            shade(f.steel, 1.13),
            Surface::Sheet,
        );
        lid.surface_box(
            roof + Vec3::new(0.466, 0.064, 0.),
            Vec3::new(0.031, 0.028, 1.),
            f.steel,
            Surface::Sheet,
        );
        chunk.attach(lid, Some(owner), &[p], Part::Ceiling);
        let mut cap = Batch::default();
        cap.horizontal(base + Vec3::Y * 0.002, Vec2::ONE, shade(f.steel, 0.63));
        chunk.attach(cap, Some(owner), &[p], Part::PrivateCap);
        let service = g.room_at(p) == Some(RoomKind::Storage);
        bay.interior.horizontal(
            base,
            Vec2::ONE,
            if service { f.slab } else { shade(f.wall, 0.68) },
        );
        if let Some(slot) = floor.props.iter().find(|s| s.point == p) {
            provisions.place(
                &mut bay.interior,
                &mut bay.props,
                Some(cell.kind),
                slot,
                base,
            );
        }
        for (side, (dx, dy)) in SIDES.iter().copied().enumerate() {
            let q = Point::new(p.x + dx, p.y + dy);
            let Some(edge) = floor.edge_between(p, q) else {
                continue;
            };
            let external = matches!(g.room_at(q), None | Some(RoomKind::Circulation));
            let inside = closed_owner(g, q) == Some(owner);
            if inside && p > q {
                continue;
            }
            let out = Vec3::new(dx as f32, 0., dy as f32);
            let at = base + out * 0.483;
            let turn = rotation(out);
            let door = match edge.kind {
                FloorEdgeKind::Door { anchor } => Some(anchor),
                _ => None,
            };
            if !inside {
                let number = door
                    .and_then(|a| g.guests.iter().position(|r| r.entrance == a))
                    .map(|i| 201 + i);
                let mut exterior = Batch::default();
                facade(&mut exterior, at, turn, edge.kind, number, f);
                if g.wall_lights
                    .iter()
                    .any(|w| w.point == q && usize::from(w.facing) == side)
                {
                    finishes::sconce(&mut exterior, at, turn, f);
                }
                chunk.attach(exterior, Some(owner), &[p], Part::Shell);
                if external {
                    let mut cut = Batch::default();
                    if door.is_some() {
                        for x in [-0.450, 0.450] {
                            cut.surface_oriented_box(
                                at + turn * Vec3::new(x, 0.315, 0.),
                                Vec3::new(0.086, 0.63, 0.118),
                                turn,
                                f.trim,
                                Surface::Concrete,
                            );
                        }
                        cut.surface_oriented_box(
                            at + Vec3::Y * 0.022,
                            Vec3::new(0.87, 0.044, 0.176),
                            turn,
                            f.brick,
                            Surface::Brick,
                        );
                    } else {
                        cut.surface_oriented_box(
                            at + Vec3::Y * 0.31,
                            Vec3::new(1., 0.62, 0.11),
                            turn,
                            f.wall,
                            Surface::UpperLimewash,
                        );
                        cut.surface_oriented_box(
                            at + Vec3::Y * 0.632,
                            Vec3::new(1., 0.045, 0.151),
                            turn,
                            f.trim,
                            Surface::Concrete,
                        );
                    }
                    chunk.attach(cut, Some(owner), &[p], Part::CutEdge);
                }
            }
            if let Some(anchor) = door {
                for open in [false, true] {
                    let mut piece = Batch::default();
                    guest_doors::draw(&mut piece, at, side, open, external);
                    chunk.attach(
                        piece,
                        Some(owner),
                        &[p],
                        Part::Door {
                            anchor,
                            open,
                            inside: true,
                        },
                    );
                    if !inside {
                        let mut panel = Batch::default();
                        entry_leaf(&mut panel, at, turn, open, f);
                        chunk.attach(
                            panel,
                            Some(owner),
                            &[p],
                            Part::Door {
                                anchor,
                                open,
                                inside: false,
                            },
                        );
                    }
                }
            } else {
                bay.interior.surface_oriented_box(
                    at + Vec3::Y * 0.118,
                    Vec3::new(1., 0.236, 0.077),
                    turn,
                    f.wall,
                    Surface::UpperLimewash,
                );
                if service {
                    let back = bay
                        .interior
                        .exterior_details
                        .entry((side + 2) % 4)
                        .or_default();
                    facade(back, at, turn, edge.kind, None, f);
                }
            }
        }
    }
    for (owner, bay) in bays {
        chunk.attach(bay.interior, Some(owner), &bay.cells, Part::Interior);
        if !bay.props.is_empty() {
            let parent = chunk
                .cmd
                .spawn((
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    ChildOf(chunk.root),
                    Piece {
                        venue: chunk.venue,
                        cells: bay.cells,
                        owner: Some(owner),
                        part: Part::Interior,
                    },
                ))
                .id();
            for prop in bay.props {
                spawn_fixture(
                    chunk.cmd,
                    chunk.meshes,
                    chunk.assets,
                    parent,
                    prop,
                    Lod::Near,
                );
            }
        }
    }
}
