//! Secondary hair spring follow & bind-space hair lock grooming utilities.
//! Live CC0 v3 `LOD0` actors use `modular_wardrobe_v3_sculpt.glb` hairstyles + WGPU OGC cloth.
use super::{
    Expedition, Fit, MeshMorphWeights, MorphAttributes, VertexAttributeValues, falloff, smooth,
    window,
};
use bevy::prelude::*;

const HEAD: usize = 18;
const LIMIT: f32 = 0.155;

/// In the source skins each lock has three points across, seven or ten
/// rows along its length, and its own root. A malformed lock must not
/// borrow a root or a tip from the next one.
fn rows(mesh: &Mesh) -> Option<&[[f32; 2]]> {
    let VertexAttributeValues::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)? else {
        return None;
    };
    if uv.is_empty()
        || uv.len() > 32_000
        || !uv.len().is_multiple_of(3)
        || mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
    {
        return None;
    }
    let mut prev = 1.;
    let mut n = 0;
    for row in uv.chunks_exact(3) {
        let v = row[0][1];
        if row != [[0., v], [0.5, v], [1., v]]
            || !(0.0..=1.).contains(&v)
            || (prev == 1. && v != 0.)
            || (prev != 1. && v <= prev)
        {
            return None;
        }
        n = if v == 0. { 1 } else { n + 1 };
        if n > MAX_ROWS {
            return None;
        }
        prev = v;
    }
    (prev == 1.).then_some(uv)
}

struct Lock {
    curl: f32,
    tone: f32,
    fine: bool,
    fringe: Vec3,
    arc: Vec3,
    swing: f32,
    center: Vec3,
    cropped: bool,
    seat: Vec3,
    nape: f32,
}

impl Lock {
    fn new(fit: Fit, row: usize, root: Vec3, end: Vec3) -> Self {
        let a = (row as u32 + 3).wrapping_mul(0x9E3779B9);
        let curl = (a >> 16) as f32 / 32767.5 - 1.;
        let tone = ((a ^ (a >> 13)).wrapping_mul(0x85EBCA6B) >> 16) as f32 / 32767.5 - 1.;
        let fine = a % 13 == 2;
        let center = Vec3::new(0., fit.eye.y, fit.eye.z);
        let p = end * 1000. - center;
        let front = window(p.y, -48., -12., 36., 84.)
            * smooth(p.z, -18., 9.)
            * (1. - smooth(p.x.abs(), 55., 78.));
        // Reverse the part on the shorter bob. Sweep the crop up from
        // the temples, then taper the nape above the collar.
        let long = fit.closed > -2.5;
        let direction = if fit.count == 11752 { -1. } else { 1. };
        let x = p.x * direction;
        let part = if long { -18. } else { -27. };
        let across = smooth(x, part - 14., part + 7.);
        let side = direction * (across * 2. - 1.);
        let crest = falloff((x - part) / 25., 0.);
        let length = if long { 0.021 } else { 0.018 };
        let sweep = length * side * (1.14 - 0.52 * smooth(x.abs(), 34., 59.) + 0.19 * tone);
        let edge =
            21. + 16. * crest + 5. * curl - 17. * smooth((p.x + sweep * 1000.).abs(), 42., 68.);
        let lift = (edge - p.y).max(0.) + if long { 6. } else { 5. };
        let mut fringe = front
            * Vec3::new(
                sweep,
                0.001 * lift,
                -0.004 - 0.006 * smooth(x.abs(), 26., 59.),
            );
        let mut arc = front * Vec3::new(-0.006 * side, 0.008 + 0.004 * tone, 0.010 + 0.003 * curl);
        let temple =
            smooth(p.x.abs(), 41., 76.) * smooth(p.z, -107., -37.) * (1. - smooth(p.y, 16., 68.));
        if !long {
            let trim = 1. - smooth(p.y, -89., -36.);
            let nape = (1. - smooth(p.z, -100., -47.)) * trim;
            let sideburn = temple * (1. - smooth(p.y, 0., 34.));
            let lift = (15. + 0.66 * p.z - p.y + 4. * tone).clamp(0., 24.);
            fringe += 0.001
                * Vec3::new(
                    -p.x.signum() * (3.5 * sideburn + 5. * nape),
                    (lift + 6.) * temple + (23. + 5. * tone) * nape,
                    -(21. + 6. * curl) * temple + 11. * nape,
                );
            arc += temple * Vec3::new(0.002 * p.x.signum(), 0.004, -0.008);
        } else {
            // Pull just one side behind the ear. Leave a few fine strands
            // forward so that the profile still changes as the head turns.
            let tuck = temple * smooth(-x, 18., 62.) * if fine { 0.28 } else { 1. };
            fringe += tuck * Vec3::new(-0.008 * p.x.signum(), 0.024 + tone * 0.005, -0.038);
            arc += tuck * Vec3::new(0.007 * p.x.signum(), 0.006, -0.009);
        }
        let swing = (0.40 + 0.60 * smooth(root.distance(end), 0.052, 0.210)) * (0.92 + 0.08 * tone);
        // A crop exposes roots left below the ear or inside the neck by
        // the longer source cut. Re-seat these short locks together, once in
        // bind space. Their roots remain fixed during head turns and nods.
        let r = root * 1000. - center;
        let low = if long {
            0.
        } else {
            smooth(r.x.abs(), 56., 69.) * smooth(r.z, -75., -46.) * (1. - smooth(r.y, -5., 9.))
        };
        let nape = if long {
            0.
        } else {
            (1. - smooth(r.x.abs(), 30., 49.))
                * (1. - smooth(r.y, -43., -22.))
                * smooth(r.z, -102., -75.)
        };
        let seat = low * Vec3::new(-0.0035 * r.x.signum(), 0.022, -0.021)
            + nape * Vec3::new(0., 0., -0.03835);
        Self {
            seat,
            nape,
            curl,
            tone,
            fine,
            fringe,
            arc,
            swing,
            center,
            cropped: !long,
        }
    }

