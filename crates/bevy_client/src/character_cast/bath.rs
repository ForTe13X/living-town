//! A skinned, opaque bath wrap takes the place of the entire street
//! outfit. It covers a cut-away body at every camera angle. Hair, face,
//! hands and feet keep their own mesh, joints and expression bindings.

use super::{
    CastMaterialPolished, Cc0OriginalBodyMesh, CharacterCastAssets, FabricWeaveKind,
    LivingResidentActorRoot, ModularWardrobeAttached, PlayerCastActorRoot, SimCastActor,
    WardrobeAttachedGarment, apply_skin_anatomical_micro_shading, build_openpbr_garment_material,
    cull_mesh_triangles_in_y_band, physique::Build,
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues, skinning::SkinnedMesh},
    prelude::*,
};
use std::collections::HashMap;

#[derive(Component)]
pub(super) struct Wardrobe {
    actor: Entity,
    build: Build,
    temporary: Option<Change>,
}

impl Wardrobe {
    pub fn new(actor: Entity, build: Build) -> Self {
        Self {
            actor,
            build,
            temporary: None,
        }
    }
}

struct Change {
    normal: Handle<Mesh>,
    garments: Vec<(Entity, Visibility)>,
    wrap: Entity,
}

struct Set {
    visible_skin: Handle<Mesh>,
    wrap: Handle<Mesh>,
}

#[derive(Default)]
pub(super) struct Sets {
    outfits: HashMap<(AssetId<Mesh>, Build), Set>,
    terry: Option<Handle<StandardMaterial>>,
}

/// Vertex indices and face morphs are shared across the two body meshes.
/// Retain the shoulders above the folded edge, including on the 38-joint rig.
fn uncovered_parts(mesh: &Mesh) -> Mesh {
    let mut parts = mesh.clone();
    cull_mesh_triangles_in_y_band(&mut parts, 0.555, 1.327, Some(0.216));
    // A coarse triangle can span the hem or shoulder and still reach
    // the covered core. Never retain those faces, even on a distant rig.
    super::cull_mesh_triangles_in_y_band_any_vertex(&mut parts, 0.635, 1.23, Some(0.146), None);
    apply_skin_anatomical_micro_shading(&mut parts);
    parts
}

/// Bind by name. The near rig has additional spine and twist joints
/// which change the bone indices on the walking-distance skeleton.
struct Rig {
    left: u16,
    right: u16,
    spine: Vec<(f32, u16)>,
}

impl Rig {
    fn map(index: impl Fn(&str) -> Option<u16>) -> Option<Self> {
        let hips = index("Hips")?;
        let chest = index("Chest")?;
        let mut spine = vec![(0.907, hips), (0.989, index("Spine")?)];
        for (name, y) in [("Spine1", 1.058), ("Spine2", 1.135)] {
            if let Some(j) = index(name) {
                spine.push((y, j));
            }
        }
        spine.push((1.284, chest));
        Some(Self {
            left: index("L_Thigh")?,
            right: index("R_Thigh")?,
            spine,
        })
    }

    fn bind(&self, p: Vec3) -> ([u16; 4], [f32; 4]) {
        let (waist, hips) = self.spine[0];
        if p.y <= waist {
            // The loose hem follows the nearer leg. Blend across the
            // centre so a raised knee cannot split the front panel.
            let hem = ((waist - p.y) / 0.31).clamp(0., 1.);
            let left = (0.5 + p.x * 5.).clamp(0., 1.);
            return (
                [hips, self.left, self.right, 0],
                [1. - hem, hem * left, hem * (1. - left), 0.],
            );
        }
        for interval in self.spine.windows(2) {
            let (a, l) = interval[0];
            let (b, h) = interval[1];
            if p.y <= b {
                let t = (p.y - a) / (b - a);
                return ([l, h, 0, 0], [1. - t, t, 0., 0.]);
            }
        }
        (
            [self.spine.last().expect("chest").1, 0, 0, 0],
            [1., 0., 0., 0.],
        )
    }
}

