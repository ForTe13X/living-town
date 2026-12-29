//! Plant only after the roads, station approaches, active building
//! footprints and water are known. Neighbours compete by stable priority,
//! independently of which side of a chunk boundary streams first.
use super::{RegionalWorld, point_to_seg_dist_sq_2d};
use crate::{
    ChunkCoord, Point,
    regional::{ParcelUse, ParkPlant, ParkPlantKind, nav_topology::StreetFixtureKind2D},
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialOrd, PartialEq)]
pub enum TreeSite {
    StreetPit,
    Courtyard,
    Park,
    Garden,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TownTree {
    pub plant: ParkPlant,
    pub site: TreeSite,
}

impl TownTree {
    fn rank(self) -> (TreeSite, u8, Point, u8) {
        (
            self.site,
            self.plant.yaw,
            self.plant.at,
            self.plant.height_dm,
        )
    }

    fn radius(self) -> u32 {
        match self.site {
            TreeSite::StreetPit | TreeSite::Courtyard => 2,
            TreeSite::Park | TreeSite::Garden => 4,
        }
    }

    fn crowded_by(self, other: Self) -> bool {
        let a = self.plant.at;
        let b = other.plant.at;
        let r = self.radius().min(other.radius());
        a.x.abs_diff(b.x) <= r && a.y.abs_diff(b.y) <= r && other.rank() < self.rank()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlantBed {
    pub center: [f64; 2],
    pub seed: u64,
    /// Border colour series. A courtyard instead has a sheltered mixed bed.
    pub border: Option<u8>,
}

#[derive(Default, Debug, PartialEq)]
pub struct TownPlanting {
    pub trees: Vec<TownTree>,
    pub beds: Vec<PlantBed>,
}

impl RegionalWorld {
    fn planting_candidates(&self, c: ChunkCoord, pinned: Option<Point>) -> Arc<TownPlanting> {
        self.street_cache
            .plant_candidates
            .get_or_init((c, pinned), || {
                Arc::new(TownPlanting::survey(self, c, pinned))
            })
    }

    /// Most queried tiles never had a tree candidate. In particular, testing
    /// an entrance must not build all adjacent gardens and their front walks.
    pub fn town_trunk_at(&self, p: Point, pinned: Option<Point>) -> bool {
        self.planting_candidates(p.chunk(), pinned).trunk_at(p)
            && self.town_planting(p.chunk(), pinned).trunk_at(p)
    }

    fn tree_fits(&self, tree: TownTree, pinned: Option<Point>, here: &TownPlanting) -> bool {
        let p = tree.plant.at;
        if self.walk_touches_tile(p, pinned) {
            return false;
        }
        // Competition uses the eligible raw candidates, never a neighbour's
        // winners. That breaks recursive loads and resolves seams in either order.
        let blocks = |other: &TownTree| {
            tree.crowded_by(*other) && !self.walk_touches_tile(other.plant.at, pinned)
        };
        if here.trees.iter().any(blocks) {
            return false;
        }
        let margin = tree.radius() as i32;
        let lo = Point::new(p.x - margin, p.y - margin).chunk();
        let hi = Point::new(p.x + margin, p.y + margin).chunk();
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = ChunkCoord::new(x, y);
                if c != p.chunk() && self.planting_candidates(c, pinned).trees.iter().any(blocks) {
                    return false;
                }
            }
        }
        true
    }

    pub fn town_planting(&self, c: ChunkCoord, pinned: Option<Point>) -> Arc<TownPlanting> {
        self.street_cache.planting.get_or_init((c, pinned), || {
            let here = self.planting_candidates(c, pinned);
            if here.trees.is_empty() {
                return here;
            }
            let selected: Vec<_> = here
                .trees
                .iter()
                .copied()
                .filter(|&tree| self.tree_fits(tree, pinned, &here))
                .collect();
            if selected.len() == here.trees.len() {
                return here;
            }
            Arc::new(TownPlanting {
                trees: selected,
                beds: here.beds.clone(),
            })
        })
    }
}

impl TownPlanting {
    pub fn trunk_at(&self, p: Point) -> bool {
        self.trees.binary_search_by_key(&p, |t| t.plant.at).is_ok()
    }