    fn bend(&self, center: Vec3, axis: Vec3, v: f32) -> (Vec3, f32, f32) {
        let p = center * 1000. - self.center;
        let tip = smooth(v, 0.38, 1.);
        let loose = if self.fine { smooth(v, 0., 0.58) } else { 0. };
        let taper = if self.cropped {
            smooth(v, 0.22, 0.96)
        } else {
            tip
        };
        let width = (1. - taper * (0.852 + 0.070 * self.tone)) * (1. - 0.70 * loose);
        let bow = 4. * v * (1. - v);
        let mut d = self.fringe * smooth(v, 0., 1.)
            + self.arc * bow
            + axis * (self.curl * (0.28 * tip + bow * (0.15 + 0.48 * loose)))
            + Vec3::Y * (0.004 * self.tone * tip + 0.005 * loose * bow);
        // Flare the long locks above the cheek, then turn ends towards the
        // collar. Attenuate the adjustment at the scalp and over the ear.
        let flank = if self.cropped {
            0.
        } else {
            window(p.x.abs(), 46., 66., 107., 153.)
                * window(p.y, -224., -156., -16., 52.)
                * smooth(p.z, -114., -42.)
                * smooth(v, 0., 0.34)
        };
        let wave = (0.043 * p.y + 0.027 * p.z + self.tone * 0.51).sin();
        d.x += flank * p.x.signum() * (0.006 + 0.006 * wave - 0.004 * tip);
        d.z += flank * (0.010 - 0.007 * wave + 0.007 * self.curl * tip);
        if !self.cropped {
            // The first long segment passes the eye well before its tip
            // reaches the collar. Comb that segment around the temple too.
            // The shorter locks still establish the asymmetric part.
            let q = p + d * 1000.;
            let brush = window(q.x.abs(), 41., 59., 118., 152.)
                * window(q.y, -189., -86., 3., 51.)
                * smooth(q.z, -112., -5.)
                * smooth(v, 0., 0.182);
            d.z -= 0.001
                * brush
                * (34. + self.curl * 3.5 + 0.26 * (q.z + 44.).max(0.))
                * (1. - 0.27 * loose);
            d.x += 0.001 * q.x.signum() * brush * (3. + self.tone);
            // Tame isolated raised cards at the parting without pressing
            // the whole hairstyle onto the skull or moving a single root.
            let crown = 128. - 0.005 * q.x * q.x - 0.0037 * (q.z + 87.).powi(2);
            let lift = (q.y - crown).clamp(0., 16.) * smooth(q.y, 93., 120.);
            d.y -= 0.00089 * lift * smooth(v, 0., 0.105);
        }
        // Keep the trailing sections outside the nape. Use one displacement
        // for the three points of a section, preserving the strip width.
        let q = p + d * 1000.;
        if q.y < -49. && q.z < -37. {
            let axis = Vec3::new(q.x, 0., q.z + if self.cropped { 105. } else { 96. });
            let base = if self.cropped { 71. } else { 65. };
            let radius = base + 24. * smooth(-q.y, 107., 176.);
            let shell = smooth(-q.y, 49., 97.) * smooth(v, 0., 0.45);
            let push = (radius - axis.length()).clamp(0., 37.) * shell;
            d += 0.001 * push * axis.normalize_or(Vec3::NEG_Z);
        }
        // Each lock starts at a different point on the crown. A steep
        // root gradient paints the exposed first row as a dark rectangle.
        // Keep the base tint close across neighbours and distribute the
        // remaining variation along each shaft, towards the free end.
        let shade = (0.927 + 0.078 * self.tone)
            * (0.942 + 0.098 * smooth(v, 0., 0.61) - 0.033 * tip + 0.14 * loose);
        d += self.seat + self.nape * v * Vec3::new(0., 0.008, -0.02065);
        (d, width, shade)
    }

    fn motion(&self, position: Vec3, normal: Vec3, v: f32) -> [MorphAttributes; 2] {
        let axis =
            (position - (self.center + Vec3::new(0., 12., -86.)) * 0.001).clamp_length_max(0.115);
        let free = smooth(v, 0.09, 1.) * self.swing * LIMIT;
        [Vec3::X, Vec3::Y].map(|a| MorphAttributes {
            position: a.cross(axis) * free,
            normal: a.cross(normal) * free,
            ..Default::default()
        })
    }
}

const MAX_ROWS: usize = 16;
#[derive(Default, Clone, Copy)]
struct Section {
    // Working in millimetres in the head frame keeps the neckline in
    // the same place on both source cuts. Span retains metres.
    at: Vec3,
    span: Vec3,
    width: f32,
    shade: f32,
}

impl Lock {
    /// Preserve the hairline, part and tip. Close to the crown very
    /// short cards are wider than one segment is long. A change in their
    /// span reads as a square chip against the adjoining locks.
    fn comb_fringe(cut: &mut [Section]) -> bool {
        if cut.len() < 3 || cut[0].at.y < -8. {
            return false;
        }
        let last = cut.len() - 1;
        let radial = |p: Vec3| Vec3::new(p.x * 1.32, p.y - 12., p.z + 91.).normalize_or(Vec3::Y);
        let mut path = [Vec3::ZERO; MAX_ROWS];
        for _ in 0..2 {
            for (p, section) in path.iter_mut().zip(cut.iter()) {
                *p = section.at;
            }
            for j in 1..last {
                let n = radial(path[j]);
                let delta = (path[j - 1].midpoint(path[j + 1]) - path[j]).clamp_length_max(4.);
                // Round a kink without pulling the strand under the scalp.
                cut[j].at += 0.58 * (delta - n * delta.dot(n).min(0.) * 0.88);
            }
        }
        for j in 1..=last {
            let s = cut[j].span;
            let axis = (cut[(j + 1).min(last)].at - cut[j - 1].at).normalize_or_zero();
            let align = |v: Vec3| v - axis * axis.dot(v);
            let prev = cut[j - 1].span.normalize_or(Vec3::X);
            let sign = |v: Vec3| if prev.dot(v) < 0. { -v } else { v };
            let strip = sign(align(s).normalize_or(prev));
            let guide = sign(radial(cut[j].at).cross(axis).normalize_or(strip));
            let flow = 0.35 * strip + 0.38 * guide + 0.27 * align(prev);
            cut[j].span = flow.normalize_or(strip) * s.length();
        }
        true
    }

