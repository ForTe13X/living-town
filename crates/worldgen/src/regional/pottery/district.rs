use super::{
    PotteryProgram, PotteryShop,
    plan::{self, Frame},
};
use crate::{
    BuildingPlan, Point, Terrain,
    regional::{
        BankProgram, EstateBuilding, EstateBuildingKind, RegionalWorld, TractParcel,
        TractParcelKind, TractTile, neighborhood_shop,
    },
    sample,
    storeys::FloorCellKind,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy)]
struct Street {
    frame: Frame,
    length: i32,
}
struct Addition {
    tiles: BTreeMap<Point, TractTile>,
    parcels: Vec<TractParcel>,
    potters: Vec<PotteryShop>,
    streets: Vec<super::CommercialStreet>,
    bays: Vec<crate::regional::ParkingBay>,
}
impl Addition {
    fn paint(&mut self, p: Point, t: TractTile) {
        if t == TractTile::Street || self.tiles.get(&p) != Some(&TractTile::Street) {
            self.tiles.insert(p, t);
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    Clear,
    Road,
    Reserved,
}
struct Survey<'a> {
    world: &'a RegionalWorld,
    elevation: u16,
    protected: Vec<(Point, Point)>,
    cache: HashMap<Point, Ground>,
}
impl Survey<'_> {
    fn ground(&mut self, p: Point) -> Ground {
        *self.cache.entry(p).or_insert_with(|| {
            if self
                .protected
                .iter()
                .any(|&(min, max)| min.x <= p.x && p.x < max.x && min.y <= p.y && p.y < max.y)
            {
                return Ground::Reserved;
            }
            let Some(s) = self.world.atlas().sample(p) else {
                return Ground::Reserved;
            };
            if s.water || s.elevation_m.abs_diff(self.elevation) > 3 {
                return Ground::Reserved;
            }
            let tile = self.world.tile(p);
            if tile.feature.is_some() {
                return Ground::Reserved;
            }
            match tile.terrain {
                Terrain::Road => Ground::Road,
                Terrain::Grass | Terrain::Forest | Terrain::Field => Ground::Clear,
                _ => Ground::Reserved,
            }
        })
    }
    fn street(&mut self, add: &mut Addition, frame: Frame, limit: i32) -> Street {
        let mut length = 0;
        for y in 1..=limit {
            let row = [-5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5].map(|x| self.ground(frame.at(x, y)));
            if row.contains(&Ground::Reserved)
                || (-5..=5).any(|x| {
                    add.tiles
                        .get(&frame.at(x, y))
                        .is_some_and(|t| !matches!(t, TractTile::Street | TractTile::Sidewalk))
                })
            {
                break;
            }
            for (x, g) in (-5i32..=5).zip(row) {
                // The original road keeps its surface, geometry and ownership at the junction.
                if g == Ground::Clear {
                    add.paint(
                        frame.at(x, y),
                        if x.abs() <= 3 {
                            TractTile::Street
                        } else {
                            TractTile::Sidewalk
                        },
                    );
                }
            }
            length = y;
            if row[5] == Ground::Road {
                break;
            }
        }
        Street { frame, length }
    }
}
fn bounds(a: Point, b: Point) -> (Point, Point) {
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    )
}
fn fit(
    w: &RegionalWorld,
    bank: &super::super::BankBranch,
    end: Point,
    forward: [i32; 2],
    protected: Vec<(Point, Point)>,
) -> Addition {
    let mut add = Addition {
        tiles: BTreeMap::new(),
        parcels: Vec::new(),
        potters: Vec::new(),
        streets: Vec::new(),
        bays: Vec::new(),
    };
    let Some(end_sample) = w.atlas().sample(end) else {
        return add;
    };
    let mut survey = Survey {
        world: w,
        elevation: end_sample.elevation_m,
        protected,
        cache: HashMap::new(),
    };
    let base = Frame {
        origin: end,
        forward,
    };
    let large = bank.program == BankProgram::OfficeBonsai;
    let main = survey.street(&mut add, base, if large { 150 } else { 113 });
    if main.length < 22 {
        return Addition {
            tiles: BTreeMap::new(),
            ..add
        };
    }
    let mut streets = vec![main];
    // Use a through street plus short connecting blocks. The smaller branch puts
    // its trade on one street; the larger office district supports parallel rows.
    if large {
        for sign in [-1, 1] {
            let [dx, dy] = forward;
            let cross = [sign * dy, -sign * dx];
            let join = 18;
            let side = survey.street(
                &mut add,
                Frame {
                    origin: base.at(0, join),
                    forward: cross,
                },
                58,
            );
            if side.length >= 45 {
                let parallel = Frame {
                    origin: base.at(sign * 42, join),
                    forward,
                };
                let run = survey.street(&mut add, parallel, main.length - join);
                streets.push(run);
                for offset in [68, 126] {
                    if offset + 5 < run.length + join && offset + 5 < main.length {
                        streets.push(survey.street(
                            &mut add,
                            Frame {
                                origin: base.at(0, offset),
                                forward: cross,
                            },
                            57,
                        ));
                    }
                }
            }
            streets.push(side);
        }
    }
    let mut fronts = street_fronts(&streets, w.seed());
    // Production addresses prefer sufficient depth on the same connected street.
    // Place the teacher's upstairs wet shop and the small atelier on other lots.
    fronts.sort_by_key(|(rank, f)| (*rank, f.origin));
    let programs: &[PotteryProgram] = if large {
        &[PotteryProgram::Production, PotteryProgram::UpperWet]
    } else {
        &[PotteryProgram::Compact]
    };
    for &program in programs {
        let (width, depth) = program.size(w.version());
        if let Some(i) = fronts
            .iter()
            .position(|(_, f)| free_pad(&mut survey, &add, *f, width, depth))
        {
            let (_, f) = fronts.remove(i);
            let walk = (-3..=0).map(|y| f.at(0, y)).collect();
            let (shop, meta) = plan::build(w.seed(), w.version(), f, bank.entrance, program, walk);
            claim(&mut add, f, width, depth, shop, meta.work_entrance);
            add.potters.push(meta);
        }
    }
    // A delivery bay is an actual three-by-five marked space with a clear
    // three-wide entry from the street. The receiving passage stays separate.
    for (f, site, program) in add
        .potters
        .iter()
        .filter(|s| s.level == 0)
        .filter_map(|s| {
            let f = add.parcels.iter().find(|p| p.id == s.building)?.forward;
            Some((
                Frame {
                    origin: s.building,
                    forward: f,
                },
                s.building,
                s.program,
            ))
        })
        .collect::<Vec<_>>()
    {
        // A narrow sales wing leaves a real paved delivery pocket beside its
        // frontage. Test that pocket first, including its full aisle to the street.
        let offsets: &[i32] = if w.version()
            >= crate::regional::POTTERY_SALES_REGION_GENERATOR_VERSION
            && program == PotteryProgram::Production
        {
            &[5, -6, 7, -9, 10, -12]
        } else {
            &[7, -9, 10, -12]
        };
        for &x in offsets {
            if !(x - 1..=x + 1).all(|u| {
                add.tiles.get(&f.at(u, -1)) == Some(&TractTile::Sidewalk)
                    && (0..=6).all(|v| {
                        survey.ground(f.at(u, v)) == Ground::Clear
                            && !add.tiles.contains_key(&f.at(u, v))
                    })
            }) {
                continue;
            }
            let center = f.at(x, 4);
            for u in x - 1..=x + 1 {
                for v in 0..=6 {
                    add.tiles.insert(f.at(u, v), TractTile::Path);
                }
            }
            add.bays.push(crate::regional::ParkingBay::new(
                w.seed(),
                site,
                center,
                f.forward,
                crate::regional::ParkingUse::Retail,
                true,
            ));
            break;
        }
    }
    // Continue accepted cross streets into an outer row. Only approach from a
    // built junction and survey the entire width across every additional lot.
    let mut outer = Vec::new();
    if large {
        for sign in [-1, 1] {
            let cross = [sign * forward[1], -sign * forward[0]];
            let mut spines = Vec::new();
            for n in [18, 68, 126] {
                let origin = base.at(sign * 56, n);
                if add.tiles.get(&origin) != Some(&TractTile::Street) {
                    continue;
                }
                let arm = survey.street(
                    &mut add,
                    Frame {
                        origin,
                        forward: cross,
                    },
                    37,
                );
                if arm.length >= 30 {
                    spines.push(n);
                }
                outer.push(arm);
            }
            if let Some(&n) = spines.first() {
                let origin = base.at(sign * 84, n);
                outer.push(survey.street(
                    &mut add,
                    Frame { origin, forward },
                    (main.length - n).min(108),
                ));
            }
        }
    }
    fronts.extend(street_fronts(&outer, w.seed()));
    streets.extend(outer);
    let near_end = |p: Point| (p.x - end.x) * forward[0] + (p.y - end.y) * forward[1];
    // Smaller merchants can also use short remnant frontage between the initial
    // stores and a corner. Their complete back room and public door must fit.
    let mut corners = Vec::new();
    for street in &streets {
        for sign in [-1, 1] {
            let [dx, dy] = street.frame.forward;
            for offset in (6..street.length - 4).step_by(3) {
                let origin = street.frame.at(sign * 6, offset);
                let rank = sample(w.seed(), 0x63ce_1551, origin.x, origin.y);
                corners.push((
                    rank,
                    Frame {
                        origin,
                        forward: [sign * dy, -sign * dx],
                    },
                ));
            }
        }
    }
    corners.sort_by_key(|(rank, f)| (*rank, f.origin));
    let primary = fronts.into_iter().map(|(rank, f)| {
        (
            f,
            if rank.is_multiple_of(3) { 10 } else { 12 },
            9 + (rank % 3) as i32,
        )
    });
    let small = corners.into_iter().map(|(_, f)| (f, 8, 9));
    for (f, width, depth) in primary.chain(small) {
        if near_end(f.origin) < 24 || !free_pad(&mut survey, &add, f, width, depth) {
            continue;
        }
        let mut p = EstateBuilding::new(
            EstateBuildingKind::Office,
            f.at(-width / 2, 0),
            f.forward,
            width,
            depth,
            false,
        )
        .plan();
        neighborhood_shop::refit(&mut p, f.forward, w.seed(), w.version());
        claim(&mut add, f, width, depth, p, None);
    }
    finish_sales_frontages(w, &mut add);
    add.streets = streets
        .into_iter()
        .filter(|s| s.length > 0)
        .map(|s| {
            let end = s.frame.at(0, s.length);
            super::CommercialStreet {
                start: s.frame.origin,
                end,
                joined_existing_road: survey.ground(end) == Ground::Road,
            }
        })
        .collect();
    add
}
/// The workroom is wider than the sales wing. After allocating the delivery bay,
/// finish only the unused former crop ground inside the actual admitted parcel.
fn finish_sales_frontages(w: &RegionalWorld, add: &mut Addition) {
    for shop in add
        .potters
        .iter()
        .filter(|shop| shop.fitted_sales_displays && shop.program == PotteryProgram::Production)
    {
        let Some(parcel) = add.parcels.iter().find(|p| p.id == shop.building) else {
            continue;
        };
        let Some(receiving) = shop.work_entrance else {
            continue;
        };
        let [dx, dy] = parcel.forward;
        let plots = w.working_plots_in(parcel.min, parcel.max);
        for x in parcel.min.x..parcel.max.x {
            for y in parcel.min.y..parcel.max.y {
                let q = Point::new(x, y);
                if add.tiles.contains_key(&q)
                    || w.tile(q).terrain != Terrain::Field
                    || w.farmsteads
                        .as_ref()
                        .is_some_and(|farms| farms.tile(q).is_some())
                    || plots.iter().any(|p| p.cells().any(|cell| cell == q))
                {
                    continue;
                }
                let receiving_edge = (q.x - receiving.x) * dy - (q.y - receiving.y) * dx == 0;
                let surface = if receiving_edge {
                    TractTile::Path
                } else {
                    TractTile::Lawn
                };
                add.tiles.insert(q, surface);
            }
        }
    }
}

