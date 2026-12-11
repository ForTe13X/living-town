use super::*;
use crate::assembly_view::upper_windows::{HALF_WIDTH, HEAD, SILL};
use worldgen::{
    furnishing::living::LivingFinishTier,
    furnishing::upper_home::{UpperProgram, UpperRoom},
    storeys::FloorEdgeKind,
};

fn boundary(
    building: &BuildingPlan,
    floor: &FloorPlan,
    p: Point,
    side: usize,
) -> Option<FloorEdgeKind> {
    let (dx, dy) = SIDES[side];
    let wall = Point::new(p.x + dx, p.y + dy);
    if let Some(selected) = worldgen::windows::upper_window_face(building, floor.level, p, (dx, dy))
    {
        return Some(if selected.is_some() {
            FloorEdgeKind::Window
        } else {
            FloorEdgeKind::Wall
        });
    }
    if let Some(e) = floor.edge_between(p, wall) {
        return Some(e.kind);
    }
    if floor.cell(wall) != Some(FloorCellKind::Wall) {
        return None;
    }
    if worldgen::windows::compact_window_bay(floor, wall, side).is_some() {
        Some(FloorEdgeKind::Window)
    } else {
        Some(FloorEdgeKind::Wall)
    }
}

pub(in crate::assembly_view) fn cell(
    out: &mut SurfaceBatches,
    building: &BuildingPlan,
    floor: &FloorPlan,
    room: &UpperRoom,
    p: Point,
    (origin, elevation): (Point, f32),
    living: Option<LivingFinishTier>,
) {
    let at = ground(p) - ground(origin) + Vec3::Y * elevation;
    use worldgen::furnishing::activity::ActivityKind;
    let study = room
        .activities
        .iter()
        .any(|g| g.kind == ActivityKind::Study);
    let furnished = !room.activities.is_empty();
    let (timber, wall, wash, skirt) = match room.program {
        UpperProgram::ShopStudy => (
            [0.78, 0.65, 0.51],
            Surface::UpperLimewash,
            [0.79, 0.86, 0.76],
            [0.38, 0.29, 0.20],
        ),
        UpperProgram::StairLanding => (
            [0.97, 0.86, 0.65],
            Surface::UpperLimewash,
            [1., 0.98, 0.93],
            [0.60, 0.43, 0.27],
        ),
        UpperProgram::ShopSitting if furnished => (
            [0.68, 0.57, 0.47],
            Surface::UpperLimewash,
            if study {
                [0.82, 0.79, 0.75]
            } else {
                [0.99, 0.91, 0.72]
            },
            [0.41, 0.32, 0.25],
        ),
        UpperProgram::ShopSitting => (
            [0.79, 0.57, 0.44],
            if room.frontage.is_some() {
                Surface::UpperFlowerStripe
            } else {
                Surface::UpperWallpaper
            },
            [0.98, 1., 0.95],
            [0.50, 0.32, 0.24],
        ),
    };
    if let Some(tier) = living {
        dressing::living::floor(out, at + Vec3::Y * 0.012, tier);
    } else if matches!(floor.cell(p), Some(FloorCellKind::Room(_))) {
        out.with(if furnished {
            Surface::Oak
        } else {
            Surface::UpperBoards
        })
        .horizontal(at + Vec3::Y * 0.012, Vec2::ONE, color(timber, 1.));
    }
    for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
        let Some(edge) = boundary(building, floor, p, side) else {
            continue;
        };
        if matches!(edge, FloorEdgeKind::Door { .. }) {
            continue;
        }
        let inward = Vec3::new(-dx as f32, 0., -dy as f32);
        let right = Vec3::Y.cross(inward);
        let face = |deep: f32, left: f32, rightmost: f32, bottom: f32, top: f32| {
            let base = at - inward * deep;
            [
                base + right * left + Vec3::Y * bottom,
                base + right * rightmost + Vec3::Y * bottom,
                base + right * rightmost + Vec3::Y * top,
                base + right * left + Vec3::Y * top,
            ]
        };
        let mut paint = |left, right, bottom, top| {
            out.with(wall)
                .face(face(0.477, left, right, bottom, top), color(wash, 1.))
        };
        if edge == FloorEdgeKind::Window {
            paint(-0.5, 0.5, 0.12, SILL);
            paint(-0.5, 0.5, HEAD, 2.28);
            paint(-0.5, -HALF_WIDTH, SILL, HEAD);
            paint(HALF_WIDTH, 0.5, SILL, HEAD);
        } else {
            paint(-0.5, 0.5, 0.12, 2.28);
        }
        if furnished {
            // A timber dado wraps the painted room without crossing the window sill.
            let dado = if study { 0.66 } else { 0.39 };
            out.with(Surface::UpperBoards)
                .face(face(0.471, -0.5, 0.5, 0.125, dado), color(skirt, 1.24));
            out.with(Surface::UpperBoards).face(
                face(0.463, -0.5, 0.5, dado - 0.009, dado + 0.034),
                color(skirt, 1.53),
            );
            out.with(Surface::UpperBoards)
                .face(face(0.466, -0.5, 0.5, 2.196, 2.28), color(skirt, 1.32));
        }
        out.with(Surface::UpperBoards)
            .face(face(0.466, -0.5, 0.5, 0., 0.136), color(skirt, 1.));
        out.with(Surface::UpperBoards)
            .face(face(0.464, -0.5, 0.5, 0.136, 0.157), color(skirt, 1.16));
    }
}

