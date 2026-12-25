//! Canonical CC0 v3 `LOD0` portrait facial expressions (`42`-channel native PCA/soma/ARKit FACS)
//! and archived portrait profile fitting helpers. Live shop & showcase actors run directly on
//! `Cc0ProceduralRig` (`cc0_human_v3_sculpt_lod0.glb` + `modular_wardrobe_v3_sculpt.glb`).
#![allow(dead_code)]
use super::{
    ActorArchetype, Cc0Lod0MorphTarget, LivingResidentActorRoot, PlayerCastActorRoot, SimCastActor,
};
use crate::{
    Expedition,
    shop_encounter::{GRIP_RELAXED, smooth, window},
};
use bevy::{
    mesh::{
        VertexAttributeValues,
        morph::{MeshMorphWeights, MorphAttributes},
    },
    prelude::*,
};
use std::collections::HashMap;

#[path = "portrait_boot.rs"]
pub(super) mod boot;
#[path = "coat_buttons.rs"]
mod buttons;
#[path = "coat_cloth.rs"]
mod fabric;
#[path = "portrait_filter.rs"]
mod filter;
#[path = "portrait_fingers.rs"]
mod fingers;
#[path = "coat_front.rs"]
mod front;
#[path = "portrait_hair.rs"]
pub(super) mod hair;
#[path = "portrait_lids.rs"]
mod lids;
#[path = "portrait_scalp.rs"]
mod scalp;
#[path = "portrait_skin.rs"]
mod skin;
#[path = "portrait_source.rs"]
mod source;

use fabric::Cut;

// Use the same person-specific pigment at the roots and along the locks.
// Indirect fill separates very dark hair from unlit material.
pub(super) fn hair_tone(hair: LinearRgba) -> Color {
    let fill = (0.09 - hair.red).clamp(0., 0.082) * 0.43;
    Color::linear_rgb(
        hair.red + 0.015 + fill,
        hair.green + 0.014 + fill * 0.90,
        hair.blue + 0.014 + fill * 0.84,
    )
}

#[derive(Clone, Copy)]
struct Fit {
    eye: Vec3,
    mouth_down: f32,
    closed: f32,
    count: usize,
}

fn fit(name: &str) -> Option<Fit> {
    // mm, calibrated facial proportions for canonical portrait profile tests.
    let (x, y, z, mouth_down, closed, count) = if name.starts_with("cc0_portrait_claire") {
        (30.06, 1555.85, 24.54, 64.0, -2.05, 11752)
    } else if name.starts_with("cc0_portrait_elena") || name.starts_with("CC0HumanLOD0") {
        (30.68, 1593.17, 24.95, 64.8, -2.12, 11842)
    } else if name.starts_with("cc0_portrait_julien") {
        (31.52, 1697.64, 4.59, 73.6, -2.90, 11791)
    } else if name.starts_with("cc0_portrait_marcus") {
        (31.46, 1716.50, 1.35, 73.8, -2.90, 11783)
    } else {
        return None;
    };
    Some(Fit {
        eye: Vec3::new(x, y, z),
        mouth_down,
        closed,
        count,
    })
}

// Use the same saved record for the hair, clothing and face.
#[derive(Clone, Copy)]
pub(super) struct Look {
    iris: u8,
    hair: u8,
    outfit: fabric::Outfit,
    resident: bool,
}

impl Look {
    pub(super) fn new(dna: &sandbox_world::resident_dna::ResidentDNA, resident: bool) -> Self {
        Self {
            iris: dna.eye_hair_color[0] / 64,
            hair: (dna.hair_style_id / 3 % 4) as u8,
            outfit: if resident {
                fabric::Outfit::resident(dna)
            } else {
                fabric::Outfit::default()
            },
            resident,
        }
    }
}

#[derive(Default, Resource)]
pub(super) struct PortraitCache {
    geometry: HashMap<(AssetId<Mesh>, u8), Handle<Mesh>>,
    filtered: HashMap<AssetId<Image>, Handle<Image>>,
    skin_orm: HashMap<AssetId<Image>, Handle<Image>>,
    cloth: Option<fabric::Cloth>,
    roots: Option<Handle<Image>>,
}

#[derive(Component)]
pub(super) struct Face {
    actor: Entity,
    neutral: [f32; 3],
}

impl Face {
    pub(super) fn new(actor: Entity, dna: sandbox_world::resident_dna::ResidentDNA) -> Self {
        // Project the saved facial axes onto three fitted HM08 deformations.
        // Keep expression weights independent of the neutral proportions.
        let value = |i: usize| f32::from(dna.face_pca[i]) / 100.;
        let age = smooth(f32::from(dna.age_years), 29., 72.);
        let width = 0.93 * value(0) + 0.45 * value(4) - 0.17 * value(8);
        let profile = 0.84 * value(1) + 0.58 * value(7) - 0.29 * value(10);
        let cheek = 0.58 * value(2) + 0.62 * value(5) - 0.39 * value(6) + 0.2 - 0.83 * age;
        Self {
            actor,
            neutral: [width, profile, cheek].map(|v| v.clamp(-1., 1.)),
        }
    }

    pub(super) fn weights(&self, expression: [f32; 5]) -> [f32; CHANNELS] {
        let [a, b, c, d, e] = expression;
        let [jaw, nose, brow] = self.neutral;
        [a, b, c, d, e, jaw, nose, brow, 0., 0., 0.]
    }
}

fn falloff(x: f32, y: f32) -> f32 {
    (-(x * x + y * y)).exp()
}

#[derive(Default)]
struct Delta {
    rest: Vec3,
    blink: Vec3,
    smile: Vec3,
    demur: Vec3,
    open: Vec3,
    round: Vec3,
    neutral: [Vec3; 3],
    pigment: Vec3,
}

impl Fit {
    #[cfg(test)]
    fn shape(self, point: Vec3) -> Delta {
        self.fitted_shape(point, Vec2::ZERO)
    }

