//! Conserve occupied-frontage housing while assembling side-by-side private homes.
use super::{COMPACT_ATTACHED_REGION_GENERATOR_VERSION, RegionalWorld, block_cache::BlockCache};
use crate::{
    Point, Terrain,
    district::{Block, BuildingLot, District, Ground},
    region::{Settlement, SettlementKind},
    sample,
};
use std::sync::Arc;

const NEIGHBORHOOD: u64 = 0x38c7_729f_4e25_a133;
const FRONTAGE: u64 = 0x7c42_601e_0a9e_a827;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttachedBay {
    /// Compact edge-based homes can have different ownership on each storey.
    pub compact: bool,
    pub door: Point,
    pub rear_door: Point,
    pub sidewalk: Point,
    /// Nominal rectangular bay bounds before a rear party wall steps sideways.
    pub min: Point,
    /// Exclusive upper corner of the nominal bay.
    pub max: Point,
    pub mirrored: bool,
    pub grade_variant: u8,
    pub upper_variant: u8,
    /// West, then east party wall adjoining a neighbor.
    pub party_walls: [bool; 2],
    /// Signed world-x displacements of the west and east walls behind the jog.
    pub rear_wall_offsets: [i8; 2],
    /// Depth measured from the street facade where the rear wall jog takes effect.
    pub jog_start: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttachedDonor {
    pub door: Point,
    pub units: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttachedHomes {
    pub settlement: u32,
    pub block: Point,
    pub bays: Vec<AttachedBay>,
    pub previous: Vec<AttachedDonor>,
    pub bay_width: u8,
    pub depth: u8,
}

pub(super) struct Fit {
    pub description: AttachedHomes,
    pub lots: Vec<BuildingLot>,
}
impl Fit {
    /// Keep the proven land/street fit and paid dwelling count. Center the
    /// smaller row within that envelope and release the difference as yard.
    fn compact(mut self, draw: u64) -> Self {
        let desc = &mut self.description;
        let first = desc.bays[0];
        let irregular = desc.bays.iter().any(|b| b.rear_wall_offsets != [0, 0]);
        // Empirical regular frontage mix, keyed separately from street
        // admission, dimensions and mirroring. A row shares its ground plan.
        if !irregular {
            let program = sample(draw, 0x43f7_19a3_0e5d_78b1, desc.block.x, desc.block.y);
            let grade = match program % 1000 {
                0..486 => 0,
                486..581 => 2,
                _ => 1 + 2 * ((program >> 32) as u8 % 2),
            };
            for bay in &mut desc.bays {
                bay.grade_variant = grade;
            }
        }
        let width = if irregular { 7 } else { 6 };
        let depth = if irregular { 11 } else { 10 };
        let count = desc.bays.len();
        let start = first.min.x + (i32::from(desc.bay_width - width) * count as i32) / 2;
        let facing = (first.rear_door.y - first.door.y).signum();
        let back = first.door.y + facing * (i32::from(depth) - 1);
        let mut seams = vec![0i8; count + 1];
        if irregular {
            // Two pairs of a six-unit frontage interlock near the back. Keep
            // the jog on the room side of each plan, opposite its stair.
            let direction = desc
                .bays
                .iter()
                .flat_map(|b| b.rear_wall_offsets)
                .find(|&v| v != 0)
                .unwrap_or(0)
                .signum();
            if count == 6 {
                // The intact pair sits at one end. Reverse the complete
                // frontage as a group, including the two lending seams.
                for (index, bay) in desc.bays.iter_mut().enumerate() {
                    bay.mirrored = index % 2 == 1;
                }
                let altered = if direction < 0 { [3, 5] } else { [1, 3] };
                for seam in altered {
                    seams[seam] = direction;
                }
            } else {
                for seam in (1..count)
                    .rev()
                    .filter(|&s| !desc.bays[s - 1].mirrored)
                    .take(2)
                {
                    seams[seam] = direction;
                }
            }
        }
        for (i, (bay, lot)) in desc.bays.iter_mut().zip(&mut self.lots).enumerate() {
            let origin = Point::new(start + i as i32 * i32::from(width), first.door.y);
            let offsets = [seams[i], seams[i + 1]];
            *lot = BuildingLot::attached(
                origin,
                [width, depth],
                facing,
                bay.mirrored,
                [bay.grade_variant, bay.upper_variant],
                offsets,
            );
            let rear_x = if irregular { 5 } else { 2 };
            bay.compact = true;
            bay.door = lot.door;
            bay.rear_door = Point::new(
                origin.x
                    + if bay.mirrored {
                        i32::from(width) - 1 - rear_x
                    } else {
                        rear_x
                    },
                back,
            );
            bay.sidewalk.x = lot.door.x;
            bay.min = Point::new(origin.x, back.min(origin.y));
            bay.max = Point::new(origin.x + i32::from(width), back.max(origin.y) + 1);
            bay.jog_start = 2;
            bay.rear_wall_offsets = offsets;
        }
        desc.bay_width = width;
        desc.depth = depth;
        self
    }
    pub fn removes(&self, door: Point) -> bool {
        self.description.previous.iter().any(|d| d.door == door)
    }
}
pub(super) type AttachedCache = BlockCache<Arc<Fit>>;

#[derive(Clone, Copy)]
struct Slot {
    left: i32,
    right: i32,
    donor: Option<AttachedDonor>,
    slot: i32,
}

struct Proposal {
    slots: Vec<Slot>,
    units: u8,
    facing: i32,
    width: u8,
}

impl RegionalWorld {
    fn compact_fit_at(&self, point: Point) -> Option<Arc<Fit>> {
        if self.version < COMPACT_ATTACHED_REGION_GENERATOR_VERSION {
            return None;
        }
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        self.attached_fit(district, district.block_at(point), anchor)
    }

    pub fn compact_owner_at(&self, point: Point, level: i8) -> Option<Point> {
        self.compact_fit_at(point)?
            .lots
            .iter()
            .find(|lot| lot.compact_owner(point, level))
            .map(|l| l.door)
    }

    pub fn compact_edge_between(
        &self,
        from: Point,
        to: Point,
        level: i8,
    ) -> Option<crate::storeys::FloorEdge> {
        if u64::from(from.x.abs_diff(to.x)) + u64::from(from.y.abs_diff(to.y)) != 1 {
            return None;
        }
        // The row, including the one-cell ring around its exterior, is inside
        // its parent block. Both ordered queries resolve to the same boundary.
        let fit = self.compact_fit_at(from)?;
        fit.lots.iter().find_map(|lot| {
            let raw = lot
                .compact_edge(from, to, level)
                .or_else(|| lot.compact_edge(to, from, level))?;
            if self.version >= super::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
                && level == 1
                && lot.compact_owner(from, level) != lot.compact_owner(to, level)
            {
                let fitted =
                    self.furnished_houses
                        .as_ref()?
                        .get(self, *lot, self.select_cellar(*lot));
                return fitted
                    .resolved_storeys
                    .as_ref()?
                    .floor(level)?
                    .edge_between(from, to)
                    .copied();
            }
            Some(raw)
        })
    }
    /// One fitted street frontage, returned for any point in its parent block.
    pub fn attached_homes_at(&self, point: Point) -> Option<AttachedHomes> {
        self.attached.as_ref()?;
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        self.attached_fit(district, district.block_at(point), anchor)
            .map(|f| f.description.clone())
    }

    /// The individual private bay for a building's own street door.
    pub fn attached_bay_at(&self, door: Point) -> Option<AttachedBay> {
        self.attached.as_ref()?;
        let anchor = self.atlas.sample(door)?.settlement?;
        let district = self.district(anchor);
        self.attached_fit(district, district.block_at(door), anchor)?
            .description
            .bays
            .iter()
            .find(|b| b.door == door)
            .copied()
    }

    pub(super) fn attached_fit(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Option<Arc<Fit>> {
        let cache = self.attached.as_ref()?;
        if !matches!(
            anchor.kind,
            SettlementKind::Metro | SettlementKind::Regional | SettlementKind::Town
        ) {
            return None;
        }
        let seed = self.seed ^ u64::from(anchor.id);
        let cluster = sample(
            seed,
            NEIGHBORHOOD,
            block.key.x.div_euclid(4),
            block.key.y.div_euclid(4),
        );
        let draw = sample(seed, FRONTAGE, block.key.x, block.key.y);
        let rate = if cluster % 100 < 37 { 64 } else { 5 };
        if draw % 100 >= rate {
            return None;
        }
        cache.fit((anchor.id, block.key), || {
            if self.housing_mix_fit(district, block, anchor).is_some() {
                return None;
            }
            self.plan_attached(district, block, anchor, draw)
                .map(|fit| {
                    if self.version >= COMPACT_ATTACHED_REGION_GENERATOR_VERSION {
                        let mut fit = fit.compact(draw);
                        if self.version >= super::UPPER_HOME_REGION_GENERATOR_VERSION {
                            for lot in &mut fit.lots {
                                lot.fit_shelf_landing();
                            }
                        }
                        fit
                    } else {
                        fit
                    }
                })
                .filter(|fit| {
                    fit.lots
                        .iter()
                        .all(|&lot| self.riparian_frontage_fits(district, lot))
                })
                .map(Arc::new)
        })
    }

    fn plan_attached(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        draw: u64,
    ) -> Option<Fit> {
        let lots: Vec<_> = self
            .baseline_lots_in(district, block, anchor, block.rect.min, block.rect.max)
            .collect();
        let original = district.lots(block);
        let mut proposals = Vec::new();
        for facing in [1, -1] {
            let mut run: Vec<Slot> = Vec::new();
            for (slot, left, right) in district.frontages(block) {
                let lot = lots.iter().find(|l| {
                    (left..right).contains(&l.door.x)
                        && l.door.y - l.outward_from_door(1).y == facing
                });
                let donor = lot.and_then(|l| {
                    if l.door == self.objective.door {
                        return None;
                    }
                    let units = if l.is_single_house_candidate() {
                        1
                    } else {
                        l.belt_apartment_units()?
                    };
                    Some(AttachedDonor {
                        door: l.door,
                        units,
                    })
                });
                // A genuinely vacant parcel can widen a row that absorbs a prior apartment.
                // Keep vacated catalogue donors and nonresidential uses excluded.
                if donor.is_none()
                    && (lot.is_some()
                        || original.iter().any(|l| {
                            (left..right).contains(&l.door.x)
                                && l.door.y - l.outward_from_door(1).y == facing
                        }))
                {
                    run.clear();
                    continue;
                }
                run.push(Slot {
                    left,
                    right,
                    donor,
                    slot,
                });
                for start in 0..run.len().saturating_sub(1) {
                    let segment = &run[start..];
                    let units: u8 = segment
                        .iter()
                        .filter_map(|s| s.donor)
                        .map(|d| d.units)
                        .sum();
                    if units < 2
                        || (segment.iter().any(|s| s.donor.is_none())
                            && !segment.iter().filter_map(|s| s.donor).any(|d| d.units > 1))
                    {
                        continue;
                    }
                    // Reserve a strip outside each end wall so other uses keep their setbacks.
                    let width = ((right - segment[0].left - 2) / i32::from(units)).min(11);
                    if (7..=11).contains(&width) {
                        proposals.push(Proposal {
                            slots: segment.to_vec(),
                            units,
                            facing,
                            width: width as u8,
                        });
                    }
                }
            }
        }
        proposals.sort_by_key(|p| {
            let from_apartments: u8 = p
                .slots
                .iter()
                .filter_map(|s| s.donor)
                .filter(|d| d.units > 1)
                .map(|d| d.units)
                .sum();
            (
                std::cmp::Reverse(from_apartments),
                std::cmp::Reverse(p.units),
                sample(draw, FRONTAGE, p.slots[0].slot, p.facing),
            )
        });
        proposals
            .into_iter()
            .find_map(|p| self.fit_frontage(district, block, anchor, &lots, p, draw))
    }

    fn fit_frontage(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        existing: &[BuildingLot],
        p: Proposal,
        draw: u64,
    ) -> Option<Fit> {
        let facing = p.facing;
        let depth = 16 + ((draw >> 17) % 3) as u8;
        let left = p.slots.first()?.left;
        let span = p.slots.last()?.right - left;
        let start = left + (span - i32::from(p.units) * i32::from(p.width)) / 2;
        let street = if facing > 0 {
            block.rect.min.y
        } else {
            block.rect.max.y
        };
        // Use the yard-side edge of the public pavement for all bay approaches.
        let sidewalk = (1..9)
            .map(|i| street + facing * i)
            .rfind(|y| district.ground(block, Point::new(start, *y)) == Ground::Sidewalk)?;
        let front = sidewalk + facing * (2 + ((draw >> 12) % 3) as i32);
        let grade = ((draw >> 24) % 4) as u8;
        let upper = ((draw >> 29) % 4) as u8;
        let mut lots = Vec::new();
        let mut bays = Vec::new();
        let mirrors = |i: u8| (u64::from(i) + (draw >> 60)) % 2 == 1;
        // Jog only the edge opposite the stair hall in both homes. This adds
        // bedroom and kitchen area without moving the stairs or pinching either hall.
        let jogged_seam = (p.width >= 9 && (draw >> 46).is_multiple_of(9))
            .then(|| (0..p.units - 1).find(|&i| !mirrors(i)))
            .flatten();
        let jog = if draw & (1 << 41) == 0 { 2 } else { -2 };
        for i in 0..p.units {
            let mirrored = mirrors(i);
            let offsets = [
                if i.checked_sub(1).is_some_and(|j| Some(j) == jogged_seam) {
                    jog
                } else {
                    0
                },
                if Some(i) == jogged_seam { jog } else { 0 },
            ];
            let origin = Point::new(start + i32::from(i) * i32::from(p.width), front);
            // Many groups repeat the entire pair; some owners repartition an upper storey.
            let upper_variant = if (draw >> 37) % 3 == 1 && i == p.units / 2 {
                (upper + 1) % 4
            } else {
                upper
            };
            let lot = BuildingLot::attached(
                origin,
                [p.width, depth],
                facing,
                mirrored,
                [grade, upper_variant],
                offsets,
            );
            if !self.riparian_frontage_fits(district, lot) {
                return None;
            }
            let rect = lot.rect();
            if existing.iter().any(|other| {
                !p.slots
                    .iter()
                    .filter_map(|s| s.donor)
                    .any(|d| d.door == other.door)
                    && other.intersects(rect.min, rect.max)
            }) {
                return None;
            }
            for at in lot.footprint_tiles() {
                if district.ground(block, at) != Ground::Yard
                    || !self.row_surface(at, anchor)?.is_land_for_row()
                {
                    return None;
                }
            }
            let walk = Point::new(lot.door.x, sidewalk);
            let rear = lot.outward_from_door(-(i32::from(depth) - 1));
            let rear_exit = Point::new(
                if mirrored {
                    origin.x + i32::from(offsets[0]) + 2
                } else {
                    origin.x + i32::from(p.width) + i32::from(offsets[1]) - 3
                },
                rear.y + facing,
            );
            if self.reserves_riparian_ground(rear_exit)
                || !self.row_surface(rear_exit, anchor)?.is_land_for_row()
                || existing.iter().any(|other| {
                    !p.slots
                        .iter()
                        .filter_map(|s| s.donor)
                        .any(|d| d.door == other.door)
                        && other.contains(rear_exit)
                })
            {
                return None;
            }
            for y in sidewalk.min(front)..=sidewalk.max(front) {
                if y == front {
                    continue;
                }
                let surface = self.row_surface(Point::new(lot.door.x, y), anchor)?;
                if y == sidewalk {
                    if surface != Terrain::Pavement {
                        return None;
                    }
                } else if !surface.is_land_for_row() {
                    return None;
                }
            }
            bays.push(AttachedBay {
                compact: false,
                door: lot.door,
                rear_door: Point::new(rear_exit.x, rear.y),
                sidewalk: walk,
                min: Point::new(origin.x, rect.min.y),
                max: Point::new(origin.x + i32::from(p.width), rect.max.y),
                rear_wall_offsets: offsets,
                jog_start: depth - 6,
                mirrored,
                grade_variant: grade,
                upper_variant,
                party_walls: [i > 0, i + 1 < p.units],
            });
            lots.push(lot);
        }
        for x in bays.first()?.sidewalk.x..=bays.last()?.sidewalk.x {
            if self.row_surface(Point::new(x, sidewalk), anchor)? != Terrain::Pavement {
                return None;
            }
        }
        Some(Fit {
            lots,
            description: AttachedHomes {
                settlement: anchor.id,
                block: block.key,
                bays,
                previous: p.slots.iter().filter_map(|s| s.donor).collect(),
                bay_width: p.width,
                depth,
            },
        })
    }

    fn row_surface(&self, at: Point, anchor: Settlement) -> Option<Terrain> {
        let sample = self.atlas.sample(at)?;
        if sample.water
            || sample.settlement?.id != anchor.id
            || self.site_tile(at, sample.elevation_m).is_some()
        {
            return None;
        }
        let tile = self.compose(at, sample, None);
        (tile.walkable() && tile.feature.is_none()).then_some(tile.terrain)
    }
}

impl Terrain {
    fn is_land_for_row(self) -> bool {
        matches!(self, Terrain::Grass | Terrain::Field)
    }
}
