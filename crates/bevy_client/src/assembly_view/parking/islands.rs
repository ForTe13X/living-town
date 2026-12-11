//! Raised court edges and the painted overlap with the admitted public walk.
use super::*;
use worldgen::regional::{MedicalParkingIsland, ParkPlant, ParkPlantKind, RegionalWorld};

const SOIL_HEIGHT: f32 = 0.122;
const CURB_HEIGHT: f32 = 0.191;
#[path = "island_foliage.rs"]
pub(super) mod foliage;

#[derive(Default)]
pub(super) struct Models {
    post: Handle<WorldAsset>,
    bollard: Handle<WorldAsset>,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let scene = |file| server.load(GltfAssetLabel::Scene(0).from_asset(file));
        Self {
            post: scene("kits/models/hospital83-parking-post.glb"),
            bollard: scene("kits/models/hospital83-island-bollard.glb"),
        }
    }

    pub(super) fn draw(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
        commands: &mut Commands,
        parent: Entity,
        paint: &mut Batch,
    ) {
        let origin = ground(coord.origin());
        for island in world.medical_parking_islands_in_chunk(coord) {
            if let Some((at, facing)) = island.sign.zip(island.sign_facing()) {
                spawn(commands, parent, self.post.clone(), at, origin, facing);
            }
        }
        for court in world
            .medical_campuses()
            .iter()
            .filter_map(|campus| campus.parking.as_ref())
            .filter(|court| !court.islands.is_empty())
        {
            for island in &court.islands {
                if let Some(at) = island.guard().filter(|p| p.chunk() == coord) {
                    let facing = island.across.map(|axis| -axis);
                    spawn(commands, parent, self.bollard.clone(), at, origin, facing);
                }
            }
            for pair in court.walk_to_entrance.windows(2) {
                let p = pair[0];
                if p.chunk() != coord || !court.pavement().any(|tile| tile == p) {
                    continue;
                }
                let next = pair[1];
                let forward = Vec2::new((next.x - p.x) as f32, (next.y - p.y) as f32);
                let size = Vec2::splat(0.77) - forward.abs() * 0.657;
                let base = ground(p) - origin + Vec3::Y * (PAVEMENT_HEIGHT + 0.008);
                for (i, n) in [-0.29, -0.07, 0.15, 0.37].into_iter().enumerate() {
                    paint.horizontal(
                        base + Vec3::new(forward.x * n, 0.0, forward.y * n),
                        size,
                        color([0.81, 0.78, 0.65], 0.93 + 0.02 * i as f32),
                    );
                }
            }
        }
    }
}

fn spawn(
    commands: &mut Commands,
    parent: Entity,
    model: Handle<WorldAsset>,
    point: Point,
    origin: Vec3,
    [dx, dy]: [i32; 2],
) {
    let yaw = (-dx as f32).atan2(-dy as f32);
    commands.spawn((
        WorldAssetRoot(model),
        Transform::from_translation(ground(point) - origin + Vec3::Y * SOIL_HEIGHT)
            .with_rotation(Quat::from_rotation_y(yaw)),
        Visibility::Inherited,
        ChildOf(parent),
    ));
}

pub(in crate::assembly_view) fn draw_tile(
    geom: &mut ChunkGeometry,
    island: &MedicalParkingIsland,
    at: Point,
    origin: Point,
    lod: Lod,
    seed: u64,
) {
    use surfaces::Surface::{Concrete, GardenMulch, Soil};

    let base = ground(at) - ground(origin);
    let key = visual_sample(seed ^ 0x106a_2b59_6809_9e7d, at);
    let mut min = Vec2::splat(-0.5);
    let mut max = Vec2::splat(0.5);
    let fitted = island.plants.as_deref();
    let soil_tint = if fitted.is_some() {
        color([0.38, 0.31, 0.24], 0.92 + 0.13 * unit(key))
    } else {
        color([0.45, 0.37, 0.28], 0.95 + 0.10 * unit(key))
    };
    let curb_width = MedicalParkingIsland::CURB_WIDTH_M;
    let curb_tint = color([0.63, 0.61, 0.56], 0.92 + 0.13 * unit(key >> 9));
    let curb = if geom.habitat_trees {
        geom.ground_surfaces.with(Concrete)
    } else {
        &mut geom.ground
    };
    curb.box_at(
        base + Vec3::Y * (0.5 * SOIL_HEIGHT),
        Vec3::new(1.0, SOIL_HEIGHT, 1.0),
        curb_tint,
    );
    for (dx, dy) in SIDES {
        if island.contains(Point::new(at.x + dx, at.y + dy)) {
            continue;
        }
        match (dx, dy) {
            (-1, _) => min.x += curb_width,
            (1, _) => max.x -= curb_width,
            (_, -1) => min.y += curb_width,
            _ => max.y -= curb_width,
        }
        let normal = Vec3::new(dx as f32, 0.0, dy as f32);
        let size = Vec3::new(
            0.993 - normal.x.abs() * (0.993 - curb_width),
            CURB_HEIGHT - SOIL_HEIGHT,
            0.993 - normal.z.abs() * (0.993 - curb_width),
        );
        curb.box_at(
            base + normal * (0.5 - curb_width * 0.5)
                + Vec3::Y * (0.5 * (SOIL_HEIGHT + CURB_HEIGHT)),
            size,
            curb_tint,
        );
    }
    let soil = if geom.habitat_trees {
        geom.ground_surfaces
            .with(if geom.fitted_soils { GardenMulch } else { Soil })
    } else {
        &mut geom.ground
    };
    let center = (min + max) * 0.5;
    let soil_y = SOIL_HEIGHT + 0.0015;
    soil.horizontal(
        base + Vec3::new(center.x, soil_y, center.y),
        max - min,
        soil_tint,
    );
    if let Some(plants) = fitted {
        for plant in plants.iter().filter(|plant| plant.at == at) {
            foliage::draw(&mut geom.decor, base + Vec3::Y * soil_y, plant, lod, key);
        }
        return;
    }

    if island.sign == Some(at) || island.guard() == Some(at) {
        return;
    }

    let along =
        (at.x - island.origin.x) * island.along[0] + (at.y - island.origin.y) * island.along[1];
    let shrub = along % 3 == 1 || (along == 0 && island.sign.is_none());
    let plant = ParkPlant {
        at,
        kind: ParkPlantKind::Shrub,
        variant: (key >> 56) as u8,
        yaw: (key >> 48) as u8,
        radius_dm: 4,
        height_dm: if shrub { 6 } else { 3 },
    };
    civic::shrub(
        &mut geom.decor,
        base + Vec3::Y * soil_y,
        &plant,
        if shrub {
            color([0.27, 0.36, 0.22], 1.0)
        } else {
            color([0.48, 0.55, 0.36], 1.0)
        },
        lod,
        key,
    );
}