    fn fitted_shape(self, point: Vec3, uv: Vec2) -> Delta {
        // All falloffs are in millimetres, with bounds before the expensive math.
        let p = point * 1000.0;
        let x = p.x.abs();
        let sign = p.x.signum();
        let dx = x - self.eye.x;
        let y = p.y - self.eye.y;
        let z = p.z - self.eye.z;
        let mut out = Delta {
            pigment: Vec3::ONE,
            ..Default::default()
        };
        if x > 82.0 || !(-112.0..=56.0).contains(&y) || z < -19.0 {
            return out;
        }
        let front = smooth(z, -19.0, -3.5);
        let socket = front * falloff(dx / 22.0, (y - 0.8) / 12.5);
        let cheek = front * falloff((x - 38.0) / 23.0, (y + 24.0) / 20.0);
        let brow = front * falloff(dx / 20.0, (y - 17.0 + 0.010 * dx * dx) / 7.0);
        let lip_y = y + self.mouth_down;
        let lip = smooth(z, -6.0, 7.0) * falloff(x / 21.0, lip_y / 8.7);
        let corner = front * falloff((x - 23.0) / 16.6, (lip_y + 1.6) / 12.7);
        let jaw = front * falloff((x - 13.0) / 25.0, (lip_y + 13.0) / 19.0);
        let nose = smooth(z, 12., 22.) * falloff(x / 12.0, (y + 36.0) / 10.0);
        // Both edges have to meet past the outer corner of the iris. At
        // closure carry the skin below the rim over the *rotated* cornea.
        // A patch can show through the lower lid even with no seam gap,
        // especially looking down at the returning loaf.
        let lid = smooth(z, -7.5, -1.78)
            * (1. - smooth(dx.abs(), 14.18, 17.4))
            * (1. - smooth(y.abs(), 6.58, 15.5));
        let seam = self.closed + 0.031 * dx + 0.005 * dx * dx;
        let roll = smooth(z, -9.3, 0.4)
            * (1. - smooth(dx.abs(), 11.5, 17.4))
            * (1. - smooth(y.abs(), 8.5, 15.5));
        let mut advance = 1.07 + 0.44 * (1. - smooth(y, -5.5, -0.9)) + 0.42 * smooth(dx, 0.3, 6.);
        if self.closed < -2.5 {
            // The two deeper rims fall off faster towards the temple.
            advance += (1. - smooth(y, -4., -0.1)) * (0.21 + 0.56 * smooth(dx, 0.6, 5.));
        }
        // The upper and lower loops sample the arc at different X
        // coordinates. Compress each rim by nine microns to seal the gap
        // between their linear interpolants at full blink.
        let seal = 0.009 * (1. - 2. * smooth(y, seam - 0.27, seam + 0.27));
        out.blink = Vec3::new(0., (seam + seal - y) * lid, roll * advance) * 0.001;
        let half = if sign > 0.0 { 1.0 } else { 0.825 };
        let low_lid = socket * window(-y, 1.1, 5.2, 9.0, 17.0);
        out.smile = Vec3::new(
            sign * (2.92 * corner * half + 0.61 * cheek),
            7.15 * corner * half + 5.81 * cheek + 2.11 * low_lid - 0.43 * jaw
                + 0.98 * brow
                + 1.02 * lip
                + 0.89 * falloff(x / 5.2, lip_y / 7.) * front,
            -2.53 * corner + 3.24 * cheek + 0.81 * low_lid
                - 0.48 * lip
                - 1.36 * front * falloff((x - 25.) / 4.55, (lip_y - 0.5) / 6.5),
        ) * 0.001;
        // The mouth seam is a curve with a small dip below the Cupid's
        // bow. A radial muscle on each side alone makes a sharp valley
        // at x=0, especially as the jaw opens. Carry both rims along a
        // continuous arc, preserving the upper ridge and a later lift
        // in the corners. Fade back into the cheek before the nose.
        let span = (p.x / 20.).clamp(-1., 1.);
        let bow = smooth(x, 4.1, 24.7);
        let peak = falloff((x - 8.7) / 5.3, (lip_y - 1.85) / 4.);
        let rise = 2.72 + bow * (4.82 + 0.82 * span) - 0.74 * peak;
        let mouth = front * (1. - smooth(x, 19.5, 32.)) * (1. - smooth(lip_y.abs(), 3.5, 10.));
        out.smile.y += mouth * (rise * 0.001 - out.smile.y);
        out.smile.x += mouth * (span * 0.00352 - out.smile.x);
        // Both rims follow the cheek. At closure they must still meet,
        // so remove this fraction of travel from the blink weight below.
        let arc = 0.00131 * falloff(dx / 18., 0.);
        let rim = front * (1. - smooth(dx.abs(), 14.18, 19.)) * (1. - smooth(y.abs(), 6.8, 13.));
        out.smile.y += rim * (arc + SQUINT * out.blink.y - out.smile.y);
        // A smile has borrowed a fraction of the blink. Carry the same
        // fraction of the cornea clearance in depth as well as in height.
        out.smile.z += SQUINT * out.blink.z;
        // Lift the inside of one brow first. Leave the outer corner and
        // lower rim at rest. The contact loop still closes on a blink.
        let inner = front * falloff((dx + 9.) / 12.5, (y - 15.8) / 6.7) * smooth(y, 6., 12.);
        out.demur = Vec3::new(
            -sign * (corner * 0.86 + 0.92 * inner),
            3.26 * brow * (if sign > 0. { 1. } else { 0.21 }) + 1.87 * inner + 1.47 * corner * half
                - 0.119 * lip_y.clamp(-5., 5.) * lip,
            0.75 * lip + 0.5 * cheek,
        ) * 0.001;
        // The lips sit on two different planes. Roll the lower one back as
        // the chin falls. Keep both corners and the bridge of the nose stable.
        let oral = front * falloff(x / 21.5, lip_y / 12.6);
        let edge = skin::lower_lip(uv);
        let lower = edge.unwrap_or_else(|| 1. - smooth(lip_y, -1.0, 1.2));
        let chin = front * falloff(x / 39., (lip_y + 25.) / 24.);
        let hinge = lower * (4.95 * chin + 5.55 * oral);
        out.open = Vec3::new(
            -0.63 * sign * corner,
            -hinge + 0.93 * oral * (1. - lower),
            -0.28 * hinge + 0.54 * lip,
        ) * 0.001;
        if let Some(side) = edge {
            // Close the neutral lip gap without flattening the Cupid's bow.
            // Taper before the oral commissures and keep the interior dark.
            let contact = falloff(x / 12., (lip_y - 0.37) / 1.8) * front;
            // Close the lateral gap under each peak. The upper rim
            // carries more of this correction than the moving lower lip.
            let peak = window(x, 0.6, 10.5, 11.6, 18.4) * front * falloff(0., (lip_y - 1.25) / 3.9);
            let travel = if self.closed > -2.5 { 0.00148 } else { 0.00098 };
            out.rest.y = 0.00048 * (2. * side - 1.) * contact + travel * (side - 0.89) * peak;
        }
        // The mouth does not open all the way to the edge of a smile.
        // At the commissures the lower lip rolls up to meet the upper
        // lip. Preserve the central opening and the hinge at the chin.
        let pinch = window(x, 13.2, 19.4, 21.3, 24.6) * window(lip_y, -4.9, -1.6, 1.1, 4.2) * front;
        if let Some(side) = edge {
            out.rest.y += 0.00134 * pinch * (side - 0.29);
            out.open.y *= 1. - 0.83 * pinch;
        }
        out.round = Vec3::new(
            -3.31 * sign * corner,
            -0.12 * lip_y * oral,
            3.2 * oral + corner,
        ) * 0.001;
        // Preserve the baked maps. Small regional shifts keep the lips, lower
        // lids, temples and cheek planes readable under a broad shop light.
        out.pigment =
            Vec3::ONE - Vec3::new(0.19, 0.23, 0.20) * socket - Vec3::new(0.07, 0.11, 0.13) * brow
                + Vec3::new(0.075, -0.078, -0.065) * (cheek + 0.60 * nose)
                + Vec3::new(0.025, -0.174, -0.118) * lip;
        let upper = front * falloff(x / 19.0, (lip_y - 5.4) / 4.6);
        let seam = front * falloff(x / 19., (lip_y - 0.58) / 2.22);
        let lash = socket * falloff(dx / 17.4, (y - 4.0 + dx * dx * 0.017) / 1.25);
        let jawline = front * falloff(x / 34., (lip_y + 14.) / 5.);
        let forehead = skin::forehead(uv);
        let ridge = front
            * falloff(
                (forehead.x.abs() - 34.) / 17.5,
                (forehead.y - skin::arch(forehead.x)) / 3.4,
            );
        let tear = socket * falloff(dx / 11., (y + 4.4 - dx * dx * 0.013) / 1.3);
        let bridge = smooth(z, 9., 17.) * falloff(x / 6., (y + 18.) / 19.);
        out.pigment +=
            Vec3::new(0.10, 0.045, 0.023) * bridge + Vec3::new(0.15, -0.036, -0.05) * tear;
        out.pigment *= Vec3::ONE
            - Vec3::new(0.20, 0.42, 0.37) * upper
            - Vec3::new(0.51, 0.67, 0.64) * seam
            - Vec3::new(0.32, 0.41, 0.43) * ridge
            - Vec3::splat(0.71 * lash + 0.14 * jawline);
        // Recesses under the nasal ala, the lip ridge and the tear trough
        // retain local colour when the soft return wraps across the face.
        let depth = if self.closed < -2.5 { 46.5 } else { 38.4 };
        let ala = smooth(z, 15., 24.) * falloff((x - 9.1) / 4.4, (y + depth) / 3.75);
        let cavity = skin::recess(uv) * smooth(z, 12., 19.);
        let bow = front * falloff((x - 5.) / 8., (lip_y + 3.75) / 1.65);
        let under = front * falloff((dx + 2.) / 17.5, (y + 8.8 + dx * 0.1) / 3.6);
        let hollow = front * falloff((x - 43.0) / 18., (y + 44. - 0.55 * (x - 40.)) / 12.);
        let fold = front * falloff((x - 19. + 0.41 * (y + 49.)) / 3.4, (y + 50.) / 12.);
        out.pigment *= Vec3::ONE
            - Vec3::splat(0.31 * ala + 0.13 * fold + 0.135 * hollow)
            - Vec3::new(0.17, 0.21, 0.115) * under;
        out.pigment *= Vec3::ONE - Vec3::new(0.934, 1., 1.) * cavity;
        out.pigment += Vec3::new(0.071, 0.039, 0.029) * bow;
        // Neutral shapes avoid the eye opening and fade before the scalp,
        // neck and ears. All deltas below are authored in millimetres.
        let rest = 0.001
            * smooth(z, -19., -8.)
            * (1. - smooth(x, 61., 79.))
            * window(y, -111., -95., 29., 50.)
            * smooth((dx / 17.).powi(2) + (y / 7.7).powi(2), 1.05, 2.1);
        let chin_plane = falloff(x / 37., (lip_y + 23.) / 18.);
        let mandible = falloff((x - 39.) / 26., (lip_y + 8.) / 29.);
        let nose_tip = falloff(x / 12., (y + 34.) / 13.) * smooth(z, 7., 21.);
        let sign_x = (p.x / 14.).clamp(-1., 1.);
        out.neutral = [
            Vec3::new(
                sign_x * (5.8 * mandible + 1.6 * cheek + 1.1 * corner),
                -3.45 * chin_plane,
                2.65 * chin_plane + 1.15 * jaw,
            ),
            Vec3::new(
                sign_x * 1.72 * nose,
                -1.55 * nose_tip,
                4.38 * nose_tip + 2.25 * bridge - 0.96 * lip,
            ),
            Vec3::new(
                sign_x * 1.8 * cheek,
                2.63 * brow + 1.94 * cheek + 0.41 * sign_x * corner,
                3.41 * cheek + 1.69 * brow + 1.24 * oral,
            ),
        ]
        .map(|v| v * rest);
        if edge.is_some() {
            let inner = if uv.y > 0.935 {
                1.
            } else {
                // Fade the lip seam onto the cheek before the corner turns.
                0.67 * window(uv.x * 1024., 924.5, 928.2, 933.6, 937.)
                    * (1. - 0.62 * smooth(x, 9., 23.))
            };
            out.pigment *= Vec3::ONE.lerp(Vec3::new(0.22, 0.08, 0.08), inner);
            let fold = window(uv.x * 1024., 924.9, 928.1, 935.7, 939.);
            out.pigment *= Vec3::ONE - Vec3::new(0.57, 0.72, 0.69) * (pinch * fold);
        }
        out.pigment = out.pigment.clamp(Vec3::splat(0.055), Vec3::splat(1.26));
        out
    }

