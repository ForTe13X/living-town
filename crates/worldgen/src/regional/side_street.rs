//! Small houses on perpendicular streets in already inhabited residential blocks.
#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
use super::{
    Block, BuildingLot, District, FrontageZone, RegionalWorld, Settlement, block_cache::BlockCache,
    distance_squared,
};
use crate::{BuildingKind, Point, Terrain, district::Ground, sample};
use std::{collections::BTreeMap, sync::Arc};

const COTTAGE: u64 = 0x6534_13f0_e547_dbe2;
const CONTEXT: i32 = 112;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct SideStreets {
    #[serde(skip)]
    blocks: BlockCache<Arc<Vec<BuildingLot>>>,
    #[serde(skip)]
    frontages: BlockCache<Arc<Vec<BuildingLot>>>,
    special: BTreeMap<(i32, i32), Vec<Point>>,
}

impl SideStreets {
    pub(super) fn clear_plans(&self) {
        self.blocks.clear();
        self.frontages.clear();
    }

    pub(super) fn new(world: &RegionalWorld) -> Self {
        let mut result = Self::default();
        let institutions = world
            .settlement_tracts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(world.urban_districts().iter().flat_map(|s| &s.parcels))
            .filter_map(|p| p.plan_ref())
            .filter(|p| {
                matches!(
                    p.kind,
                    BuildingKind::Civic
                        | BuildingKind::Hospital
                        | BuildingKind::Shop
                        | BuildingKind::Workshop
                ) || p.storefront.is_some()
            })
            .map(|p| p.door);
        for point in institutions
            .chain(world.farmsteads().iter().map(|site| site.shed))
            .chain(world.industrial_sites().iter().map(|s| s.id))
            .chain(
                world
                    .employment_estates()
                    .iter()
                    .flat_map(|s| s.buildings.iter().map(|b| b.id)),
            )
            .chain(world.civic_sites().iter().map(|s| s.id))
        {
            result
                .special
                .entry((point.x.div_euclid(CONTEXT), point.y.div_euclid(CONTEXT)))
                .or_default()
                .push(point);
        }
        result
    }

