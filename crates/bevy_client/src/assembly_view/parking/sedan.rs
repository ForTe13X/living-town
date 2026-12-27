//! Geometry and animation for close-range cars. The parking ledger
//! owns the vehicle identity. None of these visual samples feed back into it.
mod coachwork;

use super::{CAR_BODIES, CarAppearance, Point, SimCastActor, ground_rel, model_index};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

pub(super) const AXLE: f32 = 1.44;
pub(super) const TRACK: f32 = 0.80;
const RADIUS: f32 = 0.332;
const CORNERS: [(f32, f32); 4] = [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)];

type Finish = Handle<StandardMaterial>;

#[derive(Default)]
struct Body {
    chassis: Handle<Mesh>,
    crown: Handle<Mesh>,
    cabin: [Handle<Mesh>; 3],
    canopy: [Handle<Mesh>; 2],
    lamps: [Handle<Mesh>; 3],
}

#[derive(Default)]
pub(super) struct Model {
    bodies: [Body; 4],
    paint: [Finish; 6],
    cabin: [Finish; 3],
    canopy: [Finish; 2],
    wheel: [(Handle<Mesh>, Finish); 2],
    digits: [Handle<Mesh>; 10],
    lamps: [[Finish; 2]; 3],
}

impl Model {
    pub(super) fn load(server: &AssetServer) -> Self {
        let mesh = |part: coachwork::Panels| server.add(part.mesh());
        let surface = |family: &str, metallic: f32, perceptual_roughness: f32| StandardMaterial {
            base_color_texture: Some(server.load(format!("kits/shared_pbr/{family}-Diffuse.ktx2"))),
            metallic,
            perceptual_roughness,
            ..default()
        };
        let enamel = |[r, g, b]: [u8; 3]| {
            server.add(StandardMaterial {
                base_color: Color::srgb_u8(r, g, b),
                base_color_texture: Some(server.load("kits/shared_pbr/vehicle-coat-Diffuse.ktx2")),
                metallic: 0.27,
                perceptual_roughness: 0.31,
                clearcoat: 0.85,
                clearcoat_perceptual_roughness: 0.17,
                ..default()
            })
        };
        let glass = server.add(StandardMaterial {
            base_color_texture: Some(server.load("kits/shared_pbr/clear-glass-Diffuse.ktx2")),
            base_color: Color::srgba(0.22, 0.34, 0.39, 0.42),
            perceptual_roughness: 0.11,
            reflectance: 0.67,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        let lamp = |color: Color, lit: LinearRgba| {
            [LinearRgba::BLACK, lit].map(|emissive| {
                server.add(StandardMaterial {
                    base_color: color,
                    base_color_texture: Some(
                        server.load("kits/shared_pbr/emissive-optic-Diffuse.ktx2"),
                    ),
                    perceptual_roughness: 0.24,
                    emissive,
                    emissive_exposure_weight: 0.,
                    ..default()
                })
            })
        };
        let chrome = server.add(surface("brushed-aluminum", 0.83, 0.31));
        let polymer = server.add(surface("matte-polymer", 0., 0.69));
        let (tire, rim) = coachwork::wheel();
        Self {
            bodies: CAR_BODIES.map(|body| {
                let car = coachwork::Coachwork::build(body);
                Body {
                    chassis: mesh(car.paint),
                    crown: mesh(car.roof),
                    cabin: [mesh(car.bright), mesh(car.trim), mesh(car.seats)],
                    canopy: [mesh(car.surround), mesh(car.glass)],
                    lamps: [mesh(car.headlights), mesh(car.running), mesh(car.stop)],
                }
            }),
            paint: [
                [48, 93, 151],
                [182, 194, 205],
                [160, 42, 52],
                [64, 75, 88],
                [36, 108, 89],
                [233, 229, 214],
            ]
            .map(enamel),
            cabin: [
                chrome.clone(),
                polymer.clone(),
                server.add(surface("leather", 0., 0.65)),
            ],
            canopy: [polymer, glass],
            wheel: [
                (mesh(tire), server.add(surface("rubber", 0., 0.83))),
                (mesh(rim), chrome),
            ],
            digits: std::array::from_fn(|i| mesh(coachwork::plate_digit(i))),
            lamps: [
                lamp(
                    Color::srgb_u8(220, 228, 230),
                    LinearRgba::rgb(3.0, 2.61, 2.02),
                ),
                lamp(
                    Color::srgb_u8(165, 17, 23),
                    LinearRgba::rgb(0.97, 0.026, 0.009),
                ),
                lamp(
                    Color::srgb_u8(133, 15, 13),
                    LinearRgba::rgb(3.46, 0.055, 0.022),
                ),
            ],
        }
    }

    pub(super) fn spawn(
        &self,
        commands: &mut Commands,
        root: Entity,
        appearance: CarAppearance,
        seed: u64,
        id: u32,
        lights: bool,
    ) -> Rig {
        let paint = usize::from(appearance.paint) % self.paint.len();
        let body = &self.bodies[model_index(appearance.body)];
        let part = |commands: &mut Commands, parent, mesh: &Handle<Mesh>, finish: &Finish, pos| {
            commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(finish.clone()),
                    Transform::from_translation(pos),
                    ChildOf(parent),
                ))
                .id()
        };
        part(
            commands,
            root,
            &body.chassis,
            &self.paint[paint],
            Vec3::ZERO,
        );
        for (mesh, finish) in body.cabin.iter().zip(&self.cabin) {
            part(commands, root, mesh, finish, Vec3::ZERO);
        }
        let mut number = plate_number(seed, id);
        for i in 0..5 {
            let digit = &self.digits[(number % 10) as usize];
            part(
                commands,
                root,
                digit,
                &self.cabin[1],
                coachwork::stamp_position(i),
            );
            number /= 10;
        }
        let roof = part(commands, root, &body.crown, &self.paint[paint], Vec3::ZERO);
        for (mesh, finish) in body.canopy.iter().zip(&self.canopy) {
            part(commands, roof, mesh, finish, Vec3::ZERO);
        }
        let wheels = CORNERS.map(|(side, end)| {
            let transform = Transform::from_xyz(TRACK * side, RADIUS, AXLE * end)
                .with_rotation(wheel_rotation(side, end, 0., 0.));
            let hub = commands
                .spawn((transform, Visibility::Inherited, ChildOf(root)))
                .id();
            for (mesh, finish) in &self.wheel {
                part(commands, hub, mesh, finish, Vec3::ZERO);
            }
            hub
        });
        let state = [lights, lights, false];
        let lamps = std::array::from_fn(|i| {
            part(
                commands,
                root,
                &body.lamps[i],
                &self.lamps[i][usize::from(state[i])],
                Vec3::ZERO,
            )
        });
        Rig {
            roof,
            wheels,
            lamps,
            state,
            motion: default(),
        }
    }
}