    // A soft local occlusion term under the swept hairline, at the temples,
    // and in the hollow between chin and collar. Use head-space distances.
    // The ears, neck and forehead move with the actor under a moving key.
    fn shelter(self, point: Vec3) -> Vec3 {
        let q = point * 1000. - Vec3::new(0., self.eye.y, self.eye.z);
        let x = q.x.abs();
        if x > 109. || !(-216.0..=116.).contains(&q.y) || q.z < -161. {
            return Vec3::ONE;
        }
        let long = self.closed > -2.5;
        let side = if self.count == 11752 { -q.x } else { q.x };
        let part = falloff((side + if long { 18. } else { 27. }) / 29., 0.);
        let edge = 34. + 12. * part - 18. * smooth(x, 36., 64.);
        let bangs = smooth(q.y, edge - 18., edge + 11.) * smooth(q.z, -73., -9.);
        let temple = smooth(x, 43., 76.)
            * smooth(-q.z, -9., 34.)
            * window(q.y, if long { -96. } else { -59. }, -15., 56., 100.);
        let chin = window(-q.y, 77., 114., 144., 198.)
            * (1. - smooth(q.z, -37., 4.))
            * (1. - smooth(x, 28., 64.));
        let occlusion = (0.39 * bangs + 0.34 * temple + 0.48 * chin).min(0.55);
        Vec3::ONE - Vec3::new(0.93, 0.99, 1.) * occlusion
    }

