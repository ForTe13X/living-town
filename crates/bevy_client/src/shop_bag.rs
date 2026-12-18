//! The tactical rig has its own paper bag attached to its elbow. Its explicit
//! visibility bypasses the hidden explorer root. In perspective, bind a single
//! handle to the live left hand instead. Contents still belong to the sandbox.
use super::{ArmLayer, Digits, Expedition, Limb, PlayerCastActorRoot};
use crate::explorer_figure::{RoutineProp, RoutinePropKind};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{PrimitiveTopology, morph::MeshMorphWeights},
    prelude::*,
    transform::helper::TransformHelper,
};

#[derive(Component)]
pub(in crate::character_cast) struct Wrist(pub Entity);
#[derive(Component)]
pub(in crate::character_cast) struct Bag;

// Thread one loop through the fingers. The slack loop hangs on
// the outside throughout. Pulling it out through a closed fist made it
// cut through the hand on both the way up and the return.
// Nine coefficients carry the held edge, one opens the gussets.
const SPREAD: usize = 9;
const BASIS: usize = SPREAD + 1;
const CLOSED_RIM: Vec3 = Vec3::new(0., -0.116, 0.);
pub(super) const MOUTH: Vec3 = Vec3::new(-0.164, -0.142, 0.);
pub(super) const GRIP: Vec3 = Vec3::new(0.035, 0.103, -0.008);

fn fold_matrix(bag: Quat, wrist: Quat) -> Mat3 {
    let hand = Mat3::from_quat(bag.inverse() * wrist);
    Mat3::from_cols(-hand.x_axis, -hand.y_axis, hand.z_axis) - Mat3::IDENTITY
}

fn fold_weights(bag: Quat, wrist: Quat, amount: f32) -> [f32; BASIS] {
    let kept = fold_matrix(bag, wrist).to_cols_array();
    let mut shape = [0.; BASIS];
    shape[..SPREAD].copy_from_slice(&kept);
    shape[SPREAD] = amount;
    shape
}

// The large roll is 306 x 170 mm before rounding. The fingers need
// clearance at the lip too. Allow two layers inside the gussets.
// One small sRGB map, shared by both prints. Keep the outer strips
// free of ink for the gussets, handles and unprinted inside faces.
const SHEET: (u32, u32) = (256, 192);

fn wrapping() -> Vec<u8> {
    let (width, height) = SHEET;
    let mut paper = Vec::with_capacity((width * height * 4) as usize);
    let grain = |x: u32, y: u32| {
        let h = x.wrapping_mul(0x9629_5213) ^ y.wrapping_mul(0x9e37_79b9);
        let n = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
        f32::from((n >> 16) as u16) / 65535.
    };
    // The same fruit as the preserves label, with a dry green border.
    let green = Vec3::new(0.324, 0.578, 0.615);
    let oxide = Vec3::new(0.856, 0.32, 0.296);
    let smooth = super::smooth;
    for row in 0..height {
        for column in 0..width {
            let x = column as f32 - 127.5;
            let y = row as f32 - 86.5;
            let fleck = grain(column, row);
            let pulp = grain(column / 4, row / 2);
            let fiber = grain(column, row / 6);
            // The same folded reinforcing patches as the lining, directly
            // under the two broad paper straps. Side creases catch the light
            // opposite their corresponding recess. Keep the fruit clear.
            let edge = x.abs() - 117.5;
            let fold = (y - 58.).abs();
            let a = (x.abs() - 71.4).abs();
            let v = row as f32;
            let patch =
                |dx: f32, dy: f32| 1. - smooth((a - dx).max((v - 12.).abs() - dy), -0.55, 0.55);
            let tab = patch(9.9, 10.);
            let seal = patch(8.9, 9.);
            let seam = 1. - smooth((v - 13.4).abs(), 0.15, 1.);
            let diagonal = (a - 5.8 - 0.36 * (v - 6.)).abs();
            let tug = (1. - smooth(diagonal, 0.3, 2.3)) * (1. - smooth(v, 2., 46.));
            let shade = 0.848 + 0.101 * fleck + 0.052 * pulp + 0.039 * fiber
                - 0.11 * (1. - smooth(fold, 0.25, 1.6))
                - 0.087 * (1. - smooth(edge.abs(), 0.2, 2.7))
                + 0.055 * (1. - smooth((edge + 1.7).abs(), 0.2, 1.9))
                - 0.064 * tug
                - 0.143 * (tab - seal)
                + 0.045 * seal
                - 0.106 * seam * (1. - smooth(x.abs(), 109., 116.));
            let mut dye = Vec3::ONE;
            if x.abs() < 55. && y.abs() < 55. {
                let jitter = (pulp - 0.5) * 0.9;
                let radius = x.hypot(y) + jitter;
                let ink = |r: f32| 1. - smooth(r + jitter, -0.52, 0.52);
                let rim = ink(((radius - 43.).abs() - 1.7).min((radius - 48.).abs() - 0.62));
                let off = x - 11.;
                let h = y + 21.;
                let leaf = ink((off * 0.46).hypot(h + off * 0.42) - 5.6);
                let stem = ink((x - y * 0.19 - 2.8).abs().max((y + 16.).abs() * 0.18) - 1.8);
                dye = dye.lerp(green, rim.max(leaf).max(stem));
                let core = ((x.abs() - 5.8 + (y - 3.) * 0.105).hypot((y - 6.) * 0.854) - 16.8)
                    .min(x.hypot((y - 6.) * 1.34) - 16.);
                let seed = (0.84 * (x + 12.) + 0.29 * (y - 1.)).hypot((y - 1.) * 0.53) - 2.9;
                dye = dye.lerp(oxide, ink(core) * (1. - ink(seed)));
                dye = dye.lerp(Vec3::ONE, 0.035 + 0.47 * smooth(fleck, 0.94, 1.));
            }
            for channel in (dye * shade).to_array() {
                paper.push((channel * 255.).round() as u8);
            }
            paper.push(255);
        }
    }
    paper
}