/// A permutation of the five-digit registration space per world. Consecutive
/// ledger entries need not look like a queue of sequential licence plates.
fn plate_number(seed: u64, id: u32) -> u32 {
    (((seed % 100_000) * 48_271 + u64::from(id) * 16_037 + 1_009) % 100_000) as u32
}

fn wheel_rotation(side: f32, end: f32, angle: f32, steer: f32) -> Quat {
    let mirror = if side < 0. { PI } else { 0. };
    let steering = if end > 0. { steer } else { 0. };
    Quat::from_rotation_y(steering) * Quat::from_rotation_x(angle) * Quat::from_rotation_y(mirror)
}

pub(super) struct Rig {
    pub(super) roof: Entity,
    wheels: [Entity; 4],
    lamps: [Entity; 3],
    state: [bool; 3],
    motion: Motion,
}

#[derive(Default)]
struct Motion {
    last: Option<(Point, Vec3, f32)>,
    roll: [f32; 2],
    steer: f32,
    speed: f32,
    cruise: f32,
    brake_left: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) origin: Point,
    pub(super) position: Vec3,
    pub(super) yaw: f32,
    pub(super) dt: f32,
    pub(super) lights: bool,
}

impl Motion {
    /// Signed distance in the car's moving frame, including the difference
    /// between inside and outside wheel paths. Ignore origin shifts and jumps.
    fn advance(&mut self, sample: Sample) {
        let Sample {
            origin,
            position,
            yaw,
            dt,
            ..
        } = sample;
        let Some((old, prev, heading)) = self.last.replace((origin, position, yaw)) else {
            return;
        };
        if dt <= 0. {
            return;
        }
        let displacement = position - (prev + ground_rel(old, origin));
        let turn = (yaw - heading + PI).rem_euclid(TAU) - PI;
        let (s, c) = (heading + 0.5 * turn).sin_cos();
        let distance = displacement.dot(Vec3::new(s, 0., c));
        if displacement.length_squared() > 36. || dt > 0.5 {
            self.speed = 0.;
            self.cruise = 0.;
            self.brake_left = 0.;
            self.steer = 0.;
            return;
        }
        let target = if distance.abs() > 0.002 {
            for (roll, side) in self.roll.iter_mut().zip([1., -1.]) {
                *roll = (*roll + (distance - side * TRACK * turn) / RADIUS).rem_euclid(TAU);
            }
            (2. * AXLE * turn / distance).atan().clamp(-0.47, 0.47)
        } else {
            0.
        };
        self.steer += (target - self.steer) * (1. - (-dt * 12.).exp());

        // One-metre simulation steps are uneven across render frames. Compare
        // two time windows to reject the normal pulses at cruising speed.
        self.speed += (distance.abs() / dt - self.speed) * (1. - (-dt * 6.).exp());
        self.cruise += (self.speed - self.cruise) * (1. - (-dt * 2.9).exp());
        self.brake_left = if self.cruise > 2. && self.speed < self.cruise * 0.71 {
            0.38
        } else {
            (self.brake_left - dt).max(0.)
        };
    }
}