    // The crop has a gap above the ear and a few locks which start
    // below the earlobe. Reuse those strips at the hairline. Work in
    // the same head frame as the fringe so the fold follows the turn.
    // Returns true only for strips which also need a new root span.
    fn crop_edges(&self, rows: &[f32], cut: &mut [Section]) -> bool {
        let Vec3 { x, y, z } = cut[0].at;
        let tone = self.tone;
        let curl = self.curl;
        if y < -34. && (x.abs() > 40. || z > -128.) {
            // Ear to occiput. Fit the root against an elliptical section,
            // then bow the fibre away from the skull as it falls.
            let side = x.signum();
            let offset = (curl + 1.) * 0.5;
            for (&v, s) in rows.iter().zip(cut) {
                let h = 25. + tone * 9. + 6. * offset - v * (87. + 14. * offset + tone * 4.);
                let back =
                    -104. - 42. * offset - 8. * smooth(v, 0., 0.83) + 8. * v * (1. - v) * tone;
                let r = 77. - 0.188 * (-h).clamp(0., 69.);
                let dz = (back + 90.) * 0.802;
                let lateral = side * (r * r - dz * dz).max(190.).sqrt();
                let normal = Vec3::new(lateral, 0., 0.802 * dz).normalize();
                let lift = 1. + 36. * v * (1. - v) + v * (10. + 3. * tone);
                s.at = Vec3::new(lateral, h, back) + normal * lift;
                s.span = Vec3::new(-normal.z, 0., normal.x) * side * 0.023;
                s.width = (1. + 0.14 * tone) * (1. - 0.925 * smooth(v, 0.42, 1.));
            }
            return true;
        }
        if y < 22. && z <= -143. && x.abs() <= 56. {
            // Round the back into the nape. Stagger the ends clear of
            // the neck fold and keep a little of each original parting.
            let depth = |x: f32, y: f32| {
                let nape = 1. - smooth(y, -65., 11.);
                190. - 28. * nape - (0.009 + 0.003 * nape) * x * x
            };
            let start = y + 10. * smooth(-y, 41., 83.);
            let length = 43. + 15. * (1. - smooth(y, -60., 16.));
            let tip = (y - 30.)
                .min((y - length).max(-85.) + 5. * curl)
                .max(-97. + 5. * curl);
            for (&v, s) in rows.iter().zip(cut) {
                let wave = 4. * v * (1. - v);
                let axis = x + (0.11 * x + curl * 6.) * v + 4.5 * wave * tone;
                let h = start + v * (tip - start);
                let back = -depth(axis, h) + (z + depth(x, y)) * (1. - smooth(v, 0., 0.55));
                let normal = Vec3::new(axis * 0.024, 0., -1.).normalize();
                s.at = Vec3::new(axis, h, back) + normal * (7. * wave + 5. * v);
                s.span = Vec3::new(-normal.z, 0., normal.x) * 0.025;
                s.width = (1. + 0.18 * tone) * (1. - 0.90 * smooth(v, 0.48, 1.));
            }
            return true;
        }
        // Shorter forward layers turn back above the ear. Keep their
        // original roots and don't disturb the parting or outer brow.
        for (&v, s) in rows.iter().zip(cut).skip(1) {
            let Vec3 { x, y, z } = s.at;
            let edge = 87. + (y * 0.30).clamp(-3., 16.) + tone * 2.8;
            let narrow =
                0.945 * smooth(v, 0., 0.83) * (x.abs() - edge).max(0.) * smooth(-z, 33., 76.);
            let comb = 9.
                * smooth(x.abs(), 63., 90.)
                * smooth(-z, 65., 102.)
                * (1. - smooth(y, 4., 50.))
                * smooth(v, 0.03, 0.82);
            s.at -= Vec3::new(x.signum() * narrow, 0.33 * narrow, 0.32 * narrow + comb);
        }
        false
    }

    // Break the outline with individual narrow locks on the outer layer.
    // Use existing strips and joint weights. Keep the part seated and the
    // region around the eyes clear, even on the side facing the lens.
    fn loosen(&self, rows: &[f32], cut: &mut [Section]) {
        let tip = cut[rows.len() - 1].at;
        if !self.fine && self.curl < 0.84 {
            return;
        }
        let near_face = smooth(tip.z, -26., 10.) * (1. - smooth(tip.x.abs(), 53., 82.));
        let drape = near_face * window(tip.y, 16., 29., 53., 78.);
        let bend = 0.5 + 0.5 * self.tone;
        // A sparse crop quickly resolves into isolated pixels if a narrow
        // strip is lifted as far off the crown as a full-length lock.
        let lift = if self.cropped { 0.67 } else { 1. };
        let taper = match (self.cropped, self.fine) {
            (true, true) => 0.42,
            (true, false) => 0.62,
            (false, true) => 0.61,
            (false, false) => 0.82,
        };
        let loose = if self.fine { 1. } else { 0.72 };
        for (&v, s) in rows.iter().zip(cut).skip(1) {
            let p = s.at;
            let shell = smooth(p.y, -124., 18.);
            let free = smooth(v, 0., 0.35);
            let crest = Vec3::new(p.x * 1.2, (p.y - 12.).max(-6.), p.z + 91.).normalize_or(Vec3::Y);
            let wave = 4. * v * (1. - v);
            let rise = (3.8 + 4.9 * bend) * wave + (2.6 + 2.5 * self.curl) * v;
            let curl = s.span.normalize_or_zero() * (v * 5.4 + self.curl * 1.86).sin() * 2.6;
            s.at += (crest * rise + curl) * (free * shell * loose * lift);
            // Leave short pieces by the temple, thinning as they come
            // forward. Their roots still overlap the body of the hair.
            let fall = drape * smooth(v, 0.28, 0.94) * loose;
            s.at.y -= (s.at.y - 18.).clamp(0., 11. + 6. * bend) * fall;
            s.at.z += 3.2 * fall;
            s.width *= 1. - free * (0.4 + 0.6 * shell) * taper;
            s.shade *= 1. + free * 0.065;
        }
    }

