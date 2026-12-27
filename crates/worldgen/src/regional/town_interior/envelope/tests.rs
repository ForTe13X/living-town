use super::*;
use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;

#[test]
fn clearance_tracks_eaves_and_partial_intersections_in_rotated_streets() {
    for angle in (0..24).map(|i| f64::from(i) * std::f64::consts::PI / 12.) {
        let (s, c) = angle.sin_cos();
        let wall = [167_886., -286_413.];
        let context = TownEnvelope {
            neighbours: vec![Neighbour {
                obb: OrientedBox {
                    center: [wall[0] - s * 2.8 + c * 2., wall[1] + c * 2.8 + s * 2.],
                    half_extents: [1.3, 2.],
                    angle_rad: angle,
                },
                roof: 31.,
            }],
        };
        let f = context.facade(wall, [-s, c]);
        assert!(f.clear(2., 0.5, 0.50, 23.));
        assert!(!f.clear(2., 0.5, 1.15, 23.));
        assert!(f.clear(-2., 0.5, 1.15, 23.));
        assert!(f.clear(2., 0.5, 1.15, 31.5));
        assert!(!f.clear(0., 3., 1.15, 30.));
        assert!(context.facade(wall, [s, -c]).clear(2., 1., 1.15, 23.));
    }
}

#[test]
fn taller_corners_keep_their_own_shopfronts_out_of_lower_neighbours() {
    let mut opposed = 0;
    let mut over = 0;
    let mut seam = 0;
    for seed in [42, 573114, 99173] {
        let w = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut n = 0;
        for b in w
            .non_grid_towns()
            .iter()
            .flat_map(|t| t.buildings.iter())
            .filter(|b| b.storeys >= 4)
        {
            if n >= 28 {
                break;
            }
            let envelope = w.town_envelope(b, None);
            if envelope.neighbours.is_empty() {
                continue;
            }
            n += 1;
            let section = w.town_section(b);
            let (s, c) = b.obb.angle_rad.sin_cos();
            let [x, z] = b.obb.center;
            let [hw, hd] = b.obb.half_extents;
            let upper = section.slab(b.storeys as i8 - 1) + 0.85;
            assert!(section.low <= section.high && section.eaves() > upper);
            for (normal, offset, width) in [
                ([c, s], hw, hd),
                ([-c, -s], hw, hd),
                ([-s, c], hd, hw),
                ([s, -c], hd, hw),
            ] {
                let face =
                    envelope.facade([x + offset * normal[0], z + offset * normal[1]], normal);
                let span = width as f32 - 0.5;
                if !face.clear(0., span, 1.30, section.slab(0) + 2.) {
                    opposed += 1;
                    if face.clear(0., span, 1.30, upper) {
                        over += 1;
                    }
                }
            }
            if envelope.neighbours.iter().any(|n| {
                let [x, z] = n.obb.center;
                Point::new(x.floor() as i32, z.floor() as i32).chunk() != b.owner_chunk()
            }) {
                seam += 1;
            }
        }
        assert_eq!(n, 28);
    }
    eprintln!(
        "{opposed} blocked shopfronts, {over} clear above adjacent roofs, {seam} across chunks"
    );
    assert!(opposed > 30 && over > 4 && seam > 10);
}