/// A broad daylight contribution at a real window, or diffuse room bounce in an internal hall.
/// The room's lamp and TV retain their separate local lights.
pub(in crate::assembly_view) fn lights(
    cmd: &mut Commands,
    parent: Entity,
    view: &storeys::StoreyView<'_>,
) {
    let Some(rooms) = view.storeys.upper_home.get(&view.level) else {
        return;
    };
    let Some(floor) = view.storeys.floor(view.level) else {
        return;
    };
    let elevation = FLOOR + storey_elevation(view.building.kind, view.level);
    for room in rooms {
        if view
            .gallery_unit
            .is_some_and(|id| id != room.entrance.point)
        {
            continue;
        }
        let Some(&first) = room.cells.first() else {
            continue;
        };
        let base = ground(view.building.id);
        let centre =
            room.cells.iter().map(|&p| ground(p) - base).sum::<Vec3>() / room.cells.len() as f32;
        // Each fitted opening supplies its own switchable daylight.
        if room.frontage.as_ref().is_some_and(|bays| !bays.is_empty()) {
            continue;
        }
        let window = room.cells.iter().find_map(|&p| {
            (0..4)
                .find(|&s| boundary(view.building, floor, p, s) == Some(FloorEdgeKind::Window))
                .map(|s| (p, s))
        });
        let (place, tint, power) = match window {
            Some((p, side)) => {
                let (dx, dy) = SIDES[side];
                (
                    ground(p) - base - Vec3::new(dx as f32, 0., dy as f32) * 0.65,
                    Color::srgb(1., 0.96, 0.88),
                    95_000.,
                )
            }
            None => (centre, Color::srgb(1., 0.91, 0.79), 63_000.),
        };
        cmd.spawn((
            PointLight {
                color: tint,
                intensity: power,
                radius: 1.0,
                range: 7.7,
                ..default()
            },
            Transform::from_translation(place + Vec3::Y * (elevation + 2.17)),
            ChildOf(parent),
        ));
        if (place - centre).length_squared() > 4. {
            let diffuse = centre.lerp(ground(first) - base, 0.10);
            cmd.spawn((
                PointLight {
                    color: Color::srgb(1., 0.91, 0.83),
                    intensity: 36_000.,
                    radius: 1.25,
                    range: 6.8,
                    ..default()
                },
                Transform::from_translation(diffuse + Vec3::Y * (elevation + 2.23)),
                ChildOf(parent),
            ));
        }
    }
}
