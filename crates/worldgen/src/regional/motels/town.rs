//! Compact roadside lodging at an inhabited town gateway. The source stock consists
//! of actual previous-version ordinary lots, including their outdoor entrance paths.
use super::*;
use crate::district::{BuildingLot, District, Ground};
const TOWN: u64 = 0x4a1d_862f_b707_1609;
pub(super) struct TownLots {
    anchor: Settlement,
    district: District,
    blocks: FxHashMap<Point, Vec<BuildingLot>>,
}
impl TownLots {
    pub(super) fn new(w: &RegionalWorld, a: Settlement) -> Self {
        Self {
            anchor: a,
            district: w.district(a),
            blocks: FxHashMap::default(),
        }
    }
    fn in_rect(&mut self, w: &RegionalWorld, r: Rect) -> Vec<BuildingLot> {
        let lo = self.district.block_at(r.min).key;
        let hi = self
            .district
            .block_at(Point::new(r.max.x - 1, r.max.y - 1))
            .key;
        let mut found = vec![];
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let k = Point::new(x, y);
                let block = self.district.block(k);
                let lots = self.blocks.entry(k).or_insert_with(|| {
                    w.lots_in(
                        self.district,
                        block,
                        self.anchor,
                        block.rect.min,
                        block.rect.max,
                    )
                    .collect()
                });
                found.extend(lots.iter().copied());
            }
        }
        found
    }
    pub(super) fn preserves_ordinary(&mut self, w: &RegionalWorld, bounds: Rect) -> bool {
        let vicinity = Rect {
            min: Point::new(bounds.min.x - 24, bounds.min.y - 24),
            max: Point::new(bounds.max.x + 24, bounds.max.y + 24),
        };
        self.in_rect(w, vicinity).into_iter().all(|lot| {
            let footprint = lot.rect();
            if footprint.intersects(bounds.min, bounds.max) {
                return false;
            }
            let block = self.district.block_at(lot.door);
            (1..=24)
                .map(|d| lot.outward_from_door(d))
                .take_while(|&p| self.district.ground(block, p) == Ground::Yard)
                .all(|p| !bounds.contains(p))
        })
    }
    pub(super) fn neighbors(&mut self, w: &RegionalWorld, p: Point) -> usize {
        let r = Rect {
            min: Point::new(p.x - 150, p.y - 150),
            max: Point::new(p.x + 151, p.y + 151),
        };
        self.in_rect(w, r)
            .iter()
            .filter(|lot| distance_squared(lot.door, p) <= 150 * 150)
            .count()
    }
}
impl MotelAtlas {
    pub(super) fn select_town_neighborhoods(
        &mut self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
    ) {
        let mut stats = MotelSitingStats::new(SettlementKind::Town, MotelContext::TownNeighborhood);
        let Some(roads) = &w.stitched else { return };
        let mut selected = Vec::new();
        for &a in w
            .atlas
            .settlements()
            .iter()
            .filter(|s| s.kind == SettlementKind::Town)
        {
            let mut links: Vec<_> = w
                .atlas
                .roads()
                .iter()
                .filter(|r| r.class >= RoadClass::Collector)
                .filter_map(|r| {
                    let other = if r.from == a.id {
                        r.to
                    } else if r.to == a.id {
                        r.from
                    } else {
                        return None;
                    };
                    Some((
                        Reverse(r.class),
                        sample(w.seed, TOWN, a.id as i32, other as i32),
                        other,
                    ))
                })
                .collect();
            stats.eligible_approaches += links.len();
            if sample(w.seed, TOWN, a.center.x, a.center.y) % 100 >= 45 {
                continue;
            }
            links.sort_unstable();
            let Some(&(Reverse(class), roll, other)) = links.first() else {
                continue;
            };
            stats.selected_approaches += 1;
            selected.push((a, class, roll, other));
        }

        let empty = Self::default();
        struct TownOutcome {
            a: Settlement,
            class: RoadClass,
            roll: u64,
            other: u32,
            checked: usize,
            fitted: Option<(Point, (u8, u8), MotelBuilding)>,
        }
        let outcomes: Vec<TownOutcome> = selected
            .into_par_iter()
            .map(|(a, class, roll, other)| {
                let mut checked = 0usize;
                let Some(route) = roads.route(a.id, other, (a.radius * 2 + 180) as usize) else {
                    return TownOutcome {
                        a,
                        class,
                        roll,
                        other,
                        checked,
                        fitted: None,
                    };
                };
                let Some(exit) = route
                    .iter()
                    .position(|&p| distance_squared(a.center, p) >= i64::from(a.radius).pow(2))
                else {
                    return TownOutcome {
                        a,
                        class,
                        roll,
                        other,
                        checked,
                        fitted: None,
                    };
                };
                let mut town = TownLots::new(w, a);
                let start = (exit + 35).min(route.len().saturating_sub(11));
                let layout = if roll & 1 == 0 { (6, 4) } else { (7, 5) };
                let mut fitted = None;
                'frontage: for i in (start.saturating_sub(670).max(10)..=start)
                    .rev()
                    .step_by(31)
                {
                    checked += 1;
                    let p = route[i];
                    let a0 = route[i - 10];
                    let a1 = route[i + 10];
                    let horizontal = a0.x.abs_diff(a1.x) >= a0.y.abs_diff(a1.y);
                    let sign = if sample(w.seed, TOWN, p.x, p.y) & 1 == 0 {
                        1
                    } else {
                        -1
                    };
                    for units in [layout, (4, 3)] {
                        for normal in [sign, -sign] {
                            let inward = if horizontal {
                                Point::new(0, normal)
                            } else {
                                Point::new(normal, 0)
                            };
                            let f = Frontage {
                                a,
                                other,
                                class,
                                street: p,
                                inward,
                                distance: i,
                                rooms: units,
                            };
                            if let Some(b) = empty.fit(w, protected, Some(&mut town), f) {
                                fitted = Some((p, units, b));
                                break 'frontage;
                            }
                        }
                    }
                }
                TownOutcome {
                    a,
                    class,
                    roll,
                    other,
                    checked,
                    fitted,
                }
            })
            .collect();

        for outcome in outcomes {
            let Some((win_p, units, b)) = outcome.fitted else {
                stats.checked_frontages += outcome.checked;
                continue;
            };
            let conflict = self
                .sites
                .iter()
                .any(|s| distance_squared(s.site.entrance, win_p) < 900 * 900);
            if !conflict {
                stats.checked_frontages += outcome.checked;
                stats.filled_sites += 1;
                stats.guest_rooms += usize::from(units.0) + usize::from(units.1);
                self.insert(b);
                continue;
            }
            let a = outcome.a;
            let class = outcome.class;
            let roll = outcome.roll;
            let other = outcome.other;
            let Some(route) = roads.route(a.id, other, (a.radius * 2 + 180) as usize) else {
                continue;
            };
            let Some(exit) = route
                .iter()
                .position(|&p| distance_squared(a.center, p) >= i64::from(a.radius).pow(2))
            else {
                continue;
            };
            let mut town = TownLots::new(w, a);
            let start = (exit + 35).min(route.len().saturating_sub(11));
            let layout = if roll & 1 == 0 { (6, 4) } else { (7, 5) };
            'frontage: for i in (start.saturating_sub(670).max(10)..=start)
                .rev()
                .step_by(31)
            {
                stats.checked_frontages += 1;
                let p = route[i];
                if self
                    .sites
                    .iter()
                    .any(|b| distance_squared(p, b.site.entrance) < 700 * 700)
                {
                    continue;
                }
                let a0 = route[i - 10];
                let a1 = route[i + 10];
                let horizontal = a0.x.abs_diff(a1.x) >= a0.y.abs_diff(a1.y);
                let sign = if sample(w.seed, TOWN, p.x, p.y) & 1 == 0 {
                    1
                } else {
                    -1
                };
                for units in [layout, (4, 3)] {
                    for normal in [sign, -sign] {
                        let inward = if horizontal {
                            Point::new(0, normal)
                        } else {
                            Point::new(normal, 0)
                        };
                        let f = Frontage {
                            a,
                            other,
                            class,
                            street: p,
                            inward,
                            distance: i,
                            rooms: units,
                        };
                        if let Some(b) = self.fit(w, protected, Some(&mut town), f) {
                            stats.filled_sites += 1;
                            stats.guest_rooms += usize::from(units.0) + usize::from(units.1);
                            self.insert(b);
                            break 'frontage;
                        }
                    }
                }
            }
        }
        self.stats.push(stats);
    }
}
