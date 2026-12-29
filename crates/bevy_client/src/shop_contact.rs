//! Close-range contact in the filled light of a shop. The floor finish is
//! fixed. A moving ankle controls the width and density of the penumbra.
//! The shade belongs to the foot, so retiring a streamed rig retires it too.
use super::{
    ActorFootwearAttached, CastMaterialPolished, LivingResidentActorRoot, PlayerCastActorRoot,
    SimCastActor,
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    transform::helper::TransformHelper,
};

#[derive(Component)]
pub(super) struct Contact;

const STEPS: usize = 16;
pub(super) struct Finish {
    mesh: Handle<Mesh>,
    density: [Handle<StandardMaterial>; STEPS],
}

// A short dark core beneath the sole with a broader, weak contribution
// from the calf. The vertex weights fall to zero before the mesh boundary.
fn penumbra() -> Mesh {
    const N: u32 = 16;
    let mut positions = vec![[0., 0., 0.]];
    let mut colors: Vec<[f32; 4]> = vec![[1., 1., 1., 0.81]];
    let mut indices = Vec::new();
    for (k, (half_width, half_length, a)) in [
        (0.043, 0.107, 0.74),
        (0.064, 0.141, 0.56),
        (0.087, 0.167, 0.37),
        (0.13, 0.205, 0.236),
        (0.23, 0.29, 0.134),
        (0.37, 0.415, 0.058),
        (0.55, 0.59, 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        let start = positions.len() as u32;
        for i in 0..N {
            let t = std::f32::consts::TAU * i as f32 / N as f32;
            positions.push([half_width * t.cos(), 0., half_length * t.sin()]);
            colors.push([1., 1., 1., a]);
            let r = start + i;
            let s = start + (i + 1) % N;
            if k == 0 {
                indices.extend([0, s, r]);
            } else {
                indices.extend([r - N, s - N, s, r - N, s, r]);
            }
        }
    }
    let normals = vec![[0., 1., 0.]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

impl Finish {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        Self {
            mesh: meshes.add(penumbra()),
            density: std::array::from_fn(|index| {
                materials.add(StandardMaterial {
                    base_color: Color::linear_rgba(
                        0.001,
                        0.001,
                        0.002,
                        (index + 1) as f32 / STEPS as f32,
                    ),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })
            }),
        }
    }
}

fn impression(foot: GlobalTransform, root: GlobalTransform) -> Option<(Transform, usize)> {
    let size = root.affine().matrix3.y_axis.length();
    if !(0.5..=1.6).contains(&size) {
        return None;
    }
    let floor = root.translation().y;
    let ankle = foot.translation();
    // Canonical CC0 v3 `L_Foot`/`R_Foot` local +Y runs down-forward toward `ToeBase`.
    // Keep the contact flat even during a heel lift, bank or change in heading.
    let axis = foot.rotation() * Vec3::Y;
    let forward = axis.with_y(0.).try_normalize()?;
    let heel = ((ankle.y - floor) / size - 0.088).max(0.);
    let toe = ((ankle.y - floor) / size + axis.y * 0.142 - 0.014).max(0.);
    let clearance = heel.min(toe) * 0.70 + (heel + toe) * 0.15;
    let lift = crate::shop_encounter::smooth(clearance, 0.004, 0.158);
    let density = ((1. - lift.sqrt() * 0.64 - lift * 0.36) * STEPS as f32).round() as usize;
    if density == 0 {
        return None;
    }
    let center = (0.066 + (heel - toe).clamp(-0.055, 0.075) * 0.63) * size;
    let point = (ankle + forward * center).with_y(floor + 0.004);
    let shade = Transform::from_translation(point)
        .with_rotation(Quat::from_rotation_y(forward.x.atan2(forward.z)))
        .with_scale(Vec3::new(1. + 0.55 * lift, 1., 1. + 0.23 * lift) * size);
    Some((
        GlobalTransform::from(shade).reparented_to(&foot),
        density - 1,
    ))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn ground(
    mut commands: Commands,
    exp: Option<Res<crate::Expedition>>,
    mut finish: Local<Option<Finish>>,
    mut active: Local<bool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut feet: Query<(Entity, &mut ActorFootwearAttached)>,
    actors: Query<&SimCastActor, Or<(With<LivingResidentActorRoot>, With<PlayerCastActorRoot>)>>,
    mut set: ParamSet<(
        TransformHelper,
        Query<
            (
                &mut Transform,
                &mut Visibility,
                &mut MeshMaterial3d<StandardMaterial>,
            ),
            With<Contact>,
        >,
    )>,
) {
    let enabled = exp.as_deref().is_some_and(|e| {
        e.is_archviz()
            && crate::shop_encounter::in_shop(e)
            && e.world.player_level() == 0
            && !e.force_exterior
    });
    if !enabled && !*active {
        return;
    }
    *active = enabled;
    for (entity, mut tag) in &mut feet {
        let sample = (|| {
            if !enabled || !actors.get(tag.owner).ok()?.is_lod0 {
                return None;
            }
            let helper = set.p0();
            let root = helper.compute_global_transform(tag.owner).ok()?;
            let foot = helper.compute_global_transform(entity).ok()?;
            impression(foot, root)
        })();
        let Some((local, level)) = sample else {
            if let Some(id) = tag.contact
                && let Ok((_, mut visibility, _)) = set.p1().get_mut(id)
            {
                visibility.set_if_neq(Visibility::Hidden);
            }
            continue;
        };
        let shared = finish.get_or_insert_with(|| Finish::new(&mut meshes, &mut materials));
        let tint = MeshMaterial3d(shared.density[level].clone());
        if let Some(id) = tag.contact
            && let Ok((mut tf, mut visibility, mut mat)) = set.p1().get_mut(id)
        {
            tf.set_if_neq(local);
            visibility.set_if_neq(Visibility::Inherited);
            if mat.0 != tint.0 {
                *mat = tint;
            }
        } else {
            tag.contact = Some(
                commands
                    .spawn((
                        Name::new("Sole contact"),
                        Contact,
                        CastMaterialPolished,
                        NotShadowCaster,
                        Mesh3d(shared.mesh.clone()),
                        tint,
                        local,
                        Visibility::Inherited,
                        ChildOf(entity),
                    ))
                    .id(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sole_contact_follows_a_banked_ankle_on_the_actual_storey_and_fades_when_lifted() {
        let root = GlobalTransform::from_translation(Vec3::new(8., 28.296, 7.));
        for yaw in [0., 1.6, -2.] {
            let turn =
                Quat::from_rotation_y(yaw) * Quat::from_rotation_x(std::f32::consts::TAU / 3.);
            let ankle = |h: f32| {
                GlobalTransform::from(Transform::from_xyz(8.1, 28.296 + h, 7.1).with_rotation(turn))
            };
            let pose = ankle(0.086);
            let (local, dense) = impression(pose, root).expect("grounded sole");
            let ground = pose.mul_transform(local);
            assert!((ground.translation().y - 28.300).abs() < 0.00001);
            assert!((ground.rotation() * Vec3::Y).distance(Vec3::Y) < 0.001);
            assert!(
                (ground.rotation() * Vec3::Z).dot(Quat::from_rotation_y(yaw) * Vec3::Z) > 0.999
            );
            assert!(
                dense
                    > impression(ankle(0.161), root)
                        .expect("partially raised heel")
                        .1
            );
            assert!(impression(ankle(0.30), root).is_none());
        }
    }

    #[test]
    fn every_ring_faces_the_camera_side_of_the_floor() {
        let mesh = penumbra();
        let p = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .expect("foot shadow vertex positions")
            .as_float3()
            .expect("foot shadow positions are XYZ");
        let indices: Vec<_> = mesh
            .indices()
            .expect("foot shadow triangulation")
            .iter()
            .collect();
        for tri in indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p[tri[i]]));
            assert!((b - a).cross(c - a).y > 0.);
        }
    }

    #[test]
    fn cc0_v3_foot_bind_pose_produces_grounded_sole_contact_and_fades_on_lift() {
        let root = GlobalTransform::from_translation(Vec3::new(3.0, 0.0, -2.0));
        // Exact CC0 v3 `L_Foot` world bind orientation (+Y = (+0.037, -0.457, +0.889), y = 0.071 m).
        let cc0_foot_rot =
            Quat::from_rotation_arc(Vec3::Y, Vec3::new(0.037, -0.457, 0.889).normalize());
        let grounded = GlobalTransform::from(
            Transform::from_xyz(3.132, 0.071, -1.990).with_rotation(cc0_foot_rot),
        );
        let lifted = GlobalTransform::from(
            Transform::from_xyz(3.132, 0.165, -1.990).with_rotation(cc0_foot_rot),
        );
        let high = GlobalTransform::from(
            Transform::from_xyz(3.132, 0.320, -1.990).with_rotation(cc0_foot_rot),
        );
        let (local, dense_ground) = impression(grounded, root).expect("grounded CC0 v3 foot");
        let contact_world = grounded.mul_transform(local);
        assert!((contact_world.translation().y - 0.004).abs() < 1e-4);
        let (_, dense_lifted) = impression(lifted, root).expect("partially lifted CC0 v3 foot");
        assert!(dense_ground > dense_lifted);
        assert!(impression(high, root).is_none());
    }
}
