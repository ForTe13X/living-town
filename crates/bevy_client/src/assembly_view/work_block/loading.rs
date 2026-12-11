//! Moving curtains and mounted controls for signed receiving bays.
use super::*;
use crate::scene_kit::{FixtureFamily, FixtureTier};
use std::sync::OnceLock;
use worldgen::regional::WorksLoadingBay;

const CURTAIN_HEIGHT: f32 = 3.02;
const TRAVEL_SECONDS: f32 = 0.55;
pub(super) const HOOD_HEIGHT: f32 = 3.57;

#[derive(Default)]
pub(in crate::assembly_view) struct Models {
    frame: Handle<WorldAsset>,
    curtain: Handle<WorldAsset>,
    control: Handle<WorldAsset>,
    skid: Handle<WorldAsset>,
    paired_frames: [Handle<WorldAsset>; 2],
    divider: OnceLock<floor_zones::Models>,
    server: Option<AssetServer>,
}

impl Models {
    pub(in crate::assembly_view) fn load(server: &AssetServer, tier: FixtureTier) -> Self {
        let scene = |name| {
            server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
        };
        Self {
            frame: scene("works77-loading-frame"),
            curtain: scene("works77-loading-shutter"),
            control: scene("works81-receiving-control"),
            skid: server.load(
                GltfAssetLabel::Scene(0).from_asset(FixtureFamily::WorksReceivingSkid.model(tier)),
            ),
            paired_frames: [scene("works105-dock-01"), scene("works105-dock-02")],
            divider: OnceLock::new(),
            server: Some(server.clone()),
        }
    }

    pub(super) fn skid(&self) -> Handle<WorldAsset> {
        self.skid.clone()
    }
}

/// Fit the shared skid envelope to the wall-side row of the hardstand pad.
pub(super) fn fit_skids(bay: &WorksLoadingBay, origin: Point) -> Option<(Transform, [f32; 2])> {
    const SKID_GAP: f32 = 0.12;
    let [[left, _, front], [right, _, rear]] = FixtureFamily::WorksReceivingSkid.bounds();
    let width = right - left;
    if 2.0 * width + SKID_GAP >= 2.0 || rear - front >= 1.0 {
        return None;
    }

    // Form the subcell centre after subtracting the render origin.
    let origin = ground(origin);
    let centre = bay
        .staging_wall_row()
        .map(|cell| ground(cell) - origin)
        .into_iter()
        .sum::<Vec3>()
        * 0.5;
    let [dx, dz] = bay.inward.map(|component| component as f32);
    let inward = Vec3::new(dx, 0.0, dz);
    let lateral = Vec3::new(dz, 0.0, -dx);
    let pivot = centre + Vec3::Y * PAVEMENT_HEIGHT
        - lateral * ((left + right) * 0.5)
        - inward * ((front + rear) * 0.5);
    let pose =
        Transform::from_translation(pivot).with_rotation(Quat::from_rotation_y(dx.atan2(dz)));
    let offset = (width + SKID_GAP) * 0.5;
    Some((pose, [-offset, offset]))
}

#[cfg(test)]
mod skid_tests {
    use super::*;

    #[test]
    fn paired_docks_face_their_signed_aprons_across_chunk_origins() {
        for inward @ [dx, dz] in [[0, -1], [-1, 0], [0, 1], [1, 0]] {
            let boundary = |d| if d > 0 { -25 } else { -24 };
            let first = Point::new(boundary(-dz), boundary(dx));
            let second = Point::new(first.x - 6 * dz, first.y + 6 * dx);
            let origin = first.chunk().origin();
            let side = outward_side(inward).unwrap();
            let expected = Vec3::new(dx as f32, 0.0, dz as f32);
            let [a, b] = [first, second].map(|p| wall_mount(p, p.chunk().origin(), side));
            let second_origin = ground(second.chunk().origin()) - ground(origin);
            assert_ne!(first.chunk(), second.chunk());
            assert!((a.rotation * Vec3::Z).distance(expected) < 0.0001);
            assert!((b.rotation * Vec3::Z).distance(expected) < 0.0001);
            let threshold = ground(first) - ground(origin) + Vec3::Y * FLOOR - expected * 0.501;
            assert!(a.translation.distance(threshold) < 0.0001);
            assert!(
                (b.translation + second_origin - a.translation)
                    .distance(ground(second) - ground(first))
                    < 0.0001
            );
        }
    }

