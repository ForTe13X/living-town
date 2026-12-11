//! Native lounge furniture attached to authoritative domestic seats, cabinet and rug cells.
use super::*;
use worldgen::furnishing::seating::{SeatForm, SeatingRug};

pub(super) const CABINET_TOP: f32 = 0.72;
pub(in crate::assembly_view) fn cabinet_tray() -> (Vec3, Vec2) {
    (
        Vec3::new(0., CABINET_TOP + 0.021, -0.188),
        Vec2::new(0.606, 0.177),
    )
}

pub(in crate::assembly_view) struct Models {
    hide: [Handle<WorldAsset>; 2],
    chenille: [Handle<WorldAsset>; 2],
    slate: [Handle<WorldAsset>; 2],
    cabinet: Handle<WorldAsset>,
    baked_cabinet: Option<Handle<WorldAsset>>,
    lamp: Handle<WorldAsset>,
    rug: Handle<WorldAsset>,
    waiting_rug: Handle<WorldAsset>,
    study_companion: Handle<WorldAsset>,
    dining_companion: Handle<WorldAsset>,
}
impl Models {
    pub(in crate::assembly_view) fn load(server: &AssetServer) -> Self {
        let scene = |name, index| {
            server.load(
                GltfAssetLabel::Scene(index).from_asset(format!("kits/models/parlor-{name}.glb")),
            )
        };
        let asset = |name| scene(name, 0);
        Self {
            hide: [asset("hide-chair"), asset("hide-sofa")],
            chenille: [asset("chenille-chair"), asset("chenille-sofa")],
            slate: [scene("chenille-chair", 1), scene("chenille-sofa", 1)],
            cabinet: asset("side-cabinet"),
            baked_cabinet: None,
            lamp: asset("reading-lamp"),
            rug: asset("hearth-rug"),
            study_companion: server.load(
                GltfAssetLabel::Scene(0)
                    .from_asset("kits/models/home-activity-rug-tobacco-medallion.glb"),
            ),
            dining_companion: server.load(
                GltfAssetLabel::Scene(0)
                    .from_asset("kits/models/home-activity-rug-moss-medallion.glb"),
            ),
            waiting_rug: server
                .load(GltfAssetLabel::Scene(0).from_asset("kits/models/nursing-waiting-rug.glb")),
        }
    }

    pub(super) fn prepare_baked_cabinet(&mut self, server: &AssetServer) {
        self.baked_cabinet.get_or_insert_with(|| {
            server
                .load(GltfAssetLabel::Scene(0).from_asset("kits/models/parlor140-side-cabinet.glb"))
        });
    }
}

fn rug_bounds(rug: &SeatingRug, anchor: Point) -> Option<(Vec3, Vec3)> {
    let (dx, dz) = SIDES[usize::from(rug.facing)];
    let right = (-dz, dx);
    let mut local = rug.cells.iter().map(|p| {
        let x = p.x - anchor.x;
        let z = p.y - anchor.y;
        IVec2::new(x * right.0 + z * right.1, -x * dx - z * dz)
    });
    let first = local.next()?;
    let (min, max) = local.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let center = (min + max).as_vec2() * 0.5;
    let span = (max - min + IVec2::ONE).as_vec2();
    Some((
        Vec3::new(center.x, 0.012, center.y),
        Vec3::new(span.x - 0.10, 1., span.y - 0.15),
    ))
}

pub(super) struct RoomStyle {
    pub(super) waiting: bool,
    pub(super) paired: Option<worldgen::furnishing::activity::ActivityKind>,
    pub(super) upholstery: u8,
    pub(super) baked_walnut: bool,
}

/// A private property buys one suite of furniture; its detached neighbours retain their editions.
pub(super) fn sitting_upholstery(seed: u64, property: Point) -> u8 {
    match worldgen::windows::facade_sample(seed, property) % 3 {
        0 => 3, // Slate chenille
        1 => 1, // Warm patterned chenille
        _ => 0, // Chestnut hide
    }
}

