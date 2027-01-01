//! Match a successful transfer to the fixture and the unit that changed hands.
//! Resolve stock once. Individual fittings supply their local supports.
use super::*;
use crate::{
    Expedition,
    character_cast::Cc0BoneRole as Bone,
    explorer_figure::{ExplorerCc0Player, PlayerCc0BoneRest, PlayerCc0Pose},
};
use bevy::{ecs::system::SystemParam, transform::helper::TransformHelper};
use inhabited::stock::{self, FittedTop};
use sandbox_world::stock::{ItemKind, StockContainer};

/// The selected unit belongs to the old layout on pickup and the new
/// one on return. An unchanged count cannot supply a grip.
fn occupied<'a>(
    before: &'a StockContainer,
    after: &'a StockContainer,
    item: ItemKind,
) -> Option<(&'a StockContainer, bool)> {
    if before.at != after.at || before.wall_mounted || after.wall_mounted {
        return None;
    }
    let count = |bin: &StockContainer| {
        bin.stacks
            .iter()
            .filter(|s| s.item == item)
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
    };
    match count(before).cmp(&count(after)) {
        std::cmp::Ordering::Greater => Some((before, true)),
        std::cmp::Ordering::Less => Some((after, false)),
        std::cmp::Ordering::Equal => None,
    }
}

fn fitted(world: &Sandbox, bin: &StockContainer) -> Option<FittedTop> {
    let plan = world.active_building_plan()?;
    dressing::home_worktop(world, bin)
        .or_else(|| dressing::bedroom::storage_top(world, bin))
        .or_else(|| compound_grocery::stock_top(&compound_grocery::fit(world, plan)?, bin))
        .or_else(|| tract_trade::reachable_top(world, bin))
}

/// Resolve the material in the local axes of the actual installation.
/// Keep imported displays and the mounted feed handle on their own sockets.
pub(crate) fn shelf_grip(
    world: &Sandbox,
    before: &StockContainer,
    item: ItemKind,
) -> Option<ShelfTarget> {
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let (source, taking) = occupied(before, &after, item)?;
    let base = ground_rel(source.at.point, world.player());
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(source.facing));
    let loose = |top| stock::selected(top, source, item);
    if let Some(p) = preserves_market::jar_pocket(world, source, item) {
        return ShelfTarget::from_piece(stock::Piece::Jar(p), item, taking, turn, base);
    }
    if let Some(piece) = fitted(world, source).and_then(loose) {
        return ShelfTarget::from_piece(piece, item, taking, turn, base);
    }
    if let Some(p) = pottery::shelf_grip(world, before, &after, item) {
        return Some((base + turn * p).into());
    }
    outdoor_worktop::grip(world, source, item, taking)
}

