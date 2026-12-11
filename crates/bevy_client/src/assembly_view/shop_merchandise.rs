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
        let palette = palette(goods, style);
        let key = visual_sample(0x6009_2390_d082_291a, point);
        let shift = (key % 4) as usize;
        let ink = |index: usize| palette[(index + shift) % 4];
        match goods {
            ShopGoods::Books if placement.role == Role::Shelf => {
                for x in [-0.46, 0.46] {
                    piece([x, 0.49, 0.], [0.065, 0.98, 0.72], boards);
                }
                for (row, y) in [0.08, 0.52].into_iter().enumerate() {
                    piece([0., y, 0.], [0.89, 0.06, 0.72], edge);
                    let n = if lod == Lod::Near { 8 } else { 4 };
                    let pitch = 0.81 / n as f32;
                    for i in 0..n {
                        let x = -0.405 + (i as f32 + 0.5) * pitch;
                        let height = 0.23 + 0.045 * ((i + row) % 3) as f32;
                        piece(
                            [x, y + 0.03 + height * 0.5, 0.03],
                            [pitch * 0.90, height, 0.53],
                            ink(i + row),
                        );
                    }
                }
            }
            ShopGoods::Clothing if placement.role == Role::Shelf => {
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
            }
            _ => {
                for x in [-0.36, 0.36] {
                    piece([x, 0.31, 0.], [0.085, 0.62, 0.66], boards);
                }
                piece([0., 0.66, 0.], [0.95, 0.09, 0.88], edge);
                if goods == ShopGoods::Groceries {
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

fn palette(goods: ShopGoods, style: &Style) -> [Tint; 4] {
    let colors = match goods {
        ShopGoods::Books => [
            [0.55, 0.17, 0.13],
            [0.14, 0.33, 0.36],
            [0.73, 0.53, 0.27],
            [0.31, 0.25, 0.40],
        ],
        ShopGoods::Groceries => [
            [0.38, 0.55, 0.18],
            [0.76, 0.27, 0.13],
            [0.86, 0.57, 0.15],
            [0.29, 0.43, 0.17],
        ],
        ShopGoods::Clothing => [
            [0.24, 0.34, 0.49],
            [0.70, 0.51, 0.42],
            [0.37, 0.48, 0.40],
            [0.73, 0.66, 0.53],
        ],
        ShopGoods::Hardware => [
            [0.23, 0.39, 0.37],
            [0.58, 0.26, 0.16],
            [0.61, 0.56, 0.44],
            [0.79, 0.69, 0.48],
        ],
    };
    colors.map(|swatch| mix_color(style.accent, swatch, 0.88))
}
