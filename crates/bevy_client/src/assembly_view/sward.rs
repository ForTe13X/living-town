//! Low-frequency pasture structure shared by the near ribbons and both terrain rings.
//! All coordinates here are metres. Only the renderer samples this field.
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor},
        storage::ShaderBuffer,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use worldgen::Point;

/// Effective reflectance of unresolved dry foliage. A sun glint from
/// a single leaf should not whiten an entire grazing hillside.
pub(super) const DRY_REFLECTANCE: f32 = 0.056;

/// A depth pixel can contain dozens of crossing blades. A short screen-space
/// ray then shadows the stems with themselves and leaves bands on the soil.
/// Both materials still receive the real canopy and building shadow maps.
pub(super) fn filter_grass_contacts(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(fragment) = descriptor.fragment.as_mut() {
        let contact = ShaderDefVal::from("CONTACT_SHADOWS");
        fragment.shader_defs.retain(|def| def != &contact);
    }
}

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

/// Roll the large part of both spatial phases into the frame buffer in double precision.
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

type Soles = [[Vec3; 2]; 2];

/// Two live heel-to-ball segments, their last supports and a shared XZ bound.
/// Use the actual bone transforms after foot IK. A swinging sole can brush
/// a tip but must not drag the previous impression along with it.
#[derive(Clone, Copy)]
struct Prints([Vec4; 9]);

impl Prints {
    const EMPTY: Self = Self([Vec4::ZERO; 9]);

    fn follow(feet: Option<Soles>, dt: f32, prior: Option<(Self, Vec3)>) -> Self {
        let Some(feet) = feet else { return Self::EMPTY };
        let mut rows = [Vec4::ZERO; 9];
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for (i, sole) in feet.into_iter().enumerate() {
            let live = 1 + i * 2;
            let held = live + 4;
            rows[live..live + 2].copy_from_slice(&sole.map(|p| p.extend(1.)));
            // Keep a heel or toe pivot fixed until the last contact leaves.
            // Measure speed after bringing both skeletons into the same frame.
            rows.copy_within(live..live + 2, held);
            if let Some((old, shift)) = prior {
                let travel = |j: usize| sole[j].distance(old.0[live + j].truncate() + shift);
                if old.0[live].w > 0. && travel(0).min(travel(1)) > 0.002 + dt * 0.45 {
                    let power = (old.0[held].w - dt / 0.45).max(0.);
                    rows[held..held + 2].fill(Vec4::ZERO);
                    if power > 0. && travel(0).max(travel(1)) < 2. {
                        for j in 0..2 {
                            rows[held + j] = (old.0[held + j].truncate() + shift).extend(power);
                        }
                    }
                }
            }
        }
        for p in &rows[1..] {
            if p.w > 0. {
                lo = lo.min(p.xz());
                hi = hi.max(p.xz());
            }
        }
        // The blade shader has zero influence beyond 28 cm.
        rows[0] = Vec4::new(lo.x - 0.30, lo.y - 0.30, hi.x + 0.30, hi.y + 0.30);
        Self(rows)
    }
}

#[derive(Clone, Copy)]
struct History {
    epoch: u64,
    seed: u64,
    origin: Point,
    weather: Vec3,
    prints: Prints,
}

const FIELD_ROWS: usize = 4 + 2 * 9;
#[derive(Clone, Copy)]
struct Meadow {
    epoch: u64,
    seed: u64,
    origin: Point,
    weather: super::substrate::SoilWeather,
    tint: Vec4,
}

/// Updating a material makes Bevy re-extract every mesh using it. Keep
/// the weather and wind in one fixed-size buffer, separate from surfaces.
#[derive(Resource)]
pub(crate) struct FieldBuffer {
    pub handle: Handle<ShaderBuffer>,
    // Keep the three shared modules resident even between terrain rings.
    _modules: Option<[Handle<Shader>; 3]>,
    last: Option<History>,
}

impl FieldBuffer {
    fn new(buffers: &mut Assets<ShaderBuffer>) -> Self {
        let mut buffer =
            ShaderBuffer::new(vec![[0.0_f32; 4]; FIELD_ROWS], RenderAssetUsages::default());
        buffer.label = "meadow frame".into();
        Self {
            handle: buffers.add(buffer),
            _modules: None,
            last: None,
        }
    }