// Give the lining a full row of fibres. Stretching the clear strip
// beside the print over the entire inside produced horizontal streaks.
// One 256-square atlas, one draw call, the same 444 moving vertices.
fn lining(mut sheet: Vec<u8>) -> Vec<u8> {
    let w = SHEET.0;
    let smooth = super::smooth;
    sheet.reserve((w * 64 * 4) as usize);
    for row in 0..64u32 {
        let depth = row as f32 / 63.;
        let lip = 1. - smooth((row as f32 - 5.0).abs(), 0.4, 1.6);
        for col in 0..w {
            let h = col.wrapping_mul(0x73dc_b29b) ^ row.wrapping_mul(0xadd9_1971);
            let grit = (h ^ (h >> 16)).wrapping_mul(0x384f_5891);
            let fleck = f32::from((grit >> 24) as u8) / 255.;
            let across = (col as f32 - 127.5).abs();
            let side = smooth(across, 91., 127.);
            let tab = (1. - smooth((across - 68.5).abs(), 8.6, 10.5))
                * (1. - smooth(depth, 0.141, 0.165));
            let y = 0.868 + 0.097 * fleck - 0.13 * side - 0.080 * lip - 0.070 * tab - 0.064 * depth;
            let value = (y * 255.).round() as u8;
            sheet.extend_from_slice(&[value, value, value, 255]);
        }
    }
    sheet
}

fn paper_map() -> Image {
    crate::shop_surface::opaque_map(
        SHEET.0,
        SHEET.1 + 64,
        lining(wrapping()),
        false,
        bevy::image::ImageAddressMode::ClampToEdge,
    )
}

#[derive(Clone, Copy)]
enum Facet {
    Wall(f32, [f32; 2]),
    Pleat,
    Strap,
    Edge,
}

