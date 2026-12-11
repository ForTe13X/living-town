//! Draw the signed crop, stock, equipment and freight positions of grain sites.
use super::*;
use crate::Expedition;
use worldgen::regional::{GrainElevator, GrainTile};

const SILO: &str = "kits/models/grain158-silo.glb";
const TOWER: &str = "kits/models/grain158-bucket-tower.glb";
const INTAKE: &str = "kits/models/grain158-intake.glb";
const LOADOUT: &str = "kits/models/grain158-loadout.glb";
const SCALE: &str = "kits/models/grain158-scale.glb";
// The model deck is .049 m high. Leave 2 mm above the road mesh.
const SCALE_SETBACK: f32 = 0.047;
const TRUCK: &str = "kits/models/grain158-truck.glb";

pub(super) const LOADOUT_SUPPORT: (Vec3, Vec2) =
    (Vec3::new(0., 0.2785, -0.135), Vec2::new(0.620, 0.280));

pub(super) fn draw(world: &Sandbox, coord: ChunkCoord, lod: Lod, geom: &mut ChunkGeometry) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin = coord.origin();
    let at = |point| ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    for site in region.grain_elevators_in_chunk(coord) {
        let facing = direction(site.inward);
        let tower_height = tower_link_height(site);
        for bin in site.bins.iter().filter(|bin| bin.center.chunk() == coord) {
            let radius = f32::from(bin.radius);
            geom.outdoor_imports.push(ImportedFixture {
                path: SILO,
                pose: Transform::from_translation(at(bin.center))
                    .with_rotation(facing)
                    .with_scale(Vec3::new(radius, f32::from(bin.height), radius)),
            });
        }
        if site.tower.chunk() == coord {
            geom.outdoor_imports.push(ImportedFixture {
                path: TOWER,
                pose: Transform::from_translation(at(site.tower))
                    .with_rotation(facing)
                    .with_scale(Vec3::new(1., tower_height / 9.2, 1.)),
            });
            for bin in &site.bins {
                let top = at(bin.center) + Vec3::Y * (1.229 * f32::from(bin.height) - 0.12);
                let head = at(site.tower) + Vec3::Y * tower_height;
                conveyor(&mut geom.decor, head, top);
            }
        }
        if site.intake.point.chunk() == coord {
            geom.outdoor_imports.push(ImportedFixture {
                path: INTAKE,
                pose: Transform::from_translation(at(site.intake.point)).with_rotation(
                    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(site.intake.facing)),
                ),
            });
        }
        if site.loadout.point.chunk() == coord {
            geom.outdoor_stock.push(outdoor_worktop::Worktop {
                point: site.loadout.point,
                path: LOADOUT,
                pose: Transform::from_translation(at(site.loadout.point)).with_rotation(
                    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(site.loadout.facing)),
                ),
                support: LOADOUT_SUPPORT,
            });
        }
        if let Some(scale) = site.scale.get(site.scale.len() / 2)
            && scale.chunk() == coord
        {
            geom.outdoor_imports.push(ImportedFixture {
                path: SCALE,
                pose: Transform::from_translation(
                    ground(*scale) - ground(origin) - Vec3::Y * SCALE_SETBACK,
                )
                .with_rotation(facing),
            });
        }
        for &point in site.field_rows.iter().filter(|p| p.chunk() == coord) {
            crop_row(
                &mut geom.decor,
                at(point),
                point,
                site.inward,
                lod,
                world.seed(),
            );
        }
        for &point in site.staff_route.iter().chain(&site.intake_route) {
            if point.chunk() == coord
                && region
                    .grain_elevator_at(point)
                    .is_some_and(|(_, role)| role == GrainTile::Staff)
            {
                geom.decor.horizontal(
                    at(point) + Vec3::Y * 0.003,
                    Vec2::splat(0.78),
                    color([0.60, 0.55, 0.36], 1.),
                );
            }
        }
    }
}

fn direction(inward: [i32; 2]) -> Quat {
    Quat::from_rotation_arc(
        Vec3::NEG_Z,
        Vec3::new(inward[0] as f32, 0., inward[1] as f32),
    )
}

fn tower_link_height(site: &GrainElevator) -> f32 {
    site.bins.iter().fold(9.2_f32, |height, bin| {
        height.max(1.229 * f32::from(bin.height) + 1.1)
    })
}

fn conveyor(mesh: &mut Batch, from: Vec3, to: Vec3) {
    let reach = to - from;
    let length = reach.normalize();
    let across = length.cross(Vec3::Y).normalize();
    let up = across.cross(length);
    let rotation = Quat::from_mat3(&Mat3::from_cols(length, up, across));
    let center = (from + to) * 0.5;
    mesh.oriented_box(
        center,
        Vec3::new(reach.length(), 0.26, 0.44),
        rotation,
        color([0.52, 0.56, 0.55], 1.),
    );
    for side in [-0.20, 0.20] {
        mesh.oriented_box(
            center + rotation * Vec3::new(0., -0.18, side),
            Vec3::new(reach.length(), 0.072, 0.055),
            rotation,
            color([0.29, 0.35, 0.37], 1.),
        );
    }
}

