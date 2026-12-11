//! The emergency court presents the reserved ground, unloading roof and parked fleet.
use super::*;
use worldgen::regional::{
    MedicalEmergencyCourt, MedicalEmergencyRect, MedicalEmergencySurface as SurfaceUse,
};

#[derive(Default)]
pub(super) struct Models {
    ambulance: Handle<WorldAsset>,
    roof: Handle<WorldAsset>,
    support: Handle<WorldAsset>,
    fascia: Handle<WorldAsset>,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let load = |part| {
            server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/emergency84-{part}.glb")),
            )
        };
        Self {
            ambulance: load("ambulance"),
            roof: load("canopy"),
            support: load("support"),
            fascia: load("fascia"),
        }
    }

    pub(super) fn draw(
        &self,
        world: &Sandbox,
        (coord, parent): (ChunkCoord, Entity),
        commands: &mut Commands,
        paint: &mut Batch,
    ) {
        let WorldSource::Region(region) = world.worldgen() else {
            return;
        };
        let chunk = ground(coord.origin());
        for court in region
            .medical_campuses()
            .iter()
            .filter_map(|campus| campus.emergency.as_ref())
        {
            self.vehicles(court, coord, chunk, commands, parent, paint);
            self.cover(court, world, (coord, parent), chunk, commands);
            mark_transfer(court, coord, chunk, paint);
        }
    }

    fn vehicles(
        &self,
        court: &MedicalEmergencyCourt,
        coord: ChunkCoord,
        chunk: Vec3,
        commands: &mut Commands,
        parent: Entity,
        paint: &mut Batch,
    ) {
        for bay in &court.bays {
            if bay.center.chunk() != coord {
                continue;
            }
            let forward = vector(bay.forward);
            let right = Vec3::new(forward.z, 0.0, -forward.x);
            let base = ground(bay.center) - chunk + Vec3::Y * PAVEMENT_HEIGHT;
            if bay.parked {
                spawn(
                    commands,
                    parent,
                    self.ambulance.clone(),
                    base,
                    forward.x.atan2(forward.z),
                );
            }
            let tint = color([0.83, 0.77, 0.61], 0.95);
            for side in [-1.44, 1.44] {
                line(paint, base + right * side, forward, 4.86, 0.074, tint);
            }
            line(paint, base - forward * 2.44, right, 2.93, 0.084, tint);
        }
    }

    fn cover(
        &self,
        court: &MedicalEmergencyCourt,
        world: &Sandbox,
        (coord, parent): (ChunkCoord, Entity),
        chunk: Vec3,
        commands: &mut Commands,
    ) {
        let rect = court.canopy;
        let length = i32::from(rect.length);
        let along = vector(rect.along);
        let across = vector(rect.across);
        let front = vector(court.bays[0].forward);
        let yaw = (-front.x).atan2(-front.z);
        let base = ground(rect.origin) - chunk
            + 0.5 * f32::from(rect.width - 1) * across
            + Vec3::Y * PAVEMENT_HEIGHT;
        for start in (0..length).step_by(4) {
            let owner = Point::new(
                rect.origin.x + start * rect.along[0],
                rect.origin.y + start * rect.along[1],
            );
            if owner.chunk() != coord {
                continue;
            }
            let center = base + (start as f32 + 1.5) * along;
            let cover = CoveredRoof(rect);
            let cover_visibility = cover.visibility(world);
            spawn(commands, parent, self.roof.clone(), center, yaw)
                .insert((cover, cover_visibility));
        }
        if rect.origin.chunk() == coord {
            let cover = CoveredRoof(rect);
            let cover_visibility = cover.visibility(world);
            let face = base + 0.5 * (length - 1) as f32 * along + front * 1.586;
            spawn(commands, parent, self.fascia.clone(), face, yaw)
                .insert((cover, cover_visibility));
        }
        for post in court.canopy_posts {
            if post.chunk() == coord {
                spawn(
                    commands,
                    parent,
                    self.support.clone(),
                    ground(post) - chunk + Vec3::Y * PAVEMENT_HEIGHT,
                    yaw,
                );
            }
        }
    }
}

