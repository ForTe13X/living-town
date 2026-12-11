//! Interior finishes and equipment attached to the commercial building program.
use super::*;
use worldgen::{PropRole, PropSlot, hotel::HotelKitchenStation};

pub(super) fn wall(
    m: &mut Batch,
    f: &FacadeFace,
    room: Option<HotelSpace>,
    edge: FloorEdgeKind,
    lit: bool,
    p: &Finishes,
) {
    let mut piece = |x, y, z, w, h, d, t| block(m, f, [x, y, z], [w, h, d], t);
    let kitchen = room == Some(HotelSpace::Kitchen);
    let dining = room == Some(HotelSpace::Dining);
    let trim = if kitchen { p.frame } else { p.wood };
    let plaster = if kitchen {
        p.porcelain
    } else if dining {
        shade(p.brick, 1.12)
    } else {
        shade(p.stone, 1.05)
    };
    let window = edge == FloorEdgeKind::Window;
    piece(
        0.,
        0.47,
        -0.50,
        1.00,
        0.94,
        0.15,
        if kitchen { p.tile } else { shade(trim, 0.86) },
    );
    piece(0., 0.93, -0.50, 1.00, 0.07, 0.18, trim);
    piece(0., 0.08, -0.50, 1.0, 0.16, 0.18, shade(p.frame, 0.8));
    if window {
        for x in [-0.46, 0.46] {
            piece(x, 1.56, -0.50, 0.08, 1.21, 0.13, p.frame);
        }
        piece(0., 1.54, -0.50, 0.86, 1.04, 0.045, p.glass);
        piece(0., 1.53, -0.50, 0.03, 1.12, 0.11, p.frame);
        piece(0., 1.76, -0.50, 0.97, 0.03, 0.10, p.frame);
        piece(0., 2.20, -0.50, 1.00, 0.18, 0.15, plaster);
    } else {
        piece(0., 1.61, -0.50, 1.00, 1.30, 0.14, plaster);
        if lit {
            for z in [-0.616, -0.383] {
                piece(0., 1.78, z, 0.15, 0.34, 0.11, trim);
                piece(
                    0.,
                    1.79,
                    z,
                    0.24,
                    0.19,
                    0.16,
                    color([0.98, 0.84, 0.55], 1.5),
                );
            }
        }
    }
    piece(0., 2.30, -0.50, 1.00, 0.085, 0.18, shade(trim, 0.92));
}