fn crop_row(mesh: &mut Batch, at: Vec3, point: Point, inward: [i32; 2], lod: Lod, seed: u64) {
    let across_rows = Vec3::new(inward[0] as f32, 0., inward[1] as f32);
    let row = Vec3::new(across_rows.z, 0., -across_rows.x);
    let variation = unit(visual_sample(seed, point));
    let base = at - Vec3::Y * PAVEMENT_HEIGHT;
    let ridge = Vec2::new(
        row.x.abs().mul_add(0.68, 0.32),
        row.z.abs().mul_add(0.68, 0.32),
    );
    mesh.horizontal(
        base + Vec3::Y * 0.006,
        ridge,
        color([0.35, 0.25, 0.16], 0.9 + 0.1 * variation),
    );
    for (index, offset) in [-0.24, 0.24].into_iter().enumerate() {
        let height = 1.37 + (variation + index as f32 * 0.29).fract() * 0.65;
        let stalk = base + row * offset + across_rows * ((variation - 0.5) * 0.16);
        mesh.box_at(
            stalk + Vec3::Y * height * 0.5,
            Vec3::new(0.045, height, 0.045),
            color([0.34, 0.43, 0.17], 1.),
        );
        let count = if lod == Lod::Far { 2 } else { 5 };
        for leaf in 0..count {
            let level = leaf as f32 / count as f32;
            let shoot =
                Quat::from_rotation_y((leaf + index) as f32 * 2.399 + variation) * across_rows;
            maize_leaf(
                mesh,
                stalk + Vec3::Y * height * (0.24 + 0.55 * level),
                shoot,
                level,
            );
        }
        mesh.box_at(
            stalk + Vec3::Y * (height - 0.09),
            Vec3::new(0.075, 0.18, 0.075),
            color([0.66, 0.54, 0.29], 1.),
        );
    }
}

fn maize_leaf(mesh: &mut Batch, base: Vec3, shoot: Vec3, level: f32) {
    let half = shoot.cross(Vec3::Y) * (0.060 - 0.017 * level);
    let reach = shoot * (0.53 - 0.24 * level);
    let shoulder = base + 0.45 * reach + Vec3::Y * (0.15 + 0.08 * level);
    let tip = base + reach + Vec3::Y * (0.04 + 0.10 * level);
    let green = color([0.29, 0.39, 0.14], 0.93 + 0.15 * level);
    let bright = color([0.37, 0.45, 0.18], 0.93 + 0.15 * level);
    let blade = [
        base - half * 0.22,
        shoulder - half,
        shoulder + half,
        base + half * 0.22,
    ];
    let end = [
        shoulder - half,
        tip - half * 0.07,
        tip + half * 0.07,
        shoulder + half,
    ];
    mesh.face(blade, green);
    mesh.face(end, bright);
    mesh.face([blade[3], blade[2], blade[1], blade[0]], bright);
    mesh.face([end[3], end[2], end[1], end[0]], green);
}
#[derive(Component)]
pub(crate) struct GrainTruck {
    site: Point,
    origin: Point,
}

pub(super) fn attach_trucks(
    commands: &mut Commands,
    parent: Entity,
    world: &Sandbox,
    coord: ChunkCoord,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let ids: Vec<_> = region
        .grain_elevators_in_chunk(coord)
        .filter(|site| site.id.chunk() == coord)
        .map(|site| site.id)
        .collect();
    if !ids.is_empty() {
        commands.queue(move |world: &mut World| {
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(TRUCK));
            for site in ids {
                world.spawn((
                    GrainTruck {
                        site,
                        origin: coord.origin(),
                    },
                    WorldAssetRoot(model.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(parent),
                ));
            }
        });
    }
}

pub(crate) fn sync(
    expedition: Res<Expedition>,
    mut vehicles: Query<(&GrainTruck, &mut Transform, &mut Visibility)>,
) {
    let world = &expedition.world;
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    for (truck, mut pose, mut visibility) in &mut vehicles {
        let Some((site, point)) = world
            .grain_elevator_stock(truck.site)
            .and_then(|state| Some((region.grain_elevator(state.site)?, state.truck?)))
        else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let route = &site.truck_route;
        if let Some(index) = route.iter().position(|p| *p == point) {
            let (from, to) = if let Some(next) = route.get(index + 1) {
                (point, *next)
            } else {
                (route[index.saturating_sub(1)], point)
            };
            pose.rotation = direction([(to.x - from.x).signum(), (to.y - from.y).signum()]);
        }
        pose.translation = ground(point) - ground(truck.origin);
        *visibility = Visibility::Inherited;
    }
}