fn pattern(open: bool) -> (Mesh, Vec<bool>) {
    let mut p = Vec::new();
    let mut colors = Vec::new();
    let mut pin = Vec::new();
    let kraft = Vec3::new(0.47, 0.259, 0.124);
    let ink = Vec3::new(0.056, 0.098, 0.085);
    use Facet::*;
    let mut uv = Vec::new();
    let mouth = if open { MOUTH } else { CLOSED_RIM };
    let low = -0.268;
    // Reversing the triangles is cheaper than a second material and
    // gives us unprinted interiors. Align both copies with the same
    // morph basis. No depth bias or transparent layering.
    let mut panel = |quad: [Vec3; 4], color: Vec3, facet: Facet| {
        for (normal, order) in [(1., [0, 1, 2, 2, 3, 0]), (-1., [0, 3, 2, 2, 1, 0])] {
            for index in order {
                let point = quad[index];
                let s = [0., 0., 1., 1.][index];
                let t = [1., 0., 0., 1.][index];
                let (u, v, shade) = match facet {
                    Wall(face, [a, b]) => {
                        // Use the cut dimensions before translating the rim.
                        let depth = [a, b, b, a][index] / low;
                        if normal == face {
                            (
                                if face > 0. { 1. - s } else { s },
                                0.002 + 0.744 * depth,
                                color,
                            )
                        } else {
                            let ao = 0.79 - 0.50 * depth;
                            (0.02 + s * 0.96, 0.758 + 0.232 * depth, kraft * ao)
                        }
                    }
                    Pleat => (
                        0.04 + s * 0.92,
                        0.758 + 0.232 * t,
                        color * (1. - 0.36 * s) * (1. - 0.16 * t),
                    ),
                    Strap => (
                        0.325 + s * 0.350,
                        0.818 + 0.092 * t,
                        color * (0.83 + 0.21 * t),
                    ),
                    Edge => (0.02 + 0.96 * s, 0.830 + t * 0.04, color),
                };
                p.push(point.to_array());
                uv.push([u, v]);
                colors.push(shade.extend(1.).to_array());
                pin.push(matches!(facet, Strap) && point.y >= -0.02);
            }
        }
    };
    let at = |x, y, z| mouth + Vec3::new(x, y, z);
    let wide = if open { 0.131 } else { 0.088 };
    panel(
        [
            at(-0.101, low, -0.174),
            at(0.101, low, -0.174),
            at(0.101, low, 0.174),
            at(-0.101, low, 0.174),
        ],
        kraft * 0.37,
        Edge,
    );
    for s in [-1., 1.] {
        let wall = |y: f32, z: f32| {
            let t = (y - low) / -low;
            at(s * (0.101 + t * (wide - 0.101)), y, z * (0.174 + t * 0.010))
        };
        for (a, b, c) in [
            (low, -0.246, kraft * 0.65),
            (-0.246, -0.225, ink),
            (-0.225, -0.217, kraft * 1.22),
            (-0.217, -0.213, ink),
            (-0.213, -0.020, kraft),
            (-0.020, -0.011, kraft * 0.84),
            (-0.011, 0., kraft * 1.12),
        ] {
            panel(
                [wall(a, -1.), wall(b, -1.), wall(b, 1.), wall(a, 1.)],
                c,
                Wall(s, [a, b]),
            );
        }
        for z in [-1., 1.] {
            let edge = wall(0., z);
            let crease = at(0., -0.018, z * if open { 0.168 } else { 0.143 });
            panel(
                [wall(low, z), edge, crease, at(0., low, z * 0.174)],
                kraft * if z * s > 0. { 0.73 } else { 0.86 },
                Pleat,
            );
            if z > 0. {
                let seam = Vec3::X * (s * 0.007);
                panel(
                    [edge, edge - seam, wall(0., -z) - seam, wall(0., -z)],
                    kraft * 1.18,
                    Edge,
                );
            }
            let folded = s < 0.;
            // A twisted strip shows the full width of the strap along the
            // broad side of the bag. It rolls edge-on to enter the fist.
            let straight = Vec3::new(0.0025, 0., z * 0.0065);
            let hook = Vec3::X * 0.0037;
            let rest = 0.00045;
            let loop_path = if folded {
                [
                    (wall(-0.010, z * 0.56), straight),
                    (at(-wide - 0.019, -0.026, z * 0.102), straight),
                    (at(-wide - 0.025, -0.098, z * 0.067), Vec3::Y * 0.004),
                    (at(-wide - 0.023, -0.119, z * 0.033), Vec3::Y * 0.004),
                    (at(-wide - 0.020, -0.122, 0.), Vec3::Y * 0.004),
                ]
            } else {
                // The wrist turns palm-up under load. The two sides
                // stop following the fist at different heights.
                let mid = if !open {
                    Vec3::new(0.056, -0.059, z * 0.088)
                } else if z > 0. {
                    Vec3::new(-0.018, -0.048, 0.083)
                } else {
                    Vec3::new(-0.018, -0.107, -0.069)
                };
                [
                    (wall(-0.010, z * 0.56), straight),
                    (mid, straight),
                    (
                        Vec3::new(if z > 0. { 0.005 } else { 0. }, -0.00455, z * 0.065),
                        hook,
                    ),
                    (Vec3::new(0.002, rest, z * 0.033), hook),
                    (Vec3::new(0.002, rest, 0.), hook),
                ]
            };
            for pair in loop_path.windows(2) {
                let [(a, wa), (b, wb)] = [pair[0], pair[1]];
                panel([a - wa, a + wa, b + wb, b - wb], kraft * 0.95, Strap);
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.compute_flat_normals();
    (mesh, pin)
}

fn paper() -> Mesh {
    use bevy::mesh::{VertexAttributeValues::Float32x3, morph::MorphAttributes};
    let (mut mesh, pins) = pattern(false);
    let (opened, _) = pattern(true);
    let (Some(Float32x3(p)), Some(Float32x3(n)), Some(Float32x3(q)), Some(Float32x3(d))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        opened.attribute(Mesh::ATTRIBUTE_POSITION),
        opened.attribute(Mesh::ATTRIBUTE_NORMAL),
    ) else {
        return mesh;
    };
    let mut targets = vec![MorphAttributes::default(); pins.len() * BASIS];
    for (i, pin) in pins.iter().enumerate() {
        let opening = &mut targets[SPREAD * pins.len() + i];
        opening.position = Vec3::from_array(q[i]) - Vec3::from_array(p[i]);
        opening.normal = Vec3::from_array(d[i]) - Vec3::from_array(n[i]);
        if !pin {
            continue;
        }
        for col in 0..3 {
            for row in 0..3 {
                let change = &mut targets[(3 * col + row) * pins.len() + i];
                change.position[row] = p[i][col];
                change.normal[row] = n[i][col];
            }
        }
    }
    mesh.set_morph_targets(targets);
    mesh
}

pub(in crate::character_cast) fn prepare(
    mut cmd: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    cmd.spawn((
        Name::new("Shop • paper bag"),
        crate::footfall_audio::CounterSource::Paper(CLOSED_RIM),
        Bag,
        Mesh3d(meshes.add(paper())),
        MeshMorphWeights::Value {
            weights: vec![0.; BASIS],
        },
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.94,
            reflectance: 0.22,
            base_color_texture: Some(images.add(paper_map())),
            ..default()
        })),
        Visibility::Hidden,
        Transform::default(),
    ));
}

