//! Horizontal distance and emitter anchor for ordered room rectangles in the
//! compatibility study. The outdoor edge score precedes tile-center snapping.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosestPoint {
    pub squared: f32,
    pub position: [f32; 2],
}

fn tile_center(query: [f32; 2], position: [f32; 2]) -> ClosestPoint {
    let dx = f64::from(query[0] - position[0]);
    let dy = f64::from(query[1] - position[1]);
    ClosestPoint {
        squared: (dx * dx + dy * dy) as f32,
        position,
    }
}

/// Evaluate a segment along one coordinate. The source projection uses a
/// float numerator, a double division and distance, and a float incumbent.
fn update_edge(
    query: [f32; 2],
    axis: usize,
    start: f32,
    end: f32,
    fixed: f32,
    best: &mut ClosestPoint,
) {
    let length = end - start;
    let ratio = f64::from((query[axis] - start) * length) / f64::from(length).powi(2);
    let along = f64::from(start) + ratio.clamp(0.0, 1.0) * f64::from(length);
    let shift = f64::from(query[axis]) - along;
    let normal = f64::from(query[1 - axis]) - f64::from(fixed);
    let squared = shift * shift + normal * normal;
    if squared < f64::from(best.squared) {
        best.squared = squared as f32;
        best.position[axis] = along as i32 as f32 + 0.5;
        best.position[1 - axis] = fixed;
    }
}

fn rectangle(query: [f32; 2], rect: [i32; 4]) -> ClosestPoint {
    let [x, y, width, height] = rect;
    let x2 = x.wrapping_add(width) as f32;
    let y2 = y.wrapping_add(height) as f32;
    let x = x as f32;
    let y = y as f32;
    if width == 1 && height == 1 {
        return tile_center(query, [x + 0.5, y + 0.5]);
    }
    if (x..x2).contains(&query[0]) && (y..y2).contains(&query[1]) {
        return tile_center(query, query.map(|v| v.floor() + 0.5));
    }
    let mut best = ClosestPoint {
        squared: f32::MAX,
        position: [0.0; 2],
    };
    if width > 1 {
        update_edge(query, 0, x + 0.5, x2 - 0.5, y + 0.5, &mut best);
        update_edge(query, 0, x2 - 0.5, x + 0.5, y2 - 0.5, &mut best);
    }
    if height > 1 {
        update_edge(query, 1, y + 0.5, y2 - 0.5, x2 - 0.5, &mut best);
        update_edge(query, 1, y2 - 0.5, y + 0.5, x + 0.5, &mut best);
    }
    best
}

/// Rooms retain their rectangle order. A half-unit squared score ends the
/// search; an empty building preserves the caller's original output position.
pub fn building_closest_point(
    rooms: &[Vec<[i32; 4]>],
    query: [f32; 2],
    original_output: [f32; 2],
) -> ClosestPoint {
    let mut best = ClosestPoint {
        squared: f32::MAX,
        position: original_output,
    };
    for rect in rooms.iter().flatten() {
        let candidate = rectangle(query, *rect);
        if candidate.squared < best.squared {
            best = candidate;
        }
        if candidate.squared <= 0.5 {
            break;
        }
    }
    best
}

/// The render cell considers buildings supplied by its cutaway pass. Each
/// camera tracks its own membership, with the ten-tile boundary on the near side.
pub fn collapsed_building_is_black(candidate: bool, squared_distance: f32) -> bool {
    candidate && squared_distance > 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_room_within_half_a_squared_tile_owns_the_anchor() {
        let single = [0, 0, 1, 1];
        let larger = [1, 0, 3, 4];
        for (rects, position, score) in [
            ([single, larger], [0.5, 0.5], 0x3e85_38ef),
            ([larger, single], [1.5, 0.5], 0x3e75_f6fe),
        ] {
            let result = building_closest_point(&[rects.to_vec()], [1.01, 0.49], [0.0; 2]);
            assert_eq!(result.position, position);
            assert_eq!(result.squared.to_bits(), score);
        }
    }

    #[test]
    fn a_projected_edge_can_snap_across_a_negative_tile_boundary() {
        let result = building_closest_point(&[vec![[-3, -4, 5, 3]]], [-1.75, -5.5], [0.0; 2]);
        assert_eq!(result.position, [-0.5, -3.5]);
        assert_eq!(result.squared, 4.0);
        assert!(!collapsed_building_is_black(true, 100.0));
        assert!(collapsed_building_is_black(true, 100.0_f32.next_up()));
        assert!(!collapsed_building_is_black(false, 101.0));
    }
}
