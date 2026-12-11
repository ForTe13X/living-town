use super::*;
use crate::Expedition;
use sandbox_world::compat_math::window_target_alpha;
use std::collections::BTreeMap;

#[derive(Component)]
pub(crate) struct HallPane {
    pub(crate) tile: Point,
    pub(crate) cutaway: bool,
    pub(crate) alpha: f32,
}
#[derive(Default)]
pub(crate) struct PaneMaterials(BTreeMap<u32, Handle<StandardMaterial>>);
impl PaneMaterials {
    pub(crate) fn new(materials: &mut Assets<StandardMaterial>, kit: &Kit) -> Self {
        let mut bank = BTreeMap::new();
        let style = kit.style(Role::Roof);
        for (x, y) in (-5..=5).flat_map(|x| (-5..=5).map(move |y| (x, y))) {
            for cutaway in [true, false] {
                let alpha = window_target_alpha(1., None, cutaway, Some([x as f32, y as f32]));
                bank.entry(alpha.to_bits()).or_insert_with(|| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgba(
                            0.34 + 0.21 * style.accent[0],
                            0.49 + 0.15 * style.accent[1],
                            0.55 + 0.18 * style.accent[2],
                            alpha,
                        ),
                        alpha_mode: AlphaMode::Blend,
                        cull_mode: None,
                        perceptual_roughness: 0.34,
                        ..default()
                    })
                });
            }
        }
        Self(bank)
    }
}
pub(in crate::assembly_view) fn spawn(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    view: &StoreyView,
) {
    let Some((HotelLayout::Hall(s), cut)) = view.hotel else {
        return;
    };
    let Some(floor) = view.storeys.floor(view.level) else {
        return;
    };
    let y = FLOOR + storey_elevation(view.building.kind, view.level) + 0.018;
    let origin = ground(view.building.id);
    // The occupied guest area has a ceiling light at an actual furnishing
    // position. A corridor sconce is anchored to a modeled entrance.
    let mut anchors = Vec::new();
    if let Some(area) = cut.hall_room {
        let mut slots: Vec<_> = floor
            .props
            .iter()
            .filter(|q| s.space_at(view.seed, q.point, view.level) == Some(area))
            .collect();
        slots.sort_by_key(|q| {
            (
                q.role != worldgen::PropRole::Lamp,
                q.role != worldgen::PropRole::Table,
                q.point,
            )
        });
        for q in slots {
            if anchors
                .iter()
                .all(|a: &Point| a.x.abs_diff(q.point.x) + a.y.abs_diff(q.point.y) >= 7)
            {
                anchors.push(q.point);
            }
            if anchors.len() == 3 {
                break;
            }
        }
    }
    for anchor in anchors {
        cmd.spawn((
            PointLight {
                intensity: 18_000.,
                range: 8.,
                radius: 0.27,
                color: Color::srgb(1., 0.90, 0.77),
                ..default()
            },
            Transform::from_translation(ground(anchor) - origin + Vec3::Y * (y + 2.18)),
            ChildOf(parent),
        ));
    }
    for e in &floor.edges {
        if e.kind != FloorEdgeKind::Window {
            continue;
        }
        let (a, b) = match (floor.cell(e.a), floor.cell(e.b)) {
            (Some(_), None) => (e.a, e.b),
            (None, Some(_)) => (e.b, e.a),
            _ => continue,
        };
        if let Some(room) = s.space_at(view.seed, a, view.level)
            && cut.sight.is_some_and(|o| !o.state(lowrise::finish(room)).1)
        {
            continue;
        }
        let f = face_at(a, b, origin, y);
        let matching = (b.x - a.x) * cut.eye.x + (b.y - a.y) * cut.eye.y > 0;
        let mut mesh = Batch::default();
        f.panel(
            &mut mesh,
            Vec3::new(0., 1.25, -0.50),
            Vec2::new(0.82, 0.89),
            [1.; 4],
        );
        cmd.spawn((
            Mesh3d(meshes.add(mesh.into_mesh())),
            MeshMaterial3d(assets.panes.0[&1f32.to_bits()].clone()),
            ChildOf(parent),
            HallPane {
                tile: a,
                cutaway: matching,
                alpha: 1.,
            },
        ));
    }
}
pub(crate) fn sync(
    exp: Res<Expedition>,
    assets: Res<ViewAssets>,
    mut panes: Query<(&mut HallPane, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let p = exp.world.player();
    for (mut pane, mut mat) in &mut panes {
        let delta = [(p.x - pane.tile.x) as f32, (p.y - pane.tile.y) as f32];
        // Opposite-square native light is unavailable in this authored map.
        let target = window_target_alpha(pane.alpha, None, pane.cutaway, Some(delta));
        if target != pane.alpha {
            mat.0 = assets.panes.0[&target.to_bits()].clone();
            pane.alpha = target;
        }
    }
}
pub(super) fn frame(m: &mut Batch, f: &FacadeFace, back: bool, p: &Finishes) {
    block(m, f, [0., 0.37, -0.5], [1., 0.74, 0.13], p.stone);
    block(m, f, [0., 0.778, -0.5], [0.99, 0.075, 0.18], p.wood);
    for x in [-0.445, 0.445] {
        block(m, f, [x, 1.26, -0.5], [0.055, 1.02, 0.09], p.frame);
    }
    block(m, f, [0., 1.73, -0.5], [0.93, 0.065, 0.12], p.frame);
    block(m, f, [0., 1.49, -0.5], [0.89, 0.033, 0.068], p.frame);
    if back {
        block(m, f, [0., 2.04, -0.5], [1., 0.528, 0.13], p.stone);
    }
}