pub(in crate::character_cast) fn carrying(e: &Expedition) -> bool {
    e.is_archviz()
        && e.proc_interior.is_none()
        && !e.force_exterior
        && !e.world.inventory().is_empty()
        && crate::explorer_figure::active_routine_props(&e.world)[0]
            == Some(RoutinePropKind::GroceryBag)
}

// A loaded bag needs a little space beside the thigh. Rotate the
// upper arm about the shoulder, preserving elbow flexion and hand pose.
// In front of the body the other hand needs to reach through the lip.
fn clear_thigh(shoulder: Vec3, handle: Vec3, body: GlobalTransform, open: f32) -> Option<Quat> {
    let facing = Quat::from_rotation_y(body.rotation().to_euler(EulerRot::YXZ).0);
    let arm = facing.inverse() * (handle - shoulder);
    let center = (facing.inverse() * (shoulder - body.translation())).x;
    let radius = arm.x.hypot(arm.y);
    if arm.y >= 0. || radius < 0.08 || arm.x + center >= 0.332 {
        return None;
    }
    let want = ((0.332 - center) / radius).clamp(-0.99, 0.99).asin();
    let forward = (facing.inverse() * (handle - body.translation())).z;
    let angle = (want - arm.x.atan2(-arm.y)).clamp(0., 0.28)
        * (1. - super::smooth(open, 0.42, 0.91))
        * (1. - super::smooth(forward, 0.234, 0.337));
    (angle > 0.0001).then(|| Quat::from_axis_angle(facing * Vec3::Z, angle))
}