    fn update(
        &mut self,
        buffers: &mut Assets<ShaderBuffer>,
        field: Meadow,
        feet: Option<Soles>,
        elapsed: f32,
    ) {
        let Meadow {
            epoch,
            seed,
            origin,
            weather,
            tint,
        } = field;
        let current = frame(seed, origin, weather.wind_seconds);
        // Only the gust phases need a previous anchor. Use the other two
        // lanes for the snow depth on either side of this frame.
        let now = Vec3::new(weather.snow_depth_m, current.z, current.w);
        let last = self.last.filter(|h| (h.epoch, h.seed) == (epoch, seed));
        let prints = Prints::follow(
            feet,
            elapsed,
            last.map(|h| (h.prints, super::ground_rel(h.origin, origin))),
        );
        let previous = last.map_or(now, |h| h.weather);
        self.last = Some(History {
            epoch,
            seed,
            origin,
            weather: now,
            prints,
        });
        let motion = Vec4::new(now.x, previous.x, previous.y, previous.z);
        let surface = Vec4::new(
            weather.wetness,
            DRY_REFLECTANCE,
            weather.snow_cover,
            weather.puddles,
        );
        let mut bytes = [[0.; 4]; FIELD_ROWS];
        bytes[..4].copy_from_slice(&[current, motion, surface, tint].map(|v| v.to_array()));
        bytes[4..13].copy_from_slice(&prints.0.map(|v| v.to_array()));
        // The previous model uses the old origin in the velocity prepass.
        bytes[13..].copy_from_slice(&last.map_or(prints, |h| h.prints).0.map(|v| v.to_array()));
        let data = buffers
            .get(&self.handle)
            .and_then(|b| b.cast_slice::<[f32; 4]>());
        if data != Some(bytes.as_slice()) {
            let mut buffer = buffers
                .get_mut(&self.handle)
                .expect("resident field buffer");
            buffer
                .cast_slice_mut::<[f32; 4]>()
                .unwrap()
                .copy_from_slice(&bytes);
        }
    }
}

pub(super) fn install(app: &mut App) {
    if app.world().contains_resource::<FieldBuffer>() {
        return;
    }
    if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
        app.init_asset::<ShaderBuffer>();
    }
    let mut state = FieldBuffer::new(&mut app.world_mut().resource_mut::<Assets<ShaderBuffer>>());
    // Queue imports before any dependent material requests its first
    // pipeline. The default loader still owns dependency and reload tracking.
    if app.world().contains_resource::<Assets<Shader>>()
        && let Some(server) = app.world().get_resource::<AssetServer>()
    {
        state._modules = Some(
            [
                "shaders/crown_mask.wesl",
                "shaders/sward.wesl",
                "shaders/bedrock.wesl",
            ]
            .map(|path| server.load(path)),
        );
    }
    app.insert_resource(state).add_systems(
        PostUpdate,
        sync_frame
            .after(bevy::transform::TransformSystems::Propagate)
            .run_if(resource_exists::<crate::Expedition>),
    );
}

fn sync_frame(
    mut field: ResMut<FieldBuffer>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    expedition: Res<crate::Expedition>,
    time: Res<Time>,
    actor: Query<Entity, With<crate::explorer_figure::ExplorerCc0Player>>,
    explorer: Query<&crate::explorer_figure::PlayerCc0Pose, With<crate::ExplorerView>>,
    bones: Query<(&crate::explorer_figure::PlayerCc0BoneRest, &GlobalTransform)>,
) {
    let world = &expedition.world;
    use crate::character_cast::Cc0BoneRole::{LFoot, RFoot};
    let feet = || {
        if world.player_level() != 0 || world.is_indoors() || expedition.stair_motion.is_some() {
            return None;
        }
        let pose = explorer.single().ok()?;
        if pose.is_driving || pose.is_seated || pose.is_supine {
            return None;
        }
        let actor = actor.single().ok()?;
        let mut feet = [None; 2];
        for (bone, tf) in &bones {
            if bone.actor_ent != actor {
                continue;
            }
            let foot = match bone.role {
                LFoot => 0,
                RFoot => 1,
                _ => continue,
            };
            let sole = bone.sole(tf);
            if !sole.into_iter().all(Vec3::is_finite) || feet[foot].replace(sole).is_some() {
                return None;
            }
        }
        Some([feet[0]?, feet[1]?])
    };
    field.update(
        &mut buffers,
        Meadow {
            epoch: expedition.view_restore_epoch,
            seed: world.seed(),
            origin: expedition.render_origin,
            weather: super::substrate::soil_weather(world),
            tint: super::substrate::seasonal_soil_turf_tint(world.season()),
        },
        feet(),
        time.delta_secs(),
    );
}