// Cross sections from the turned hem to the folded upper edge, in
// character metres. Each entry gives height, two radii and centre Z.
const BANDS: &[[f32; 4]] = &[
    [0.510, 0.194, 0.142, 0.024],
    [0.482, 0.216, 0.159, 0.024],
    [0.491, 0.218, 0.161, 0.024],
    [0.519, 0.217, 0.158, 0.024],
    [0.532, 0.216, 0.157, 0.024],
    [0.546, 0.215, 0.156, 0.024],
    [0.595, 0.212, 0.153, 0.024],
    [0.651, 0.210, 0.149, 0.022],
    [0.707, 0.208, 0.146, 0.018],
    [0.765, 0.207, 0.145, 0.014],
    [0.820, 0.205, 0.145, 0.010],
    [0.878, 0.198, 0.141, 0.008],
    [0.932, 0.187, 0.136, 0.010],
    [0.987, 0.170, 0.129, 0.019],
    [1.042, 0.159, 0.119, 0.028],
    [1.097, 0.151, 0.115, 0.032],
    [1.152, 0.158, 0.117, 0.033],
    [1.207, 0.173, 0.126, 0.030],
    [1.262, 0.179, 0.132, 0.025],
    [1.300, 0.180, 0.132, 0.023],
    [1.301, 0.191, 0.142, 0.023],
    [1.312, 0.193, 0.144, 0.023],
    [1.326, 0.192, 0.142, 0.022],
    [1.372, 0.189, 0.136, 0.019],
    [1.383, 0.181, 0.130, 0.019],
    [1.371, 0.135, 0.093, 0.019],
];

fn fold(section: [f32; 4], angle: f32) -> Vec3 {
    let [y, x, z, centre] = section;
    let (s, c) = angle.sin_cos();
    let pleat = 0.004 * (angle * 11. + 2.1 * y).sin() + 0.002 * (angle * 7. - 3. * y).sin();
    let flap = ((angle - 0.55 - 0.19 * y).cos().max(0.)).powi(96);
    let tuck = 0.016 * flap;
    let drop = (0.012 * (angle * 3.).sin() + 0.009 * flap) * ((0.88 - y) * 3.).clamp(0., 1.);
    Vec3::new(
        (x + pleat + tuck) * s,
        y - drop,
        (z + pleat + tuck) * c + centre,
    )
}

// The vertically ribbed wardrobe weave supplies the small-scale loops.
// Keep the broader dyed stripes and lapel shadows in the cloth itself.
fn yarn(row: usize, angle: f32) -> [f32; 4] {
    let teal = Vec3::new(0.072, 0.33, 0.34);
    let cream = Vec3::new(0.92, 0.88, 0.74);
    let slate = Vec3::new(0.024, 0.098, 0.125);
    let dye = match row {
        1 | 2 | 5 | 21 | 24 | 25 => cream,
        0 | 3 | 19 | 20 | 22 => slate,
        4 | 23 => teal.lerp(cream, 0.28),
        _ => teal,
    };
    let lap = angle - 0.55 - 0.19 * BANDS[row][0];
    let edge = (lap + 0.012).cos().max(0.).powi(180);
    let shade = (lap - 0.14).cos().max(0.).powi(130);
    let colour = dye.lerp(cream, 0.16 * edge) * (1. - 0.48 * shade);
    colour.extend(1.).to_array()
}

const SIDES: usize = 54;