// The sign is fixed to an actual public/service threshold. Both sides can be
// read during play: a glass, a place setting, a saucepan or an ascending stair.
pub(super) fn portal(
    m: &mut Batch,
    f: &FacadeFace,
    a: Option<HotelSpace>,
    b: Option<HotelSpace>,
    p: &Finishes,
) {
    use HotelSpace::*;
    let pair = [a, b];
    let icon = if pair.contains(&Some(Bar)) {
        [0b11111, 0b10001, 0b01010, 0b00100, 0b00100, 0b01110]
    } else if pair.contains(&Some(Kitchen)) {
        [0b00010, 0b01000, 0b01110, 0b11111, 0b10001, 0b01110]
    } else if pair.contains(&Some(Dining)) {
        [0b10101, 0b10101, 0b11101, 0b01001, 0b01001, 0b01001]
    } else if pair.contains(&Some(Stairwell)) {
        [0b00011, 0b00010, 0b00110, 0b00100, 0b01100, 0b11000]
    } else {
        return;
    };
    for x in [-0.46, 0.46] {
        block(m, f, [x, 1.62, -0.5], [0.07, 0.49, 0.11], p.frame);
    }
    block(m, f, [0., 1.88, -0.50], [0.99, 0.43, 0.14], p.frame);
    block(m, f, [0., 1.68, -0.50], [1., 0.025, 0.16], p.brass);
    for z in [-0.578, -0.422] {
        for (r, mask) in icon.iter().enumerate() {
            for c in 0..5 {
                if mask & (1 << (4 - c)) != 0 {
                    block(
                        m,
                        f,
                        [(c as f32 - 2.) * 0.05, 1.88 + (2.5 - r as f32) * 0.049, z],
                        [0.052, 0.051, 0.018],
                        p.porcelain,
                    );
                }
            }
        }
    }
}
pub(super) fn furnish(
    m: &mut Batch,
    f: &FacadeFace,
    room: Option<HotelSpace>,
    slot: &PropSlot,
    site: HotelLayout,
    p: &Finishes,
) -> bool {
    use HotelSpace::*;
    let mut piece = |x, y, z, w, h, d, t| block(m, f, [x, y, z], [w, h, d], t);
    let porcelain = p.porcelain;
    let bright = shade(p.porcelain, 1.11);
    let metal = mix_color([0.52, 0.57, 0.56], [0.71, 0.74, 0.72], 0.65);
    let index = (slot.point.x + slot.point.y).rem_euclid(4);
    match (room, slot.role) {
        (Some(Bar | Lobby), PropRole::Counter) => {
            let bar = room == Some(Bar);
            piece(0., 0.55, 0., 1., 1.02, 0.74, p.wood);
            piece(0., 0.48, 0.378, 0.82, 0.69, 0.018, shade(p.wood, 0.79));
            piece(0., 0.48, 0.391, 0.70, 0.55, 0.013, p.wood);
            piece(
                0.,
                1.085,
                0.,
                1.,
                0.11,
                0.87,
                if bar { p.frame } else { p.stone },
            );
            piece(0., 1.034, 0.438, 1., 0.035, 0.027, p.brass);
            if bar {
                piece(0., 0.25, 0.44, 1., 0.039, 0.04, p.brass);
                if index == 0 {
                    piece(-0.10, 1.30, 0., 0.085, 0.33, 0.1, p.brass);
                    piece(0.02, 1.47, 0., 0.30, 0.055, 0.065, p.brass);
                    piece(0.16, 1.42, 0., 0.043, 0.11, 0.046, metal);
                } else {
                    for x in [-0.22, 0.02, 0.24] {
                        piece(x, 1.22, -0.20, 0.10, 0.17, 0.10, p.glass);
                    }
                }
            } else if index == 0 {
                piece(-0.16, 1.17, 0., 0.22, 0.06, 0.20, p.frame);
                piece(-0.16, 1.27, 0., 0.042, 0.18, 0.055, p.frame);
                piece(-0.16, 1.39, 0., 0.39, 0.26, 0.047, p.frame);
                piece(0.21, 1.15, 0.12, 0.23, 0.021, 0.17, porcelain);
            } else if index == 2 {
                piece(0.06, 1.18, 0.22, 0.17, 0.07, 0.12, p.brass);
                piece(0.06, 1.23, 0.22, 0.042, 0.045, 0.04, p.brass);
            }
        }
        (Some(Bar), PropRole::Shelf) => {
            piece(0., 0.92, -0.24, 0.96, 1.78, 0.09, p.wood);
            for y in [0.17, 0.67, 1.18, 1.77] {
                piece(0., y, 0., 0.96, 0.059, 0.54, p.wood);
            }
            for y in [0.36, 0.86, 1.37] {
                for (i, x) in [-0.31, -0.12, 0.09, 0.31].into_iter().enumerate() {
                    let glass = [p.glass, p.brick, p.cloth, p.brass][i];
                    piece(x, y, 0.05, 0.12, 0.31, 0.12, glass);
                    piece(x, y + 0.19, 0.05, 0.059, 0.10, 0.059, glass);
                    piece(x, y, 0.114, 0.086, 0.065, 0.012, porcelain);
                }
            }
        }
        (Some(Kitchen), PropRole::Counter) => {
            let station = site.kitchen_station(slot.point);
            piece(0., 0.48, 0., 0.97, 0.72, 0.72, metal);
            piece(0., 0.11, 0., 0.82, 0.18, 0.60, p.frame);
            piece(0., 0.88, 0., 0.995, 0.075, 0.80, bright);
            piece(0., 0.98, -0.36, 0.98, 0.18, 0.065, metal);
            match station {
                Some(HotelKitchenStation::Fridge) => {
                    piece(0., 1.12, 0., 0.97, 1.98, 0.75, metal);
                    piece(0., 1.32, 0.39, 0.9, 1.36, 0.031, bright);
                    piece(-0.33, 1.26, 0.43, 0.047, 0.36, 0.061, p.frame);
                    for y in [0.33, 0.39, 0.45] {
                        piece(0., y, 0.39, 0.73, 0.021, 0.020, p.frame);
                    }
                }
                Some(HotelKitchenStation::Range) => {
                    piece(0., 0.53, 0.369, 0.70, 0.36, 0.030, p.frame);
                    piece(0., 0.51, 0.390, 0.49, 0.23, 0.014, p.glass);
                    piece(0., 0.76, 0.42, 0.66, 0.038, 0.065, metal);
                    for x in [-0.26, 0.26] {
                        for z in [-0.17, 0.15] {
                            piece(x, 0.925, z, 0.30, 0.035, 0.23, p.frame);
                            piece(x, 0.955, z, 0.17, 0.027, 0.14, shade(p.brick, 0.7));
                        }
                    }
                    piece(-0.23, 1.025, 0.14, 0.23, 0.12, 0.17, metal);
                    piece(-0.08, 1.065, 0.14, 0.14, 0.028, 0.044, p.frame);
                    for x in [-0.3, -0.1, 0.1, 0.3] {
                        piece(x, 0.79, 0.378, 0.044, 0.044, 0.028, p.frame);
                    }
                }
                Some(HotelKitchenStation::Sink) => {
                    for x in [-0.22, 0.22] {
                        piece(x, 0.922, 0.06, 0.37, 0.019, 0.42, p.frame);
                        piece(x, 0.934, 0.06, 0.28, 0.014, 0.32, p.glass);
                    }
                    piece(0., 1.10, -0.24, 0.035, 0.34, 0.035, metal);
                    piece(0., 1.26, -0.14, 0.035, 0.043, 0.22, metal);
                }
                _ => {
                    piece(-0.13, 0.936, 0.02, 0.55, 0.025, 0.36, p.wood);
                    piece(-0.14, 0.96, 0.03, 0.28, 0.018, 0.060, metal);
                    piece(0.06, 0.96, 0.03, 0.15, 0.028, 0.043, p.frame);
                    piece(-0.24, 0.63, 0.376, 0.30, 0.035, 0.04, p.frame);
                    piece(0.24, 0.63, 0.376, 0.30, 0.035, 0.04, p.frame);
                }
            }
        }
        (Some(Dining), PropRole::Table) => {
            for x in [-0.32, 0.32] {
                for z in [-0.24, 0.24] {
                    piece(x, 0.36, z, 0.075, 0.72, 0.075, p.wood);
                }
            }
            piece(0., 0.73, 0., 0.99, 0.085, 0.84, p.wood);
            piece(0., 0.784, 0., 0.43, 0.025, 0.83, p.cloth);
            for x in [-0.31, 0.31] {
                piece(x, 0.794, 0.01, 0.22, 0.025, 0.22, porcelain);
                piece(x, 0.813, 0.01, 0.15, 0.013, 0.15, bright);
                piece(x, 0.866, -0.20, 0.072, 0.15, 0.074, p.glass);
                piece(x, 0.787, 0.215, 0.19, 0.016, 0.027, metal);
            }
            piece(0., 0.855, 0., 0.10, 0.13, 0.10, porcelain);
            piece(0., 0.964, 0., 0.065, 0.11, 0.065, p.brick);
        }
        (Some(Dining), PropRole::Chair) => {
            for x in [-0.20, 0.20] {
                for z in [-0.19, 0.19] {
                    piece(x, 0.22, z, 0.055, 0.44, 0.055, p.wood);
                }
            }
            piece(0., 0.47, 0., 0.53, 0.095, 0.49, p.cloth);
            for x in [-0.21, 0.21] {
                piece(x, 0.70, -0.21, 0.05, 0.52, 0.055, p.wood);
            }
            piece(0., 0.81, -0.21, 0.48, 0.18, 0.055, p.wood);
        }
        (Some(Bar), PropRole::Chair) => {
            piece(0., 0.065, 0., 0.49, 0.08, 0.48, p.frame);
            piece(0., 0.39, 0., 0.085, 0.70, 0.085, p.brass);
            piece(0., 0.27, 0., 0.32, 0.039, 0.30, p.frame);
            piece(0., 0.77, 0., 0.54, 0.14, 0.50, p.cloth);
        }
        (Some(Lobby | Lounge), PropRole::Chair) => {
            piece(0., 0.34, 0., 0.77, 0.53, 0.73, p.cloth);
            piece(0., 0.54, 0.03, 0.63, 0.13, 0.60, shade(p.cloth, 1.13));
            for x in [-0.38, 0.38] {
                piece(x, 0.51, 0., 0.11, 0.45, 0.78, p.cloth);
            }
            piece(0., 0.70, -0.33, 0.78, 0.51, 0.15, p.cloth);
        }
        _ => return false,
    }
    true
}
