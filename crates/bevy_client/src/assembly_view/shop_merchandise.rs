//! Shelf contents and sales fixtures fitted to the occupied shop's solid prop slots.

use super::{
    Batch, Lod, ModelPlacement, Point, Role, RoomKind, Style, Tint, color, mix_color, visual_sample,
};
use bevy::prelude::Vec3;

use worldgen::regional::ShopGoods;

pub(super) fn fixture(
    goods: ShopGoods,
    batch: &mut Batch,
    placement: ModelPlacement,
    room: RoomKind,
    style: &Style,
    point: Point,
    lod: Lod,
) -> bool {
    if !matches!(room, RoomKind::Retail | RoomKind::Storage)
        || !matches!(placement.role, Role::Counter | Role::Shelf | Role::Table)
        || lod == Lod::Far
    {
        return false;
    }
    let size = Vec3::from_array(style.size) * placement.scale;
    let mut piece = |xyz, dimensions, tint| {
        let at = Vec3::from_array(xyz) * size;
        batch.oriented_box(
            placement.origin + placement.rotation * at,
            Vec3::from_array(dimensions) * size,
            placement.rotation,
            tint,
        );
    };
    let boards = color(style.color, 0.96);
    let edge = color(style.accent, 1.08);
    let metal = mix_color(style.accent, [0.28, 0.31, 0.32], 0.74);
    if room == RoomKind::Storage {
        let carton = mix_color(style.color, [0.61, 0.43, 0.25], 0.76);
        for y in [0.10, 0.56] {
            piece([0., y, 0.], [0.94, 0.065, 0.82], boards);
            for x in [-0.22, 0.22] {
                piece([x, y + 0.18, 0.], [0.39, 0.29, 0.63], carton);
                if lod == Lod::Near {
                    piece([x, y + 0.33, 0.], [0.06, 0.012, 0.64], edge);
                }
            }
        }
        for x in [-0.46, 0.46] {
            piece([x, 0.48, 0.], [0.055, 0.96, 0.81], metal);
        }
    } else if placement.role == Role::Counter {
        piece([0., 0.42, 0.], [0.87, 0.84, 0.79], boards);
        piece([0., 0.87, 0.], [0.98, 0.09, 0.89], edge);
        piece([-0.18, 0.94, 0.05], [0.31, 0.08, 0.25], metal);
        piece([-0.18, 1.04, -0.02], [0.28, 0.16, 0.055], metal);
        piece(
            [-0.18, 1.05, -0.05],
            [0.23, 0.1, 0.012],
            color([0.17, 0.39, 0.40], 1.0),
        );
    } else {
        let key = visual_sample(0x6009_2390_d082_291a, point);
        let variant = ((key >> 4) % 3) as usize;
        let palette = palette(goods, style, variant);
        let shift = (key % 4) as usize;
        let ink = |index: usize| palette[(index + shift) % 4];
        match goods {
            ShopGoods::Books if placement.role == Role::Shelf => {
                for x in [-0.46, 0.46] {
                    piece([x, 0.49, 0.], [0.065, 0.98, 0.72], boards);
                }
                for (row, y) in [0.08, 0.52].into_iter().enumerate() {
                    piece([0., y, 0.], [0.89, 0.06, 0.72], edge);
                    if variant == 1 && row == 1 {
                        // Curated horizontal art-monograph stacks flanking a featured folio.
                        for (si, x) in [-0.27, 0.0, 0.27].into_iter().enumerate() {
                            let tiers = if si == 1 { 4 } else { 3 };
                            for t in 0..tiers {
                                piece(
                                    [x, y + 0.055 + t as f32 * 0.058, 0.02],
                                    [0.22, 0.048, 0.52],
                                    ink(si + t),
                                );
                            }
                        }
                    } else if variant == 2 && row == 1 {
                        // Face-out vinyl/magazine display pockets along the upper tier.
                        for i in 0..4 {
                            let x = -0.30 + i as f32 * 0.20;
                            piece([x, y + 0.16, 0.08], [0.16, 0.24, 0.04], ink(i + 1));
                            piece([x, y + 0.12, -0.06], [0.16, 0.22, 0.04], ink(i + 3));
                        }
                    } else {
                        let n = if lod == Lod::Near { 8 } else { 4 };
                        let pitch = 0.81 / n as f32;
                        for i in 0..n {
                            let x = -0.405 + (i as f32 + 0.5) * pitch;
                            let height = 0.23 + 0.045 * ((i + row + variant) % 3) as f32;
                            piece(
                                [x, y + 0.03 + height * 0.5, 0.03],
                                [pitch * 0.90, height, 0.53],
                                ink(i + row),
                            );
                        }
                    }
                }
            }
            ShopGoods::Clothing if placement.role == Role::Shelf => {
                if variant == 2 {
                    // Boutique folded linen, outerwear & knitwear double-tier display shelving.
                    for x in [-0.44, 0.44] {
                        piece([x, 0.49, 0.], [0.06, 0.96, 0.72], boards);
                    }
                    for (row, y) in [0.14, 0.54].into_iter().enumerate() {
                        piece([0., y, 0.], [0.88, 0.055, 0.70], edge);
                        for (col, x) in [-0.26, 0.0, 0.26].into_iter().enumerate() {
                            for tier in 0..3 {
                                piece(
                                    [x, y + 0.06 + tier as f32 * 0.072, 0.02],
                                    [0.21, 0.062, 0.50],
                                    ink(row + col + tier),
                                );
                            }
                        }
                    }
                } else {
                    for x in [-0.42, 0.42] {
                        piece([x, 0.05, 0.], [0.11, 0.09, 0.81], metal);
                        piece([x, 0.48, 0.], [0.055, 0.89, 0.055], metal);
                    }
                    piece([0., 0.93, 0.], [0.92, 0.05, 0.06], edge);
                    for i in 0..5 {
                        let x = -0.31 + i as f32 * 0.155;
                        piece([x, 0.86, 0.], [0.033, 0.10, 0.06], metal);
                        piece([x, 0.76, 0.], [0.085, 0.12, 0.60], ink(i));
                        piece([x, 0.53, 0.], [0.09, 0.39, 0.43], ink(i));
                    }
                    if variant == 1 {
                        // Lower shoebox & folded-sweater deck beneath the garment rail.
                        piece([0., 0.14, 0.], [0.84, 0.045, 0.68], boards);
                        for (bi, x) in [-0.24, 0.0, 0.24].into_iter().enumerate() {
                            piece([x, 0.22, 0.02], [0.20, 0.11, 0.40], ink(bi + 2));
                        }
                    }
                }
            }
            _ => {
                for x in [-0.36, 0.36] {
                    piece([x, 0.31, 0.], [0.085, 0.62, 0.66], boards);
                }
                piece([0., 0.66, 0.], [0.95, 0.09, 0.88], edge);
                if goods == ShopGoods::Groceries {
                    match variant {
                        1 => {
                            // Artisanal bakery & pastry table with tiered bread trays and ribbon boxes.
                            piece([0., 0.75, -0.14], [0.84, 0.08, 0.38], boards);
                            piece([0., 0.83, 0.18], [0.84, 0.12, 0.34], edge);
                            for i in 0..3 {
                                let x = -0.26 + i as f32 * 0.26;
                                piece([x, 0.84, -0.14], [0.20, 0.11, 0.24], ink(i));
                                piece([x, 0.94, 0.18], [0.19, 0.13, 0.20], ink(i + 2));
                            }
                        }
                        2 => {
                            // Pantry & apothecary bottle/jar tasting rows on slatted risers.
                            piece([0., 0.74, 0.12], [0.86, 0.08, 0.34], boards);
                            for i in 0..5 {
                                let x = -0.34 + i as f32 * 0.17;
                                piece([x, 0.85, -0.20], [0.10, 0.22, 0.10], ink(i));
                                piece([x, 0.89, 0.12], [0.11, 0.18, 0.11], ink(i + 1));
                            }
                        }
                        _ => {
                            for x in [-0.24, 0.24] {
                                piece([x, 0.76, 0.], [0.43, 0.12, 0.77], boards);
                            }
                            for i in 0..4 {
                                for j in 0..3 {
                                    let x = -0.35 + i as f32 * 0.23;
                                    let z = -0.26 + j as f32 * 0.24;
                                    piece([x, 0.86, z], [0.17, 0.15, 0.19], ink(i / 2 + j / 2));
                                }
                            }
                        }
                    }
                } else if goods == ShopGoods::Hardware && variant == 1 {
                    // Paint tins, battery packs & electrical hardware canisters.
                    for i in 0..3 {
                        let x = -0.27 + i as f32 * 0.27;
                        piece([x, 0.80, -0.16], [0.18, 0.20, 0.18], ink(i));
                        piece([x, 0.77, 0.18], [0.20, 0.14, 0.22], ink(i + 2));
                    }
                } else if goods == ShopGoods::Hardware && variant == 2 {
                    // Cast-iron cookware & upright boxed hardware kits.
                    for (i, x) in [-0.24, 0.24].into_iter().enumerate() {
                        piece([x, 0.74, -0.10], [0.34, 0.06, 0.34], metal);
                        piece([x, 0.82, 0.18], [0.32, 0.22, 0.18], ink(i + 1));
                    }
                } else {
                    for (i, x) in [-0.23, 0.23].into_iter().enumerate() {
                        for j in 0..3 {
                            piece(
                                [x, 0.74 + j as f32 * 0.065, 0.],
                                [0.37, 0.06, 0.58],
                                ink(i + j),
                            );
                        }
                    }
                }
            }
        }
    }
    true
}