fn wrap(rig: &Rig) -> Mesh {
    // Sew adjacent panels together. Split only the back seam for UVs,
    // with exactly the same position, rig weights and normals on both sides.
    let columns = SIDES + 1;
    let count = BANDS.len() * columns;
    let mut points = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    let mut tangents = Vec::with_capacity(count);
    let mut uv = Vec::with_capacity(count);
    let mut colours = Vec::with_capacity(count);
    let mut joints = Vec::with_capacity(count);
    let mut weights = Vec::with_capacity(count);
    let mut indices = Vec::with_capacity((BANDS.len() - 1) * SIDES * 6);
    for c in 0..columns {
        let angle = std::f32::consts::TAU * ((c % SIDES) as f32 / SIDES as f32 - 0.5);
        let mut distance = 0.;
        for (r, &band) in BANDS.iter().enumerate() {
            let p = fold(band, angle);
            let prev = fold(BANDS[r.saturating_sub(1)], angle);
            let next = fold(BANDS[(r + 1).min(BANDS.len() - 1)], angle);
            let rise = (p - prev).normalize_or_zero() + (next - p).normalize_or_zero();
            let tangent = (fold(band, angle + 0.012) - fold(band, angle - 0.012)).normalize();
            let (bones, influence) = rig.bind(p);
            distance += p.distance(prev);
            points.push(p.to_array());
            normals.push(tangent.cross(rise).normalize().to_array());
            tangents.push(tangent.extend(1.).to_array());
            uv.push([c as f32 / SIDES as f32, distance / 1.12]);
            colours.push(yarn(r, angle));
            joints.push(bones);
            weights.push(influence);
            if r + 1 < BANDS.len() && c < SIDES {
                let a = (c * BANDS.len() + r) as u32;
                let b = a + BANDS.len() as u32;
                indices.extend([a, b, b + 1, a, b + 1, a + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(joints),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
    .with_inserted_indices(Indices::U32(indices))
}

/// Resolve only visible rig owners. Resident identity survives ECS slot
/// reuse, and the controlled character may change during a visit.
fn wrapped(
    world: &sandbox_world::Sandbox,
    player: bool,
    resident: Option<&LivingResidentActorRoot>,
    actor: &SimCastActor,
) -> bool {
    let id = if player {
        world.active_protagonist_id()
    } else if let Some(resident) = resident
        && actor.desired_posture == sandbox_world::site_cast_sim::ActorPosture::TakeShower
        && let Some(id) = world.agent_store().slot_for_stable_id(resident.0)
    {
        id
    } else {
        return false;
    };
    world
        .agent_shower_phase(id)
        .is_some_and(|phase| phase.wearing_wrap())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync(
    mut commands: Commands,
    expedition: Option<Res<crate::Expedition>>,
    assets: Option<Res<CharacterCastAssets>>,
    mut sets: Local<Sets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    actors: Query<(
        Has<PlayerCastActorRoot>,
        Option<&LivingResidentActorRoot>,
        &SimCastActor,
    )>,
    mut bodies: Query<
        (
            &mut Wardrobe,
            &Cc0OriginalBodyMesh,
            &mut Mesh3d,
            &SkinnedMesh,
            &ChildOf,
        ),
        With<ModularWardrobeAttached>,
    >,
    mut clothes: Query<(&Name, &mut Visibility), With<WardrobeAttachedGarment>>,
    names: Query<&Name>,
    children: Query<&Children>,
) {
    for (mut wardrobe, base, mut skin, rig, parent) in &mut bodies {
        let wants_wrap = expedition.as_ref().is_some_and(|exp| {
            actors
                .get(wardrobe.actor)
                .is_ok_and(|(player, resident, actor)| wrapped(&exp.world, player, resident, actor))
        });
        if wants_wrap == wardrobe.temporary.is_some() {
            continue;
        }
        if let Some(change) = wardrobe.temporary.take() {
            skin.0 = change.normal;
            for (entity, visibility) in change.garments {
                if let Ok((_, mut layer)) = clothes.get_mut(entity) {
                    *layer = visibility;
                }
            }
            commands.entity(change.wrap).try_despawn();
            continue;
        }

        // Prepare the replacement completely before hiding any layer.
        // An incomplete or unfamiliar skeleton stays fully dressed.
        let Some(assets) = assets.as_deref() else {
            continue;
        };
        let build = wardrobe.build;
        let Sets { outfits, terry } = &mut *sets;
        let set = match outfits.entry((base.0.id(), build)) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let Some(body) = meshes.get(&base.0) else {
                    continue;
                };
                let Some(layout) = Rig::map(|key| {
                    let index = rig
                        .joints
                        .iter()
                        .position(|&joint| names.get(joint).is_ok_and(|n| n.as_str() == key))?;
                    u16::try_from(index).ok()
                }) else {
                    continue;
                };
                let parts = uncovered_parts(body);
                e.insert(Set {
                    visible_skin: meshes.add(build.fitted(parts)),
                    wrap: meshes.add(build.fitted(wrap(&layout))),
                })
            }
        };
        let Ok(siblings) = children.get(parent.parent()) else {
            continue;
        };
        let mut garments = Vec::new();
        for sibling in siblings.iter() {
            if let Ok((name, mut vis)) = clothes.get_mut(sibling)
                && !name.as_str().starts_with("WardrobeHair")
            {
                garments.push((sibling, *vis));
                *vis = Visibility::Hidden;
            }
        }
        let terry = terry.get_or_insert_with(|| {
            let weave = FabricWeaveKind::RibKnit;
            materials.add(build_openpbr_garment_material(
                Color::WHITE,
                weave,
                assets.fabric_tex_for_weave(weave),
            ))
        });
        let layer = commands
            .spawn((
                Name::new("Bath wrap"),
                Mesh3d(set.wrap.clone()),
                MeshMaterial3d(terry.clone()),
                rig.clone(),
                bevy::camera::visibility::DynamicSkinnedMeshBounds,
                CastMaterialPolished,
                ModularWardrobeAttached,
                WardrobeAttachedGarment,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(parent.parent()),
            ))
            .id();
        wardrobe.temporary = Some(Change {
            normal: std::mem::replace(&mut skin.0, set.visible_skin.clone()),
            wrap: layer,
            garments,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_panel_stays_joined_and_opaque_on_both_skeleton_layouts() {
        for lod in 0..3 {
            let source =
                super::super::rig_test::Rig::load(&format!("cc0_human_v3_sculpt_lod{lod}"));
            let bones = &source.names;
            let layout = Rig::map(|name| bones.iter().position(|k| k == name).map(|j| j as u16))
                .expect("bath joints on the exported skeleton");
            let body = source.mesh(0);
            let visible = uncovered_parts(&body);
            assert_eq!(visible.count_vertices(), body.count_vertices());
            let skin = visible
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
                .expect("skin");
            let faces = visible.indices().expect("indexed body");
            assert!(faces.len() > 100 && faces.len() < body.indices().expect("source").len());
            assert!(faces.iter().all(|i| {
                let [x, y, _] = skin[i];
                x.abs() > 0.146 || !(0.635..=1.23).contains(&y)
            }));
            // The privacy cut is made in canonical space. No build
            // may reintroduce skin triangles or separate the panels.
            for build in [
                Build::Regular,
                Build::Slender,
                Build::Full,
                Build::BroadShoulders,
                Build::BroadHips,
            ] {
                let parts = build.fitted(visible.clone());
                assert!(parts.indices().expect("cut").iter().eq(faces.iter()));
                let cloth = build.fitted(wrap(&layout));
                let points = cloth
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .and_then(|a| a.as_float3())
                    .expect("wrap positions");
                let Some(VertexAttributeValues::Float32x4(colours)) =
                    cloth.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("missing cloth colours")
                };
                assert!(colours.iter().all(|c| c[3] == 1.));
                let rim = points
                    .iter()
                    .filter(|p| p[1] > 1.29)
                    .fold(0_f32, |r, p| r.max(p[0].abs()));
                assert!((0.16..0.23).contains(&rim));
                let attr = |key| cloth.attribute(key).expect("missing wrap vertex attribute");
                let normals = attr(Mesh::ATTRIBUTE_NORMAL)
                    .as_float3()
                    .expect("wrap normals");
                let VertexAttributeValues::Float32x4(tangents) = attr(Mesh::ATTRIBUTE_TANGENT)
                else {
                    panic!("tangents")
                };
                let VertexAttributeValues::Float32x2(uv) = attr(Mesh::ATTRIBUTE_UV_0) else {
                    panic!("UV")
                };
                let VertexAttributeValues::Uint16x4(joints) = attr(Mesh::ATTRIBUTE_JOINT_INDEX)
                else {
                    panic!("joints")
                };
                let VertexAttributeValues::Float32x4(weights) = attr(Mesh::ATTRIBUTE_JOINT_WEIGHT)
                else {
                    panic!("weights")
                };
                let seam = BANDS.len() * SIDES;
                assert_eq!(points.len(), seam + BANDS.len());
                for i in 0..points.len() {
                    let n = Vec3::from_array(normals[i]);
                    let t = Vec4::from_array(tangents[i]).truncate();
                    assert!(n.is_normalized() && t.is_normalized() && n.dot(t).abs() < 0.0001);
                    assert!(joints[i].iter().all(|&j| usize::from(j) < bones.len()));
                    let w = weights[i];
                    assert!(
                        (w.iter().sum::<f32>() - 1.).abs() < 1e-6 && w.iter().all(|&v| v >= 0.)
                    );
                    if i >= seam {
                        let j = i - seam;
                        assert_eq!(uv[i], [1., uv[j][1]]);
                        assert_eq!(points[i], points[j]);
                        assert_eq!(normals[i], normals[j]);
                        assert_eq!(colours[i], colours[j]);
                        assert_eq!(joints[i], joints[j]);
                        assert_eq!(weights[i], weights[j]);
                    }
                }
                // After joining the UV seam, only the inner edges of the
                // top and bottom hems may have a single adjacent triangle.
                let mut uses = HashMap::new();
                let indices: Vec<_> = cloth
                    .indices()
                    .expect("indexed wrap")
                    .iter()
                    .map(|i| i % seam)
                    .collect();
                for tri in indices.chunks_exact(3) {
                    for e in 0..3 {
                        let (a, b) = (tri[e], tri[(e + 1) % 3]);
                        assert_ne!(a, b);
                        *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    }
                }
                assert_eq!(uses.values().filter(|&&n| n == 1).count(), 2 * SIDES);
                for ((a, b), n) in uses {
                    let row = a % BANDS.len();
                    let edge = b % BANDS.len() == row && (row == 0 || row + 1 == BANDS.len());
                    assert_eq!(n, if edge { 1 } else { 2 });
                }
            }
        }
        assert!(Rig::map(|k| (k != "R_Thigh").then_some(1)).is_none());
    }
}