    fn skin(self, mesh: &mut Mesh, inverse: Option<&[Mat4]>) -> bool {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return false;
        };
        if pos.len() != self.count {
            return false;
        }
        let n = pos.len();
        let mut targets = vec![MorphAttributes::default(); n * CHANNELS];
        let mut colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(c)) if c.len() == n => c.clone(),
            None => vec![[1.0; 4]; n],
            _ => return false,
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            return false;
        };
        if uv.len() != n
            || (Vec2::from_array(uv[474]) * 1024.).distance(Vec2::new(924.7, 529.2)) > 0.75
        {
            return false;
        }
        let mut rest = pos.clone();
        for (i, p) in pos.iter().enumerate() {
            let point = Vec3::from_array(*p);
            let d = self.fitted_shape(point, Vec2::from_array(uv[i]));
            rest[i] = (point + d.rest).to_array();
            targets[i].position = d.blink;
            targets[n + i].position = d.smile;
            targets[2 * n + i].position = d.demur;
            targets[3 * n + i].position = d.open;
            targets[4 * n + i].position = d.round;
            for (channel, shape) in d.neutral.into_iter().enumerate() {
                targets[(5 + channel) * n + i].position = shape;
            }
            for (c, v) in colors[i][..3]
                .iter_mut()
                .zip((d.pigment * self.shelter(point)).to_array())
            {
                *c *= v;
            }
        }
        if let Some(bind) = inverse {
            fingers::bind(mesh, bind, &mut targets[LEFT_CURL * n..]);
        }
        shade_shapes(mesh, &rest, &mut targets);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, rest);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        lids::bind(self, mesh, &mut targets);
        boot::covered_skin(mesh);
        if !skin::bind(mesh) {
            return false;
        }
        mesh.set_morph_targets(targets);
        mesh.set_morph_target_names(vec![
            "Blink".into(),
            "Smile".into(),
            "Decline".into(),
            "JawOpen".into(),
            "Purse".into(),
            "JawWidth".into(),
            "Profile".into(),
            "CheekBrow".into(),
            "RelaxLeftFingers".into(),
            "RelaxRightFingers".into(),
            "CarryLoop".into(),
        ]);
        true
    }

    // The source iris is recessed. The environment sees a convex tear
    // film above it. Fit one continuous surface into the existing eye skin,
    // including smooth normals across the UV seam. All distances here in mm.
    fn corneal_surface(self, p: Vec3, normal: Vec3) -> (Vec3, Vec3, Vec3) {
        let mut center = self.eye;
        center.x = center.x.copysign(p.x);
        let v = p - center;
        let r2 = v.truncate().length_squared();
        let r = r2.sqrt();
        let dome = smooth(v.z, 0.5, 3.5) * (1. - smooth(r, 6.4, 10.75));
        let point = p + Vec3::Z * ((7.48 - 0.032 * r2 - v.z) * dome);
        // The optical surface is steeper than the shaded iris underneath it.
        let glass = Vec3::new(0.099 * v.x, 0.099 * v.y, 1.).normalize();
        let n = normal.lerp(glass, dome).normalize_or(normal);
        // Soften sclera, with a narrow limbal ring. Leave the pupil, colour
        // and iris markings in the texture. Catchlights come from the scene.
        let rim = falloff((r - 5.96) / 0.85, 0.);
        let outer = smooth(r, 6.12, 9.35);
        let iris = window(r, 1.7, 3.2, 4.3, 5.8);
        let return_light = 1.0 - smooth(v.y, -3., 1.8);
        let tint = Vec3::splat(1. - 0.322 * rim)
            + Vec3::new(2.16, 2.28, 1.70) * iris * (1. + 1.13 * return_light)
            - Vec3::new(0.34, 0.413, 0.438) * outer;
        // Darken the sclera near both canthi. Fade the upper half under
        // the lid. Keep the return on the iris and tear film highlights.
        let corners = smooth(v.x.abs(), 7.6, 13.3);
        let level = v.y + 0.010 * v.x * v.x;
        let shade = 0.39 * smooth(level, 0.43, 4.72) + 0.28 * corners;
        let tint = tint * (1. - shade * smooth(v.z, -0.6, 3.));
        (point, n, tint)
    }

    fn eyes(self, mesh: &mut Mesh, iris: u8) -> bool {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return false;
        };
        let Some(VertexAttributeValues::Float32x3(norm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return false;
        };
        if pos.len() != 552
            || norm.len() != pos.len()
            || mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        {
            return false;
        }
        let mut positions = Vec::with_capacity(pos.len());
        let mut normals = Vec::with_capacity(pos.len());
        let mut colors = Vec::with_capacity(pos.len());
        for (&p, &n) in pos.iter().zip(norm) {
            let (point, normal, tint) =
                self.corneal_surface(Vec3::from_array(p) * 1000., Vec3::from_array(n));
            positions.push((point * 0.001).to_array());
            normals.push(normal.to_array());
            let r = (Vec2::new(point.x.abs(), point.y) - self.eye.truncate()).length();
            let colour = match iris {
                0 => Vec3::new(1.13, 1.43, 1.19),
                1 => Vec3::new(1.53, 0.81, 0.57),
                2 => Vec3::new(1.21, 1.12, 0.91),
                _ => Vec3::new(0.80, 1.19, 1.83),
            };
            let value = tint * Vec3::ONE.lerp(colour, window(r, 1.7, 3.1, 4.8, 6.1));
            colors.push(value.extend(1.).to_array());
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        true
    }
}

/// Use changes in area-weighted face normals, keeping the baked normal and
/// its UV seams at rest. Only triangles touched by a facial shape contribute
/// to a difference. The entire solve runs once per loaded body, never per pose.
fn shade_shapes(mesh: &Mesh, pos: &[[f32; 3]], shapes: &mut [MorphAttributes]) {
    let Some(indices) = mesh.indices() else {
        return;
    };
    let n = pos.len();
    let mut rest = vec![Vec3::ZERO; n];
    let mut iter = indices.iter();
    while let (Some(i), Some(j), Some(k)) = (iter.next(), iter.next(), iter.next()) {
        if i >= n || j >= n || k >= n {
            continue;
        }
        let [a, b, c] = [i, j, k].map(|v| Vec3::from_array(pos[v]));
        // Only the finger correctives may affect triangles below the head.
        let hand = a.y.max(b.y).max(c.y) < 1.40;
        if hand
            && [i, j, k].iter().all(|&v| {
                shapes[LEFT_CURL * n + v].position == Vec3::ZERO
                    && shapes[RIGHT_CURL * n + v].position == Vec3::ZERO
                    && shapes[CARRY_LOOP * n + v].position == Vec3::ZERO
            })
        {
            continue;
        }
        let ab = b - a;
        let ac = c - a;
        let original = ab.cross(ac);
        for v in [i, j, k] {
            rest[v] += original;
        }
        for layer in shapes
            .chunks_exact_mut(n)
            .skip(if hand { LEFT_CURL } else { 0 })
        {
            let [u, v, w] = [i, j, k].map(|idx| layer[idx].position);
            if u.length_squared() + v.length_squared() + w.length_squared() < 1e-14 {
                continue;
            }
            let change = (ab + v - u).cross(ac + w - u) - original;
            for idx in [i, j, k] {
                layer[idx].normal += change;
            }
        }
    }
    for (i, layer) in shapes.chunks_exact_mut(n).enumerate() {
        let limit = if i == CARRY_LOOP { 1.82 } else { 0.52 };
        for (m, &base) in layer.iter_mut().zip(&rest) {
            if m.normal == Vec3::ZERO {
                continue;
            }
            m.normal = match (base.try_normalize(), (base + m.normal).try_normalize()) {
                (Some(before), Some(after)) => (after - before).clamp_length_max(limit),
                _ => Vec3::ZERO,
            };
        }
    }
}