    // Root coordinates on the front of these four scalps fit a common
    // ellipsoid, in millimetres relative to the eyes. Lay the fringe along
    // its surface. Independent offsets on the same 25 mm wide locks create
    // crossing wedges when the head turns into the light.
    fn parting(&self, style: u8, part: f32, rows: &[f32], cut: &mut [Section]) -> f32 {
        let n = rows.len();
        if n < 3 {
            return 0.;
        }
        let root = cut[0].at;
        let tip = cut[n - 1].at;
        let (divide, crest, sweep, length) = match style {
            // Open wave, close sweep, centre part and a lifted crop.
            0 => (19., 7., 0.61, 0.),
            1 => (32., 3., 0.85, 19.),
            2 => (4., 6., 0.53, 7.),
            _ => (26., 11., 0.78, 28.),
        };
        if !self.cropped && tip.y < -65. {
            // A higher bob should still follow the jaw. Recede toward
            // the ear, with the same fixed root and an unbroken curve.
            for (&v, s) in rows.iter().zip(cut).skip(1) {
                let end = smooth(-s.at.y, 37., 163.) * smooth(v, 0.12, 0.87);
                let side = smooth(s.at.x.abs(), 41., 79.) * smooth(s.at.z, -127., -43.);
                s.at.y += length * end * (0.73 + 0.27 * side);
                s.at.z -= length * 0.52 * end * side;
            }
            return 0.;
        }
        let weight = smooth(root.y, 35., 58.)
            * smooth(root.z, -61., -20.)
            * (1. - smooth(root.x.abs(), 49., 72.))
            * smooth(tip.y, -48., -8.)
            * smooth(tip.z, -63., -20.);
        if weight <= 0. {
            return 0.;
        }
        let center = Vec3::new(0., 20., -75.);
        let radii = Vec3::new(93., 109., 108.);
        let p = (root - center) / radii;
        let azimuth = p.x.atan2(p.z);
        let latitude = p.y.atan2(p.x.hypot(p.z));
        let x = root.x * part + divide;
        let side = if x >= 0. { part } else { -part };
        let wave = (root.y * 0.148 + root.x * 0.031).sin();
        let swing = sweep
            * (0.97 + wave * 0.085 + self.tone * 0.092)
            * (1. - 0.38 * smooth(root.x.abs(), 33., 65.));
        let under = smooth((azimuth + side * swing).abs(), 0.52, 1.26);
        let open = 1. - smooth(x.abs(), 0., 47.);
        let line = 0.059 + 0.19 * open + 0.006 * length + 0.056 * self.curl - 0.28 * under;
        let drop = (latitude - line).clamp(0.06, 0.62 + 0.09 * wave);
        for (&v, s) in rows.iter().zip(cut.iter_mut()).skip(1) {
            let bow = 4. * v * (1. - v);
            let (sa, ca) = (azimuth + side * swing * (v + 0.047 * bow)).sin_cos();
            let (sb, cb) = (latitude - drop * v + 0.068 * bow).sin_cos();
            let normal = Vec3::new(sa * cb, sb, ca * cb);
            let loft = (crest + 1.8 * wave + self.tone) * bow + 1.7 * self.curl * v;
            let radius = p.length() + (1. - p.length()) * smooth(v, 0., 0.66);
            let guide = center + normal * (radii * radius + Vec3::splat(loft));
            s.at = s.at.lerp(guide, weight);
            s.width *= 1. - weight * (0.36 + 0.24 * v) * smooth(v, 0., 0.38);
        }
        // Bring the across-strip axis onto the new flow. Preserve its
        // sign even at a glancing angle so the outer columns cannot swap.
        for j in 1..n {
            let tangent = (cut[(j + 1).min(n - 1)].at - cut[j - 1].at).normalize_or_zero();
            let prev = cut[j - 1].span;
            let toward = ((cut[j].at - center) / (radii * radii))
                .cross(tangent)
                .normalize_or_zero();
            let edge = cut[j].span;
            let aligned = toward * edge.length().copysign(toward.dot(prev));
            let next = edge.lerp(aligned, weight);
            cut[j].span = next.normalize_or(prev.normalize_or(Vec3::X))
                * edge.length().copysign(next.dot(prev));
        }
        weight
    }