    pub(super) fn original_frontages(
        &self,
        world: &RegionalWorld,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Arc<Vec<BuildingLot>> {
        self.frontages.get_or_insert((anchor.id, block.key), || {
            Arc::new(
                world
                    .frontage_lots_in(district, block, anchor, block.rect.min, block.rect.max)
                    .collect(),
            )
        })
    }

    pub(super) fn cottages(
        &self,
        world: &RegionalWorld,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Option<Arc<Vec<BuildingLot>>> {
        self.blocks.fit((anchor.id, block.key), || {
            let local = self.original_frontages(world, district, block, anchor);
            if local.iter().filter(|lot| lot.dwelling_count() > 0).count() < 2
                || local.iter().any(|lot| sensitive(*lot))
            {
                return None;
            }
            let center = Point::new(
                (block.rect.min.x + block.rect.max.x) / 2,
                (block.rect.min.y + block.rect.max.y) / 2,
            );
            if world.frontage_zone_at(center) != Some(FrontageZone::Residential) {
                return None;
            }
            let reach = CONTEXT + 22;
            let a = district
                .block_at(Point::new(
                    block.rect.min.x - reach,
                    block.rect.min.y - reach,
                ))
                .key;
            let z = district
                .block_at(Point::new(
                    block.rect.max.x + reach,
                    block.rect.max.y + reach,
                ))
                .key;
            // Context is an exclusion, so the first qualifying neighbour is
            // conclusive. Check the local block first, then move outwards.
            let nearby = std::cell::LazyCell::new(|| {
                let mut keys: Vec<_> = (a.y..=z.y)
                    .flat_map(|y| (a.x..=z.x).map(move |x| Point::new(x, y)))
                    .collect();
                keys.sort_unstable_by_key(|&key| distance_squared(key, block.key));
                keys
            });
            let near_business = |at: Point| {
                nearby.iter().any(|&key| {
                    self.original_frontages(world, district, district.block(key), anchor)
                        .iter()
                        .any(|&lot| {
                            sensitive(lot)
                                && distance_squared(center_of(lot), at) <= i64::from(CONTEXT).pow(2)
                        })
                })
            };
            let yards = world
                .zoning
                .as_ref()
                .and_then(|zone| zone.yards(world, district, anchor, block));
            let mut admitted: Vec<BuildingLot> = Vec::new();
            for facing in [1, -1] {
                let line = block.key.x + i32::from(facing < 0);
                // A residential street carries a run for several blocks. The
                // adjoining parallel street keeps the original gardens.
                let phase = sample(
                    world.seed ^ u64::from(anchor.id),
                    COTTAGE,
                    line.div_euclid(8),
                    block.key.y.div_euclid(4),
                );
                if line.rem_euclid(2) != (phase & 1) as i32 {
                    continue;
                }
                let street_x = if facing == 1 {
                    block.rect.min.x
                } else {
                    block.rect.max.x
                };
                let Some(clearance) = (1..16).find(|&n| {
                    district.ground(block, Point::new(street_x + facing * n, center.y))
                        == Ground::Yard
                }) else {
                    continue;
                };
                let center_y = center.y;
                // Start inside the long side of the block. The usual rows
                // facing the other two streets reserve both back gardens.
                for offset in [0, -17, 17] {
                    let roll = sample(world.seed, COTTAGE, street_x + facing, center_y + offset);
                    let y = center_y + offset + (roll % 5) as i32 - 2;
                    let door = Point::new(
                        street_x + facing * (clearance + 5 + ((roll >> 9) % 5) as i32),
                        y,
                    );
                    let width = 8 + ((roll >> 16) % 4) as i32;
                    let depth = 11 + ((roll >> 24) % 4) as i32;
                    let Some(candidate) =
                        BuildingLot::side_street_cottage(world.seed, door, width, depth, facing)
                    else {
                        continue;
                    };
                    let center = center_of(candidate);
                    if self.near_special(center)
                        || world.frontage_zone_at(door) != Some(FrontageZone::Residential)
                    {
                        continue;
                    }
                    let r = candidate.rect();
                    let pad_min = Point::new(r.min.x - 2, r.min.y - 3);
                    let pad_max = Point::new(r.max.x + 2, r.max.y + 3);
                    if !block.rect.contains(pad_min)
                        || !block.rect.contains(pad_max)
                        || local
                            .iter()
                            .chain(&admitted)
                            .any(|other| other.intersects(pad_min, pad_max))
                    {
                        continue;
                    }
                    // Reject reserved open yards, including ground without a roof.
                    if yards.as_ref().is_some_and(|sites| {
                        sites.iter().any(|yard| {
                            yard.min.x < pad_max.x
                                && yard.max.x > pad_min.x
                                && yard.min.y.min(yard.curb.y) < pad_max.y
                                && yard.max.y.max(yard.curb.y + 1) > pad_min.y
                        })
                    }) {
                        continue;
                    }
                    let length = street_x.abs_diff(door.x);
                    let crossed_drive = (1..=length).any(|step| {
                        local
                            .iter()
                            .chain(&admitted)
                            .any(|other| other.contains(candidate.outward_from_door(step as i32)))
                    });
                    let blocks_old_approach = local.iter().any(|existing| {
                        (1..=24)
                            .map(|n| existing.outward_from_door(n))
                            .take_while(|&p| district.ground(block, p) == Ground::Yard)
                            .any(|p| candidate.contains(p))
                    });
                    let crosses_yard = yards.as_ref().is_some_and(|sites| {
                        (1..=length).any(|step| {
                            sites.iter().any(|yard| {
                                yard.surface(candidate.outward_from_door(step as i32))
                                    .is_some()
                            })
                        })
                    });
                    if !crosses_yard
                        && !crossed_drive
                        && !blocks_old_approach
                        && world.riparian_frontage_fits(district, candidate)
                        && !near_business(center)
                        && clear_site(world, district, block, anchor, candidate, street_x)
                    {
                        admitted.push(candidate);
                    }
                }
            }
            (!admitted.is_empty()).then(|| Arc::new(admitted))
        })
    }

    fn near_special(&self, p: Point) -> bool {
        let x = p.x.div_euclid(CONTEXT);
        let y = p.y.div_euclid(CONTEXT);
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                self.special.get(&(x + dx, y + dy)).is_some_and(|sites| {
                    sites
                        .iter()
                        .any(|&s| distance_squared(p, s) <= i64::from(CONTEXT).pow(2))
                })
            })
        })
    }
}