/// Silent subtitle timing. The articulations soften closures and settle before
/// the pose releases. These are three specific lines, not generated speech.
fn articulation(reply: sandbox_world::inhabitants::MealReply, t: f32) -> [f32; 2] {
    use sandbox_world::inhabitants::MealReply::*;
    let beats: &[(f32, f32, f32, f32)] = match reply {
        Accepted => &[
            (1.68, 0.15, 0.74, 0.07),
            (2.00, 0.09, 0.55, 0.),
            (2.16, 0.11, 0.39, 0.),
            (2.35, 0.11, 0.46, 0.15),
            (2.56, 0.17, 0.82, 0.),
        ],
        Full => &[
            (1.68, 0.15, 0.72, 0.10),
            (1.97, 0.20, 0.38, 0.84),
            (2.37, 0.18, 0.70, 0.07),
        ],
        AlreadyServed => &[
            (1.68, 0.15, 0.70, 0.),
            (1.96, 0.09, 0.52, 0.),
            (2.12, 0.14, 0.62, 0.13),
            (2.47, 0.19, 0.40, 0.94),
        ],
    };
    let mut open: f32 = 0.;
    let mut purse: f32 = 0.;
    for &(center, duration, height, round) in beats {
        let lift = 1. - smooth((t - center).abs(), duration * 0.10, duration);
        open = open.max(lift * height);
        purse = purse.max(lift * round);
    }
    [open, purse]
}

/// The source collar consists of five rings. Read the actual anchor and
/// two bind influences from it. A folded, ribbed edge must bend with the
/// neck, including in a nod. Leave other garment topologies alone.
fn drape_collar(mesh: &mut Mesh, cut: Cut) -> bool {
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return false;
    };
    let Some(VertexAttributeValues::Uint16x4(joints)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        return false;
    };
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        return false;
    };
    if p.len() != 206 || p.len() != joints.len() || p.len() != weights.len() {
        return false;
    }
    let (mut low, mut high) = (0, 0);
    let (mut back, mut front) = (p[0][2], p[0][2]);
    for (i, v) in p.iter().enumerate() {
        if v[1] < p[low][1] {
            low = i;
        }
        if v[1] > p[high][1] {
            high = i;
        }
        back = back.min(v[2]);
        front = front.max(v[2]);
    }
    let rise = p[high][1] - p[low][1];
    let chest = joints[low][0];
    let Some(neck) = (0..4).find(|&i| joints[high][i] != chest && weights[high][i] > 0.1) else {
        return false;
    };
    if !(0.051..0.053).contains(&rise) || !(0.201..0.207).contains(&(front - back)) {
        return false;
    }
    *mesh = knit(
        p[low][1],
        0.5 * (front + back),
        chest,
        joints[high][neck],
        weights[high][neck],
        cut,
    );
    true
}