    /// Resample a long card along the original lock above the collar.
    /// Moving only its tip leaves the bend at the shoulder in the middle
    /// of the cut, giving an angular spur where the head turns.
    fn comb(&self, part: f32, rows: &[f32], cut: &mut [Section; MAX_ROWS]) -> bool {
        let last = rows.len() - 1;
        let root = cut[0].at;
        let tip = cut[last].at;
        if self.cropped || tip.y > -94. || root.y - tip.y < 62. {
            return Self::comb_fringe(&mut cut[..=last]);
        }
        let nape = (1. - smooth(root.x.abs(), 36., 63.))
            * (1. - smooth(root.y, -32., 0.))
            * smooth(root.z, -147., -78.);
        let loose = smooth(part * root.x, 44., 70.) * smooth(root.z, -72., -27.);
        let collar = -(147.
            + loose * 18.
            + self.tone * 7.
            + self.curl * 3.
            + smooth(-root.z, 80., 165.) * 6.);
        let mut end = last as f32;
        for (j, pair) in cut[..=last].windows(2).enumerate() {
            let (a, b) = (pair[0].at.y, pair[1].at.y);
            if b < collar && a >= collar {
                end = j as f32 + (a - collar) / (a - b);
                break;
            }
        }
        let mut path = *cut;
        for j in 1..=last {
            if path[j].span.dot(path[j - 1].span) < 0. {
                path[j].span *= -1.;
            }
        }
        for _ in 0..2 {
            let prev = path;
            for j in 1..last {
                let middle = (prev[j - 1].at + prev[j + 1].at) * 0.5;
                path[j].at = prev[j].at.lerp(middle, 0.61);
            }
        }
        for (i, &v) in rows.iter().enumerate() {
            let sample = end * v;
            let j = (sample as usize).min(last - 1);
            let t = (sample - j as f32).min(1.);
            let (a, b) = (path[j], path[j + 1]);
            let mut q = a.at.lerp(b.at, t);
            let z = q.z;
            q.z -= nape * (140. + z - 4. * self.tone).max(0.) * (1. - smooth(-q.y, 105., 155.));
            let side = loose * smooth(v, 0., 0.26) * smooth(-q.y, -20., 26.);
            q.x += part
                * side
                * (84. + self.tone * 5. + (q.y * 0.037).sin() * 3.
                    - 8. * smooth(-q.y, 56., 140.)
                    - q.x.abs());
            q.z += side
                * (-37. + self.tone * 6. - 0.14 * (q.y + 46.) - 10. * smooth(-q.y, 120., 170.) - z);
            if v > 0. && q.y < -38. && q.z < -44. {
                let radial = Vec3::new(q.x, 0., q.z + 98.);
                let radius = 71. + 19. * smooth(-q.y, 110., 155.);
                let push = (radius - radial.length()).clamp(0., 32.) * smooth(-q.y, 38., 90.);
                q += radial.normalize_or(Vec3::NEG_Z) * push;
            }
            // Turn the free ends under the cheek. Keep the nape support
            // and the root fixed. Vary the bend less than the loose fibres.
            let curve =
                smooth(-q.y, 46., 162.) * smooth(v, 0., 0.31) * smooth(q.x.abs(), 69., 104.);
            let turn = 8. + 6. * smooth(q.z, -113., -46.) + 3. * self.tone;
            q.x -= q.x.signum() * curve * turn;
            q.z += curve * (10. + 3. * self.curl);
            cut[i].at = q;
            cut[i].span = a.span.lerp(b.span, t);
        }
        // Project each cross-section onto the new tangent plane. A
        // change of sign between two rows would fold the strip in half.
        for i in 1..=last {
            let tangent = (cut[(i + 1).min(last)].at - cut[i - 1].at).normalize_or_zero();
            let span = cut[i].span;
            let across = span - tangent * span.dot(tangent);
            let dir = across.normalize_or(cut[i - 1].span.normalize_or(Vec3::X));
            cut[i].span = dir * span.length().copysign(dir.dot(cut[i - 1].span));
        }
        true
    }
}