fn center_of(lot: BuildingLot) -> Point {
    let r = lot.rect();
    Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}

fn sensitive(lot: BuildingLot) -> bool {
    matches!(
        lot.frontage_kind(),
        BuildingKind::Shop | BuildingKind::Workshop
    ) || lot.storefront().is_some()
}

/// Reclaim the old front lobby for a single-level sales floor and stockroom.
/// Existing apartment-over-retail, separate stair, and shared gallery programs
/// retain their actual upper structure and individual access.
pub(super) fn commercial_floor(
    sites: &SideStreets,
    seed: u64,
    district: District,
    lot: BuildingLot,
) -> BuildingLot {
    if lot.frontage_kind() != BuildingKind::Shop
        || lot.dwelling_count() != 1
        || sample(seed, 0x4544_d9ab_cae3_0201, lot.door.x, lot.door.y).is_multiple_of(5)
    {
        return lot;
    }
    if !sites.near_special(center_of(lot))
        && lot.shop_access().is_some_and(|access| {
            access.kind == super::ShopAccessKind::FrontLobby && !access.has_shared_gallery()
        })
    {
        district.fit_frontage(lot, BuildingKind::Shop, true)
    } else {
        lot
    }
}

fn clear_site(
    world: &RegionalWorld,
    district: District,
    block: Block,
    anchor: Settlement,
    lot: BuildingLot,
    street_x: i32,
) -> bool {
    // Two-pass pure boolean check (100% bit-exact): validate cheap ground/terrain/elevation/donor
    // invariants across the footprint before touching lazy SiteLayer/Hotel/Studio caches.
    let mut low = u16::MAX;
    let mut high = 0;
    for p in lot.footprint_tiles() {
        if district.ground(block, p) != Ground::Yard {
            return false;
        }
        let Some(land) = world.atlas.sample(p) else {
            return false;
        };
        if land.water
            || land.settlement.map(|s| s.id) != Some(anchor.id)
            || world.urban.donor_at(p).is_some()
            || world.tracts.donor_at(p).is_some()
        {
            return false;
        }
        let tile = world.compose(p, land, None);
        if tile.feature.is_some()
            || !matches!(
                tile.terrain,
                Terrain::Grass | Terrain::Forest | Terrain::Field
            )
        {
            return false;
        }
        low = low.min(land.elevation_m);
        high = high.max(land.elevation_m);
        if high - low > 2 {
            return false;
        }
    }
    for p in lot.footprint_tiles() {
        let Some(land) = world.atlas.sample(p) else {
            return false;
        };
        if world.projected_site_tile(p, land.elevation_m).is_some()
            || world.studio_at_envelope(p).is_some()
        {
            return false;
        }
    }
    let valid = |p: Point| {
        let land = world.atlas.sample(p)?;
        if land.water
            || land.settlement?.id != anchor.id
            || world.urban.donor_at(p).is_some()
            || world.tracts.donor_at(p).is_some()
        {
            return None;
        }
        let tile = world.compose(p, land, None);
        if world.projected_site_tile(p, land.elevation_m).is_some()
            || world.studio_at_envelope(p).is_some()
        {
            return None;
        }
        Some((tile, land.elevation_m))
    };
    if high - low > 2 {
        return false;
    }
    let mut pavement = false;

    let mut previous = None::<u16>;
    let length = street_x.abs_diff(lot.door.x);
    for n in 0..=length {
        let p = lot.outward_from_door(n as i32);
        let Some((tile, grade)) = valid(p) else {
            return false;
        };
        if !tile.walkable()
            || tile.feature.is_some()
            || n == length && tile.terrain != Terrain::Road
            || previous.is_some_and(|h| h.abs_diff(grade) > 1)
        {
            return false;
        }
        pavement |= tile.terrain == Terrain::Pavement;
        previous = Some(grade);
    }
    pavement
}