    fn survey(region: &RegionalWorld, coord: ChunkCoord, pinned: Option<Point>) -> Self {
        let mut plan = Self::default();
        if !region.features().non_grid_towns {
            return plan;
        }
        let parcels = region.non_grid_parcels_in_chunk(coord);
        let roads = region.non_grid_road_edges_arc_in_chunk(coord);
        if parcels.is_empty()
            && roads.is_empty()
            && region.non_grid_buildings_in_chunk(coord).is_empty()
        {
            return plan;
        }
        let street = region.street_plan(coord, pinned);
        let nearby_sites: Vec<_> = region.nearby_site_entrances(coord, pinned).collect();
        let hits_site = |x: f64, z: f64, pad: f64| {
            nearby_sites.iter().any(|site| {
                x >= f64::from(site.min.x) - pad
                    && x <= f64::from(site.max.x) + pad
                    && z >= f64::from(site.min.y) - pad
                    && z <= f64::from(site.max.y) + pad
            })
        };
        let mut buildings = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                buildings.extend(region.solid_non_grid_buildings_in_chunk(
                    ChunkCoord::new(coord.x + dx, coord.y + dy),
                    pinned,
                ));
            }
        }
        let hits_bldg = |x: f64, z: f64, pad: f64| {
            hits_site(x, z, pad) || buildings.iter().any(|b| b.contains_padded(x, z, pad))
        };
        let hits_any_road = |x: f64, z: f64, pad: f64| {
            roads.iter().any(|edge| {
                edge.points.windows(2).any(|s| {
                    point_to_seg_dist_sq_2d(x, z, s[0][0], s[0][1], s[1][0], s[1][1])
                        < (pad + f64::from(edge.tier.half_width_m())).powi(2)
                })
            })
        };
        let open_ground = |p: Point, rad: f64| {
            !region.rail_reserves_point(p, rad)
                && !region.street_reserved_by_megaproject(f64::from(p.x), f64::from(p.y))
                && !region.atlas().is_open_water(p)
                && !street
                    .clearance
                    .iter()
                    .any(|q| (q[0] - f64::from(p.x)).hypot(q[1] - f64::from(p.y)) < 2.)
                && !street
                    .crossings
                    .iter()
                    .any(|c| c.contains(f64::from(p.x), f64::from(p.y), 1.))
        };
        let mut try_plant = |wx: f64, wz: f64, hash: usize, site: TreeSite| {
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if pt.chunk() != coord {
                return;
            }
            let (kind, radius_dm, height_dm) = match site {
                TreeSite::StreetPit => (
                    ParkPlantKind::Elm,
                    22 + (hash % 9) as u8,
                    64 + ((hash >> 3) % 21) as u8,
                ),
                TreeSite::Courtyard => (
                    ParkPlantKind::Birch,
                    22 + (hash % 9) as u8,
                    56 + ((hash >> 3) % 18) as u8,
                ),
                _ => (
                    [ParkPlantKind::Elm, ParkPlantKind::Oak, ParkPlantKind::Birch][hash % 3],
                    34 + (hash % 15) as u8,
                    78 + ((hash >> 3) % 34) as u8,
                ),
            };
            if !open_ground(pt, f64::from(radius_dm) * 0.1 + 0.4)
                || region.point_inside_non_grid_vehicle_lane(pt)
            {
                return;
            }
            if site != TreeSite::StreetPit
                && region
                    .street_contact(f64::from(pt.x), f64::from(pt.y), pinned)
                    .is_some()
            {
                return;
            }
            if site != TreeSite::Courtyard
                && (hits_bldg(f64::from(pt.x), f64::from(pt.y), 1.15)
                    || buildings.iter().any(|b| {
                        b.approach_world.x.abs_diff(pt.x) <= 1
                            && b.approach_world.y.abs_diff(pt.y) <= 1
                    }))
            {
                return;
            }
            for dz in -2..=2 {
                for dx in -2..=2 {
                    if region
                        .building_id_at(Point::new(pt.x + dx, pt.y + dz))
                        .is_some_and(|id| !region.is_legacy_building_suppressed(id, pinned))
                    {
                        return;
                    }
                }
            }
            plan.trees.push(TownTree {
                site,
                plant: ParkPlant {
                    at: pt,
                    kind,
                    variant: (hash % 8) as u8,
                    yaw: hash.wrapping_mul(53) as u8,
                    radius_dm,
                    height_dm,
                },
            });
        };
        for fix in &street.fixtures {
            if fix.kind == StreetFixtureKind2D::TreePit
                && !hits_site(fix.center[0], fix.center[1], 2.4)
            {
                try_plant(
                    fix.center[0],
                    fix.center[1],
                    (fix.id as usize).wrapping_mul(31) ^ usize::from(fix.variant),
                    TreeSite::StreetPit,
                );
            }
        }
        for parcel in parcels {
            let hw = parcel.obb.half_extents[0];
            let hd = parcel.obb.half_extents[1];
            if hw < 4.4 || hd < 4.4 {
                continue;
            }
            let ca = parcel.obb.angle_rad.cos();
            let sa = parcel.obb.angle_rad.sin();
            let is_park = parcel.use_kind == ParcelUse::PocketPark;
            let quads: &[(f64, f64)] = if is_park {
                &[
                    (-0.56, -0.54),
                    (0.56, -0.52),
                    (-0.54, 0.56),
                    (0.54, 0.54),
                    (-0.34, -0.68),
                    (0.68, 0.30),
                    (-0.68, 0.28),
                    (0.32, 0.68),
                ]
            } else {
                &[
                    (-0.55, -0.52),
                    (0.54, -0.54),
                    (-0.52, 0.55),
                    (0.56, 0.52),
                    (0.0, -0.66),
                    (0.0, 0.66),
                ]
            };
            for (qi, &(fx, fz)) in quads.iter().enumerate() {
                let h = parcel.id.wrapping_mul(29) ^ qi.wrapping_mul(17);
                if !is_park && qi >= 4 && !h.is_multiple_of(2) {
                    continue;
                }
                let jx = ((h % 11) as f64 / 10.0 - 0.5) * 1.6;
                let jz = (((h >> 4) % 11) as f64 / 10.0 - 0.5) * 1.6;
                let lx = hw * fx + jx;
                let lz = hd * fz + jz;
                if lx.abs() < 2.2 || lz.abs() < 2.2 {
                    continue;
                }
                let wx = parcel.obb.center[0] + lx * ca - lz * sa;
                let wz = parcel.obb.center[1] + lx * sa + lz * ca;
                if !hits_bldg(wx, wz, 2.85) && !hits_any_road(wx, wz, 2.85) {
                    try_plant(
                        wx,
                        wz,
                        h,
                        if is_park {
                            TreeSite::Park
                        } else {
                            TreeSite::Garden
                        },
                    );
                }
            }
            for (fi, &(fx, fz)) in [
                (-0.30_f64, -0.28_f64),
                (0.30, 0.28),
                (-0.56, 0.50),
                (0.56, -0.50),
            ]
            .iter()
            .enumerate()
            {
                if !(parcel.id + fi).is_multiple_of(2) {
                    continue;
                }
                let h = parcel.id.wrapping_mul(43) ^ fi.wrapping_mul(23);
                let jx = ((h & 0x3f) as f64 / 63.0 - 0.5) * 0.90;
                let jz = (((h >> 6) & 0x3f) as f64 / 63.0 - 0.5) * 0.90;
                let lx = hw * fx + jx;
                let lz = hd * fz + jz;
                if lx.abs() < 1.85 || lz.abs() < 1.85 {
                    continue;
                }
                let wx = parcel.obb.center[0] + lx * ca - lz * sa;
                let wz = parcel.obb.center[1] + lx * sa + lz * ca;
                let pt = Point::new(wx.round() as i32, wz.round() as i32);
                if pt.chunk() != coord || hits_bldg(wx, wz, 2.15) || hits_any_road(wx, wz, 2.35) {
                    continue;
                }
                if open_ground(pt, 1.0) && region.street_contact(wx, wz, pinned).is_none() {
                    plan.beds.push(PlantBed {
                        center: [wx, wz],
                        seed: h as u64,
                        border: Some(((parcel.id + fi) % 5) as u8),
                    });
                }
            }
        }
        for b in buildings.iter() {
            let Some(court) = b.structure().ground().court() else {
                continue;
            };
            if court.size().into_iter().min().unwrap() < 3200 {
                continue;
            }
            let [wx, wz] = b.survey_box(court).center;
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if pt.chunk() == coord
                && open_ground(pt, 1.7)
                && !hits_any_road(wx, wz, 2.)
                && !hits_site(wx, wz, 2.2)
            {
                let seed = (b.style_hash & 0xffff) as usize;
                let clearance = 2400 + (seed % 9) as i32 * 100;
                if court.expanded(-clearance).contains(b.interior_point_mm(pt)) {
                    try_plant(wx, wz, seed, TreeSite::Courtyard);
                }
                plan.beds.push(PlantBed {
                    center: [wx, wz],
                    seed: b.style_hash,
                    border: None,
                });
            }
        }
        plan.trees.sort_by_key(|t| (t.plant.at, t.rank()));
        plan.trees.dedup_by_key(|t| t.plant.at);
        plan
    }
}

#[cfg(test)]
mod tests;