pub(super) fn spawn(
    cmd: &mut Commands,
    models: &Models,
    group: &SeatingGroup,
    room: RoomStyle,
    root: Entity,
    base: impl Fn(Point) -> Vec3,
    seen: &mut Vec<(Point, Entity)>,
) {
    let Some(&left) = group.seats.first() else {
        return;
    };
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(group.facing));
    let room_part = |cmd: &mut Commands, point, seen: &mut Vec<(Point, Entity)>| {
        let entity = cmd
            .spawn((
                Transform::from_translation(base(point)).with_rotation(turn),
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        seen.push((point, entity));
        entity
    };
    let style = match room.upholstery % 4 {
        1 => &models.chenille,
        3 => &models.slate,
        _ => &models.hide,
    };
    let model = |cmd: &mut Commands, handle: &Handle<WorldAsset>, transform: Transform, parent| {
        cmd.spawn((WorldAssetRoot(handle.clone()), transform, ChildOf(parent)));
    };
    let parent = room_part(cmd, left, seen);
    match (group.form, group.seats.as_slice()) {
        (SeatForm::Sofa, [a, b]) => {
            // The model's two cushions straddle the centres of the two occupied tiles.
            let midpoint = turn.inverse() * (base(*b) - base(*a)) * 0.5;
            model(
                cmd,
                &style[1],
                Transform::from_translation(midpoint),
                parent,
            );
        }
        _ => {
            model(cmd, &style[0], Transform::IDENTITY, parent);
            for &other in &group.seats[1..] {
                let seat = room_part(cmd, other, seen);
                model(cmd, &style[0], Transform::IDENTITY, seat);
            }
        }
    }
    if let Some((center, scale)) = group.rug.as_ref().and_then(|r| rug_bounds(r, left)) {
        model(
            cmd,
            match room.paired {
                Some(worldgen::furnishing::activity::ActivityKind::Study) => {
                    &models.study_companion
                }
                Some(worldgen::furnishing::activity::ActivityKind::Dining) => {
                    &models.dining_companion
                }
                _ if room.waiting => &models.waiting_rug,
                _ => &models.rug,
            },
            Transform::from_translation(center).with_scale(scale),
            parent,
        );
    }
    if let Some(p) = group.side_table {
        let cabinet = room_part(cmd, p, seen);
        let handle = if room.baked_walnut {
            models
                .baked_cabinet
                .as_ref()
                .expect("prepared walnut finish")
        } else {
            &models.cabinet
        };
        model(cmd, handle, Transform::IDENTITY, cabinet);
        if !group.has_lamp() {
            return;
        }
        let lamp = Vec3::new(0.217, CABINET_TOP, 0.132);
        model(
            cmd,
            &models.lamp,
            Transform::from_translation(lamp),
            cabinet,
        );
        cmd.spawn((
            PointLight {
                color: Color::srgb(1., 0.88, 0.71),
                intensity: 26_000.,
                radius: 0.19,
                range: 4.15,
                ..default()
            },
            Transform::from_translation(lamp + Vec3::Y * 0.345),
            ChildOf(cabinet),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upstairs_properties_keep_all_three_upholsteries_in_rotation() {
        let seen: BTreeSet<_> = (0..40)
            .map(|x| sitting_upholstery(42, Point::new(x * 5, -17 * x)))
            .collect();
        assert_eq!(seen, BTreeSet::from([0, 1, 3]));
    }
    #[test]
    fn four_rug_rotations_share_only_their_declared_working_floor() {
        let a = Point::new(-91, 270);
        for facing in 0..4u8 {
            let (x, z) = SIDES[usize::from(facing)];
            let cells = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(side, fwd)| Point::new(a.x - z * side + x * fwd, a.y + x * side + z * fwd));
            let (center, size) = rug_bounds(
                &SeatingRug {
                    cells: cells.to_vec(),
                    facing,
                },
                a,
            )
            .unwrap();
            assert_eq!(center, Vec3::new(0.5, 0.012, -0.5));
            assert!(size.x > 1.8 && size.x < 2. && size.z > 1.7 && size.z < 2.);
        }
    }
    #[test]
    fn actual_cabinet_support_keeps_the_front_service_strip_clear_of_lamp_and_plant() {
        let (center, span) = cabinet_tray();
        assert!(center.x.abs() + span.x * 0.5 < 0.791 * 0.5);
        assert!(center.z.abs() + span.y * 0.5 < 0.598 * 0.5);
        assert!(center.z + span.y * 0.5 < -0.07);
        assert!((center.y - CABINET_TOP).abs() < 0.025);
    }
}