fn ease(
    helper: &TransformHelper,
    parents: &Query<&ChildOf>,
    names: &Query<&Name>,
    wrist: Entity,
    grip: Vec3,
    root: GlobalTransform,
    open: f32,
) -> Option<(Entity, Quat)> {
    let fore = parents.get(wrist).ok()?.parent();
    let upper = parents.get(fore).ok()?.parent();
    if names.get(fore).ok()?.as_str() != "L_Forearm"
        || names.get(upper).ok()?.as_str() != "L_UpperArm"
    {
        return None;
    }
    let tf = helper.compute_global_transform(upper).ok()?;
    let turn = clear_thigh(tf.translation(), grip, root, open)?;
    let base = helper
        .compute_global_transform(parents.get(upper).ok()?.parent())
        .ok()?;
    Some((upper, base.rotation().inverse() * turn * tf.rotation()))
}

fn carry(arm: GlobalTransform, body: GlobalTransform, open: f32) -> Transform {
    let anchor = arm.transform_point(GRIP);
    let yaw = body.rotation().to_euler(EulerRot::YXZ).0;
    let facing = Quat::from_rotation_y(yaw);
    let reach = facing.inverse() * (anchor - body.translation());
    // Keep the handles fixed. Move the bottom slightly away from the knee.
    let roll = ((0.365 - reach.x) * 2.6).clamp(0.05, 0.32);
    let swing = (reach.z * 0.66).clamp(-0.25, 0.25);
    Transform::from_translation(anchor).with_rotation(
        facing
            * Quat::from_rotation_z(roll * (1. - open))
            * Quat::from_rotation_x(swing * (1. - open)),
    )
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(in crate::character_cast) fn sync(
    exp: Option<Res<Expedition>>,
    mut legacy: Query<(&RoutineProp, &mut Visibility), Without<Bag>>,
    mut bags: Query<
        (
            Entity,
            &mut Visibility,
            &mut MeshMorphWeights,
            &mut crate::footfall_audio::CounterSource,
        ),
        With<Bag>,
    >,
    players: Query<
        &Visibility,
        (
            With<PlayerCastActorRoot>,
            Without<Bag>,
            Without<RoutineProp>,
        ),
    >,
    wrists: Query<(Entity, &Wrist, &Children)>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    mut layer: ResMut<ArmLayer>,
    mut set: ParamSet<(TransformHelper, Query<&mut Transform>)>,
) {
    let Ok((bag, mut visible, mut folds, mut source)) = bags.single_mut() else {
        return;
    };
    let mut find = || {
        let e = exp.as_deref().filter(|e| e.is_archviz())?;
        for (tag, mut vis) in &mut legacy {
            if tag.0 == RoutinePropKind::GroceryBag {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
        if !carrying(e) {
            return None;
        }
        let (wrist, tag, kids) = wrists.single().ok()?;
        if *players.get(tag.0).ok()? == Visibility::Hidden {
            return None;
        }
        let helper = set.p0();
        let hand = helper.compute_global_transform(wrist).ok()?;
        let root = helper.compute_global_transform(tag.0).ok()?;
        Some((wrist, hand, root, kids))
    };
    let Some((wrist, mut hand, root, kids)) = find() else {
        visible.set_if_neq(Visibility::Hidden);
        return;
    };
    let open = layer.pickup.as_ref().map_or(0., |load| load.open);
    if let Some((upper, turn)) = ease(
        &set.p0(),
        &parents,
        &names,
        wrist,
        hand.transform_point(GRIP),
        root,
        open,
    ) {
        layer.overlay(upper, turn, 1., &mut set.p1());
        let Ok(adjusted) = set.p0().compute_global_transform(wrist) else {
            visible.set_if_neq(Visibility::Hidden);
            return;
        };
        hand = adjusted;
    }
    let mut arm = Limb::default();
    for kid in kids.iter() {
        if let Ok(n) = names.get(kid)
            && let Some(part) = n.as_str().strip_prefix("L_")
        {
            arm.bind(part, kid);
        }
    }
    let mut transforms = set.p1();
    Digits::handle().apply(&arm, 1., &mut layer, &mut transforms);
    if let Ok(mut tf) = transforms.get_mut(bag) {
        tf.set_if_neq(carry(hand, root, open));
        if let Some(load) = layer.pickup.as_mut() {
            load.paper = Some(*tf);
        }
        // The opening moves by a hand span while packing. Use the
        // same coefficient as the two edges of the paper below the loop.
        source.set_if_neq(crate::footfall_audio::CounterSource::Paper(
            CLOSED_RIM.lerp(MOUTH, open),
        ));
        let next = fold_weights(tf.rotation, hand.rotation(), open);
        if matches!(&*folds, MeshMorphWeights::Value{weights} if weights.len()==BASIS && weights.as_slice()!=next)
            && let MeshMorphWeights::Value { weights } = &mut *folds
        {
            weights.copy_from_slice(&next);
        }
        visible.set_if_neq(Visibility::Inherited);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn grip_survives_aim_changes_and_the_bag_stays_upright() {
        for phase in [0., 1., 2., 3.] {
            let body =
                Transform::from_xyz(-12., 18., 1.).with_rotation(Quat::from_rotation_y(phase));
            let wrist =
                Transform::from_translation(body.transform_point(Vec3::new(0.28, 0.93, 0.05)))
                    .with_rotation(body.rotation * Quat::from_rotation_x(2. * phase));
            let pose = carry(wrist.into(), body.into(), 0.);
            assert!(
                pose.translation
                    .distance(wrist.transform_point(Vec3::new(0.035, 0.103, -0.008)))
                    < 1e-5
            );
            assert!((pose.rotation * Vec3::Y).y > 0.91);
            let fold = fold_matrix(pose.rotation, wrist.rotation);
            for tip in [-0.065, 0.065] {
                let p = Vec3::new(0.002, 0.00025, tip);
                let desired = wrist.transform_point(Vec3::new(0.033, 0.10275, tip - 0.008));
                let held = pose.transform_point(p + fold * p);
                assert!(held.distance(desired) < 1e-5);
            }
        }
    }
    #[test]
    fn loaded_arm_clears_the_thigh_without_lengthening_or_disturbing_the_opening() {
        for turn in [0., 1.25, -2.43, 2.84] {
            let body = Transform::from_xyz(6., -14., 2.).with_rotation(Quat::from_rotation_y(turn));
            let upper = body.transform_point(Vec3::new(0.188, 1.461, -0.120));
            let grip = body.transform_point(Vec3::new(0.232, 0.911, 0.053));
            let fix = clear_thigh(upper, grip, body.into(), 0.).unwrap();
            let revised = upper + fix * (grip - upper);
            let local = body.rotation.inverse() * (revised - body.translation);
            assert!((local.x - 0.332).abs() < 1e-5);
            assert!((grip.distance(upper) - revised.distance(upper)).abs() < 1e-5);
            assert!(clear_thigh(upper, grip, body.into(), 1.).is_none());
            assert!(clear_thigh(upper, revised, body.into(), 0.).is_none());
        }
    }

    #[test]
    fn a_single_loop_stays_in_the_fist_and_the_spare_hangs_outside() {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        let m = paper();
        let (spread, pins) = pattern(true);
        let Some(Float32x3(a)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(Float32x3(b)) = spread.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let targets = m.get_morph_targets().unwrap();
        let wrist = Quat::from_rotation_x(-1.32) * Quat::from_rotation_z(std::f32::consts::PI);
        let mut vertices = [0; 3];
        for amount in [0., 0.5, 1.] {
            let weights = fold_weights(Quat::IDENTITY, wrist, amount);
            for (i, &v) in a.iter().enumerate() {
                let p = Vec3::from_array(v);
                let q = Vec3::from_array(b[i]);
                let result = weights
                    .iter()
                    .zip(targets.chunks_exact(a.len()))
                    .fold(p, |v, (s, t)| v + t[i].position * *s);
                let held = wrist * Vec3::new(-p.x, -p.y, p.z);
                let want = if pins[i] {
                    vertices[0] += 1;
                    held
                } else {
                    if q.x < MOUTH.x - 0.140 {
                        vertices[1] += 1;
                        assert!(q.y < MOUTH.y && p.x < -0.100 && p.y < -0.116);
                    } else {
                        vertices[2] += 1;
                    }
                    p.lerp(q, amount)
                };
                assert!(result.distance(want) < 1e-6);
            }
        }
        assert!(vertices.iter().all(|v| *v > 0));
    }

    #[test]
    fn sound_origin_matches_both_edges_as_the_bag_opens() {
        use bevy::mesh::VertexAttributeValues::Float32x3;
        let mesh = paper();
        let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let targets = mesh.get_morph_targets().unwrap();
        let disp = &targets[p.len() * SPREAD..];
        for open in [0., 0.17, 0.81, 1.] {
            let center = CLOSED_RIM.lerp(MOUTH, open);
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = -min;
            for (v, d) in p.iter().zip(disp) {
                let corner = Vec3::from_array(*v) + d.position * open;
                if corner.z.abs() > 0.1839 && (corner.y - center.y).abs() < 0.00001 {
                    min = min.min(corner);
                    max = max.max(corner);
                }
            }
            assert!(min.midpoint(max).distance(center) < 0.00001);
        }
    }

    #[test]
    fn produce_print_is_outside_and_survives_the_fold() {
        use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3};
        let (a, _) = pattern(false);
        let (b, _) = pattern(true);
        let vertex_uv = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(Float32x2(uv)) => uv.clone(),
            _ => panic!(),
        };
        let uv = vertex_uv(&a);
        assert_eq!(uv, vertex_uv(&b));
        assert!(uv.iter().flatten().all(|s| (0.0..=1.0).contains(s)));
        for mesh in [a, b] {
            let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Float32x3(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
                panic!()
            };
            let midpoint = (p[0][0] + p[1][0]) * 0.5;
            let mut halves = [0; 2];
            for i in 0..uv.len() {
                if uv[i][1] < 0.75 && uv[i][0] > 0.5 {
                    let x = p[i][0] - midpoint;
                    assert!(x * n[i][0] > 0.);
                    halves[usize::from(x > 0.)] += 1;
                }
            }
            assert_eq!(halves, [21, 21]);
        }
        let print = wrapping();
        let atlas = lining(print.clone());
        assert_eq!(atlas.len(), 256 * 256 * 4);
        assert!(
            atlas[print.len()..]
                .chunks_exact(4)
                .all(|p| p[0] == p[1] && p[0] == p[2] && p[3] == 255)
        );
        let inside: Vec<_> = uv.iter().filter(|p| p[1] > 0.75).collect();
        assert!(inside.iter().all(|v| v[1] > 0.754) && inside.iter().any(|v| v[0] > 0.9));
        assert_eq!(print.len(), (SHEET.0 * SHEET.1 * 4) as usize);
        assert!(print.chunks_exact(4).all(|v| v[3] == 255));
        // The print is sRGB. Check contrast after decoding, over an
        // area large enough to read through the natural flecks in the ink.
        let mut fruit = 0;
        let mut border = 0;
        for (i, pixel) in print.chunks_exact(4).enumerate() {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
            let dye = Color::srgb_u8(r, g, b).to_linear();
            let paint = dye.red > 3. * dye.green;
            let leaf = dye.green > 2. * dye.red;
            if paint || leaf {
                let u = i % SHEET.0 as usize;
                let v = i / SHEET.0 as usize;
                assert!((72..184).contains(&u) && (31..143).contains(&v));
                fruit += usize::from(paint);
                border += usize::from(leaf);
            }
        }
        assert!((1150..1700).contains(&fruit), "red pixels: {fruit}");
        assert!((900..1800).contains(&border), "green pixels: {border}");
    }

    #[test]
    fn no_degenerate_faces_in_folded_paper() {
        use bevy::mesh::VertexAttributeValues;
        let m = paper();
        let Some(VertexAttributeValues::Float32x3(n)) = m.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!()
        };
        assert!(n.len() < 480 && n.iter().all(|v| Vec3::from_array(*v).is_normalized()));
    }
}
