use crate::{Point, Terrain, Tile, ease, sample};

const LAND: u64 = 0x6499_5c5d_fef1_739e;
const RIDGES: u64 = 0x74a9_0fd6_79b9_47e7;
const DETAIL: u64 = 0x786b_d7bf_d624_df89;
const RAINFALL: u64 = 0xb747_4ea9_d323_837a;
const CANOPY: u64 = 0xfffa_d937_b67f_3b8c;

pub(crate) fn tile(seed: u64, point: Point) -> Tile {
    let broad = noise(seed, LAND, point, 82);
    let ridges = noise(seed, RIDGES, point, 36);
    let detail = noise(seed, DETAIL, point, 13);
    let elevation = ((broad * 5 + ridges * 3 + detail * 2) / 10) as u8;

    let terrain = match elevation {
        0..=91 => Terrain::Water,
        92..=104 => Terrain::Sand,
        184.. => Terrain::Rock,
        _ => {
            let wetness = noise(seed, RAINFALL, point, 61);
            let canopy = noise(seed, CANOPY, point, 19);
            if (wetness * 2 + canopy) / 3 > 126 && elevation >= 112 {
                Terrain::Forest
            } else {
                Terrain::Grass
            }
        }
    };
    Tile {
        terrain,
        feature: None,
        elevation,
    }
}

pub(super) fn noise(seed: u64, salt: u64, point: Point, scale: i32) -> i32 {
    let [top, bottom] = noise_rows(seed, salt, point, scale);
    ease(top, bottom, point.y.rem_euclid(scale), scale)
}

#[inline]
fn noise_rows(seed: u64, salt: u64, point: Point, scale: i32) -> [i32; 2] {
    let x = point.x.div_euclid(scale);
    let y = point.y.div_euclid(scale);
    let dx = point.x.rem_euclid(scale);
    let value = |x, y| (sample(seed, salt, x, y) >> 56) as i32;
    let top = ease(value(x, y), value(x + 1, y), dx, scale);
    let bottom = ease(value(x, y + 1), value(x + 1, y + 1), dx, scale);
    [top, bottom]
}

/// Inclusive bounds on a rectangle wholly inside one noise cell. Each
/// horizontal interpolation is monotone even with integer rounding.
/// The vertical interpolation is monotone in each input and, for fixed
/// inputs, in y. The two rows need not slope in the same direction.
pub(super) fn noise_bounds(
    seed: u64,
    salt: u64,
    lo: Point,
    hi: Point,
    scale: i32,
) -> Option<[i32; 2]> {
    if lo.x.div_euclid(scale) != hi.x.div_euclid(scale)
        || lo.y.div_euclid(scale) != hi.y.div_euclid(scale)
    {
        return None;
    }
    let [a, b] = noise_rows(seed, salt, lo, scale);
    let [c, d] = noise_rows(seed, salt, hi, scale);
    let ends = |u, v| [lo, hi].map(|p| ease(u, v, p.y.rem_euclid(scale), scale));
    let [x, y] = ends(a.min(c), b.min(d));
    let [s, t] = ends(a.max(c), b.max(d));
    Some([x.min(y), s.max(t)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_noise_stays_within_the_cell_envelope() {
        let scale = 31;
        for ix in -3..=3 {
            for iy in -3..=3 {
                let lo = Point::new(ix * scale + 2, iy * scale + 7);
                let hi = Point::new(lo.x + 23, lo.y + 21);
                let [low, high] = noise_bounds(42, LAND, lo, hi, scale).unwrap();
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        assert!((low..=high).contains(&noise(42, LAND, Point::new(x, y), scale)));
                    }
                }
                assert!(
                    noise_bounds(42, LAND, lo, Point::new(hi.x + scale, hi.y), scale).is_none()
                );
            }
        }
    }
}
