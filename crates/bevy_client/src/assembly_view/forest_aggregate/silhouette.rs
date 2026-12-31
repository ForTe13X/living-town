//! Sixteen original, deterministic projections shared by every distant tree.
//! Bake these once at material creation. The signed normal, cavity light and
//! coverage channels are linear data. The tree's actual colour lives on the mesh.
//! There is no image file to regenerate when moving to a new seed or season.

const N: usize = 128;
pub(super) const SIZE: u32 = (4 * N) as u32;
pub(super) const LEVELS: u32 = 5;
pub(super) const BYTES: usize = 4 * (512 * 512 + 256 * 256 + 128 * 128 + 64 * 64 + 32 * 32);

struct Rng(u32);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let v = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277_803_737);
        ((v ^ (v >> 22)) >> 8) as f32 / 16_777_216.
    }

    fn signed(&mut self) -> f32 {
        self.unit() * 2. - 1.
    }
}

struct Sheet {
    rng: Rng,
    depth: Vec<f32>,
    wood: Vec<bool>,
}

impl Sheet {
    // Each rounded clump hides the twigs behind it. Gaps between the smallest
    // sprays survive all the way to the alpha-tested silhouette.
    fn dab(&mut self, x: f32, y: f32, z: f32, rx: f32, ry: f32, bark: bool) {
        for j in
            ((y - ry) as usize).max(2)..=((y + ry) as usize).min(if bark { N - 1 } else { N - 3 })
        {
            let v = (j as f32 + 0.5 - y) / ry;
            for i in ((x - rx) as usize).max(2)..=((x + rx) as usize).min(N - 3) {
                let u = (i as f32 + 0.5 - x) / rx;
                let d = 1. - u * u - v * v;
                if d < 0. {
                    continue;
                }
                let p = j * N + i;
                let front = z + d.sqrt() * rx.min(ry);
                if front > self.depth[p] {
                    self.depth[p] = front;
                    self.wood[p] = bark;
                }
            }
        }
    }

    fn limb(&mut self, start: [f32; 2], end: [f32; 2], r: f32) {
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let n = (dx.hypot(dy) * 1.35).ceil().max(1.) as usize;
        let bow = self.rng.signed() * 2.5;
        for step in 0..=n {
            let t = step as f32 / n as f32;
            let x = start[0] + dx * t + t * (1. - t) * bow;
            let y = start[1] + dy * t;
            let w = (r * (1. - 0.76 * t)).max(0.54);
            self.dab(x, y, -36., w, w, true);
        }
    }

    fn spray(&mut self, x: f32, y: f32, z: f32, r: f32, aspect: f32) {
        for _ in 0..28 {
            let a = self.rng.unit() * std::f32::consts::TAU;
            let offset = self.rng.unit().sqrt();
            let u = x + r * offset * a.cos();
            let v = y + r * offset * aspect * a.sin();
            let d = z + r * (1. - offset * offset).sqrt() + 1.2 * self.rng.signed();
            let size = (0.12 + self.rng.unit() * 0.24) * r;
            self.dab(u, v, d, size, size * aspect, false);
            for _ in 0..6 {
                let sx = u + size * self.rng.signed() * 2.;
                let sy = v + size * self.rng.signed() * 2. * aspect;
                let width = 0.58 + 0.69 * self.rng.unit();
                self.dab(sx, sy, d + 1.8, width, 0.87, false);
            }
        }
    }

    fn broadleaf(&mut self) {
        let x = 64. + 6. * self.rng.signed();
        self.limb([64., 128.], [x, 48.], 2.45);
        let edge = 39. + 5. * self.rng.unit();
        for i in 0..17 {
            let a = i as f32 * 2.39996 + self.rng.signed() * 0.17;
            let t = (i as f32 / 16.).sqrt();
            let u = x + edge * t * a.cos();
            let v = 51. + 33. * t * a.sin() + self.rng.signed() * 5.;
            let fork = [0.48 * (x + u), 69. + 0.40 * (v - 51.)];
            self.limb([x, 79.], fork, 1.65);
            self.limb(fork, [u, v], 0.95);
            let r = 10. + self.rng.unit() * 6.;
            let z = (1. - t * t).sqrt() * 27. + self.rng.signed() * 6.;
            self.spray(u, v, z, r, 0.92);
        }
    }

