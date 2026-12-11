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
    let x = point.x.div_euclid(scale);
    let y = point.y.div_euclid(scale);
    let dx = point.x.rem_euclid(scale);
    let dy = point.y.rem_euclid(scale);
    let value = |x, y| (sample(seed, salt, x, y) >> 56) as i32;
    let top = ease(value(x, y), value(x + 1, y), dx, scale);
    let bottom = ease(value(x, y + 1), value(x + 1, y + 1), dx, scale);
    ease(top, bottom, dy, scale)
}