fn palette(goods: ShopGoods, style: &Style, variant: usize) -> [Tint; 4] {
    let colors = match (goods, variant % 3) {
        (ShopGoods::Books, 0) => [
            [0.55, 0.17, 0.13],
            [0.14, 0.33, 0.36],
            [0.73, 0.53, 0.27],
            [0.31, 0.25, 0.40],
        ],
        (ShopGoods::Books, 1) => [
            [0.76, 0.34, 0.20],
            [0.21, 0.44, 0.42],
            [0.84, 0.72, 0.45],
            [0.24, 0.29, 0.46],
        ],
        (ShopGoods::Books, _) => [
            [0.44, 0.24, 0.34],
            [0.22, 0.38, 0.54],
            [0.72, 0.61, 0.44],
            [0.27, 0.44, 0.31],
        ],
        (ShopGoods::Groceries, 0) => [
            [0.38, 0.55, 0.18],
            [0.76, 0.27, 0.13],
            [0.86, 0.57, 0.15],
            [0.29, 0.43, 0.17],
        ],
        (ShopGoods::Groceries, 1) => [
            [0.82, 0.61, 0.33],
            [0.78, 0.31, 0.26],
            [0.91, 0.85, 0.72],
            [0.54, 0.34, 0.21],
        ],
        (ShopGoods::Groceries, _) => [
            [0.26, 0.46, 0.27],
            [0.72, 0.54, 0.22],
            [0.32, 0.51, 0.58],
            [0.68, 0.25, 0.22],
        ],
        (ShopGoods::Clothing, 0) => [
            [0.24, 0.34, 0.49],
            [0.70, 0.51, 0.42],
            [0.37, 0.48, 0.40],
            [0.73, 0.66, 0.53],
        ],
        (ShopGoods::Clothing, 1) => [
            [0.48, 0.22, 0.20],
            [0.21, 0.27, 0.36],
            [0.64, 0.47, 0.25],
            [0.31, 0.39, 0.32],
        ],
        (ShopGoods::Clothing, _) => [
            [0.82, 0.79, 0.71],
            [0.54, 0.64, 0.71],
            [0.66, 0.57, 0.48],
            [0.44, 0.54, 0.47],
        ],
        (ShopGoods::Hardware, 0) => [
            [0.23, 0.39, 0.37],
            [0.58, 0.26, 0.16],
            [0.61, 0.56, 0.44],
            [0.79, 0.69, 0.48],
        ],
        (ShopGoods::Hardware, 1) => [
            [0.78, 0.47, 0.18],
            [0.24, 0.42, 0.61],
            [0.74, 0.24, 0.20],
            [0.76, 0.74, 0.68],
        ],
        (ShopGoods::Hardware, _) => [
            [0.28, 0.31, 0.34],
            [0.66, 0.44, 0.24],
            [0.36, 0.49, 0.33],
            [0.72, 0.60, 0.35],
        ],
    };
    colors.map(|swatch| mix_color(style.accent, swatch, 0.88))
}
