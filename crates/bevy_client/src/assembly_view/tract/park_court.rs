//! Materials for a park's signed seating courts and sidewalk mouths.
use super::*;
use worldgen::regional::ParkPauseCourtSize;

pub(super) fn seat(
    output: &mut Vec<ImportedFixture>,
    park: &NeighborhoodPark,
    point: Point,
    at: Vec3,
    rotation: Quat,
) {
    let compact = park.pause_court().is_some_and(|court| {
        court.size == ParkPauseCourtSize::Single
            && court.seats.iter().any(|seat| seat.bench == point)
    });
    let path = if compact || park.kind == ParkKind::VillageGreen {
        "kits/models/park126-bench-timber.glb"
    } else {
        "kits/models/park126-bench-civic.glb"
    };
    output.push(ImportedFixture {
        path,
        pose: Transform::from_translation(at).with_rotation(rotation),
    });
}

pub(super) fn paving(
    terrain: &mut Batch,
    park: &NeighborhoodPark,
    point: Point,
    tile: TractTile,
    at: Vec3,
    sample: u64,
    lod: Lod,
) -> bool {
    let Some(court) = park.pause_court() else {
        return false;
    };
    let court_cell = court.cells.contains(&point);
    let gate = (tile == TractTile::Sidewalk && park.entrances.contains(&point))
        .then(|| gate_heading(park, point))
        .flatten();
    if !court_cell && gate.is_none() {
        return false;
    }
    let compact = court.size == ParkPauseCourtSize::Single;
    let (field, edging) = match park.kind {
        ParkKind::VillageGreen => ([0.78, 0.67, 0.53], [0.70, 0.60, 0.47]),
        ParkKind::FormalGarden => ([0.76, 0.73, 0.63], [0.58, 0.58, 0.52]),
        ParkKind::NeighborhoodSquare => ([0.80, 0.76, 0.69], [0.57, 0.58, 0.58]),
    };
    terrain.surface_top(at, Vec2::ONE, color(field, 0.82), Surface::ParkSetts);
    if lod == Lod::Far {
        return true;
    }

    let rotation = gate.map_or(Quat::IDENTITY, cardinal_rotation);
    for row in 0usize..4 {
        // The half-length ends let the bond continue across tile and chunk seams.
        let shifted = !row.is_multiple_of(2);
        let spans: &[(f32, f32)] = if shifted {
            &[(-0.5, 0.25), (-0.25, 0.50), (0.25, 0.25)]
        } else {
            &[(-0.5, 0.50), (0.0, 0.50)]
        };
        for (column, &(x, width)) in spans.iter().enumerate() {
            let center =
                at + rotation * Vec3::new(x + width / 2., 0.002, (row as f32 + 0.5) * 0.25 - 0.5);
            let shade = 0.95 + 0.15 * unit(sample.rotate_left((row * 13 + column * 7) as u32));
            let size = if gate.is_some_and(|[dx, _]| dx != 0) {
                Vec2::new(0.237, width - 0.013)
            } else {
                Vec2::new(width - 0.013, 0.237)
            };
            terrain.surface_top(center, size, color(field, shade), Surface::ParkSetts);
        }
    }

    for (dx, dz) in SIDES {
        let edge = gate.map_or_else(
            || {
                let next = Point::new(point.x + dx, point.y + dz);
                !court.cells.contains(&next) && !matches!(park.tile(next), Some(TractTile::Path))
            },
            |[fx, fz]| dx * fx + dz * fz == 0,
        );
        if edge {
            let size = if dx == 0 {
                Vec2::new(1., 0.075)
            } else {
                Vec2::new(0.075, 1.)
            };
            let at = at + Vec3::new(dx as f32 * 0.4625, 0.006, dz as f32 * 0.4625);
            let material = if compact && court_cell {
                Surface::Brick
            } else {
                Surface::ParkSetts
            };
            terrain.surface_top(at, size, color(edging, 1.04), material);
        }
    }
    true
}

fn gate_heading(park: &NeighborhoodPark, gate: Point) -> Option<[i32; 2]> {
    SIDES
        .into_iter()
        .filter_map(|(dx, dy)| {
            let inside = Point::new(gate.x + dx, gate.y + dy);
            (park.tile(inside) == Some(TractTile::Path)).then_some((
                inside.x.abs_diff(park.center.x) + inside.y.abs_diff(park.center.y),
                [dx, dy],
            ))
        })
        .min()
        .map(|(_, heading)| heading)
}