fn street_fronts(streets: &[Street], seed: u64) -> Vec<(u64, Frame)> {
    let mut fronts = Vec::new();
    for street in streets {
        for sign in [-1, 1] {
            let [dx, dy] = street.frame.forward;
            let inward = [sign * dy, -sign * dx];
            // Two independent sides have variable 12–15 square frontage widths.
            let mut n = 8;
            while n + 6 < street.length {
                let door = street.frame.at(sign * 6, n);
                let rank = sample(seed, 0xcab0_63f0, door.x, door.y);
                fronts.push((
                    rank,
                    Frame {
                        origin: door,
                        forward: inward,
                    },
                ));
                n += 13 + (rank % 3) as i32;
            }
        }
    }
    fronts
}
fn free_pad(survey: &mut Survey<'_>, add: &Addition, f: Frame, width: i32, depth: i32) -> bool {
    // The street is seven squares wide with two public sidewalk squares beside it.
    if add.tiles.get(&f.at(0, -1)) != Some(&TractTile::Sidewalk)
        || add.tiles.get(&f.at(0, -3)) != Some(&TractTile::Street)
    {
        return false;
    }
    let left = -width / 2;
    (left - 1..=left + width).all(|x| {
        (0..=depth).all(|y| {
            let p = f.at(x, y);
            survey.ground(p) == Ground::Clear && !add.tiles.contains_key(&p)
        })
    })
}
fn claim(
    add: &mut Addition,
    f: Frame,
    width: i32,
    depth: i32,
    plan: BuildingPlan,
    side: Option<Point>,
) {
    let left = -width / 2;
    let (min, max) = bounds(f.at(left, 0), f.at(left + width - 1, depth - 1));
    let Some(floor) = plan
        .resolved_storeys
        .as_ref()
        .and_then(|storeys| storeys.floor(0))
    else {
        return;
    };
    for cell in &floor.cells {
        let role = match cell.kind {
            FloorCellKind::Door => TractTile::Door,
            FloorCellKind::Room(r) => TractTile::Room(r),
            FloorCellKind::Wall => TractTile::Wall,
            FloorCellKind::Opening => continue,
        };
        add.tiles.insert(cell.point, role);
    }
    // The independent receiving door has a continuous paved side passage which
    // subsequent frontages reserve, all the way back to the sidewalk.
    if let Some(side) = side {
        for y in 0..depth {
            add.tiles.insert(f.at(left - 1, y), TractTile::Path);
            if f.at(left, y) == side {
                break;
            }
        }
    }
    let approach = f.at(0, -1);
    add.parcels.push(TractParcel {
        id: plan.id,
        kind: TractParcelKind::Service,
        donor: None,
        approach,
        forward: f.forward,
        min,
        max,
        compact: None,
        donor_lot: None,
        plan: Some(plan),
        path: bounds(approach, approach),
    });
}
impl RegionalWorld {
    pub(in crate::regional) fn fit_pottery_blocks(&mut self) {
        let banks: Vec<_> = self
            .bank_branches()
            .filter(|b| b.program != BankProgram::Compact)
            .cloned()
            .collect();
        for b in banks {
            let Some(tract) = self.settlement_tract_at(b.entrance) else {
                continue;
            };
            let Some(end) = tract.street_centerline().last().copied() else {
                continue;
            };
            let tract_id = tract.id;
            let protected = self
                .public_courts()
                .iter()
                .map(|s| (s.min, s.max))
                .chain(self.fringe_sites().iter().map(|s| (s.min, s.max)))
                .chain(self.industrial_sites().iter().map(|s| (s.min, s.max)))
                .chain(self.employment_estates().iter().map(|s| (s.min, s.max)))
                .chain(self.civic_sites().iter().map(|s| (s.min, s.max)))
                .chain(self.settlement_tracts().iter().map(|s| (s.min, s.max)))
                .chain(self.urban_districts().iter().map(|s| (s.min, s.max)))
                .chain(self.motels().iter().map(|s| s.site.bounds()))
                .filter(|(a, z)| {
                    a.x < end.x + 180 && z.x > end.x - 180 && a.y < end.y + 180 && z.y > end.y - 180
                })
                .collect();
            let addition = fit(self, &b, end, tract.forward, protected);
            self.tracts.extend_commercial_street(
                tract_id,
                addition.parcels,
                addition.tiles,
                addition.streets,
            );
            for bay in addition.bays {
                self.parking.register_merchant_bay(bay);
            }
            self.pottery_shops
                .extend(addition.potters.into_iter().map(|s| (s.building, s)));
        }
    }
}