    // A whorl has one stem attachment and a different length and pitch
    // on each side. Exposed pine branches sweep up, heavy spruce skirts
    // hang down, and the oldest trees leave a length of bare bole.
    fn conifer(&mut self, form: usize) {
        let (levels, hem, reach, sag, bend, power): (u32, f32, f32, f32, f32, f32) = match form {
            0 => (12, 94., 47., 16., 3., 0.82),
            1 => (14, 102., 42., 10., -5., 0.76),
            2 => (10, 80., 51., -5., 8., 0.49),
            _ => (12, 87., 48., 5., -7., 0.63),
        };
        let x = 64. + bend;
        self.limb([64., 128.], [x, 3.], 2.3);
        // Keep a narrow leader. Branches emerge in groups, with room
        // for sky between one lower tier and the next.
        for i in 0..levels {
            let t = i as f32 / (levels - 1) as f32;
            let y = 9. + t * (hem - 9.) + self.rng.signed() * 1.7;
            let cx = x - bend * y / 128.;
            let taper = t.powf(power);
            let whorl = (0.82 + self.rng.unit() * 0.28) * (4. + reach * taper);
            let radius = 2.65 + 7.7 * taper;
            let mass = radius * (0.88 + 0.26 * self.rng.unit());
            let heart = 10. + self.rng.signed() * 6.;
            self.spray(cx, y, heart, mass * 1.25, 1.0);
            for side in [-1., 1.] {
                if t > 0.55 && self.rng.unit() < 0.09 {
                    continue;
                }
                let length = (whorl * (0.70 + 0.42 * self.rng.unit()))
                    .min(57. - (cx - 64.) * side - 5. * taper);
                let lift = (2. + self.rng.unit() * 5.) * (0.34 + taper);
                let rise = self.rng.signed() * (1. + 4. * taper);
                let drop = (sag + 9. * self.rng.signed()) * taper;
                let mut stem = [cx, y];
                for j in 1..=5 {
                    let f = j as f32 / 5.;
                    let tip = [
                        cx + side * f * length,
                        y + rise * f.sqrt() + drop * f - lift * f.powi(3),
                    ];
                    self.limb(stem, tip, 1.15 - 0.5 * f);
                    let r = mass * (1.06 - 0.46 * f);
                    let z = length * 0.51 * (1. - f) + self.rng.signed() * 4.;
                    let dy = self.rng.signed() * (1. + 2.4 * taper);
                    self.spray(tip[0], tip[1] + dy, z, r, 0.58);
                    stem = tip;
                }
            }
        }
    }

    // A coarse cell spans several tree heights. Project a stand into its
    // profile so distant hills retain the rhythm of many small crowns.
    fn stand(&mut self, conifer: bool) {
        for i in 0..9 {
            let cx = if i == 4 {
                64.
            } else {
                10. + i as f32 * 13.5 + self.rng.signed() * 2.
            };
            let top = 6. + self.rng.unit() * 21.;
            let z = self.rng.signed() * 8.;
            self.limb([cx, 128.], [cx, 43.], 0.93);
            for j in 0..19 {
                let t = j as f32 / 18.;
                let span = if conifer {
                    6. * t
                } else {
                    5.6 * (1. - (2. * t - 1.).powi(2)).sqrt()
                };
                let x = cx + self.rng.signed() * span;
                let y = top + t * (106. - top);
                let r = if conifer { 2.1 + 3.3 * t } else { 4.9 };
                self.spray(x, y, z + 8. * (1. - t), r, 1.72);
            }
        }
    }

    fn overhead(&mut self, conifer: bool) {
        for i in 0..36 {
            let t = (i as f32 / 35.).sqrt();
            let a = i as f32 * 2.39996;
            let d = 46. * t + 3. * self.rng.signed();
            let h = if conifer {
                53. * (1. - t)
            } else {
                33. * (1. - t * t).sqrt()
            };
            let r = 8. + 6. * self.rng.unit();
            self.spray(64. + d * a.cos(), 64. + d * a.sin(), h, r, 0.97);
        }
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let p = y * N + x;
        let z = self.depth[p];
        if self.wood[p] {
            return [128, 128, 0, 255];
        }
        if !z.is_finite() {
            return [128, 128, 0, 0];
        }
        let delta = |dx: isize, dy: isize| {
            let u = x.saturating_add_signed(dx).min(N - 1);
            let v = y.saturating_add_signed(dy).min(N - 1);
            (self.depth[v * N + u] - z).clamp(-5., 5.)
        };
        let gradient = |dx, dy| {
            let fine = delta(dx, dy) - delta(-dx, -dy);
            let coarse = delta(dx * 4, dy * 4) - delta(-4 * dx, -4 * dy);
            (0.093 * fine + 0.048 * coarse).clamp(-1., 1.)
        };
        let cavity = (delta(0, -3) + delta(-3, -2) + delta(3, -2) + delta(0, 4)) / 20.;
        let light = (0.47 + z * 0.009 - 0.32 * cavity).clamp(0.11, 1.);
        [
            (128. - 126. * gradient(1, 0)) as u8,
            (128. + 126. * gradient(0, 1)) as u8,
            (255. * light) as u8,
            255,
        ]
    }
}

