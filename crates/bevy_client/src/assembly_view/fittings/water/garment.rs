//! Both hands and the falling jet meet the same strip of cloth. Work in
//! the installed tap frame so the fold can travel across a rotated basin.
use super::*;

pub(in crate::assembly_view::fittings) struct Garment {
    center: Vec3,
    across: Vec3,
    front: Vec3,
    fall: f32,
    drop: f32,
    phase: f32,
}

impl Garment {
    pub(in crate::assembly_view::fittings) const PERIOD: f32 = 1.42;

    pub(in crate::assembly_view::fittings) fn at(
        top: Vec3,
        drop: f32,
        front: Vec3,
        t: f32,
    ) -> Self {
        // The effect mesh is sampled at 30 Hz. Reach targets must follow the
        // same sample, even while rendering at another cadence.
        let time = ((t * 30.).floor() + 0.5) / 30.;
        let phase = time * std::f32::consts::TAU / Self::PERIOD;
        let fall = drop.min(0.235) * (0.45 + 0.08 * (phase * 2.).cos());
        Self {
            center: top - Vec3::Y * fall,
            across: front.cross(Vec3::Y),
            front,
            fall,
            drop,
            phase,
        }
    }

    pub(super) fn depth(&self) -> f32 {
        self.fall
    }

    pub(in crate::assembly_view::fittings) fn grips(&self) -> [Vec3; 2] {
        [self.point(1., 0.), self.point(-1., 0.)]
    }

    // u spans the grips, v runs from the far hem to the near hem. Pulls
    // alternate. Releasing tension narrows the strip and deepens its folds.
    fn point(&self, u: f32, v: f32) -> Vec3 {
        let (pull, twist) = self.phase.sin_cos();
        let slack = pull * pull;
        let span = 0.115 - 0.031 * slack;
        let lift = (0.025 + 0.018 * slack) * u * u + 0.017 * twist * u;
        let hem = 0.038 * v * v - twist * 0.027 * u * v;
        let fold = (u * 9.42 + 3. * v + pull).sin() - pull.sin();
        let y = (lift - hem + fold * (1. - u * u) * (0.004 + 0.007 * slack))
            .clamp(self.fall - 0.93 * self.drop, self.fall * 0.80);
        self.center
            + self.across * (span * u)
            + self.front * (0.083 * v + 0.037 * u * pull)
            + Vec3::Y * y
    }

    pub(super) fn draw(&self, batch: &mut Batch) {
        const N: i32 = 16;
        const M: i32 = 10;
        let p = |i: i32, j: i32| {
            self.point(2. * i as f32 / N as f32 - 1., 2. * j as f32 / M as f32 - 1.)
        };
        for i in 0..N {
            for j in 0..M {
                let rgb = if j == 1 || j == M - 2 {
                    [0.88, 0.68, 0.36]
                } else if i == 0 || i == N - 1 || j == 0 || j == M - 1 {
                    [0.05, 0.23, 0.26]
                } else {
                    [0.13, 0.57, 0.56]
                };
                let tint = color(rgb, 0.96 - 0.12 * ((i + j) % 2) as f32);
                batch.face([p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)], tint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_grips_hold_both_hems_and_water_hits_the_low_fold() {
        for yaw in [-1.17, 0., 1.57, 2.47] {
            let front = Quat::from_rotation_y(yaw) * Vec3::Z;
            let top = Vec3::new(-0.24, 1.1, 0.6);
            for drop in [0.08, 0.15, 0.24] {
                for frame in 0..90 {
                    let cloth = Garment::at(top, drop, front, frame as f32 / 60.);
                    let [a, b] = cloth.grips();
                    assert!((0.16..0.25).contains(&a.distance(b)));
                    assert!((top - Vec3::Y * cloth.depth()).distance(cloth.point(0., 0.)) < 1e-5);
                    let mut mesh = Batch::default();
                    cloth.draw(&mut mesh);
                    for end in [a, b] {
                        assert!(mesh.positions.contains(&end.to_array()));
                    }
                    assert!(
                        mesh.positions
                            .iter()
                            .all(|p| p[1] < top.y && p[1] > top.y - drop)
                    );
                    assert!(mesh.normals.iter().all(|n| n[1] > 0.));
                }
            }
        }
    }
}