impl Rig {
    pub(super) fn update(
        &mut self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        model: &Model,
        sample: Sample,
    ) {
        self.motion.advance(sample);
        for (i, (side, end)) in CORNERS.into_iter().enumerate() {
            if let Ok(mut t) = transforms.get_mut(self.wheels[i]) {
                let rot = wheel_rotation(side, end, self.motion.roll[i % 2], self.motion.steer);
                if t.rotation != rot {
                    t.rotation = rot;
                }
            }
        }
        let state = [sample.lights, sample.lights, self.motion.brake_left > 0.];
        for (i, &on) in state.iter().enumerate() {
            if self.state[i] != on {
                commands
                    .entity(self.lamps[i])
                    .insert(MeshMaterial3d(model.lamps[i][usize::from(on)].clone()));
            }
        }
        self.state = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_are_stable_per_world_and_distinct_within_a_series() {
        let mut numbers = vec![false; 100_000];
        for i in 0..100_000 {
            let plate = plate_number(u64::MAX, i) as usize;
            assert!(!numbers[plate]);
            numbers[plate] = true;
        }
        assert_ne!(plate_number(42, 0), plate_number(573114, 0));
        assert_eq!(plate_number(42, 0), plate_number(42, 100_000));
    }

    fn sample(z: f32, yaw: f32, dt: f32) -> Sample {
        Sample {
            origin: Point::new(250_000, -249_984),
            position: Vec3::new(0., 0., z),
            yaw,
            dt,
            lights: false,
        }
    }

    #[test]
    fn one_revolution_reverse_rebase_and_jump_preserve_wheel_phase() {
        let mut motion = Motion::default();
        let step = TAU * RADIUS;
        motion.advance(sample(0., 0., 0.1));
        motion.advance(sample(step * 0.25, 0., 0.1));
        assert!((motion.roll[0] - PI * 0.5).abs() < 1e-5);
        motion.advance(sample(step, 0., 0.1));
        assert!(motion.roll[0].cos() > 0.99999);
        let mut reverse = sample(step * 0.75, 0., 0.1);
        reverse.origin.y += 96;
        reverse.position.z -= 96.;
        motion.advance(reverse);
        assert!((motion.roll[0] - PI * 1.5).abs() < 0.0001);
        assert_eq!(motion.roll[0], motion.roll[1]);
        let phase = motion.roll;
        motion.advance(sample(160., 0., 0.1));
        assert_eq!(motion.roll, phase);
        assert_eq!(motion.brake_left, 0.);
    }

    #[test]
    fn steering_takes_short_arc_across_pi_and_inner_wheel_rolls_less() {
        let mut motion = Motion::default();
        motion.advance(sample(0., PI - 0.04, 0.05));
        motion.advance(sample(-0.6, -PI + 0.04, 0.05));
        assert!((0.09..0.20).contains(&motion.steer));
        assert!(motion.roll[0] < motion.roll[1]);
        let expected = 2. * TRACK * 0.08 / RADIUS;
        assert!((motion.roll[1] - motion.roll[0] - expected).abs() < 1e-4);
        for (side, end) in CORNERS {
            let axle = wheel_rotation(side, end, motion.roll[0], motion.steer) * Vec3::X;
            assert!(axle.x * side > 0.9);
            assert_eq!(axle.z.abs() > 0.01, end > 0.);
        }
    }

    #[test]
    fn lamps_respond_to_sustained_slowing_not_grid_pulses() {
        for fps in [24, 30, 60, 120] {
            let dt = 1. / fps as f32;
            let mut motion = Motion::default();
            let mut z = 0.;
            for i in 0..fps * 4 {
                let grid = (i as f32 * dt * 13.5).floor();
                z += (grid - z) * (1. - (-14. * dt).exp());
                motion.advance(sample(z, 0., dt));
                assert_eq!(motion.brake_left, 0., "false stop at {fps} fps frame {i}");
            }
            for _ in 0..fps / 5 {
                motion.advance(sample(z, 0., dt));
            }
            assert!(motion.brake_left > 0.);
            for _ in 0..fps * 2 {
                motion.advance(sample(z, 0., dt));
            }
            assert_eq!(motion.brake_left, 0.);
        }
    }
}