fn knit(hem: f32, center_z: f32, chest: u16, neck: u16, neck_share: f32, cut: Cut) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const STEPS: u32 = 64;
    const ROWS: u32 = 24;
    let mut positions = Vec::new();
    let mut uv = Vec::with_capacity(((STEPS + 1) * (ROWS + 1)) as usize);
    let mut palette = Vec::new();
    let mut indices = Vec::new();
    let mut ids = Vec::new();
    let mut weights = Vec::new();
    for j in 0..=ROWS {
        let t = j as f32 / ROWS as f32;
        let bind = neck_share * smooth(t, 0.11, 0.94);
        for i in 0..=STEPS {
            let angle = (i % STEPS) as f32 * std::f32::consts::TAU / STEPS as f32;
            let s = angle.sin();
            let tuck = 0.5 + 0.5 * (t * 13.7 + s * 1.32 + (angle * 3.0).cos() * 0.39).sin();
            let (p, shade) = cut.drape(center_z, angle, tuck, t);
            positions.push([p.x, hem + p.y, p.z]);
            uv.push([20.0 * i as f32 / STEPS as f32, 3.0 * (1.0 - t)]);
            ids.push([chest, neck, 0, 0]);
            weights.push([1. - bind, bind, 0., 0.]);
            palette.push((cut.edge(j) * shade).extend(1.).to_array());
            if j < ROWS && i < STEPS {
                let a = j * (STEPS + 1) + i;
                let c = a + STEPS + 1;
                indices.extend_from_slice(&[a, a + 1, c, c, a + 1, c + 1]);
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, palette);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(ids),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    mesh.insert_indices(Indices::U32(indices));
    // Adjacent rows are only a few millimetres apart. Angle weighting
    // treats their squared edge products as zero at this scale.
    mesh.compute_area_weighted_normals();
    // Keep a UV seam for the repeated stitches. Join lighting at the seam.
    if let Some(VertexAttributeValues::Float32x3(ns)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
        for row in ns.chunks_exact_mut((STEPS + 1) as usize) {
            let i = STEPS as usize;
            let n = (Vec3::from_array(row[0]) + Vec3::from_array(row[i]))
                .normalize_or(Vec3::Z)
                .to_array();
            row[0] = n;
            row[i] = n;
        }
    }
    let _ = mesh.generate_tangents();
    mesh
}

impl PortraitCache {
    pub(super) fn knitted_edge(
        &mut self,
        mat: &mut StandardMaterial,
        images: &mut Assets<Image>,
        look: Look,
    ) {
        self.cloth
            .get_or_insert_with(|| fabric::Cloth::new(images))
            .scarf(mat, look.outfit);
    }

    pub(super) fn dress(
        &mut self,
        mat: &mut StandardMaterial,
        images: &mut Assets<Image>,
        look: Look,
        coat: bool,
    ) {
        self.cloth
            .get_or_insert_with(|| fabric::Cloth::new(images))
            .apply(mat, look.outfit, coat);
    }
}

pub(super) const CHANNELS: usize = 11;
const LEFT_CURL: usize = 8;
const RIGHT_CURL: usize = 9;
const CARRY_LOOP: usize = 10;
const SQUINT: f32 = 0.199;

impl PortraitCache {
    pub(super) fn variant(
        &mut self,
        name: &str,
        mesh: &Handle<Mesh>,
        meshes: &mut Assets<Mesh>,
        look: Look,
        inverse: Option<&[Mat4]>,
    ) -> Option<Handle<Mesh>> {
        // Cache by the relevant feature only, never by person or a
        // cross-product of features. A given mesh has at most four fits.
        let cut = look.outfit.cut;
        let slot = if name.contains("_Eyes") {
            look.iris
        } else if name.contains("_HairCards") {
            look.hair
        } else if name.contains("_Collar") {
            cut as u8
        } else {
            0
        };
        let id = (mesh.id(), slot);
        if let Some(existing) = self.geometry.get(&id) {
            return Some(existing.clone());
        }
        let fit = fit(name)?;
        let source = meshes.get(mesh.id())?;
        if !matches!(source.try_has_morph_targets(), Ok(false)) {
            return None;
        }
        let mut model = source.clone();
        let changed = if name.contains("_Body") {
            fit.skin(&mut model, inverse)
        } else if name.contains("_Eyes") {
            fit.eyes(&mut model, slot)
        } else if name.contains("_HairCards") {
            hair::dress(fit, &mut model, slot)
        } else if name.contains("_ScalpCap") {
            scalp::dress(fit, &mut model)
        } else if name.contains("_Collar") {
            drape_collar(&mut model, cut)
        } else if name.contains("_Belt") {
            buttons::fit(name, &mut model)
        } else if name.contains("_Boots") {
            boot::leather(&mut model)
        } else if name.contains("_Coat") {
            front::tailor(fit, &mut model)
        } else if name.contains("_Trousers") && !look.resident {
            front::waistband(fit, &mut model)
        } else {
            false
        };
        if !changed {
            return None;
        }
        let new = meshes.add(model);
        self.geometry.insert(id, new.clone());
        Some(new)
    }
}

// The speaker's first lift relaxes during the line, then builds again
// as the eyes return. The smaller courtesy smile on a refusal fades
// during the visitor's answering nod. Sample the same curves when the
// player makes a second offer mid-reaction.
fn response(
    reply: sandbox_world::inhabitants::MealReply,
    t: f32,
    player: bool,
) -> (f32, f32, [f32; 2]) {
    let accepted = reply == sandbox_world::inhabitants::MealReply::Accepted;
    match (player, accepted) {
        (true, true) => (0.62 * window(t, 1.81, 2.35, 2.75, 3.50), 0., [0.; 2]),
        (true, false) => (
            0.56 * window(t, 2.40, 2.88, 3.05, 3.53),
            0.32 * window(t, 1.96, 2.24, 2.41, 2.76),
            [0.; 2],
        ),
        (false, true) => (
            window(t, 1.16, 1.82, 2.87, crate::shop_encounter::DURATION)
                * (0.78
                    + 0.16 * window(t, 1.38, 1.68, 1.75, 2.02)
                    + 0.22 * window(t, 2.03, 2.52, 2.83, 3.39)),
            0.22 * window(t, 0.83, 1.25, 1.48, 2.31),
            articulation(reply, t),
        ),
        (false, false) => (
            0.42 * window(t, 1.22, 1.94, 2.37, 3.12),
            0.52 * window(t, 0.91, 1.33, 1.64, 2.36),
            articulation(reply, t),
        ),
    }
}

fn offer_expression(
    reply: sandbox_world::inhabitants::MealReply,
    t: f32,
    player: bool,
    prior: Option<(sandbox_world::inhabitants::MealReply, f32)>,
) -> (f32, f32, [f32; 2]) {
    let (smile, brow, speech) = response(reply, t, player);
    let Some((last, at)) = prior else {
        return (smile, brow, speech);
    };
    // The eyebrow may already be lifting to inspect the next loaf
    // before the old smile has relaxed. Keep the two channels independent.
    let (old_smile, old_brow, end) = response(last, at, player);
    let voice = if speech == [0.; 2] { end } else { speech };
    (smile.max(old_smile), brow.max(old_brow), voice)
}

// A loose hand should not read as a second offer. The two corrections
// are independent. Clear them before any sampled grip. The refusal has
// its own left-hand pose which owns the gesture while the palm is open.
fn empty_fingers(
    seed: u64,
    player: bool,
    carrying: bool,
    pickup: Option<f32>,
    offer: Option<f32>,
) -> [f32; 2] {
    let amount = 0.69 + 0.034 * ((seed >> 12) % 6) as f32;
    let left = if carrying {
        0.
    } else if !player && let Some(t) = offer {
        amount * (1. - window(t, 0.03, 0.29, 2.69, 3.12))
    } else {
        amount
    };
    let right = if player && let Some(t) = offer {
        1. - window(t, 0., 0.22, 2.69, GRIP_RELAXED)
    } else if let Some(t) = pickup {
        1. - smooth(t, 0., 0.24)
    } else {
        1.
    };
    [left, right * (1.52 - amount)]
}

/// Map shop-encounter facial cues `(blink, smile, demur, [jaw_open, mouth_pucker])` directly onto
/// canonical CC0 v3 `LOD0` `42`-channel morph targets (`18..42` ARKit FACS), preserving identity
/// PCA (`0..12`) and somatotype (`12..18`) channels untouched.
pub(super) fn apply_shop_expression_to_cc0_facs(
    weights: &mut [f32],
    blink: f32,
    smile: f32,
    demur: f32,
    speech: [f32; 2],
) {
    if weights.len() < 42 {
        return;
    }
    let blink = blink.clamp(0.0, 1.0);
    let smile = smile.clamp(0.0, 1.0);
    let demur = demur.clamp(0.0, 1.0);
    let open = speech[0].clamp(0.0, 1.0);
    let purse = speech[1].clamp(0.0, 1.0);
    weights[18] = blink; // eyeBlinkLeft
    weights[19] = blink; // eyeBlinkRight
    weights[26] = demur; // browInnerUp
    weights[29] = (demur * 0.65).clamp(0.0, 1.0); // browOuterUpLeft
    weights[30] = (demur * 0.25).clamp(0.0, 1.0); // browOuterUpRight
    weights[31] = open; // jawOpen
    weights[32] = smile; // mouthSmileLeft
    weights[33] = smile; // mouthSmileRight
    weights[34] = (demur * 0.35 * (1.0 - smile)).clamp(0.0, 1.0); // mouthFrownLeft
    weights[35] = (demur * 0.35 * (1.0 - smile)).clamp(0.0, 1.0); // mouthFrownRight
    weights[36] = purse; // mouthPucker
    weights[37] = (open * 0.45 + purse * 0.30).clamp(0.0, 1.0); // mouthFunnel
    weights[39] = (smile * 0.55).clamp(0.0, 1.0); // cheekSquintLeft
    weights[40] = (smile * 0.55).clamp(0.0, 1.0); // cheekSquintRight
}

#[allow(clippy::type_complexity)]
pub(super) fn expression(
    time: Res<Time>,
    exp: Option<Res<Expedition>>,
    actors: Query<(
        &SimCastActor,
        Option<&LivingResidentActorRoot>,
        Has<PlayerCastActorRoot>,
        &Visibility,
    )>,
    mut cc0_faces: Query<(&Cc0Lod0MorphTarget, &mut MorphWeights)>,
    mut faces: Query<(&Face, &mut MeshMorphWeights)>,
) {
    let exchange = exp
        .as_deref()
        .filter(|e| e.is_archviz())
        .and_then(|e| e.bread.beat.as_ref());

    // Drive native 42-channel ARKit FACS morph targets on canonical CC0 v3 `LOD0` actors
    // whenever a shop bread exchange, visit greeting, reply, or personal social beat is active.
    if let Some(e) = exp.as_deref().filter(|e| e.is_archviz()) {
        for (target, mut morph_weights) in &mut cc0_faces {
            let Ok((actor, resident, player, visibility)) = actors.get(target.0) else {
                continue;
            };
            if *visibility == Visibility::Hidden {
                continue;
            }
            let in_exchange = exchange.filter(|b| player || resident.is_some_and(|r| r.0 == b.id));
            let greeting_t = if exchange.is_none() {
                resident.and_then(|person| e.visit.greeting(person.0))
            } else {
                None
            };
            let reply_info = if exchange.is_none() {
                e.visit
                    .reply()
                    .filter(|_| player || resident.is_some_and(|r| e.visit.greeting(r.0).is_some()))
            } else {
                None
            };
            let personal_info = if exchange.is_none()
                && (player || resident.is_some_and(|tag| e.visit.greeting(tag.0).is_some()))
            {
                e.visit.personal_line()
            } else {
                None
            };
            if in_exchange.is_none()
                && greeting_t.is_none()
                && reply_info.is_none()
                && personal_info.is_none()
            {
                continue;
            }

            let seed = actor.dna.seed;
            let cycle = 3.21 + (seed % 23) as f32 * 0.055;
            let t_cycle = (time.elapsed_secs() + actor.phase_offset_s * 1.79).rem_euclid(cycle);
            let mut blink = window(t_cycle, 0., 0.065, 0.10, 0.205);
            let (mut smile, mut demur) = (0.0, 0.0);
            let mut speech = [0.; 2];

            if let Some(b) = in_exchange {
                let t = b.elapsed;
                (smile, demur, speech) = offer_expression(b.reply, t, player, b.settling());
                if player {
                    blink = window(t, 0.42, 0.485, 0.52, 0.635);
                    if !b.accepted() {
                        blink += window(t, 2.295, 2.365, 2.395, 2.52);
                    }
                } else {
                    blink = if b.accepted() {
                        window(t, 1.677, 1.756, 1.801, 1.909)
                    } else {
                        window(t, 1.09, 1.16, 1.21, 1.34)
                    };
                }
                let lower = b.glance(!player);
                blink += (1. - blink) * 0.22 * lower;
            }
            if let Some(t) = greeting_t {
                smile = 0.59 * window(t, 0.06, 0.41, 0.72, 1.49);
                speech[0] = 0.34 * window(t, 0.20, 0.30, 0.34, 0.44)
                    + 0.48 * window(t, 0.36, 0.49, 0.55, 0.71);
                speech[1] = 0.51 * window(t, 0.38, 0.50, 0.57, 0.70);
            }
            if let Some((t, news)) = reply_info {
                if player {
                    speech[0] = 0.43 * window(t, 0.01, 0.11, 0.16, 0.24)
                        + 0.39 * window(t, 0.18, 0.28, 0.32, 0.42);
                    speech[1] = if news {
                        0.48 * window(t, 0.17, 0.26, 0.33, 0.43)
                    } else {
                        0.
                    };
                    smile = 0.28 * window(t, 0.63, 1.16, 1.39, 1.85);
                } else {
                    smile = smile
                        .max((if news { 0.26 } else { 0.54 }) * window(t, 0.19, 0.56, 1.09, 1.75));
                    demur = if news {
                        0.47 * window(t, 0.18, 0.41, 0.75, 1.38)
                    } else {
                        0.
                    };
                    speech[0] = speech[0].max(
                        0.39 * window(t, 0.41, 0.53, 0.57, 0.65)
                            + 0.57 * window(t, 0.62, 0.74, 0.78, 0.93)
                            + 0.37 * window(t, 0.88, 0.96, 1.03, 1.14)
                            + 0.48 * window(t, 1.10, 1.22, 1.31, 1.50),
                    );
                    speech[1] = speech[1].max(0.49 * window(t, 0.74, 0.85, 0.91, 1.05));
                }
            }
            if let Some((answer, t)) = personal_info {
                use sandbox_world::inhabitants::bonds::{Answer, SocialAction};
                if answer.answer != Answer::Welcome || answer.action == SocialAction::StepBack {
                    smile *= 0.21;
                    demur = window(t, 0.17, 0.57, 1.08, 1.86) * if player { 0.38 } else { 0.65 };
                    if !player {
                        blink = blink.max(window(t, 0.3, 0.39, 0.43, 0.57));
                    }
                } else if let Some(facing) = crate::shop_encounter::Facing::sample(e) {
                    if answer.action == SocialAction::HoldHands {
                        let glance = facing.glance_at_hands(!player);
                        smile =
                            0.68 * window(t, if player { 0.56 } else { 0.27 }, 1.26, 2.32, 2.89);
                        blink = window(t, 1.12, 1.21, 1.25, 1.37) * if player { 0.2 } else { 1. };
                        blink += (1. - blink) * glance * 0.27;
                    } else if answer.action.romantic() {
                        smile = smile.max(0.77 * window(t, 0.35, 1.0, 1.58, 2.27));
                    } else if matches!(answer.action, SocialAction::Confide | SocialAction::Advice)
                    {
                        smile *= 0.53;
                        demur = 0.39 * window(t, 0.1, 0.55, 0.97, 1.71);
                    }
                }
            }

            let settled = 0.017 + 0.006 * (seed % 5) as f32 + 0.042 * demur;
            blink += (1. - blink) * settled;
            blink *= 1. - smile * SQUINT;
            apply_shop_expression_to_cc0_facs(
                morph_weights.weights_mut(),
                blink,
                smile,
                demur,
                speech,
            );
        }
    }

    for (face, mut weights) in &mut faces {
        let Ok((actor, resident, player, visibility)) = actors.get(face.actor) else {
            continue;
        };
        if *visibility == Visibility::Hidden {
            continue;
        }
        let seed = actor.dna.seed;
        let cycle = 3.21 + (seed % 23) as f32 * 0.055;
        let t = (time.elapsed_secs() + actor.phase_offset_s * 1.79).rem_euclid(cycle);
        let mut blink = window(t, 0., 0.065, 0.10, 0.205);
        let (mut smile, mut demur) = (0.0, 0.0);
        let mut speech = [0.; 2];
        let mut curl = 0.;
        if let Some(b) = exchange.filter(|b| player || resident.is_some_and(|r| r.0 == b.id)) {
            let t = b.elapsed;
            (smile, demur, speech) = offer_expression(b.reply, t, player, b.settling());
            if player {
                blink = window(t, 0.42, 0.485, 0.52, 0.635);
                if !b.accepted() {
                    blink += window(t, 2.295, 2.365, 2.395, 2.52);
                }
            } else {
                blink = if b.accepted() {
                    window(t, 1.677, 1.756, 1.801, 1.909)
                } else {
                    window(t, 1.09, 1.16, 1.21, 1.34)
                };
                curl = b.relax_fingers();
            }
            // Follow the downward glance over the loaf. A full blink still closes both lids.
            let lower = b.glance(!player);
            blink += (1. - blink) * 0.22 * lower;
        }
        if exchange.is_none()
            && let Some(person) = resident
            && let Some(t) = exp
                .as_deref()
                .filter(|e| e.is_archviz())
                .and_then(|e| e.visit.greeting(person.0))
        {
            // A short, ordinary greeting. No speaking motion on a missed call.
            smile = 0.59 * window(t, 0.06, 0.41, 0.72, 1.49);
            speech[0] =
                0.34 * window(t, 0.20, 0.30, 0.34, 0.44) + 0.48 * window(t, 0.36, 0.49, 0.55, 0.71);
            speech[1] = 0.51 * window(t, 0.38, 0.50, 0.57, 0.70);
        }
        // A short question before the resident's reply. Let the mouth
        // rest on an idle card, with a delayed nod from the listener.
        if exchange.is_none()
            && let Some(e) = exp.as_deref().filter(|e| e.is_archviz())
            && let Some((t, news)) = e.visit.reply()
        {
            if player {
                speech[0] = 0.43 * window(t, 0.01, 0.11, 0.16, 0.24)
                    + 0.39 * window(t, 0.18, 0.28, 0.32, 0.42);
                speech[1] = if news {
                    0.48 * window(t, 0.17, 0.26, 0.33, 0.43)
                } else {
                    0.
                };
                smile = 0.28 * window(t, 0.63, 1.16, 1.39, 1.85);
            } else if resident.is_some_and(|r| e.visit.greeting(r.0).is_some()) {
                smile =
                    smile.max((if news { 0.26 } else { 0.54 }) * window(t, 0.19, 0.56, 1.09, 1.75));
                demur = if news {
                    0.47 * window(t, 0.18, 0.41, 0.75, 1.38)
                } else {
                    0.
                };
                speech[0] = speech[0].max(
                    0.39 * window(t, 0.41, 0.53, 0.57, 0.65)
                        + 0.57 * window(t, 0.62, 0.74, 0.78, 0.93)
                        + 0.37 * window(t, 0.88, 0.96, 1.03, 1.14)
                        + 0.48 * window(t, 1.10, 1.22, 1.31, 1.50),
                );
                speech[1] = speech[1].max(0.49 * window(t, 0.74, 0.85, 0.91, 1.05));
            }
        }
        // Separate a welcome from "another time". The other resident in
        // the aisle must not mouth the speaker's words or share the nod.
        if exchange.is_none()
            && let Some(e) = exp.as_deref().filter(|e| e.is_archviz())
            && (player || resident.is_some_and(|tag| e.visit.greeting(tag.0).is_some()))
            && let Some((answer, t)) = e.visit.personal_line()
        {
            use sandbox_world::inhabitants::bonds::{Answer, SocialAction};
            if answer.answer != Answer::Welcome || answer.action == SocialAction::StepBack {
                smile *= 0.21;
                demur = window(t, 0.17, 0.57, 1.08, 1.86) * if player { 0.38 } else { 0.65 };
                if !player {
                    blink = blink.max(window(t, 0.3, 0.39, 0.43, 0.57));
                }
            } else if let Some(facing) = crate::shop_encounter::Facing::sample(e) {
                if answer.action == SocialAction::HoldHands {
                    let glance = facing.glance_at_hands(!player);
                    smile = 0.68 * window(t, if player { 0.56 } else { 0.27 }, 1.26, 2.32, 2.89);
                    blink = window(t, 1.12, 1.21, 1.25, 1.37) * if player { 0.2 } else { 1. };
                    blink += (1. - blink) * glance * 0.27;
                } else if answer.action.romantic() {
                    smile = smile.max(0.77 * window(t, 0.35, 1.0, 1.58, 2.27));
                } else if matches!(answer.action, SocialAction::Confide | SocialAction::Advice) {
                    smile *= 0.53;
                    demur = 0.39 * window(t, 0.1, 0.55, 0.97, 1.71);
                }
            }
        }
        // The aperture narrows slightly in a listening face. Keep a little
        // more of the iris under the upper lid while lifting the brow.
        let settled = 0.017 + 0.006 * (seed % 5) as f32 + 0.042 * demur;
        blink += (1. - blink) * settled;
        blink *= 1. - smile * SQUINT;
        let mut next = face.weights([blink, smile, demur, speech[0], speech[1]]);
        let carrying = player
            && exp
                .as_deref()
                .is_some_and(super::shop_performance::bag::carrying);
        next[CARRY_LOOP] = if carrying { 1. } else { 0. };
        if let Some(e) = exp
            .as_deref()
            .filter(|e| e.is_archviz() && crate::shop_encounter::in_shop(e))
            && matches!(actor.desired_held_prop, super::ActorHeldProp::None)
        {
            let pickup = if player {
                e.shelf_reach
                    .as_ref()
                    .and_then(|r| r.pickup(&e.world))
                    .map(|(_, t)| t)
            } else {
                None
            };
            let offer = exchange.filter(|b| player || resident.is_some_and(|r| r.0 == b.id));
            let free = |time| empty_fingers(seed, player, carrying, pickup, time);
            let [mut left, mut right] = free(offer.map(|b| b.elapsed));
            if let Some((_, at)) = offer.and_then(|b| b.settling()) {
                let [l, r] = free(Some(at));
                left = left.min(l);
                right = right.min(r);
            }
            next[LEFT_CURL] = left;
            next[RIGHT_CURL] = right;
            if let Some(t) = e.visit.hold() {
                if player {
                    next[RIGHT_CURL] *= 1. - window(t, 0.05, 0.54, 2.38, 2.89);
                } else if resident.is_some_and(|r| e.visit.greeting(r.0).is_some()) {
                    next[LEFT_CURL] *= 1. - window(t, 0.33, 0.84, 2.235, 2.79);
                }
            }
        }
        next[LEFT_CURL] += curl;
        if matches!(&*weights,MeshMorphWeights::Value{weights} if weights.len()==CHANNELS && weights.as_slice()!=next)
            && let MeshMorphWeights::Value { weights } = &mut *weights
        {
            weights.copy_from_slice(&next);
        }
    }
}

pub(super) fn living_face(
    dna: sandbox_world::resident_dna::ResidentDNA,
    id: u64,
) -> ActorArchetype {
    // Additional stable entropy breaks correlations between the two face
    // families and the low bits used for costume and gait. Never recast on LOD changes.
    let other = ((dna.seed >> 4) ^ id ^ (id >> 32)) & 1 != 0;
    match (dna.is_female(), other) {
        (true, false) => ActorArchetype::ClaireParisian,
        (true, true) => ActorArchetype::ElenaAlpine,
        (false, false) => ActorArchetype::JulienParisian,
        (false, true) => ActorArchetype::MarcusEngineer,
    }
}

#[cfg(test)]
#[path = "portrait_tests.rs"]
mod tests;
