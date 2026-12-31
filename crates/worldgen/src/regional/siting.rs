//! Land claims on a completed town. Secondary developments are placed
//! before street surfacing, so use the street alignment and lots directly.
//! Calling street_surface or a finished ground patch here would recursively
//! request the very developments we are fitting.
use super::{
    OrientedBox, RegionalWorld, RoadTier, nav_topology, non_grid_town::road_tier_walk_width_m,
};
use crate::{ChunkCoord, Point, obb_overlaps_sat};

fn cuts_a_street(body: OrientedBox, tier: RoadTier, points: &[[f64; 2]]) -> bool {
    let width = f64::from(tier.half_width_m()) + road_tier_walk_width_m(tier) + 0.35;
    points.windows(2).any(|pair| {
        let [x, z] = pair[0];
        let dx = pair[1][0] - x;
        let dz = pair[1][1] - z;
        // Square end caps reserve the whole junction, even at a bend.
        obb_overlaps_sat(
            body,
            OrientedBox {
                center: [x + dx * 0.5, z + dz * 0.5],
                half_extents: [dx.hypot(dz) * 0.5 + width, width],
                angle_rad: dz.atan2(dx),
            },
            0.,
        )
    })
}

impl RegionalWorld {
    /// A building, porch, cellar stair or cultivated plot must fit as
    /// a whole. The original grid-only layouts keep their own siting.
    pub(super) fn town_land_available(&self, body: OrientedBox) -> bool {
        if !self.features().non_grid_towns {
            return true;
        }
        let [x, z] = body.center;
        let radius = body.half_extents[0].hypot(body.half_extents[1]);
        if self.rail_space_reserved(body.center, radius + 0.5) {
            return false;
        }
        let center = Point::new(x.round() as i32, z.round() as i32);
        let mut free = true;
        self.non_grid_towns
            .for_each_building_near(center, radius.ceil() as i32 + 4, |building| {
                if !free {
                    return;
                }
                let approach = building.approach_world;
                let entry = OrientedBox {
                    center: [f64::from(approach.x), f64::from(approach.y)],
                    half_extents: [1.15; 2],
                    angle_rad: 0.,
                };
                free = !obb_overlaps_sat(body, building.obb, 0.85)
                    && !obb_overlaps_sat(body, entry, 0.);
            });
        if !free {
            return false;
        }
        let reach = radius + 1.5;
        let lo = Point::new((x - reach).floor() as i32, (z - reach).floor() as i32).chunk();
        let hi = Point::new((x + reach).ceil() as i32, (z + reach).ceil() as i32).chunk();
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = ChunkCoord::new(x, y);
                if self
                    .non_grid_towns
                    .addressed_edges_in_chunk(c)
                    .any(|(_, e)| cuts_a_street(body, e.tier, &e.points))
                    || self
                        .town_gateways_in_chunk(c)
                        .any(|g| cuts_a_street(body, g.tier, &g.points))
                    || self
                        .active_buildings_in_chunk(c, None)
                        .iter()
                        .filter_map(nav_topology::building_plan_footprint_obb)
                        .any(|other| obb_overlaps_sat(body, other, 0.85))
                {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, RigidInteriorFrame};
    use std::collections::BTreeSet;

    fn check(world: &RegionalWorld, footprint: OrientedBox) {
        // Independent witnesses. Inspect the samples against the active
        // street and the whole rectangle against nearby parcels.
        let frame = RigidInteriorFrame::new(footprint);
        let [w, d] = footprint.half_extents;
        for u in -4..=4 {
            for v in -4..=4 {
                let at = frame.local_to_world([w * f64::from(u) / 4., d * f64::from(v) / 4.]);
                let p = Point::new(at[0].round() as i32, at[1].round() as i32);
                assert!(!world.point_inside_non_grid_vehicle_lane(p), "{p:?}");
                assert!(!world.rail_space_reserved(at, 0.15));
                assert!(
                    world
                        .building_id_at(p)
                        .is_none_or(|id| world.is_legacy_building_suppressed(id, None))
                );
            }
        }
        let [cx, cz] = footprint.center;
        let owner = Point::new(cx.round() as i32, cz.round() as i32).chunk();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let c = ChunkCoord::new(owner.x + dx, owner.y + dy);
                for building in world.solid_non_grid_buildings_in_chunk(c, None) {
                    assert!(!obb_overlaps_sat(footprint, building.obb, 0.));
                    let a = building.approach_world;
                    let [x, z] = frame.world_to_local([f64::from(a.x), f64::from(a.y)]);
                    assert!(x.abs() >= w + 0.8 || z.abs() >= d + 0.8);
                }
            }
        }
    }

    fn check_district_projection(world: &RegionalWorld) {
        // Use the raw grid as an independent reference for both town centres
        // and the belt where the historic streets resume.
        let mut restored = 0;
        for town in world.non_grid_towns().iter().take(24) {
            let edge = Point::new(town.center.x + town.radius_m, town.center.y);
            for coord in [town.center.chunk(), edge.chunk()] {
                let raw = world.buildings_in_chunk(coord);
                let pin = raw
                    .iter()
                    .find(|b| world.is_legacy_building_suppressed(b.id, None))
                    .map(|b| b.id);
                let chunk = world.chunk(coord);
                restored += usize::from(pin.is_some());
                for kept in std::iter::once(None).chain(pin.map(Some)) {
                    let actual = world.active_buildings_in_chunk(coord, kept);
                    let expected = raw
                        .iter()
                        .filter(|b| !world.is_legacy_building_suppressed(b.id, kept));
                    assert!(
                        actual.iter().eq(expected),
                        "projection at {coord:?} with {kept:?}"
                    );
                    let origin = coord.origin();
                    for y in 0..crate::CHUNK_SIZE {
                        for x in 0..crate::CHUNK_SIZE {
                            let p = Point::new(origin.x + x, origin.y + y);
                            let streamed = world.project_ground(p, chunk.tile(p).unwrap(), kept).0;
                            assert_eq!(
                                world.projected_ground_at(p, kept),
                                streamed,
                                "ground at {p:?} with {kept:?}"
                            );
                        }
                    }
                }
            }
        }
        assert!(restored > 0, "no displaced grid doors were exercised");
    }

    #[test]
    fn ribbon_buildings_farms_and_gardens_leave_the_actual_town_free() {
        for seed in [42, 573114, 99173] {
            let world = RegionalWorld::load_or_build_cached(seed, V3).expect("town");
            check_district_projection(&world);
            let sites = world.urban_ribbon_atlas().interiors();
            let mut uses = BTreeSet::new();
            for site in sites {
                uses.insert(site.archetype as u8);
                check(&world, site.frame.obb);
                if let Some(patio) = site.patio_obb {
                    check(&world, patio);
                }
            }
            let village = world.outer_rural_village_atlas();
            for farm in village.rural_interiors() {
                check(&world, farm.frame.obb);
                if let Some(porch) = farm.porch_obb {
                    check(&world, porch);
                }
                if let Some(cellar) = &farm.root_cellar {
                    check(&world, cellar.stairwell_obb);
                }
            }
            for field in village.crop_plots() {
                check(&world, field.plot_obb);
            }
            assert_eq!(uses.len(), 5);
            assert!(sites.len() >= 300);
            assert_eq!(village.rural_interiors().len(), 96);
            assert_eq!(village.crop_plots().len(), 48);
            eprintln!(
                "{seed}: {} urban, {} rural, {} fields",
                sites.len(),
                village.rural_interiors().len(),
                village.crop_plots().len()
            );
        }
    }
}
