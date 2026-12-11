//! Signed partition finishes and swinging interior doors for subdivided suites.
use super::*;
use crate::Expedition;
use worldgen::{furnishing::domestic::ResidentialSubdivision, storeys::FloorEdgeKind};

fn subdivisions(plan: &BuildingPlan, level: i8) -> impl Iterator<Item = &ResidentialSubdivision> {
    dressing::bedroom::plans(plan, level).filter_map(|room| room.subdivision.as_ref())
}

pub(super) fn is_partition(plan: &BuildingPlan, level: i8, a: Point, b: Point) -> bool {
    let (a, b) = (a.min(b), a.max(b));
    subdivisions(plan, level).any(|suite| {
        suite
            .partitions
            .iter()
            .any(|edge| edge.a == a && edge.b == b)
    })
}

fn turn(from: Point, to: Point) -> Quat {
    Quat::from_rotation_y(((to.x - from.x) as f32).atan2((to.y - from.y) as f32))
}

fn model(
    commands: &mut Commands,
    root: Entity,
    asset: &Handle<WorldAsset>,
    transform: Transform,
) -> Entity {
    commands
        .spawn((
            transform,
            Visibility::Inherited,
            WorldAssetRoot(asset.clone()),
            ChildOf(root),
        ))
        .id()
}

struct Leaf {
    entity: Entity,
    anchor: StoreyPosition,
    hinge: Vec3,
    frame: Quat,
    swing: f32,
}

fn leaf_transform(hinge: Vec3, frame: Quat, swing: f32) -> Transform {
    Transform::from_translation(hinge)
        .with_rotation(frame * Quat::from_rotation_y(-FRAC_PI_2 * swing))
}

pub(crate) struct View {
    key: (inhabited::Section, u64),
    root: Entity,
    leaves: Vec<Leaf>,
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    time: Res<Time>,
    mut scene: Local<Option<View>>,
) {
    let world = &expedition.world;
    let level = world.player_level();
    let fitted = world
        .active_building_plan()
        .filter(|plan| subdivisions(plan, level).next().is_some());
    let Some((plan, section)) = fitted.zip(inhabited::Section::active(
        world,
        expedition.render_origin,
        None,
        None,
    )) else {
        if let Some(view) = scene.take() {
            commands.entity(view.root).despawn();
        }
        return;
    };
    let key = (section, expedition.view_restore_epoch);
    if let Some(view) = scene.as_mut().filter(|view| view.key == key) {
        for leaf in &mut view.leaves {
            let open = world.door_open_at(leaf.anchor);
            let travel = time.delta_secs() * 8.0;
            let swing = if open {
                (leaf.swing + travel).min(1.)
            } else {
                (leaf.swing - travel).max(0.)
            };
            if leaf.swing != swing {
                leaf.swing = swing;
                commands
                    .entity(leaf.entity)
                    .insert(leaf_transform(leaf.hinge, leaf.frame, swing));
            }
        }
        return;
    }
    if let Some(view) = scene.take() {
        commands.entity(view.root).despawn();
    }

    let root = commands
        .spawn((Transform::IDENTITY, Visibility::Inherited))
        .id();
    let asset = |name| {
        server.load(
            GltfAssetLabel::Scene(0).from_asset(format!("kits/models/partition133-{name}.glb")),
        )
    };
    let wall = asset("wall");
    let casing = asset("casing");
    let door = asset("leaf");
    let at = |point| StoreyPosition { point, level };
    let shows = |point| section.observes(world, at(point));
    let base = |a, b| {
        (section.base(at(a), plan.kind) + section.base(at(b), plan.kind)) * 0.5
            + Vec3::Y * room_floors::FINISH_HEIGHT
    };
    let mut leaves = Vec::new();
    for suite in subdivisions(plan, level) {
        for edge in &suite.partitions {
            if edge.kind == FloorEdgeKind::Wall && shows(edge.a) && shows(edge.b) {
                let pose = Transform::from_translation(base(edge.a, edge.b))
                    .with_rotation(turn(edge.a, edge.b));
                model(&mut commands, root, &wall, pose);
            }
        }
        for gate in &suite.doors {
            if !shows(gate.from) || !shows(gate.to) {
                continue;
            }
            let position = base(gate.from, gate.to);
            let frame = turn(gate.from, gate.to);
            let hinge = position + frame * Vec3::new(-0.392, 0., 0.052);
            let anchor = at(gate.anchor);
            let swing = if world.door_open_at(anchor) { 1. } else { 0. };
            model(
                &mut commands,
                root,
                &casing,
                Transform::from_translation(position).with_rotation(frame),
            );
            let entity = model(
                &mut commands,
                root,
                &door,
                leaf_transform(hinge, frame, swing),
            );
            leaves.push(Leaf {
                entity,
                anchor,
                hinge,
                frame,
                swing,
            });
        }
    }
    *scene = Some(View { key, root, leaves });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hinges_open_into_the_signed_child_room_in_each_orientation() {
        for (dx, dy) in SIDES {
            let from = Point::new(10, -10);
            let to = Point::new(from.x + dx, from.y + dy);
            let frame = turn(from, to);
            let inward = Vec3::new(dx as f32, 0., dy as f32);
            let hinge = frame * Vec3::new(-0.392, 0., 0.052);
            let latch = Vec3::new(0.78, 0., 0.);
            let closed = leaf_transform(hinge, frame, 0.).transform_point(latch);
            let open = leaf_transform(hinge, frame, 1.).transform_point(latch);
            assert!((closed.dot(inward) - 0.052).abs() < 0.0001);
            assert!((open.dot(inward) - 0.832).abs() < 0.0001);
        }
    }
}