/// One masked material for the shared Ring 2/3 terrain and forest batches.
/// Leaf profiles encode their lighting radius below 0.44 in the fourth component.
/// On ground triangles, 0.5 is pasture and 1.0 is unchanged substrate.
#[derive(Asset, TypePath, AsBindGroup, Clone, PartialEq)]
pub(crate) struct DistantCover {
    #[storage(0, read_only)]
    field: Handle<ShaderBuffer>,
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
        field: &FieldBuffer,
    ) -> Handle<Self> {
        slot.get_or_insert_with(|| {
            assets.add(Self {
                field: field.handle.clone(),
                silhouettes: images.add(super::forest_aggregate::crown_atlas()),
            })
        })
        .clone()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod gpu_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_planted_end_holds_the_blades_through_toe_off_then_releases() {
        let stride = [Vec3::new(-1.4, 0., 2.), Vec3::new(-1.4, 0., 2.19)];
        let feet = [stride, stride.map(|p| p + Vec3::X * 0.22)];
        let now = Prints::follow(Some(feet), 0., None);
        let shift =
            super::super::ground_rel(Point::new(299_989, -287_162), Point::new(299_941, -287_138));
        let mut swing = feet.map(|sole| sole.map(|p| p + shift));
        swing[0][0] += Vec3::Y * 0.04;
        let pivot = Prints::follow(Some(swing), 0.025, Some((now, shift)));
        assert_eq!(pivot.0[5], swing[0][0].extend(1.));
        assert_eq!(pivot.0[6], swing[0][1].extend(1.));
        let mut next = pivot;
        for k in 1..=10 {
            for p in &mut swing[0] {
                *p += Vec3::Z * 0.07;
            }
            next = Prints::follow(Some(swing), 0.05, Some((next, Vec3::ZERO)));
            assert_eq!(next.0[7], pivot.0[7]);
            assert_eq!(next.0[1].truncate(), swing[0][0]);
            if k < 9 {
                assert_eq!(next.0[6].truncate(), pivot.0[6].truncate());
                assert!((next.0[5].w - (1. - k as f32 / 9.)).abs() < 1e-5);
                assert!(next.0[0].y < pivot.0[5].z && next.0[0].w > swing[0][1].z);
            }
        }
        assert_eq!(next.0[5], Vec4::ZERO);
        assert_eq!(
            Prints::follow(None, 0.01, Some((pivot, Vec3::ZERO))).0,
            Prints::EMPTY.0
        );
    }

    #[test]
    fn the_same_buffer_follows_the_ground_and_clears_motion_on_restore() {
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut field = FieldBuffer::new(&mut buffers);
        let start = Point::new(-255_991, 120_400);
        let end = Point::new(start.x - 48, start.y + 48);
        let weather = super::super::substrate::SoilWeather {
            wetness: 0.75,
            wind_seconds: 24.5,
            snow_depth_m: 0.,
            snow_cover: 0.,
            puddles: 0.31,
        };
        let surface = Vec4::new(0.75, DRY_REFLECTANCE, 0., 0.31);
        let tint = Vec4::new(1., 0.92, 0.80, 0.22);
        let handle = field.handle.clone();
        let read = |buffers: &Assets<ShaderBuffer>| {
            let buffer = buffers.get(&handle).unwrap();
            assert_eq!(buffer.buffer_size(), 352);
            let data: &[[f32; 4]; 4] = (&buffer.cast_slice::<[f32; 4]>().unwrap()[..4])
                .try_into()
                .unwrap();
            data.map(Vec4::from_array)
        };
        for seed in [42, 99_173, 573_114] {
            let at = |origin| frame(seed, origin, weather.wind_seconds);
            let history = |d, prior, p| Vec4::new(d, prior, at(p).z, at(p).w);
            let site = |epoch, origin, weather| Meadow {
                seed,
                epoch,
                origin,
                weather,
                tint,
            };
            let feet = [[Vec3::X, Vec3::X + Vec3::Z * 0.2]; 2];
            let rows = |buffers: &Assets<ShaderBuffer>| {
                buffers
                    .get(&handle)
                    .unwrap()
                    .cast_slice::<[f32; 4]>()
                    .unwrap()
                    .to_vec()
            };
            field.update(&mut buffers, site(1, start, weather), Some(feet), 0.);
            let first = rows(&buffers);
            assert_eq!(first[4..13], first[13..]);
            assert_eq!(first[5], [1., 0., 0., 1.]);
            assert_eq!(
                read(&buffers),
                [at(start), history(0., 0., start), surface, tint]
            );
            let snow = super::super::substrate::SoilWeather {
                snow_depth_m: 0.35,
                snow_cover: 0.72,
                ..weather
            };
            let mut frost = surface;
            frost.z = snow.snow_cover;
            field.update(&mut buffers, site(1, end, snow), None, 0.01);
            let second = rows(&buffers);
            assert_eq!(first[4..13], second[13..]);
            assert_eq!(second[4..13], [[0.; 4]; 9]);
            assert_eq!(
                read(&buffers),
                [at(end), history(0.35, 0., start), frost, tint]
            );
            field.update(&mut buffers, site(1, start, weather), Some(feet), 0.01);
            assert_eq!(
                read(&buffers),
                [at(start), history(0., 0.35, end), surface, tint]
            );
            field.update(&mut buffers, site(2, start, snow), None, 0.01);
            assert_eq!(rows(&buffers)[4..], [[0.; 4]; 18]);
            assert_eq!(
                read(&buffers),
                [at(start), history(0.35, 0.35, start), frost, tint]
            );
        }
        assert_eq!(buffers.len(), 1);
    }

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