// Keep RGB unassociated in the texture. Downsample only the covered samples,
// otherwise empty texels make every small leaf darken into a black fringe.
fn mip(pixels: &[u8], width: usize, next: &mut [u8]) {
    for (p, out) in next.chunks_exact_mut(4).enumerate() {
        let origin = (p / (width / 2)) * width * 2 + p % (width / 2) * 2;
        let mut sum = [0u32; 3];
        let mut weight = 0u32;
        for i in [origin, origin + 1, origin + width, origin + width + 1] {
            let a = u32::from(pixels[i * 4 + 3]);
            weight += a;
            for c in 0..3 {
                sum[c] += u32::from(pixels[i * 4 + c]) * a;
            }
        }
        if let Some(sum_alpha) = std::num::NonZeroU32::new(weight) {
            for c in 0..3 {
                out[c] = ((sum[c] + weight / 2) / sum_alpha) as u8;
            }
            out[3] = ((weight + 2) / 4) as u8;
        } else {
            out.copy_from_slice(&[128, 128, 0, 0]);
        }
    }
}

// Each side of a crossed profile can be straight or taper towards one end.
// Express both ends in the original sheet coordinates, so UV gradients and
// apparent branch positions survive the cut. Stands can fill their sheet.
type Profile = [[f32; 2]; 2]; // [left, right] × [root, crest]
static PROFILES: std::sync::OnceLock<[Profile; 12]> = std::sync::OnceLock::new();

pub(super) fn profile(sheet: u32) -> Profile {
    PROFILES.get_or_init(|| profiles(&generate()))[sheet as usize]
}

pub(super) fn bake() -> Vec<u8> {
    let data = generate();
    PROFILES.get_or_init(|| profiles(&data));
    data
}

// The first horizontal crossing in each row bounds any bilinear sample
// between it and the next row. Include both mips of any trilinear blend.
// Keep the border clamped by leaf_sample (up to two texels of this level)
// and half a source texel for rounding. 98/255 is just below its alpha cut.
fn profiles(data: &[u8]) -> [Profile; 12] {
    std::array::from_fn(|id| {
        let mut bytes = data;
        let mut limits = [[0.45_f32; 3]; 2];
        for level in 0..LEVELS {
            let n = N >> level;
            let margin = |p: f32| {
                let t = p / n as f32;
                if t <= (2. / n as f32).min(1. / 16.) {
                    0.
                } else {
                    (N as f32 * t - 1.) / (N - 1) as f32
                }
            };
            for y in 0..n {
                let row = (id / 4 * n + y) * (4 * n) + id % 4 * n;
                for (side, limit) in limits.iter_mut().enumerate() {
                    let mut prev = 0;
                    for x in 0..n {
                        let col = if side == 0 { x } else { n - x - 1 };
                        let alpha = bytes[4 * (row + col) + 3];
                        if alpha >= 98 {
                            let f = f32::from(alpha - 98) / f32::from(alpha - prev);
                            let u = margin(x as f32 + 0.5 - f);
                            // A supporting row contributes within one texel
                            // of its centre. Use the widest end of each taper.
                            limit[0] = limit[0].min(u);
                            limit[1] = limit[1].min(u / (1. - margin(y as f32 - 0.5)));
                            limit[2] = limit[2].min(u / (1. - margin((n - y) as f32 - 1.5)));
                            break;
                        }
                        prev = alpha;
                    }
                }
            }
            bytes = &bytes[64 * n * n..];
        }
        let [left, right] = limits.map(|[straight, crest, root]| {
            // Snap inward cuts down to a quarter texel, which survives
            // half-float storage even on the rightmost sheet.
            let steps = (4 * (N - 1)) as f32;
            let snap = |u: f32| (u * steps).floor() / steps;
            if 2. * straight >= crest.max(root) {
                [snap(straight); 2]
            } else if root > crest {
                [snap(root), 0.]
            } else {
                [0., snap(crest)]
            }
        });
        [left, right.map(|u| 1. - u)]
    })
}

