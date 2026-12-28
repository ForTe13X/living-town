//! *Last light on the inlet*, an original, silent looping miniature.
//! Paint the hills once. Each exposure moves the train, its exhaust,
//! the flock and the reflection. No asset streaming or simulation RNG.
use std::f32::consts::TAU;

pub(super) const WIDTH: usize = 640;
pub(super) const HEIGHT: usize = WIDTH / 2;
pub(super) const FPS: u32 = 15;
pub(super) const FRAMES: u32 = FPS * 14;
const W: i32 = WIDTH as i32;
const H: i32 = HEIGHT as i32;
const WATER: i32 = 225;
const RAIL: i32 = 177;
const SUN: i32 = 438;

type Paint = [u8; 4];

fn rgb(c: u32) -> Paint {
    let [_, r, g, b] = c.to_be_bytes();
    [r, g, b, 255]
}

fn mix(a: Paint, b: Paint, fraction: f32) -> Paint {
    let t = (fraction.clamp(0., 1.) * 256.) as u32;
    std::array::from_fn(|i| ((u32::from(a[i]) * (256 - t) + u32::from(b[i]) * t) >> 8) as u8)
}

fn noise(x: i32, y: i32) -> i32 {
    let key = (x as u32).wrapping_mul(0x7213bd1b) ^ (y as u32).wrapping_mul(0x45d9f3b);
    ((key ^ (key >> 13)).wrapping_mul(0x27d4eb2d) >> 24) as i32
}

struct Canvas<'a>(&'a mut [u8]);