fn vector([dx, dy]: [i32; 2]) -> Vec3 {
    Vec3::new(dx as f32, 0.0, dy as f32)
}

fn spawn<'a>(
    commands: &'a mut Commands,
    parent: Entity,
    model: Handle<WorldAsset>,
    at: Vec3,
    yaw: f32,
) -> EntityCommands<'a> {
    commands.spawn((
        WorldAssetRoot(model),
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
        Visibility::Inherited,
        ChildOf(parent),
    ))
}

/// Only the overhead work clears as the player reaches the covered floor.
/// The signed bay, curb paint, posts and vehicles remain in place.
#[derive(Component, Clone, Copy)]
pub(crate) struct CoveredRoof(MedicalEmergencyRect);

impl CoveredRoof {
    fn visibility(self, world: &Sandbox) -> Visibility {
        if world.player_level() == 0 && self.0.contains(world.player()) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }
}

pub(crate) fn sync_roof(
    expedition: Res<crate::Expedition>,
    mut covers: Query<(&CoveredRoof, &mut Visibility)>,
) {
    for (roof, mut visibility) in &mut covers {
        visibility.set_if_neq(roof.visibility(&expedition.world));
    }
}

pub(super) fn draw_tile(
    geom: &mut ChunkGeometry,
    origin: Point,
    at: Point,
    surface: SurfaceUse,
    seed: u64,
) {
    use SurfaceUse::*;
    let (material, rgb) = match surface {
        Canopy | Staging | CanopyPost => (surfaces::Surface::Concrete, [0.54, 0.56, 0.54]),
        Walk => (surfaces::Surface::Concrete, [0.54, 0.57, 0.56]),
        RoadMouth | Drive | Aisle | StallBuffer | Bay(_) => {
            (surfaces::Surface::Asphalt, [0.43, 0.46, 0.455])
        }
    };
    let key = visual_sample(seed ^ 0x19cb_c3a5_b17a_d332, at);
    let ground = ground(at) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let batch = if geom.habitat_trees {
        geom.ground_surfaces.with(material)
    } else {
        &mut geom.ground
    };
    batch.horizontal(ground, Vec2::ONE, color(rgb, 0.97 + 0.05 * unit(key)));
}

fn mark_transfer(court: &MedicalEmergencyCourt, coord: ChunkCoord, chunk: Vec3, paint: &mut Batch) {
    let cream = color([0.80, 0.74, 0.52], 0.96);
    for bay in &court.bays {
        if bay.staging.chunk() != coord {
            continue;
        }
        let forward = vector(bay.forward);
        let along = Vec3::new(forward.z, 0.0, -forward.x);
        let base = ground(bay.staging) - chunk + Vec3::Y * PAVEMENT_HEIGHT;
        for side in [-0.927, 0.927] {
            line(paint, base + along * side, forward, 0.87, 0.066, cream);
        }
        line(paint, base - forward * 0.425, along, 1.86, 0.066, cream);
    }
    for pair in court.walk_to_door.windows(2) {
        let at = pair[0];
        if at.chunk() != coord || court.surface_at(at) != Some(SurfaceUse::Walk) {
            continue;
        }
        let direction = vector([pair[1].x - at.x, pair[1].y - at.y]);
        let side = Vec3::new(direction.z, 0.0, -direction.x);
        let base = ground(at) - chunk + Vec3::Y * PAVEMENT_HEIGHT;
        for width in [-0.41, 0.41] {
            line(paint, base + side * width, direction, 0.77, 0.042, cream);
        }
    }
}

fn line(batch: &mut Batch, center: Vec3, axis: Vec3, length: f32, width: f32, tint: Tint) {
    let dir = Vec2::new(axis.x.abs(), axis.z.abs());
    batch.horizontal(
        center + Vec3::Y * 0.007,
        Vec2::splat(width) + dir * (length - width),
        tint,
    );
}
