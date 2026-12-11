//! Concrete panels and flush transitions inside a signed pedestrian passage.
use super::*;
use worldgen::regional::WorksPedestrianPassage;

pub(super) fn detail(
    geom: &mut ChunkGeometry,
    layout: &WorksPedestrianPassage,
    point: Point,
    at: Vec3,
    lod: Lod,
    key: u64,
    continuous_edges: bool,
) {
    let dx = point.x - layout.public_landing.x;
    let dz = point.y - layout.public_landing.y;
    let [along_x, along_z] = layout.along;
    let [inward_x, inward_z] = layout.inward;
    let column = dx * along_x + dz * along_z;
    let row = dx * inward_x + dz * inward_z;
    let across = Vec2::new(along_x as f32, along_z as f32);
    let into = Vec2::new(inward_x as f32, inward_z as f32);
    let patch = |batch: &mut Batch, offset: Vec2, size: Vec2, height, rgb, tone| {
        let offset = across * offset.x + into * offset.y;
        batch.horizontal(
            at + Vec3::new(offset.x, height, offset.y),
            across.abs() * size.x + into.abs() * size.y,
            color(rgb, tone),
        );
    };

    // The strip is flush across its width. The darker aggregate defines the
    // edges without adding a curb or narrowing either landing.
    let edging = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::ShopConcrete)
    } else {
        &mut geom.ground
    };
    for (edge, side) in [
        (column == 0, -1.0),
        (column == i32::from(layout.width) - 1, 1.0),
    ] {
        if edge {
            if continuous_edges {
                eased_edge(edging, at, [across, into], side, row, layout.length);
            } else {
                patch(
                    edging,
                    Vec2::new(side * 0.423, 0.0),
                    Vec2::new(0.154, 1.0),
                    0.003,
                    [0.40, 0.43, 0.43],
                    0.91 + 0.12 * unit(key >> 16),
                );
            }
        }
    }

    // Panel joints follow the walk instead of turning with the regional grid.
    if row % 3 == 2 {
        patch(
            &mut geom.decor,
            Vec2::new(0.0, -0.464),
            Vec2::new(1.0, 0.026),
            0.006,
            [0.34, 0.34, 0.32],
            0.88 + 0.12 * unit(key >> 8),
        );
    }

    if row == 1 || row == i32::from(layout.length) {
        let rear = row != 1;
        let (offset, finish, color_width) = if rear {
            (0.32, [0.77, 0.59, 0.31], 0.074)
        } else {
            (-0.32, [0.67, 0.69, 0.61], 0.055)
        };
        patch(
            &mut geom.decor,
            Vec2::new(0.0, offset),
            Vec2::new(0.88, 0.174),
            0.007,
            [0.37, 0.39, 0.38],
            0.93,
        );
        // A worn inset marks the rear edge before the asphalt service lane.
        patch(
            &mut geom.decor,
            Vec2::new(0.0, offset),
            Vec2::new(0.72, color_width),
            0.008,
            finish,
            0.72 + 0.20 * unit(key >> 24),
        );
    } else if lod == Lod::Near && key & 7 == 0 {
        let width = 0.15 + 0.13 * unit(key >> 24);
        patch(
            &mut geom.decor,
            Vec2::new(-0.18 + 0.36 * unit(key >> 32), 0.21),
            Vec2::new(width, 0.082),
            0.006,
            [0.49, 0.47, 0.43],
            0.75 + 0.14 * unit(key >> 40),
        );
    }
}

fn edge_width(along: f32, length: u8) -> f32 {
    // The finish begins and ends at the signed landing and eases into a
    // continuous strip across adjacent tiles.
    let reach = (along - 0.5).min(f32::from(length) + 0.5 - along);
    let t = (reach / 0.9).clamp(0., 1.);
    0.154 * t * t * (3. - 2. * t)
}

fn eased_edge(batch: &mut Batch, at: Vec3, axes: [Vec2; 2], side: f32, row: i32, length: u8) {
    let [across, into] = axes;
    let inner = color([0.56, 0.56, 0.52], 1.);
    let outer = color([0.44, 0.46, 0.44], 1.);
    let vertex = |x: f32, z: f32| {
        let offset = across * x + into * z;
        at + Vec3::new(offset.x, 0.003, offset.y)
    };
    for step in 0..4 {
        let near = -0.5 + step as f32 * 0.25;
        let far = near + 0.25;
        let a = edge_width(row as f32 + near, length);
        let b = edge_width(row as f32 + far, length);
        if a == 0. && b == 0. {
            continue;
        }
        let mut positions = [
            vertex(side * (0.5 - a), near),
            vertex(side * (0.5 - b), far),
            vertex(side * 0.5, far),
            vertex(side * 0.5, near),
        ];
        let mut colors = [inner, inner, outer, outer];
        if across.perp_dot(into) * side < 0. {
            positions.reverse();
            colors.reverse();
        }
        let first = batch.positions.len() as u32;
        batch
            .positions
            .extend(positions.map(|point| point.to_array()));
        batch.normals.extend([[0., 1., 0.]; 4]);
        batch.colors.extend(colors);
        batch
            .indices
            .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_passage_edge_eases_at_both_landings_and_agrees_across_tiles() {
        let length = 6;
        assert_eq!(edge_width(0.5, length), 0.);
        assert_eq!(edge_width(6.5, length), 0.);
        assert!(edge_width(0.75, length) < edge_width(1.0, length));
        assert_eq!(edge_width(0.75, length), edge_width(6.25, length));
        assert_eq!(edge_width(1. + 0.5, length), edge_width(2. - 0.5, length));
    }
}