impl ShelfTarget {
    pub(super) fn from_piece(
        piece: stock::Piece,
        kind: ItemKind,
        taking: bool,
        turn: Quat,
        base: Vec3,
    ) -> Option<Self> {
        let stock::Grip { index: grip, thumb } = piece.contact(kind)?;
        Some(Self {
            point: base + turn * grip,
            article: Some(Article {
                taking,
                kind,
                turn,
                grip,
                thumb,
                piece,
            }),
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ShelfTarget {
    pub point: Vec3,
    pub article: Option<Article>,
}

impl From<Vec3> for ShelfTarget {
    fn from(point: Vec3) -> Self {
        Self {
            point,
            article: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Article {
    pub taking: bool,
    pub kind: ItemKind,
    turn: Quat,
    grip: Vec3,
    thumb: Option<Vec3>,
    piece: stock::Piece,
}

impl Article {
    pub(crate) fn opposition(self) -> Option<Vec3> {
        self.thumb.map(|p| self.turn * (p - self.grip))
    }

    /// Affine map from shelf into finger space. A two-point hold follows
    /// the wrist from its original shelf orientation. Keep liquids upright.
    fn in_hand(
        self,
        socket: Vec3,
        joint: GlobalTransform,
        t: f32,
        swing: Option<Quat>,
    ) -> Transform {
        let mut rotation = self.turn;
        if let Some(transport) = swing.filter(|_| self.thumb.is_some()) {
            rotation = transport * self.turn;
        } else if matches!(
            self.kind,
            ItemKind::Notebook
                | ItemKind::ReferenceBook
                | ItemKind::Paperback
                | ItemKind::Cloth
                | ItemKind::BlankPaper
                | ItemKind::ReadingGuide
        ) {
            let low = ((0.76 - t) / 0.56).clamp(0., 1.);
            rotation *= Quat::from_rotation_x(1.21 * low * low * (3. - 2. * low));
        }
        // Authored skeletons can bake the character scale into a parent.
        // Keep a metre of shelf stock a metre even on a smaller actor.
        let (scale, axes, _) = joint.to_scale_rotation_translation();
        let mount = Transform::from_rotation((axes.inverse() * rotation).normalize())
            .with_scale(scale.recip());
        let mut local = mount.with_translation(socket - mount.transform_point(self.grip));
        if let Some(roll) = self.piece.model() {
            local = local.mul_transform(roll);
        }
        local
    }
}

#[derive(Component)]
pub(crate) struct HeldUnit {
    pub hand: usize,
    pub grip: Vec3,
    pub thumb: Option<Vec3>,
    pub kind: ItemKind,
    pub taking: bool,
    parent: Entity,
    revision: u64,
}

#[derive(SystemParam)]
pub(super) struct Hands<'w, 's> {
    actor: Query<'w, 's, (Entity, &'static ExplorerCc0Player)>,
    pose: Query<'w, 's, &'static PlayerCc0Pose, With<crate::ExplorerView>>,
    bones: Query<'w, 's, (Entity, &'static PlayerCc0BoneRest)>,
    transforms: TransformHelper<'w, 's>,
}

impl Hands<'_, '_> {
    fn socket(&self, world: &Sandbox, hand: usize) -> Option<(Entity, Vec3, GlobalTransform)> {
        let (id, body) = self.actor.single().ok()?;
        if body.agent_id != world.active_protagonist_id() {
            return None;
        }
        let right = hand == 1;
        let index = self.bones.iter().find_map(|(entity, bone)| {
            (bone.actor_ent == id
                && matches!(
                    (right, bone.role),
                    (
                        false,
                        Bone::LFinger {
                            digit: 1,
                            phalanx: 3
                        }
                    ) | (
                        true,
                        Bone::RFinger {
                            digit: 1,
                            phalanx: 3
                        }
                    )
                ))
            .then_some(entity)
        });
        let (joint, pad) = if let Some(index) = index {
            (index, Vec3::Y * 0.018)
        } else {
            // A distant rig may have a palm but no individual fingers.
            let wrist = if right {
                body.r_hand_ent?
            } else {
                body.l_hand_ent?
            };
            (wrist, crate::explorer_figure::grip_center(right))
        };
        let pose = self.transforms.compute_global_transform(joint).ok()?;
        (pose.scale().abs().min_element() > 1.0e-6).then_some((joint, pad, pose))
    }
}

/// Only the changed unit leaves the static batch. The actor, floor,
/// stock revision and sound all share the lifetime of ShelfReach.
pub(super) fn carry(
    mut commands: Commands,
    exp: Res<Expedition>,
    hands: Hands,
    old: Query<(Entity, &HeldUnit)>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    rolls: Option<Res<crate::shop_bread::LoafAssets>>,
) {
    let world = &exp.world;
    let next = exp
        .shelf_reach
        .as_ref()
        .and_then(|r| r.carried(world))
        .and_then(|(article, hand, t)| {
            let (joint, pad, frame) = hands.socket(world, hand)?;
            let swing = hands
                .pose
                .single()
                .ok()
                .and_then(|pose| pose.pinch)
                .filter(|pinch| pinch.right == (hand == 1))
                .map(|pinch| pinch.transport);
            Some((joint, article, hand, article.in_hand(pad, frame, t, swing)))
        });
    let mut found = false;
    for (entity, item) in &old {
        if let Some((parent, article, _, pose)) = next
            && item.parent == parent
            && item.revision == world.stock_revision()
            && item.kind == article.kind
            && item.taking == article.taking
            && !found
        {
            commands.entity(entity).insert(pose);
            found = true;
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    if found {
        return;
    }
    let Some((parent, article, hand, pose)) = next else {
        return;
    };
    let grip = article.piece.model().map_or(article.grip, |pose| {
        pose.compute_affine()
            .inverse()
            .transform_point3(article.grip)
    });
    let held = HeldUnit {
        parent,
        hand,
        grip,
        thumb: article.thumb,
        revision: world.stock_revision(),
        kind: article.kind,
        taking: article.taking,
    };
    if let stock::Piece::Jar(_) = article.piece {
        commands.spawn((
            held,
            WorldAssetRoot(assets.preserves.jar.clone()),
            pose,
            ChildOf(parent),
        ));
        return;
    }
    let (mesh, material) = if let stock::Piece::Roll(_) = article.piece {
        let Some(rolls) = rolls else {
            return;
        };
        (rolls.0.clone(), rolls.1.clone())
    } else {
        let Some((batch, _)) = article.piece.geometry(article.kind) else {
            return;
        };
        if article.kind == ItemKind::Cloth
            && let Some(live) = &assets.live
        {
            (meshes.add(inhabited::linen_mesh(batch)), live.linen.clone())
        } else {
            (meshes.add(batch.into_mesh()), assets.material.clone())
        }
    };
    commands.spawn((
        held,
        Mesh3d(mesh),
        MeshMaterial3d(material),
        pose,
        ChildOf(parent),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stock_clears_the_front_of_each_deck_before_the_wrist_drops() {
        use crate::assembly_view::fittings::{models, trundle};
        use crate::explorer_figure::ShelfReach;
        let kit = models::library();
        let cabinet = &kit.pieces[&models::Model::LinenBridge];
        let front = 1.
            + cabinet
                .vertices
                .iter()
                .map(|p| p.xyz.z)
                .fold(f32::INFINITY, f32::min);
        let decks = trundle::bridge_decks();
        for slot in [0, 1, 4, 5] {
            let deck = &decks[slot % decks.len()];
            for kind in [ItemKind::Notebook, ItemKind::Spool, ItemKind::Beans] {
                let piece = stock::Piece::Bridge { slot, units: 6 };
                let target =
                    ShelfTarget::from_piece(piece, kind, true, Quat::IDENTITY, Vec3::Z).unwrap();
                let (mesh, _) = piece.geometry(kind).unwrap();
                let grip = target.point - Vec3::Z;
                for (pad, turn) in ShelfReach::withdraw(target) {
                    assert!(pad.x.abs() < 0.41, "{kind:?}/{slot} fingers {pad:?}");
                    for &v in &mesh.positions {
                        let p = pad + turn * (Vec3::from_array(v) - grip);
                        assert!(p.x.abs() < 0.5, "{kind:?}/{slot} left the aisle at {p:?}");
                        if p.z >= front {
                            assert!(
                                (deck.y - 0.003..=deck.y + deck.room).contains(&p.y),
                                "{kind:?}/{slot} through deck at {p:?} on {}",
                                deck.y
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_pickup_stays_in_contact_when_the_body_turns_or_the_actor_scale_changes() {
        use stock::Piece;
        let corner = Vec3::new(0.26, 1.18, -0.11);
        let socket = Vec3::Y * 0.018;
        let pitch = Vec2::new(0.18, 0.12);
        for (piece, kind) in [
            (Piece::Bridge { slot: 3, units: 8 }, ItemKind::Notebook),
            (Piece::Bridge { slot: 1, units: 6 }, ItemKind::Spool),
            (
                Piece::Pocket {
                    base: corner,
                    size: 0.19,
                    slot: 2,
                },
                ItemKind::Pencil,
            ),
            (
                Piece::Roll(crate::shop_bread::on_tray(corner, pitch)),
                ItemKind::Bread,
            ),
            (Piece::Jar(corner), ItemKind::Preserves),
        ] {
            let stock::Grip { index: grip, thumb } = piece.contact(kind).unwrap();
            let mark = piece.model().map_or(grip, |m| {
                m.compute_affine().inverse().transform_point3(grip)
            });
            let probe = (grip + Vec3::Z * 0.09, grip + Vec3::Y * 0.12);
            for i in 0..4 {
                let turn = Quat::from_rotation_y(-FRAC_PI_2 * i as f32);
                let at = turn * grip;
                let article = Article {
                    kind,
                    piece,
                    grip,
                    thumb,
                    turn,
                    taking: true,
                };
                for scale in [0.86, 1., 1.14] {
                    let rot = Quat::from_euler(EulerRot::XYZ, 0.82, 1.7, -0.6);
                    let joint = GlobalTransform::from(
                        Transform::from_rotation(rot)
                            .with_scale(Vec3::splat(scale))
                            .with_translation(at - rot * socket * scale),
                    );
                    for t in [1., 0.9, 0.53, 0.1, 0.] {
                        let view = joint.mul_transform(article.in_hand(socket, joint, t, None));
                        if let Some(other) = thumb {
                            let swing = Quat::from_euler(EulerRot::XYZ, 1. - t, t - 1., 0.5 * t);
                            let held =
                                joint.mul_transform(article.in_hand(socket, joint, t, Some(swing)));
                            assert!(held.transform_point(mark).distance(at) < 1e-5);
                            assert!(
                                held.transform_point(other)
                                    .distance(at + swing * turn * (other - grip))
                                    < 1e-5
                            );
                        }
                        assert!(view.transform_point(mark).distance(at) < 1e-5);
                        let stock = Transform::from_rotation(turn)
                            .mul_transform(piece.model().unwrap_or_default());
                        if t == 1. || kind != ItemKind::Notebook {
                            for point in [probe.0, probe.1] {
                                assert!(
                                    view.transform_point(point)
                                        .distance(stock.transform_point(point))
                                        < 1e-5
                                );
                            }
                        } else if t < 0.2 {
                            assert!(view.transform_point(probe.0).y < at.y - 0.07);
                        }
                    }
                }
            }
        }
    }
}