impl Canvas<'_> {
    fn run(&mut self, x: i32, y: i32, length: i32, c: Paint) {
        if !(0..H).contains(&y) {
            return;
        }
        let l = x.max(0);
        let r = (x + length).min(W);
        if l >= r {
            return;
        }
        let at = ((y * W + l) * 4) as usize;
        for pixel in self.0[at..at + 4 * (r - l) as usize].chunks_exact_mut(4) {
            pixel.copy_from_slice(&c);
        }
    }

    fn bar(&mut self, x: i32, y: i32, w: i32, h: i32, c: Paint) {
        for v in y.max(0)..(y + h).min(H) {
            self.run(x, v, w, c);
        }
    }

    fn oval(&mut self, x: i32, y: i32, w: i32, h: i32, c: Paint) {
        for v in -h..=h {
            let t = v as f32 / (h as f32 + 0.35);
            let dx = (w as f32 * (1. - t * t).sqrt()).round() as i32;
            self.run(x - dx, y + v, 2 * dx + 1, c);
        }
    }

    fn stroke(&mut self, a: [i32; 2], b: [i32; 2], width: i32, c: Paint) {
        let [x, y] = a;
        let (u, v) = (b[0] - x, b[1] - y);
        let length = u.abs().max(v.abs()).max(1);
        for i in 0..=length {
            self.bar(x + u * i / length, y + v * i / length, width, width, c);
        }
    }

    fn pine(&mut self, x: i32, base: i32, h: i32, c: Paint) {
        let top = base - h;
        self.bar(x - h / 65, top, 1 + h / 30, h, c);
        for i in 1..=7 {
            let y = top + h * i / 10;
            let spread = (i + 4) * h / 68 + 1;
            for d in -spread..=spread {
                let droop = (5 * d.abs() + 3) / 7;
                let tuft = h / 13 + noise(x + d, y) / 96;
                self.bar(x + d, y + droop, 1, tuft, c);
            }
        }
    }

    fn sky(&mut self) {
        let top = rgb(0x393567);
        let middle = rgb(0xe36d71);
        let horizon = rgb(0xffbf67);
        for y in 0..=WATER {
            let c = if y < 92 {
                mix(top, middle, y as f32 / 92.)
            } else {
                mix(middle, horizon, (y - 92) as f32 / 64.)
            };
            for x in 0..W {
                let d = ((x - SUN).pow(2) + (y - 102).pow(2)) as f32;
                let glow = (1. - d / 46000.).max(0.).powi(3);
                self.run(x, y, 1, mix(c, rgb(0xffd666), glow * 0.87));
            }
        }
        for i in 0..72 {
            let y = 3 + noise(i, 84) * 61 / 256;
            if noise(i, 66) < 206 - 2 * y {
                self.run(noise(i, 99) * W / 256, y, 1, rgb(0xffcfaf));
            }
        }
        for (y, r, c) in [
            (102, 47, 0xffc04c),
            (102, 44, 0xffdc70),
            (102, 42, 0xfff4ad),
        ] {
            self.oval(SUN, y, r, r, rgb(c));
        }
        for (cx, cy, l, c) in [
            (105, 43, 110, 0x805079),
            (273, 72, 78, 0xdb6975),
            (544, 48, 104, 0xc76b82),
            (373, 106, 56, 0xffbf6c),
            (556, 98, 85, 0xff9b65),
            (102, 91, 137, 0xff996f),
        ] {
            self.oval(cx, cy, l, 2, rgb(c));
            for i in 0..13 {
                self.oval(
                    cx + (noise(i, cy) - 128) * l / 161,
                    cy - 1,
                    10 + noise(i + 14, cx) / 8,
                    1 + noise(i, cx) / 40,
                    rgb(c),
                );
            }
            self.run(cx - l, cy + 3, l * 2, rgb(0xffb175));
        }
        // Jagged granite, snowfields and progressively darker tree lines.
        for (row, base, relief, colour) in [
            (0, 158., 61., 0xb25f77),
            (1, 171., 48., 0x874971),
            (2, 206., 67., 0x583865),
            (3, 224., 57., 0x39315a),
        ] {
            let c = rgb(colour);
            for x in 0..W {
                let xf = x as f32;
                let mut slope = 0.;
                for (i, period) in [134, 57, 23, 9, 3].into_iter().enumerate() {
                    let a = x / period;
                    let t = (x % period) as f32 / period as f32;
                    let n = |a| noise(a, 211 + row * 7 + i as i32) as f32 / 255.;
                    slope += (n(a) * (1. - t) + n(a + 1) * t) * [0.71, 0.42, 0.17, 0.06, 0.05][i];
                }
                let dip = (1. - ((xf - 403.) / 222.).abs()).clamp(0., 1.);
                let y = (base - relief * slope + (row + 1) as f32 * 8. * dip) as i32;
                if y >= WATER {
                    continue;
                }
                self.bar(x, y, 1, WATER - y, c);
                if row == 0 && y < 115 {
                    self.bar(x, y, 1, (115 - y) / 3 + noise(x / 5, 17) % 4, rgb(0xffae80));
                }
                if row >= 2 && x % 3 == 0 {
                    self.pine(x, y + 2, (5 + noise(x, row) / 17) * (row - 1) / 2, c);
                }
            }
        }
    }

    fn trestle(&mut self) {
        let ink = rgb(0x221d3a);
        let edge = rgb(0x8f434d);
        for k in -1..9 {
            let x = k * 82 + 37;
            self.bar(x - 4, RAIL + 4, 9, 46, ink);
            self.bar(x - 7, RAIL + 38, 15, 10, ink);
            self.bar(x + 4, RAIL + 8, 2, 30, edge);
            self.bar(x - 14, RAIL + 6, 28, 6, ink);
            for dir in [-1, 1] {
                self.stroke([x, RAIL + 23], [x + dir * 24, RAIL + 4], 4, ink);
                self.stroke([x, RAIL + 14], [x + dir * 35, RAIL + 4], 2, ink);
            }
            for i in 0..5 {
                let u = x + 6 + i * 16;
                self.stroke([u - 9, RAIL + 2], [u, RAIL + 10], 2, ink);
                self.stroke([u + 8, RAIL + 2], [u, RAIL + 10], 2, ink);
            }
        }
        self.bar(0, RAIL - 1, W, 5, ink);
        self.run(0, RAIL + 4, W, edge);
        self.bar(0, RAIL + 10, W, 2, ink);
        for x in (0..W).step_by(6) {
            self.run(x, RAIL + 2, 2, rgb(0x72414e));
        }
    }

    fn birds(&mut self, t: f32) {
        for i in 0..9 {
            let a = t * TAU;
            let k = i as f32;
            let x = (271. + 126. * a.cos() + k * 12. + 4. * (3. * a + k).sin()) as i32;
            let y =
                (56. + 19. * a.sin() + (4. - k).abs() * 5. + 6. * (2. * a + 2. * k).cos()) as i32;
            let angle = ((a * 15. + k * 1.4).sin() * 3. - 1.) as i32;
            for side in [-1, 1] {
                self.stroke(
                    [x, y],
                    [x + side * (3 + i % 3), y + angle],
                    1,
                    rgb(0x3d2646),
                );
            }
        }
    }

    fn crossing(&mut self, t: f32) {
        let travel = t * 1216.;
        let x = travel as i32 - 70;
        let y = RAIL - 1;
        let ink = rgb(0x211b37);
        let gold = rgb(0xf39854);
        let cream = rgb(0xffeb94);
        let red = rgb(0x96364a);
        // Wind pushes successive puffs back along the track. The
        // locomotive and the last puff clear the frame before the cut.
        for i in (0..19).rev() {
            let age = (travel / 10.).fract() + i as f32;
            let u = x - 11 - (age * 11.) as i32;
            let v = y - 33 - (age * 2.0 + 4. * (age * 0.5 + t * TAU * 4.).sin()) as i32;
            let w = 3 + (age * 1.1) as i32;
            let colour = mix(rgb(0x61405c), rgb(0xd37675), age / 19.);
            self.oval(u, v, w, w * 3 / 5, colour);
            self.oval(u - 4, v - 3, w * 2 / 3, w / 2, colour);
        }
        for i in 0..5 {
            let u = x - 153 - i * 86;
            self.bar(u, y - 22, 82, 17, ink);
            self.bar(u - 1, y - 24, 84, 4, ink);
            self.bar(u, y - 9, 82, 4, red);
            self.run(u, y - 10, 82, gold);
            self.bar(u, y - 5, 88, 2, ink);
            for j in 0..9 {
                let glass = if noise(i, j) < 58 {
                    rgb(0xcc6346)
                } else {
                    cream
                };
                let left = u + 6 + j * 8;
                self.bar(left, y - 18, 5, 7, glass);
                self.run(left, y - 18, 5, gold);
                if noise(j, i) < 105 {
                    self.oval(left + 3, y - 12, 1, 2, ink)
                }
            }
            for col in [6, 14, 65, 73] {
                self.oval(u + col, y - 3, 3, 3, ink)
            }
        }
        // Cab, boiler, pilot and a coupled set of wheels.
        self.bar(x - 69, y - 29, 25, 25, ink);
        self.bar(x - 72, y - 31, 30, 3, red);
        self.bar(x - 65, y - 25, 8, 10, gold);
        self.bar(x - 55, y - 25, 7, 10, cream);
        self.bar(x - 45, y - 21, 37, 16, ink);
        self.oval(x - 8, y - 13, 4, 8, ink);
        self.bar(x - 36, y - 25, 10, 5, ink);
        self.bar(x - 16, y - 31, 7, 11, ink);
        self.bar(x - 19, y - 33, 13, 4, ink);
        self.bar(x - 70, y - 10, 68, 5, ink);
        self.run(x - 70, y - 12, 62, gold);
        self.stroke([x - 8, y - 10], [x, y - 3], 2, ink);
        self.oval(x - 5, y - 17, 3, 2, cream);
        for col in [62, 45, 30, 15] {
            self.oval(x - col, y - 7, 7, 7, ink);
            self.oval(x - col, y - 7, 5, 5, red);
            self.oval(x - col, y - 7, 3, 3, ink);
        }
        let crank = travel / 7.;
        self.bar(
            x - 46 + (crank.cos() * 3.) as i32,
            y - 8 + (crank.sin() * 3.) as i32,
            32,
            2,
            gold,
        );
        self.run(x - 490, y - 13, 3, rgb(0xff6453));
    }

    fn water(&mut self, phase: f32) {
        let cool = rgb(0x292c56);
        let warmth = rgb(0xffae5b);
        for y in WATER..H {
            let d = y - WATER;
            let depth = d as f32 / (H - WATER) as f32;
            let light = (d as f32 * 0.65 + phase * TAU * 3.).sin();
            let row = WATER - 1 - (d * 3 / 2 + (light * depth * 7.) as i32).max(0);
            let shift = (light * (1. + depth * 10.)) as i32;
            let flicker = noise(d, 19);
            let glint = (SUN as f32 + light * 22.) as i32;
            let streaks = if flicker < 109 { flicker / 3 } else { 0 };
            for x in 0..W {
                let j = ((row * W + (x + shift).clamp(0, W - 1)) * 4) as usize;
                let tint = [self.0[j], self.0[j + 1], self.0[j + 2], 255];
                let mut pixel = mix(tint, cool, 0.27 + depth * 0.45);
                if (x - glint).abs() < streaks {
                    pixel = mix(pixel, warmth, (0.66 - depth * 0.38) * (0.8 + 0.2 * light));
                }
                self.run(x, y, 1, pixel);
            }
            for i in 0..5 {
                let x = (noise(d, i) * W / 256) + (light * 6.) as i32;
                self.run(
                    x,
                    y,
                    3 + flicker / 20,
                    if d % 3 == 0 {
                        rgb(0x9f5971)
                    } else {
                        rgb(0x432f57)
                    },
                );
            }
        }
    }

    fn shore(&mut self) {
        for side in 0..2 {
            let colour = rgb(0x191b38);
            for dx in 0..204 {
                let x = if side == 0 { dx } else { W - 1 - dx };
                let y = 196 + dx * 3 / 5 + side * 16 + noise(dx / 6, side) / 25;
                self.bar(x, y, 1, H - y, colour);
                if dx % 11 == 0 {
                    let h = (179 - dx).max(0) / 2 + noise(dx, side) / 5;
                    self.pine(x, y + 14, h, colour);
                }
            }
        }
        for (x, h) in [(11, 241), (77, 129), (597, 188), (641, 249)] {
            self.pine(x, H + 16, h, rgb(0x11152d));
        }
    }
}

pub(super) struct Film(Vec<u8>);

impl Film {
    pub(super) fn new() -> Self {
        let mut backdrop = vec![0; 4 * WIDTH * HEIGHT];
        let mut c = Canvas(&mut backdrop);
        c.sky();
        c.trestle();
        Self(backdrop)
    }

    pub(super) fn draw(&self, data: &mut [u8], frame: Option<u32>) {
        let Some(frame) = frame else {
            for p in data.chunks_exact_mut(4) {
                p.copy_from_slice(&rgb(0x100f1b));
            }
            return;
        };
        let phase = (frame % FRAMES) as f32 / FRAMES as f32;
        data.copy_from_slice(&self.0);
        let mut c = Canvas(data);
        c.birds(phase);
        c.crossing(phase);
        c.water(phase);
        c.shore();
    }
}
