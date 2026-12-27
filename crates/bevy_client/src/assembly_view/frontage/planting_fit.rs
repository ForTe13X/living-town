//! Fit planting groups to the private strip outside an ordinary entrance.

use std::collections::BTreeSet;

use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    BuildingKind, BuildingPlan, Point, Terrain,
    design::DesignSchool,
    regional::{ParkPlant, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan},
};

use super::super::{SIDES, visual_sample};

const MAX_ALONG_WALL: i32 = 6;
const MAX_APPROACH: i32 = 12;
const PLANTING_SALT: u64 = 0x4163_c531_d8ae_0275;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PlantRole {
    ClippedShrub,
    RoundedShrub,
    LowPlant,
    Planter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Planting {
    pub point: Point,
    pub side: usize,
    pub role: PlantRole,
}

#[derive(Clone, Copy)]
struct Front {
    door: Point,
    side: usize,
}

impl Front {
    fn at(self, along: i32, outward: i32) -> Point {
        let (x, y) = SIDES[self.side];
        Point::new(
            self.door.x + x * outward - y * along,
            self.door.y + y * outward + x * along,
        )
    }

    fn exposed_wall(self, floor: &FloorPlan, along: i32) -> bool {
        floor.cell(self.at(along, 0)) == Some(FloorCellKind::Wall)
            && floor.cell(self.at(along, 1)).is_none()
    }
}

pub(super) fn fit(plan: &BuildingPlan, world: &Sandbox) -> Vec<Planting> {
    let limit = match plan.kind {
        BuildingKind::Apartment => 4,
        BuildingKind::House => 3,
        BuildingKind::Shop => 2,
        _ => return Vec::new(),
    };
    let WorldSource::Region(region) = world.worldgen() else {
        return Vec::new();
    };
    let Some(floor) = plan
        .resolved_storeys
        .as_deref()
        .and_then(|storeys| storeys.floor(0))
    else {
        return Vec::new();
    };
    let Some(front) = primary_front(plan, floor, world, region) else {
        return Vec::new();
    };
    let Some(grade) = region
        .atlas()
        .sample(front.door)
        .filter(|sample| !sample.water)
    else {
        return Vec::new();
    };
    let Some(settlement) = grade.settlement else {
        return Vec::new();
    };

    let chunk_neighborhood: BTreeSet<_> = [-MAX_ALONG_WALL - 3, MAX_ALONG_WALL + 3]
        .into_iter()
        .flat_map(|along| [-2, 4].map(|depth| front.at(along, depth).chunk()))
        .collect();
    let verges: Vec<_> = chunk_neighborhood
        .iter()
        .flat_map(|&chunk| region.urban_verge_plants_in_chunk(chunk))
        .collect();
    let parking: Vec<_> = chunk_neighborhood
        .iter()
        .flat_map(|&chunk| {
            region
                .street_plan(chunk, world.pinned_legacy_building())
                .bays
                .clone()
        })
        .collect();
    let doors: Vec<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
        .map(|cell| cell.point)
        .collect();
    let clear = |along| {
        let wall = front.at(along, 0);
        let point = front.at(along, 1);
        let tile = world.tile(point);
        tile.terrain == Terrain::Grass
            && tile.feature.is_none()
            && region.building_id_at(wall) == Some(plan.id)
            && region.building_id_at(point).is_none()
            && region.atlas().sample(point).is_some_and(|surface| {
                !surface.water
                    && surface.elevation_m == grade.elevation_m
                    && surface
                        .settlement
                        .is_some_and(|site| site.id == settlement.id)
            })
            && doors
                .iter()
                .all(|door| door.x.abs_diff(point.x) + door.y.abs_diff(point.y) > 2)
            && plan.storefront.as_ref().is_none_or(|shop| {
                wall.y != shop.entrance.y
                    || !(shop.frontage_min_x..=shop.frontage_max_x).contains(&wall.x)
            })
            && private_ground_clear(region, point)
            && !parking.iter().any(|bay| bay.blocks(point))
            && !verges.iter().any(|plant| verge_touches(plant, point))
    };
    let key = visual_sample(world.seed() ^ PLANTING_SALT, plan.id);
    let runs = [-1, 1].map(|direction| {
        let count = if plan.kind == BuildingKind::Apartment {
            limit - usize::from((key >> if direction < 0 { 8 } else { 16 }) & 3 == 0)
        } else {
            limit
        };
        (2..=MAX_ALONG_WALL)
            .map(|distance| direction * distance)
            .take_while(|&along| front.exposed_wall(floor, along))
            .skip_while(|&along| !clear(along))
            .take_while(|&along| clear(along))
            .take(count)
            .map(|along| front.at(along, 1))
            .collect::<Vec<_>>()
    });

    let preferred = (key & 1) as usize;
    let pot_side = if runs[preferred].is_empty() {
        1 - preferred
    } else {
        preferred
    };
    let school = region.design_school_at(plan.id);
    let mut fitted = Vec::new();
    for (side, run) in runs.iter().enumerate() {
        let roles = plant_roles(
            run.len(),
            side == pot_side,
            school,
            key.rotate_right(8 * side as u32),
        );
        fitted.extend(
            run.iter()
                .copied()
                .zip(roles)
                .map(|(point, role)| Planting {
                    point,
                    side: front.side,
                    role,
                }),
        );
    }
    fitted
}

fn primary_front(
    plan: &BuildingPlan,
    floor: &FloorPlan,
    world: &Sandbox,
    region: &RegionalWorld,
) -> Option<Front> {
    let door = plan.door;
    if floor.cell(door) != Some(FloorCellKind::Door) {
        return None;
    }
    (0..SIDES.len())
        .map(|side| Front { door, side })
        .find(|front| {
            floor.cell(front.at(0, 1)).is_none()
                && matches!(floor.cell(front.at(0, -1)), Some(FloorCellKind::Room(_)))
                && [-1, 1]
                    .into_iter()
                    .all(|along| front.exposed_wall(floor, along))
                && has_sidewalk(*front, world, region)
        })
}

fn has_sidewalk(front: Front, world: &Sandbox, region: &RegionalWorld) -> bool {
    let first = front.at(0, 1);
    if let Some(cell) = region.residential_front_walk_at(first) {
        // The fitted route already checks the same source street and sidewalk.
        return cell.door == front.door && cell.previous == front.door;
    }

    for depth in 1..=MAX_APPROACH {
        let point = front.at(0, depth);
        let tile = world.tile(point);
        if tile.feature.is_some() {
            return false;
        }
        if tile.terrain == Terrain::Pavement {
            // For an older entrance, require a sidewalk against a real curb.
            let outer = world.tile(front.at(0, depth + 1)).terrain;
            return region.residential_front_walk_at(point).is_none()
                && (outer == Terrain::Road
                    || (outer == Terrain::Pavement
                        && world.tile(front.at(0, depth + 2)).terrain == Terrain::Road));
        }
        if tile.terrain != Terrain::Grass {
            return false;
        }
    }
    false
}

fn private_ground_clear(region: &RegionalWorld, point: Point) -> bool {
    region.residential_front_walk_at(point).is_none()
        && region.residential_front_garden_at(point).is_none()
        && region.frontage_yard_at(point).is_none()
        && region.grocery_service_court_at(point).is_none()
        && region.residential_drive_at(point).is_none()
        && !region.parking_pavement_at(point)
        && region.neighborhood_park_at(point).is_none()
        && region.urban_approach_curve_at(point).is_none()
        && region.urban_district_tile_at(point).is_none()
        && region.settlement_tract_tile_at(point).is_none()
        && !region.ground_detail_blocks_at(point)
}

fn verge_touches(plant: &ParkPlant, point: Point) -> bool {
    let x = (10 * plant.at.x.abs_diff(point.x)).saturating_sub(5);
    let y = (10 * plant.at.y.abs_diff(point.y)).saturating_sub(5);
    x * x + y * y <= u32::from(plant.radius_dm).pow(2)
}

fn plant_roles(
    length: usize,
    has_pot: bool,
    school: DesignSchool,
    key: u64,
) -> impl Iterator<Item = PlantRole> {
    let main = match school {
        DesignSchool::ArtsAndCrafts => PlantRole::RoundedShrub,
        DesignSchool::ArtDeco => PlantRole::ClippedShrub,
        DesignSchool::Bauhaus if key & 1 == 0 => PlantRole::RoundedShrub,
        DesignSchool::Bauhaus => PlantRole::ClippedShrub,
    };
    (0..length).map(move |index| match index {
        0 if has_pot => PlantRole::Planter,
        0 => main,
        2 if main == PlantRole::RoundedShrub => PlantRole::ClippedShrub,
        2 => PlantRole::RoundedShrub,
        _ => PlantRole::LowPlant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_groups_put_primary_fixtures_first_and_keep_low_plants_between_accents() {
        assert_eq!(
            plant_roles(4, true, DesignSchool::ArtsAndCrafts, 42).collect::<Vec<_>>(),
            [
                PlantRole::Planter,
                PlantRole::LowPlant,
                PlantRole::ClippedShrub,
                PlantRole::LowPlant
            ]
        );
        assert_eq!(
            plant_roles(3, false, DesignSchool::ArtDeco, 42).collect::<Vec<_>>(),
            [
                PlantRole::ClippedShrub,
                PlantRole::LowPlant,
                PlantRole::RoundedShrub
            ]
        );
        assert_eq!(plant_roles(0, true, DesignSchool::Bauhaus, 42).count(), 0);
    }

    #[test]
    fn verge_crowns_protect_every_tile_their_bounds_touch() {
        let plant = ParkPlant {
            at: Point::new(-24, 0),
            kind: worldgen::regional::ParkPlantKind::Oak,
            variant: 0,
            yaw: 0,
            radius_dm: 17,
            height_dm: 48,
        };
        assert!(verge_touches(&plant, Point::new(-22, 0)));
        assert!(verge_touches(&plant, Point::new(-23, 1)));
        assert!(!verge_touches(&plant, Point::new(-22, 2)));
        assert!(!verge_touches(&plant, Point::new(-24, 3)));
    }
}