    #[test]
    fn skids_follow_the_hardstand_when_the_bay_rotates_or_the_origin_moves() {
        let anchor = Point::new(-71_201, -19_584);
        for inward @ [dx, dz] in [[0, -1], [-1, 0], [0, 1], [1, 0]] {
            let point = |across, depth| {
                Point::new(
                    anchor.x + across * dz + depth * dx,
                    anchor.y - across * dx + depth * dz,
                )
            };
            let bay = WorksLoadingBay {
                anchor,
                inward,
                leaves: [-1, 0, 1].map(|x| point(x, 0)),
                approaches: [-1, 0, 1].map(|x| point(x, -1)),
                staging: [point(4, -1), point(5, -1), point(4, -2), point(5, -2)],
                contact: point(0, 1),
                control: None,
            };
            let origin = point(4, -1);
            let (pose, offsets) = fit_skids(&bay, origin).unwrap();
            let expected =
                (ground(point(5, -1)) - ground(origin)) * 0.5 + Vec3::Y * PAVEMENT_HEIGHT;
            assert!(pose.translation.distance(expected) < 0.0001);
            assert!(
                (pose.rotation * Vec3::Z).distance(Vec3::new(dx as f32, 0., dz as f32)) < 0.0001
            );
            assert!((offsets[0] + 0.43).abs() < 0.0001);
            assert!((offsets[1] - 0.43).abs() < 0.0001);
        }
    }
}

#[derive(Component)]
pub(crate) struct Shutter {
    anchor: Point,
    opened: bool,
    travel: f32,
}

impl Shutter {
    fn pose(&self) -> (Transform, Visibility) {
        let visible = if self.travel >= 1.0 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        (
            Transform::from_xyz(0.0, CURTAIN_HEIGHT * self.travel, 0.0).with_scale(Vec3::new(
                1.0,
                (1.0 - self.travel).max(0.001),
                1.0,
            )),
            visible,
        )
    }
}

pub(super) fn outward_side([dx, dz]: [i32; 2]) -> Option<usize> {
    SIDES.iter().position(|&side| side == (-dx, -dz))
}

fn wall_mount(point: Point, origin: Point, side: usize) -> Transform {
    let (dx, dz) = SIDES[side];
    let outward = Vec3::new(dx as f32, 0.0, dz as f32);
    Transform::from_translation(ground(point) - ground(origin) + Vec3::Y * FLOOR + outward * 0.501)
        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * side as f32))
}