pub(super) fn dress(fit: Fit, mesh: &mut Mesh, style: u8) -> bool {
    let Some(uv) = rows(mesh) else { return false };
    let rows: Vec<_> = uv.chunks_exact(3).map(|r| r[0][1]).collect();
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return false;
    };
    if normals.len() != rows.len() * 3 {
        return false;
    }
    let mut normals = normals.clone();
    let Some(VertexAttributeValues::Float32x3(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    let n = points.len();
    if n != rows.len() * 3 {
        return false;
    }
    let mut colors = Vec::with_capacity(n);
    let mut movement = vec![MorphAttributes::default(); n * 2];
    let mut i = 0;
    while i < rows.len() {
        let start = i;
        while rows[i] < 1. {
            i += 1;
        }
        let strand = Lock::new(
            fit,
            start,
            Vec3::from_array(points[start * 3 + 1]),
            Vec3::from_array(points[i * 3 + 1]),
        );
        let mut cut = [Section::default(); MAX_ROWS];
        for (j, s) in (start..=i).zip(&mut cut) {
            let first = j * 3;
            let span = Vec3::from_array(points[first + 2]) - Vec3::from_array(points[first]);
            let p = Vec3::from_array(points[first + 1]);
            let (offset, width, shade) = strand.bend(p, span, rows[j]);
            let at = (p + if j == start { strand.seat } else { offset }) * 1000. - strand.center;
            *s = Section {
                at,
                span,
                width,
                shade,
            };
        }
        let part = if fit.count == 11752 { -1. } else { 1. };
        let reshaped = strand.comb(part, &rows[start..=i], &mut cut);
        let fringe = strand.parting(style, part, &rows[start..=i], &mut cut);
        strand.loosen(&rows[start..=i], &mut cut);
        let reseated = fit.count == 11791 && strand.crop_edges(&rows[start..=i], &mut cut);
        for j in start..=i {
            let first = j * 3;
            let Section {
                at,
                span: axis,
                width,
                shade,
            } = cut[j - start];
            let center = Vec3::from_array(points[first + 1]);
            let new_center = (at + strand.center) * 0.001;
            for k in first..first + 3 {
                let p = Vec3::from_array(points[k]);
                let q = if reseated || (reshaped && j != start) {
                    new_center + axis * ((k - first) as f32 - 1.) * (0.5 * width)
                } else if j == start && !reshaped {
                    p + strand.seat
                } else {
                    new_center + (p - center) * width
                };
                points[k] = q.to_array();
                // Smooth the normal field across neighbouring locks. Keep a
                // little of the card twist and a narrow highlight down each.
                let radial = q * 1000. - strand.center + Vec3::new(0., -15., 93.);
                let out = Vec3::new(radial.x, radial.y.max(-9.), radial.z).normalize_or(Vec3::Z);
                let mut raw = Vec3::from_array(normals[k]);
                if raw.dot(out) < 0. {
                    raw = -raw;
                }
                let across = (k - first) as f32 - 1.;
                let normal = (out.lerp(raw, 0.052) + axis.normalize_or_zero() * across * 0.034)
                    .normalize_or(out);
                normals[k] = normal.to_array();
                // The depth pass reads masked texture coverage but does
                // not multiply vertex alpha. Tint the roots in RGB only.
                let base = 1. - fringe * (1. - smooth(rows[j], 0., 0.29)) * 0.076;
                let value = shade * base * if k == first + 1 { 1.032 } else { 0.962 };
                colors.push([
                    value * (1. + 0.048 * strand.tone),
                    value,
                    value * (1. - 0.058 * strand.tone),
                    1.,
                ]);
                let [pitch, yaw] = strand.motion(q, normal, rows[j]);
                movement[k] = pitch;
                movement[n + k] = yaw;
            }
        }
        i += 1;
    }
    // Orient the ridge of each highlight with the lock. Project the
    // comb direction into the smoothed tangent plane, then round the
    // profile across the strip. This survives the normal prepass.
    for (j, &v) in rows.iter().enumerate() {
        let offset = 3 * j;
        let mid = |row: usize| Vec3::from_array(points[3 * row + 1]);
        let flow = mid(if v == 1. { j } else { j + 1 }) - mid(if v == 0. { j } else { j - 1 });
        let across = Vec3::from_array(points[offset + 2]) - Vec3::from_array(points[offset]);
        let center = Vec3::from_array(normals[offset + 1]);
        let right = flow.cross(center).normalize_or_zero();
        let right = if right.dot(across) < 0. {
            -right
        } else {
            right
        };
        for (side, xyz) in normals[offset..offset + 3].iter_mut().enumerate() {
            let raw = Vec3::from_array(*xyz);
            let tilt = 0.045 * (side as f32 - 1.);
            *xyz = (raw + right * tilt).normalize_or(raw).to_array();
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.set_morph_targets(movement);
    mesh.set_morph_target_names(vec!["NodLag".into(), "TurnLag".into()]);
    true
}

// A damped spring following a linearly turning head. Integrate the
// moving equilibrium analytically so a slower frame needs no substeps.
#[derive(Default)]
struct Swing {
    lag: Vec2,
    velocity: Vec2,
}

impl Swing {
    fn advance(&mut self, step: Vec2, dt: f32) -> Vec2 {
        const W: f32 = 21.;
        const R: f32 = 12.;
        let rate = step / dt;
        let rest = -rate * (2. * R / (W * W));
        let x = self.lag - rest;
        let v = self.velocity - rate;
        let freq = (W * W - R * R).sqrt();
        let (s, c) = (dt * freq).sin_cos();
        let fade = (-R * dt).exp();
        self.lag = rest + fade * (x * c + (v + R * x) * (s / freq));
        self.velocity = rate + fade * (v * c - (R * v + W * W * x) * (s / freq));
        self.lag.clamp_length_max(LIMIT) / LIMIT
    }
}

#[derive(Component)]
pub(in super::super) struct Hair {
    head: Entity,
    bind: Quat,
    last: Option<(u64, Quat)>,
    swing: Swing,
}

impl Hair {
    pub(in super::super) fn new(
        joints: &[Entity],
        inverse: &[Mat4],
    ) -> Option<(Self, MeshMorphWeights)> {
        let bind = inverse.get(HEAD)?.to_scale_rotation_translation().1;
        if !bind.is_finite() {
            return None;
        }
        Some((
            Self {
                head: *joints.get(HEAD)?,
                bind,
                last: None,
                swing: Swing::default(),
            },
            MeshMorphWeights::Value {
                weights: vec![0.; 2],
            },
        ))
    }

    fn update(&mut self, pose: Option<(u64, Quat)>, dt: f32) -> Vec2 {
        let previous = std::mem::replace(&mut self.last, pose);
        if let (Some((a, last)), Some((b, current))) = (previous, pose)
            && a == b
            && (0.0001..=0.14).contains(&dt)
        {
            let q = last.inverse() * current;
            // Opposite quaternion signs represent the same head pose.
            let delta = if q.w < 0. { -q } else { q }.to_scaled_axis();
            if delta.length_squared() < 0.48 * 0.48 {
                return self.swing.advance(delta.truncate(), dt);
            }
        }
        self.swing = Swing::default();
        Vec2::ZERO
    }
}

/// Sample the final head including the turn, spine, gaze and animation.
/// Never carry velocity between saves or across an abrupt camera switch.
pub(in super::super) fn follow(
    time: Res<Time>,
    exp: Option<Res<Expedition>>,
    heads: Query<(&GlobalTransform, &Name)>,
    mut locks: Query<(&mut Hair, &mut MeshMorphWeights)>,
) {
    let epoch = exp
        .as_deref()
        .filter(|e| e.is_archviz())
        .map(|e| e.view_restore_epoch);
    for (mut hair, mut blend) in &mut locks {
        let pose = epoch.and_then(|epoch| {
            let (tf, name) = heads.get(hair.head).ok()?;
            (name.as_str() == "Head").then(|| (epoch, tf.rotation() * hair.bind))
        });
        if pose.is_none() && hair.last.is_none() {
            continue;
        }
        let next = hair.update(pose, time.delta_secs()).to_array();
        if matches!(&*blend,MeshMorphWeights::Value{weights} if weights.len()==2 && weights.as_slice()!=next)
            && let MeshMorphWeights::Value { weights } = &mut *blend
        {
            weights.copy_from_slice(&next);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn same_turn_same_lag_at_mixed_frame_times_then_settle() {
        let mut a = Swing::default();
        let mut b = Swing::default();
        let speed = Vec2::new(0.29, -1.22);
        let lag = a.advance(speed * 0.12, 0.12);
        for dt in [0.01, 0.06, 0.025, 0.025] {
            b.advance(speed * dt, dt);
        }
        assert!((0.21..0.68).contains(&lag.y) && lag.x < 0.);
        assert!(a.lag.distance(b.lag) < 0.00001 && a.velocity.distance(b.velocity) < 0.00001);
        for _ in 0..24 {
            a.advance(Vec2::ZERO, 1. / 24.);
        }
        assert!(a.lag.length() < 0.00001);
    }
    #[test]
    fn sudden_jump_and_reload_drop_secondary_motion() {
        let mut hair = Hair {
            head: Entity::PLACEHOLDER,
            bind: Quat::IDENTITY,
            last: None,
            swing: Swing::default(),
        };
        let sample =
            |h: &mut Hair, epoch, t| h.update(Some((epoch, Quat::from_rotation_y(t))), 1. / 24.);
        assert_eq!(sample(&mut hair, 4, 0.), Vec2::ZERO);
        assert!(sample(&mut hair, 4, 0.23).y < -0.5);
        assert_eq!(sample(&mut hair, 5, 0.22), Vec2::ZERO);
        assert_eq!(sample(&mut hair, 5, -1.22), Vec2::ZERO);
        assert_eq!(hair.update(None, 0.), Vec2::ZERO);
    }
    #[test]
    fn scalp_seams_stay_quieter_than_the_fibres() {
        let fit = super::super::fit("cc0_portrait_elena_HairCards").unwrap();
        let part = Vec3::new(0., 1.703, -0.041);
        let tip = Vec3::new(0.042, 1.652, 0.039);
        for start in (0..8400).step_by(10) {
            let lock = Lock::new(fit, start, part, tip);
            let shade = |v| lock.bend(part.lerp(tip, v), Vec3::X * 0.02, v).2;
            assert!((0.79..1.01).contains(&shade(0.)));
            if !lock.fine {
                assert!(shade(0.5) - shade(0.) < 0.11);
            }
        }
    }

    #[test]
    fn crop_clears_the_eye_and_falls_behind_the_ear() {
        let fit =
            super::super::fit("cc0_portrait_julien").expect("test hairstyle has a portrait fit");
        let origin = Vec3::new(0., fit.eye.y, fit.eye.z) * 0.001;
        let root = origin + Vec3::new(0.054, 0.062, -0.020);
        for j in [0, 7, 21, 35, 49, 3430] {
            let pose = |v| {
                let p = origin + v;
                let lock = Lock::new(fit, j, root, p);
                assert_eq!(lock.bend(root, Vec3::X * 0.015, 0.).0, Vec3::ZERO);
                v + lock.bend(p, Vec3::X * 0.015, 1.).0
            };
            assert!(pose(Vec3::new(0.030, -0.002, 0.024)).y > 0.012);
            let side = pose(Vec3::new(0.083, -0.027, -0.019));
            assert!(side.z < -0.032 && side.y > -0.014);
            let back = pose(Vec3::new(0.033, -0.136, -0.153));
            assert!(back.y > -0.123 && back.z < -0.153);
            assert!(Vec2::new(back.x, back.z + 0.105).length() > 0.070);
        }
    }

    #[test]
    fn cropped_side_locks_follow_the_ear_and_taper_at_the_neck() {
        let fit = super::super::fit("cc0_portrait_julien").unwrap();
        let center = Vec3::new(0., fit.eye.y, fit.eye.z);
        let rows = std::array::from_fn::<_, 7, _>(|i| i as f32 / 6.);
        for (root, edge) in [
            (Vec3::new(72., -47., -112.), true),
            (Vec3::new(-75., -46., -107.), true),
            (Vec3::new(28., -44., -170.), false),
            (Vec3::new(-39., -82., -156.), false),
        ] {
            for i in [7, 21, 1757, 3906, 4900] {
                let at = (center + root) * 0.001;
                let lock = Lock::new(fit, i, at, at - Vec3::Y * 0.06);
                let mut cut = [Section::default(); 7];
                cut[0].at = root;
                assert!(lock.crop_edges(&rows, &mut cut));
                if edge {
                    assert!(cut[0].at.y > 12.);
                    assert!(cut[6].at.z < -110.);
                    assert!(cut.iter().all(|s| s.at.x.signum() == root.x.signum()));
                }
                for (j, s) in cut.iter().enumerate() {
                    assert!(s.at.is_finite() && s.at.z < -96.);
                    assert!(s.at.y > -105. && s.width > 0.);
                    assert!((0.021..0.027).contains(&s.span.length()));
                    if j > 0 {
                        assert!(s.at.y < cut[j - 1].at.y);
                    }
                }
                assert!(cut[6].width < 0.13 * cut[0].width);
                let pose = (center + cut[0].at) * 0.001;
                assert!(
                    lock.motion(pose, Vec3::Z, 0.)
                        .iter()
                        .all(|m| m.position == Vec3::ZERO)
                );
            }
        }
    }

    #[test]
    fn cropped_strands_start_on_the_hairline_and_stay_out_of_the_neck() {
        for name in ["cc0_portrait_julien", "cc0_portrait_marcus"] {
            let fit = super::super::fit(name).expect("test hairstyle has a portrait fit");
            let center = Vec3::new(0., fit.eye.y, fit.eye.z) * 0.001;
            for side in [-1., 1.] {
                for (root, end, is_side) in [
                    (
                        Vec3::new(side * 78., -6., -42.),
                        Vec3::new(side * 86., -63., -53.),
                        true,
                    ),
                    (
                        Vec3::new(side * 15., -52., -71.),
                        Vec3::new(side * 62., -115., -86.),
                        false,
                    ),
                ] {
                    let anchor = center + root * 0.001;
                    let strand = Lock::new(fit, 77, anchor, center + end * 0.001);
                    let fixed = anchor + strand.seat;
                    let tip =
                        end + 1000. * strand.bend(center + end * 0.001, Vec3::Z * 0.016, 1.).0;
                    if is_side {
                        assert!(fixed.y > center.y + 0.01 && fixed.z < center.z - 0.058);
                        assert!(tip.y > -28. && tip.z < -75.);
                    } else {
                        assert!(fixed.z < center.z - 0.10 && tip.z < -120.);
                    }
                    assert!(
                        strand
                            .motion(fixed, Vec3::Z, 0.)
                            .iter()
                            .all(|m| m.position == Vec3::ZERO)
                    );
                }
            }
        }
    }

    #[test]
    fn long_side_locks_clear_both_eyes_and_keep_the_crown_attached() {
        for name in ["cc0_portrait_elena", "cc0_portrait_claire"] {
            let fit = super::super::fit(name).expect("test hairstyle has a portrait fit");
            let o = Vec3::new(0., fit.eye.y, fit.eye.z) * 0.001;
            for sign in [-1., 1.] {
                let root = o + Vec3::new(sign * 0.068, 0.027, -0.011);
                let tip = o + Vec3::new(sign * 0.116, -0.211, -0.101);
                let l = Lock::new(fit, 2000, root, tip);
                let a = Vec3::X * 0.021;
                assert_eq!(l.bend(root, a, 0.).0, Vec3::ZERO);
                let eye = o + Vec3::new(sign * 0.076, -0.002, -0.019);
                let p = eye + l.bend(eye, a, 1. / 9.).0;
                assert!(p.z < o.z - 0.029, "eye obscured by {p}");
            }
            let up = o + Vec3::new(-0.022, 0.137, -0.103);
            let crown = Lock::new(fit, 8160, up - Vec3::Y * 0.010, o - Vec3::Z * 0.20);
            let y = up.y + crown.bend(up, Vec3::X * 0.021, 1. / 9.).0.y;
            assert!((0.120..0.130).contains(&(y - o.y)));
        }
    }

    #[test]
    fn loose_fibres_stay_outside_the_brow_and_thin_towards_their_ends() {
        let fit = super::super::fit("cc0_portrait_elena").unwrap();
        let origin = Vec3::new(0., fit.eye.y, fit.eye.z) * 0.001;
        let rows = [0., 0.2, 0.4, 0.6, 0.8, 1.];
        for sign in [-1., 1.] {
            for start in (0..8400).step_by(10) {
                let root = Vec3::new(13. * sign, 102., 0.);
                let tip = Vec3::new(37. * sign, 27., 21.);
                let strand = Lock::new(fit, start, origin + root * 0.001, origin + tip * 0.001);
                let mut cut = rows.map(|v| Section {
                    at: root.lerp(tip, v),
                    span: Vec3::X * 0.018,
                    width: 1.,
                    shade: 1.,
                });
                strand.loosen(&rows, &mut cut);
                assert_eq!(cut[0].at, root);
                assert_eq!(cut[0].width, 1.);
                for (v, c) in rows.into_iter().zip(cut) {
                    assert!(c.at.y >= 18. && c.width > 0.);
                    assert!(c.at.distance(root.lerp(tip, v)) < 19.);
                }
                if strand.fine || strand.curl >= 0.84 {
                    assert!(cut[5].width <= 0.40);
                    assert!(cut[2].at.z > root.lerp(tip, 0.4).z);
                }
            }
        }
    }

    #[test]
    fn short_fringe_shares_a_tangent_without_moving_the_part_or_hairline() {
        let mut cut = [Section::default(); 6];
        for (i, q) in cut.iter_mut().enumerate() {
            let dir = if i % 2 == 0 { 1. } else { -1. };
            q.at = Vec3::new(17. + 5. * i as f32, 65. - 3. * i as f32, 14. + 2.1 * dir);
            q.span = dir * Vec3::Y * 0.019;
        }
        let start = cut;
        assert!(Lock::comb_fringe(&mut cut));
        assert_eq!(cut[0].at, start[0].at);
        assert_eq!(cut[0].span, start[0].span);
        assert_eq!(cut[5].at, start[5].at);
        for i in 1..5 {
            let d = cut[i + 1].at - cut[i - 1].at;
            assert!(d.dot(cut[i].span).abs() < 0.0001);
            assert!(cut[i].span.dot(cut[i - 1].span) > 0.);
            assert!((cut[i].span.length() - 0.019).abs() < 1e-6);
            let p = start[i].at;
            let normal = Vec3::new(1.32 * p.x, p.y - 12., p.z + 91.).normalize();
            assert!((cut[i].at - p).dot(normal) > -0.57);
        }
    }

    #[test]
    fn long_cards_clear_the_neckline_and_keep_consistent_edges() {
        // A nape lock with a deeply inset root followed by a shoulder kink.
        let source = [
            [-17., -42., -61.],
            [-34., -67., -78.],
            [-62., -96., -91.],
            [-67., -120., -98.],
            [-83., -160., -85.],
            [-79., -188., -103.],
            [-79., -217., -122.],
            [-86., -250., -119.],
            [-52., -287., -200.],
            [-58., -317., -206.],
        ];
        for (name, part) in [("cc0_portrait_elena", 1.), ("cc0_portrait_claire", -1.)] {
            let fit = super::super::fit(name).expect("test hairstyle has a portrait fit");
            let mut cut = [Section::default(); MAX_ROWS];
            let rows: [f32; 10] = std::array::from_fn(|i| i as f32 / 9.);
            for (j, [x, y, z]) in source.into_iter().enumerate() {
                cut[j].at = Vec3::new(x * part, y, z);
                cut[j].span = Vec3::Z * if j >= 2 { -0.022 } else { 0.022 };
            }
            let eye = Vec3::new(0., fit.eye.y, fit.eye.z);
            let lock = Lock::new(
                fit,
                340,
                (cut[0].at + eye) * 0.001,
                (cut[9].at + eye) * 0.001,
            );
            assert!(lock.comb(part, &rows, &mut cut));
            assert!(cut[0].at.z < -135. && cut[9].at.y > -170.);
            for pair in cut[..10].windows(2) {
                let [a, b] = [pair[0], pair[1]];
                assert!(a.at.distance(b.at) < 32. && b.at.y < a.at.y);
                assert!(a.span.dot(b.span) > 0.);
                assert!(b.at.x.abs() > 60. || b.at.z < -120.);
            }
        }
    }

    #[test]
    fn opposing_parts_keep_the_brow_clear_and_roots_fixed() {
        for name in ["cc0_portrait_elena", "cc0_portrait_claire"] {
            let fit = super::super::fit(name).expect("test hairstyle has a portrait fit");
            let origin = Vec3::new(0., fit.eye.y, fit.eye.z) * 0.001;
            let root = origin + Vec3::new(0., 0.052, 0.021);
            let tip = origin + Vec3::new(0., -0.009, 0.025);
            let strand = Lock::new(fit, 8, root, tip);
            assert_eq!(strand.bend(root, Vec3::X * 0.02, 0.).0, Vec3::ZERO);
            assert!(
                strand
                    .motion(root, Vec3::Z, 0.)
                    .iter()
                    .all(|m| m.position == Vec3::ZERO)
            );
            let p = tip + strand.bend(tip, Vec3::X * 0.02, 1.).0;
            assert!(p.y - origin.y > 0.017);
            assert_eq!(p.x < 0., name.contains("claire"));
            for m in strand.motion(p, Vec3::Z, 1.) {
                assert!(m.position.length() < 0.018);
            }
        }
    }
}
