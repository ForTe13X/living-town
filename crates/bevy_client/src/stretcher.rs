//! Input and presentation for the sandbox's signed stretcher links.
use crate::{Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*, world_serialization::WorldAsset};
use sandbox_world::{Sandbox, StretcherMove, StretcherPose, WorldSource};
use std::{collections::BTreeMap, f32::consts::FRAC_PI_2};
use worldgen::{Point, Terrain};

const MOTION_SECONDS: f32 = 0.34;

pub(crate) fn grip(expedition: &mut Expedition, site: Point) -> bool {
    let success = expedition.world.take_stretcher(site);
    if success {
        expedition.path.clear();
        expedition.status =
            "Stretcher held. W rolls toward examination, S reverses, G releases.".into();
    }
    success
}

pub(crate) fn release(expedition: &mut Expedition) -> bool {
    let success = expedition.world.release_stretcher();
    if success {
        expedition.status = "Stretcher parked. Move to a handle and press G to regrip.".into();
    }
    success
}

pub(crate) fn toggle_grip(expedition: &mut Expedition) {
    if release(expedition)
        || expedition
            .world
            .stretcher_in_reach()
            .is_some_and(|pose| grip(expedition, pose.site))
    {
        return;
    }
    expedition.status = "Stand at a clear end of the stretcher to grip it.".into();
}

pub(crate) fn drive(expedition: &mut Expedition, advance: bool) -> StretcherMove {
    expedition.path.clear();
    expedition.step_cooldown = MOTION_SECONDS + 0.055;
    let result = expedition.world.drive_stretcher(advance);
    if result == StretcherMove::NeedContact
        && let Some(point) = next_contact(&expedition.world, advance)
    {
        expedition.status = format!(
            "Release with G, then regrip from tile {}, {}.",
            point.x, point.y
        );
        return result;
    }
    expedition.status = match result {
        StretcherMove::Moved(pose) => {
            let indoor = expedition.world.tile(pose.at).terrain == Terrain::Floor;
            sound(expedition, Cue::Stretcher { indoor });
            if pose.finished {
                "Stretcher at the examination cot. G releases."
            } else {
                "Stretcher held. W rolls toward examination, S reverses, G releases."
            }
        }
        StretcherMove::NotHeld => "Press G at a handle to grip the stretcher.",
        StretcherMove::NeedContact => "Release with G and regrip at the other end.",
        StretcherMove::DoorClosed(_) => "Park the stretcher and open the door with E.",
        StretcherMove::Blocked => "The stretcher route is occupied.",
        StretcherMove::EndOfRoute => "End of the fitted stretcher route.",
    }
    .into();
    result
}

fn next_contact(world: &Sandbox, advance: bool) -> Option<Point> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let site = world.held_stretcher()?;
    let pose = world.stretcher_pose(site)?;
    let transfer = region.medical_stretcher_transfer_at(site)?;
    let link = transfer
        .steps
        .get(usize::from(pose.step) + usize::from(advance))?;
    let player = world.player();
    link.controls
        .iter()
        .map(|contact| contact[usize::from(!advance)])
        .min_by_key(|&at| (at.x.abs_diff(player.x) + at.y.abs_diff(player.y), at))
}

struct Drawn {
    entity: Entity,
    from: StretcherPose,
    goal: StretcherPose,
    elapsed: f32,
}

#[derive(Default)]
pub(crate) struct Scene {
    model: Option<Handle<WorldAsset>>,
    epoch: Option<(u64, u32, u64)>,
    objects: BTreeMap<Point, Drawn>,
}

fn position(world: &Sandbox, p: Point, origin: Point) -> Vec3 {
    let y = match world.tile(p).terrain {
        Terrain::Floor => crate::assembly_view::FLOOR,
        Terrain::Pavement | Terrain::Road => crate::assembly_view::PAVEMENT_HEIGHT,
        _ => 0.0,
    };
    Vec3::new((p.x - origin.x) as f32, y, (p.y - origin.y) as f32)
}

fn rotation(heading: u8) -> Quat {
    Quat::from_rotation_y((2.0 - f32::from(heading)) * FRAC_PI_2)
}

#[derive(Component)]
pub(crate) struct StretcherActor;

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    time: Res<Time>,
    mut scene: Local<Scene>,
    mut transforms: Query<&mut Transform, With<StretcherActor>>,
) {
    let world = &expedition.world;
    let epoch = (
        world.seed(),
        world.generation_version(),
        expedition.view_restore_epoch,
    );
    let mut old = std::mem::take(&mut scene.objects);
    if scene.epoch != Some(epoch) {
        for (_, drawn) in std::mem::take(&mut old) {
            commands.entity(drawn.entity).despawn();
        }
        scene.epoch = Some(epoch);
    }
    let origin = expedition.render_origin;
    for pose in expedition
        .views
        .keys()
        .flat_map(|&chunk| world.stretchers_in_chunk(chunk))
    {
        let item = old.remove(&pose.site);
        let drawn = if let Some(mut drawn) = item {
            if (drawn.goal.at, drawn.goal.heading) != (pose.at, pose.heading) {
                drawn.from = drawn.goal;
                drawn.elapsed = 0.0;
            }
            drawn.goal = pose;
            drawn.elapsed = (drawn.elapsed + time.delta_secs()).min(MOTION_SECONDS);
            let t = drawn.elapsed / MOTION_SECONDS;
            let at =
                position(world, drawn.from.at, origin).lerp(position(world, pose.at, origin), t);
            let facing = rotation(drawn.from.heading).slerp(rotation(pose.heading), t);
            if let Ok(mut transform) = transforms.get_mut(drawn.entity) {
                transform.set_if_neq(Transform::from_translation(at).with_rotation(facing));
            }
            drawn
        } else {
            let model = scene.model.get_or_insert_with(|| {
                server
                    .load(GltfAssetLabel::Scene(0).from_asset("kits/models/transfer85-gurney.glb"))
            });
            let entity = commands
                .spawn((
                    StretcherActor,
                    Name::new("Emergency transport stretcher"),
                    WorldAssetRoot(model.clone()),
                    Transform::from_translation(position(world, pose.at, origin))
                        .with_rotation(rotation(pose.heading)),
                    Visibility::Inherited,
                ))
                .id();
            Drawn {
                entity,
                from: pose,
                goal: pose,
                elapsed: MOTION_SECONDS,
            }
        };
        scene.objects.insert(pose.site, drawn);
    }
    for (_, drawn) in old {
        commands.entity(drawn.entity).despawn();
    }
}