pub(in crate::assembly_view) fn spawn(
    commands: &mut Commands,
    assets: &ViewAssets,
    world: &Sandbox,
    address: &WorksAddress,
    (root, coord): (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let site = address.tenant.door;
    let models = &assets.works_loading;
    if let Some(layout) = address.warehouse_layout()
        && let Some(server) = &models.server
    {
        let divider = models
            .divider
            .get_or_init(|| floor_zones::Models::load(server));
        floor_zones::spawn(commands, divider, layout, (root, coord), (site, active));
    }
    let paired = address.loading_bays().nth(1).is_some();
    for (index, bay) in address.loading_bays().enumerate() {
        let Some(side) = outward_side(bay.inward) else {
            continue;
        };
        let mount = |p| wall_mount(p, coord.origin(), side);
        if bay.anchor.chunk() == coord {
            let frame = if paired {
                models.paired_frames.get(index).unwrap_or(&models.frame)
            } else {
                &models.frame
            };
            let bay_root = commands.spawn((mount(bay.anchor), ChildOf(root))).id();
            mark_cutaway(commands, bay_root, site, false, active);
            commands.spawn((
                WorldAssetRoot(frame.clone()),
                Visibility::Inherited,
                Transform::IDENTITY,
                ChildOf(bay_root),
            ));
            let opened = world.door_open(bay.anchor);
            let shutter = Shutter {
                anchor: bay.anchor,
                opened,
                travel: if opened { 1.0 } else { 0.0 },
            };
            let (pose, visible) = shutter.pose();
            commands.spawn((
                shutter,
                WorldAssetRoot(models.curtain.clone()),
                pose,
                visible,
                ChildOf(bay_root),
            ));
        }
        if let Some(control) = bay.control.filter(|p| p.chunk() == coord) {
            let entity = commands
                .spawn((
                    WorldAssetRoot(models.control.clone()),
                    mount(control),
                    ChildOf(root),
                ))
                .id();
            mark_cutaway(commands, entity, site, false, active);
        }
    }
}

pub(crate) fn sync(
    expedition: Res<crate::Expedition>,
    mut cues: MessageWriter<crate::SoundCueMessage>,
    time: Res<Time>,
    mut shutters: Query<(&mut Shutter, &mut Transform, &mut Visibility)>,
) {
    let advance = time.delta_secs() / TRAVEL_SECONDS;
    for (mut shutter, mut transform, mut visibility) in &mut shutters {
        let opened = expedition.world.door_open(shutter.anchor);
        if opened != shutter.opened {
            shutter.opened = opened;
            let p = expedition.world.player();
            if p.x.abs_diff(shutter.anchor.x) + p.y.abs_diff(shutter.anchor.y) <= 18
                && expedition.world.player_level() == 0
            {
                cues.write(crate::SoundCueMessage(
                    crate::footfall_audio::Cue::LoadingShutter { opening: opened },
                ));
            }
        }
        let travel = if opened {
            (shutter.travel + advance).min(1.0)
        } else {
            (shutter.travel - advance).max(0.0)
        };
        if travel != shutter.travel {
            shutter.travel = travel;
            let (pose, visible) = shutter.pose();
            transform.set_if_neq(pose);
            visibility.set_if_neq(visible);
        }
    }
}

pub(in crate::assembly_view) fn paint(
    batch: &mut Batch,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin = ground(coord.origin());
    let addresses = region
        .works_districts()
        .iter()
        .flat_map(|district| &district.tenants);
    for bay in addresses.clone().flat_map(|address| address.loading_bays()) {
        for &p in &bay.staging {
            if p.chunk() == coord {
                staging_border(batch, bay, p, origin);
            }
        }
        if lod != Lod::Far {
            for &p in &[bay.approaches[0], bay.approaches[2]] {
                if p.chunk() != coord {
                    continue;
                }
                let side = Vec2::new(
                    (p.x - bay.approaches[1].x) as f32,
                    (p.y - bay.approaches[1].y) as f32,
                );
                let mark = ground(p) - origin
                    + Vec3::new(side.x * 0.43, PAVEMENT_HEIGHT + 0.007, side.y * 0.43);
                let size = Vec2::splat(0.68) - side.abs() * 0.626;
                batch.horizontal(mark, size, color([0.71, 0.55, 0.27], 0.87));
            }
        }
    }
    if lod != Lod::Far {
        for address in addresses {
            if let Some(layout) = address.warehouse_layout() {
                floor_zones::paint_apron(batch, address, layout, coord);
            }
        }
    }
}

fn staging_border(batch: &mut Batch, bay: &WorksLoadingBay, p: Point, origin: Vec3) {
    let base = ground(p) - origin + Vec3::Y * (PAVEMENT_HEIGHT + 0.008);
    let tint = color([0.79, 0.61, 0.28], 0.92);
    for (dx, dy) in SIDES {
        if bay.staging.contains(&Point::new(p.x + dx, p.y + dy)) {
            continue;
        }
        let side = Vec2::new(dx as f32, dy as f32);
        let stripe = base + Vec3::new(side.x * 0.462, 0.0, side.y * 0.462);
        batch.horizontal(stripe, Vec2::ONE - side.abs() * 0.927, tint);
    }
}
