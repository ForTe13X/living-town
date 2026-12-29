//! Low-frequency pasture structure shared by the near ribbons and both terrain rings.
//! All coordinates here are metres. Only the renderer samples this field.
use bevy::{prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef};
use worldgen::Point;

#[derive(Clone, Copy)]
pub(super) struct Sward {
    pub stand: f32,
    pub warmth: f32,
    pub bloom: f32,
}

fn pcg(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

fn lattice(x: i32, z: i32) -> f32 {
    let h = pcg(x as u32 ^ pcg((z as u32).wrapping_add(0x9e37_79b9)));
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

pub(super) fn noise(p: Vec2) -> f32 {
    let cell = p.floor().as_ivec2();
    let f = p - p.floor();
    let u = f * f * (Vec2::splat(3.) - 2. * f);
    let row = |z| {
        let a = lattice(cell.x, z);
        a + (lattice(cell.x + 1, z) - a) * u.x
    };
    let a = row(cell.y);
    a + (row(cell.y + 1) - a) * u.y
}

/// Integer translation keeps the dyadic lattice exact over the signed regional map.
/// In the shader, carry the cell and its fraction separately for the fine frequencies.
pub(super) fn anchor(seed: u64, point: Point) -> Vec2 {
    let salt = pcg(seed as u32 ^ pcg((seed >> 32) as u32));
    Vec2::new(
        (point.x + (salt & 0xffff) as i32) as f32,
        (point.y + (salt >> 16) as i32) as f32,
    )
}

pub(super) fn sample(seed: u64, point: Point) -> Sward {
    let p = anchor(seed, point);
    let swale = noise(Vec2::new(2. * p.x - p.y, 2. * p.x + 4. * p.y) / 32.);
    let patch = noise(Vec2::new(2. * p.x + 6. * p.y, p.y - 3. * p.x) / 16.);
    let stand = 0.68 * swale + 0.32 * patch;
    Sward {
        stand,
        warmth: (0.72 - 0.70 * swale + 0.28 * patch).clamp(0., 1.),
        bloom: 0.60 * patch + 0.40 * swale,
    }
}

/// Roll the large part of both spatial phases into the uniforms in double precision.
/// The two harmonics complete 800 and 1,280 cycles per 3,600 simulation seconds.
/// Reducing the phase before converting it to f32 avoids a jump when the camera rebases.
pub(super) fn phases(origin: Point, time: f32) -> Vec2 {
    use std::f64::consts::TAU;
    let x = f64::from(origin.x);
    let z = f64::from(origin.y);
    let angle = TAU * f64::from(time) / 3600.;
    Vec2::new(
        (x * 0.43 + z * 0.31 - 800. * angle).rem_euclid(TAU) as f32,
        (x * 1.13 - z * 0.89 + 1280. * angle).rem_euclid(TAU) as f32,
    )
}

pub(super) fn frame(seed: u64, origin: Point, time: f32) -> Vec4 {
    let a = anchor(seed, origin);
    let wind = phases(origin, time);
    Vec4::new(a.x, a.y, wind.x, wind.y)
}

/// Integrate the grass colours for terrain too far away to resolve the blades.
/// This is sampled on shared terrain vertices, so cell borders agree.
pub(super) fn distance_tint(seed: u64, p: Point, season: sandbox_world::Season) -> super::Tint {
    let palette = super::outdoors::seasonal_turf_palette(season);
    let s = sample(seed, p);
    let light = 0.73 - 0.27 * (s.stand - 0.5);
    let channel = |i: usize| {
        let cool = palette.cool_root[i] * (1. - light) + palette.cool_tip[i] * light;
        let warm = palette.warm_root[i] * (1. - light) + palette.warm_tip[i] * light;
        cool + s.warmth * (warm - cool)
    };
    let mut tint = super::color([channel(0), channel(1), channel(2)], 1.0);
    tint[3] = 0.5;
    tint
}

/// One masked material for the shared Ring 2/3 terrain and forest batches.
/// Leaf profiles use a constant marker of 0.25 in the spare fourth component.
/// On ground triangles, 0.5 is pasture and 1.0 is unchanged substrate.
#[derive(Asset, TypePath, AsBindGroup, Clone, PartialEq)]
pub(crate) struct DistantCover {
    #[uniform(0)]
    frame: Vec4,
    #[uniform(1)]
    tint: Vec4,
    #[texture(2)]
    #[sampler(3)]
    silhouettes: Handle<Image>,
}

impl Material for DistantCover {
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.385)
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/distant_cover_prepass.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/distant_cover.wesl".into()
    }
}

impl DistantCover {
    pub(super) fn prepare(
        slot: &mut Option<Handle<Self>>,
        assets: &mut Assets<Self>,
        images: &mut Assets<Image>,
        expedition: &crate::Expedition,
    ) -> Handle<Self> {
        let world = &expedition.world;
        let desired = Self {
            frame: frame(
                world.seed(),
                expedition.render_origin,
                super::substrate::compute_soil_wind_time_secs(world),
            ),
            tint: super::substrate::seasonal_soil_turf_tint(world.season()),
            silhouettes: slot
                .as_ref()
                .and_then(|h| assets.get(h))
                .map(|v| v.silhouettes.clone())
                .unwrap_or_else(|| images.add(super::forest_aggregate::crown_atlas())),
        };
        let handle = slot.get_or_insert_with(|| assets.add(desired.clone()));
        if assets.get(&*handle) != Some(&desired) {
            assets
                .insert(handle.id(), desired)
                .expect("resident cover handle");
        }
        handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasture_and_wind_stay_put_across_signed_rebases_and_time_wraps() {
        let waves = |origin: Point, p: Point, time: f32| {
            let t = phases(origin, time);
            let x = (p.x - origin.x) as f32 + 0.25;
            let z = (p.y - origin.y) as f32 - 0.125;
            Vec2::new(
                (x * 0.43 + z * 0.31 + t.x).sin(),
                (x * 1.13 - z * 0.89 + t.y).sin(),
            )
        };
        for seed in [42, 99_173, u64::MAX] {
            let mut bands = [0usize; 3];
            for z in -32..32 {
                for x in -32..32 {
                    let p = Point::new(299_800 + x, -299_800 + z);
                    let q = Point::new(p.x - 144, p.y + 23);
                    assert_eq!(anchor(seed, q) + Vec2::new(144., -23.), anchor(seed, p));
                    let s = sample(seed, p);
                    bands[usize::from(s.stand > 0.35) + usize::from(s.stand > 0.65)] += 1;
                    let a = waves(p, p, 0.);
                    let b = waves(q, p, 3600.);
                    assert!(a.distance(b) < 0.0001);
                    assert!(waves(q, p, 3599.9998).distance(a) < 0.001);
                }
            }
            assert!(bands.iter().all(|&n| n > 100), "{seed} {bands:?}");
        }
        assert_ne!(
            anchor(12, Point::new(0, 0)),
            anchor((1 << 32) + 12, Point::new(0, 0))
        );
    }
}
