use super::{ParkingBay, ParkingUse, at};
use crate::{
    BuildingKind, CHUNK_SIZE, ChunkCoord, Feature, Point, Terrain, Tile,
    district::{Block, BuildingLot, District, Ground},
    region::{RegionSample, Settlement},
    regional::RegionalWorld,
    sample,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct DistrictDriveway {
    pub bay: ParkingBay,
    start: Point,
}

impl DistrictDriveway {
    pub fn paved(self, p: Point) -> bool {
        let dx = p.x - self.start.x;
        let dy = p.y - self.start.y;
        let f = self.bay.forward;
        (0..6).contains(&(dx * f[0] + dy * f[1])) && (dx * f[1] - dy * f[0]).abs() <= 1
    }
    fn touches(self, c: ChunkCoord) -> bool {
        [-1, 1].into_iter().any(|s| {
            [0, 5]
                .into_iter()
                .any(|d| at(self.start, self.bay.forward, s, d).chunk() == c)
        })
    }
}

impl RegionalWorld {
    fn driveways_on(
        &self,
        town: Settlement,
        district: District,
        block: Block,
    ) -> Option<Arc<Vec<DistrictDriveway>>> {
        self.parking.driveways.fit((town.id, block.key), || {
            let lots: Vec<_> = self
                .frontage_lots_and_services(district, block, town, block.rect.min, block.rect.max)
                .collect();
            let services = self
                .commercial
                .as_ref()
                .and_then(|c| c.block(self, district, block, town));
            let mut drives = Vec::new();
            for lot in &lots {
                let h = sample(self.seed, 0x5044_5256, lot.door.x, lot.door.y);
                if lot.frontage_kind() != BuildingKind::House || h % 100 >= 38 {
                    continue;
                }
                let outward = lot.outward_from_door(1);
                let f = [lot.door.x - outward.x, lot.door.y - outward.y];
                let side = if h & 0x200 != 0 { 1 } else { -1 };
                let mut selected = None;
                'candidate: for sign in [side, -side] {
                    for offset in 3..=12 {
                        let axis = |s, d| at(lot.door, f, sign * offset + s, d);
                        let Some(road) = (-26..=0)
                            .rev()
                            .find(|d| district.ground(block, axis(0, *d)) == Ground::Street)
                        else {
                            continue;
                        };
                        let Some(start) = (road + 1..=2)
                            .find(|d| district.ground(block, axis(0, *d)) == Ground::Yard)
                        else {
                            continue;
                        };
                        if !(-1..=1)
                            .all(|s| district.ground(block, axis(s, road)) == Ground::Street)
                        {
                            continue;
                        }
                        if !(road + 1..start + 6).all(|d| {
                            (-1..=1).all(|s| {
                                let q = axis(s, d);
                                block.rect.contains(q)
                                    && !lots
                                        .iter()
                                        .any(|other| other.contains(q) || near_door(*other, q))
                                    && !drives.iter().any(|other: &DistrictDriveway| other.paved(q))
                                    && !services
                                        .as_ref()
                                        .is_some_and(|sites| sites.iter().any(|site| site.paved(q)))
                                    && (d < start
                                        || district.ground(block, q) == Ground::Yard
                                            && !self.reserves_riparian_ground(q))
                            })
                        }) {
                            continue;
                        }
                        // Check the source terrain under the small proposed pad after cheaper lot tests.
                        let mut height = None::<u16>;
                        if !(road..start + 6).all(|d| {
                            let q = axis(0, d);
                            self.atlas.sample(q).is_some_and(|s| {
                                let ok = !s.water
                                    && s.settlement.is_some_and(|a| a.id == town.id)
                                    && height.is_none_or(|last| last.abs_diff(s.elevation_m) <= 1)
                                    && self.site_tile(q, s.elevation_m).is_none();
                                height = Some(s.elevation_m);
                                ok
                            })
                        }) {
                            continue;
                        }
                        selected = Some(DistrictDriveway {
                            start: axis(0, start),
                            bay: ParkingBay::new(
                                self.seed,
                                lot.door,
                                axis(0, start + 3),
                                f,
                                ParkingUse::Residential,
                                false,
                            ),
                        });
                        break 'candidate;
                    }
                }
                if let Some(drive) = selected {
                    drives.push(drive);
                }
            }
            (!drives.is_empty()).then(|| Arc::new(drives))
        })
    }

    pub fn district_driveways_in_chunk(&self, c: ChunkCoord) -> Vec<DistrictDriveway> {
        if self.zoning.is_none() {
            return Vec::new();
        }
        let min = c.origin();
        let max = Point::new(min.x + CHUNK_SIZE, min.y + CHUNK_SIZE);
        let mut drives = Vec::new();
        for &town in self.atlas.settlements() {
            let near = Point::new(
                town.center.x.clamp(min.x, max.x - 1),
                town.center.y.clamp(min.y, max.y - 1),
            );
            if super::super::distance_squared(town.center, near)
                > i64::from(town.radius + CHUNK_SIZE).pow(2)
            {
                continue;
            }
            let district = self.district(town);
            for block in district.blocks_in_chunk(c) {
                if let Some(v) = self.driveways_on(town, district, block) {
                    drives.extend(v.iter().copied().filter(|d| d.touches(c)));
                }
            }
        }
        drives
    }

    pub(in crate::regional) fn driveway_tile(
        &self,
        p: Point,
        s: RegionSample,
        tile: Tile,
    ) -> Option<Tile> {
        let town = s.settlement?;
        let district = self.district(town);
        let drives = self.driveways_on(town, district, district.block_at(p))?;
        let drive = drives.iter().find(|d| d.paved(p))?;
        Some(Tile {
            terrain: Terrain::Pavement,
            feature: drive.bay.blocks(p).then_some(Feature::ParkedVehicle),
            ..tile
        })
    }
}

fn near_door(lot: BuildingLot, p: Point) -> bool {
    let door = lot.door;
    (p.x - door.x).abs() + (p.y - door.y).abs() <= 2
        || (1..=9).any(|d| lot.outward_from_door(d) == p)
}