fn generate() -> Vec<u8> {
    let mut data = vec![0; BYTES];
    let mut width = SIZE as usize;
    for id in 0..16 {
        let mut sheet = Sheet {
            rng: Rng(91_163 * (1 + id) as u32),
            depth: vec![f32::NEG_INFINITY; N * N],
            wood: vec![false; N * N],
        };
        match id {
            0..4 => sheet.broadleaf(),
            4..8 => sheet.stand(id >= 6),
            8..12 => sheet.conifer(id - 8),
            _ => sheet.overhead(id >= 14),
        }
        for y in 0..N {
            for x in 0..N {
                let p = ((id / 4 * N + y) * width + id % 4 * N + x) * 4;
                data[p..p + 4].copy_from_slice(&sheet.pixel(x, y));
            }
        }
    }
    let mut level = data.as_mut_slice();
    for _ in 1..LEVELS {
        let (src, dst) = level.split_at_mut(width * width * 4);
        mip(src, width, &mut dst[..width * width]);
        width /= 2;
        level = dst;
    }
    debug_assert_eq!(level.len(), width * width * 4);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silhouettes_keep_roots_and_canopy_gaps_at_reduced_footprints() {
        let data = bake();
        let mut bytes = data.as_slice();
        let mut n = N;
        for level in 0..LEVELS {
            for id in 0..16 {
                let alpha = |x: usize, y: usize| {
                    bytes[((id / 4 * n + y) * (n * 4) + id % 4 * n + x) * 4 + 3]
                };
                let cover = (0..n * n).filter(|i| alpha(i % n, i / n) > 98).count();
                assert!(
                    (n * n / 6..n * n * 9 / 10).contains(&cover),
                    "layer {id} mip {level}, coverage {cover}/{}",
                    n * n
                );
                if id < 12 {
                    let sides = profile(id as u32);
                    let coord =
                        |i: usize| ((i as f32 + 0.5) * (N / n) as f32 - 0.5) / (N - 1) as f32;
                    for y in 0..n {
                        let v = coord(y);
                        let [l, r] = sides.map(|[root, crest]| crest + v * (root - crest));
                        assert!(l < 0.5 && r > 0.5);
                        for x in 0..n {
                            if alpha(x, y) >= 98 {
                                assert!(
                                    (l..=r).contains(&coord(x)),
                                    "sheet {id}, mip {level} at {x},{y}"
                                );
                            }
                        }
                    }
                }
                if level == 0 {
                    assert_eq!(alpha(0, n / 2), 0);
                    if id < 12 {
                        assert_eq!(alpha(n / 2, n - 1), 255);
                        if !(4..8).contains(&id) {
                            assert_eq!(alpha(n / 4, n - 1), 0);
                        }
                    }
                }
            }
            // A repeated cone survives mipmapping, but loses the skyline.
            // At least a third of the combined footprint must have a gap
            // in some projection, even at the coarsest level.
            let mut union = 0;
            let mut mixed = 0;
            for y in 2 * n..3 * n {
                for x in 0..n {
                    let visible = (0..4)
                        .filter(|v| bytes[(y * 4 * n + v * n + x) * 4 + 3] > 98)
                        .count();
                    union += usize::from(visible > 0);
                    mixed += usize::from((1..4).contains(&visible));
                }
            }
            assert!(
                mixed * 3 >= union,
                "conifers at mip {level}: {mixed}/{union}"
            );
            bytes = &bytes[4 * 16 * n * n..];
            n /= 2;
        }
        assert!(bytes.is_empty());
        for first in [0, 8] {
            let saved: f32 = (first..first + 4)
                .map(|sheet| {
                    let [[l0, l1], [r0, r1]] = profile(sheet);
                    1. - (r0 - l0 + r1 - l1) * 0.5
                })
                .sum();
            assert!(saved / 4. > 0.05, "empty margins in family {first}");
        }
    }
}
