//! One outdoor contact frame for following the player, placing boots
//! and grounding nearby residents. Keep fractional offsets local until
//! the regional ground patch has been selected.
use crate::{Expedition, unified_motion::stride};
use bevy::prelude::*;
use sandbox_world::site_cast_sim::CrowdGroundingScratch;

pub(crate) fn surface(
    exp: &Expedition,
    cache: &mut CrowdGroundingScratch,
    local: Vec2,
) -> (f32, bool) {
    let origin = exp.render_origin;
    let x = f64::from(origin.x) + f64::from(local.x);
    let z = f64::from(origin.y) + f64::from(local.y);
    let (y, clear, plaza) = cache.walker_support(&exp.world, [x, z]);
    if plaza.kind == worldgen::PlazaSurfaceKind::FlatTerrain {
        return (y, clear);
    }
    let ground = cache.sample_cached_terrain_y(&exp.world, x as f32, z as f32);
    let slab = super::resolve_plaza_grounded_y_from_sample(plaza, ground, y);
    (slab, clear && plaza.walkable)
}

pub(crate) fn boots(
    exp: &Expedition,
    cache: &mut CrowdGroundingScratch,
    actor: Vec3,
    yaw: f32,
    [left, right]: [f32; 2],
    half_width: f32,
) -> (f32, f32, [f32; 2], f32) {
    let (s, c) = yaw.sin_cos();
    let forward = Vec2::new(s, c);
    let across = Vec2::new(c, -s) * half_width;
    let mut sample = |shift: Vec2, station: f32| {
        let center = actor.xz() + shift + forward * station;
        let (y, clear) = surface(exp, cache, center);
        if !clear {
            return (0., 0.);
        }
        let (toe, front) = surface(exp, cache, center + forward * 0.11);
        let (heel, back) = surface(exp, cache, center - forward * 0.11);
        let slope = if front && back {
            stride::surface_pitch(heel, toe)
        } else {
            0.
        };
        ((y - actor.y).clamp(-0.24, 0.28), slope)
    };
    let (dy_l, pitch_l) = sample(across, left);
    let (dy_r, pitch_r) = sample(-across, right);
    // A climb puts the leading boot higher without tipping the hips
    // sideways. Remove the longitudinal component before measuring bank.
    let rise = (left - right) * (pitch_l.tan() + pitch_r.tan()) * 0.5;
    let bank = ((dy_l - dy_r - rise) / (2. * half_width).max(0.01))
        .atan()
        .clamp(-0.35, 0.35);
    (dy_l, dy_r, [pitch_l, pitch_r], bank)
}
