//! Survey existing inter-settlement road approaches near the edge of an inhabited city.
//! Every entrance has a straight walk to a measured curb on the nominated road.
use super::{
    siting::{
        conflicts, enclosing, expand, ordinary_reservations, overlaps_studio,
        previous_properties_in,
    },
    *,
};
use crate::{
    district::{BuildingLot, District},
    sample,
};
use std::cmp::Reverse;

const GATEWAY: u64 = 0x82fd_54be_206b_ade7;
const SEARCH_IN: i32 = 620;
const SEARCH_OUT: i32 = 225;
const SAMPLE_SPACING: usize = 13;
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct CrossSection {
    pub(super) axis: Point,
    pub(super) normal: Point,
}
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Corridor {
    pub(super) link: [u32; 2],
    pub(super) class: RoadClass,
    pub(super) samples: Vec<CrossSection>,
}
impl HotelAtlas {
    pub(super) fn add_corridors(&mut self, w: &RegionalWorld) {
        let mut occupied_market = Vec::new();
        // One chosen approach per city. Regional and town budgets limit how much of
        // the statewide network is considered, even if every candidate is buildable.
        for (tier, budget) in [
            (SettlementKind::Town, 12),
            (SettlementKind::Regional, 6),
            (SettlementKind::Metro, 1),
        ] {
            let mut cities: Vec<_> = w
                .atlas
                .settlements()
                .iter()
                .filter(|s| s.kind == tier)
                .collect();
            cities.sort_unstable_by_key(|s| sample(w.seed, GATEWAY, s.center.x, s.center.y));
            let mut admitted = 0;
            for &s in cities {
                if admitted == budget {
                    break;
                }
                let link = w
                    .atlas
                    .roads()
                    .iter()
                    .filter_map(|r| {
                        if r.class < RoadClass::Collector {
                            return None;
                        }
                        let other = if s.id == r.from {
                            r.to
                        } else if s.id == r.to {
                            r.from
                        } else {
                            return None;
                        };
                        Some((
                            Reverse(r.class),
                            sample(w.seed, GATEWAY, s.id as i32, other as i32),
                            other,
                        ))
                    })
                    .min();
                let Some((Reverse(class), _, other)) = link else {
                    continue;
                };
                let Some((bounds, corridor)) =
                    Corridor::survey(w, s, other, class, SEARCH_IN, SEARCH_OUT, SAMPLE_SPACING)
                else {
                    continue;
                };
                if conflicts(bounds, &occupied_market)
                    || self.precincts.iter().any(|p| {
                        p.corridor.is_none() && bounds.intersects(p.bounds.min, p.bounds.max)
                    })
                {
                    continue;
                }
                occupied_market.push(bounds);
                admitted += 1;
                let district = w.district(s);
                let blocks = exclusive_corner(
                    district.block_at(bounds.min).key,
                    district.block_at(last(bounds)).key,
                );
                self.insert(Precinct {
                    settlement: s,
                    blocks,
                    bounds,
                    corridor: Some(corridor),
                    result: OnceLock::new(),
                });
            }
        }
    }
}
struct OldBlock {
    plots: Vec<BuildingLot>,
    reserved: Vec<Rect>,
}
pub(super) struct Search<'a> {
    world: &'a RegionalWorld,
    place: Settlement,
    district: District,
    protected: Vec<Rect>,
    blocks: FxHashMap<Point, OldBlock>,
    terrain: FxHashMap<Point, Option<(Terrain, u16)>>,
}
impl<'a> Search<'a> {
    pub(super) fn new(world: &'a RegionalWorld, place: Settlement, bounds: Rect) -> Self {
        Self {
            world,
            place,
            district: world.district(place),
            protected: previous_properties_in(world, expand(bounds, 256)),
            blocks: FxHashMap::default(),
            terrain: FxHashMap::default(),
        }
    }
    pub(super) fn examined_blocks(&self) -> usize {
        self.blocks.len()
    }

    pub(super) fn surface(&mut self, p: Point) -> Option<(Terrain, u16)> {
        *self.terrain.entry(p).or_insert_with(|| {
            let w = self.world;
            let s = w.atlas.sample(p)?;
            if s.water
                || s.settlement.is_some_and(|s| s.id != self.place.id)
                || w.site_tile(p, s.elevation_m).is_some()
            {
                return None;
            }
            let t = w.compose(p, s, None);
            t.feature.is_none().then_some((t.terrain, s.elevation_m))
        })
    }
    fn block(&mut self, key: Point) -> &OldBlock {
        self.blocks.entry(key).or_insert_with(|| {
            let block = self.district.block(key);
            let reserved = ordinary_reservations(self.world, self.district, block, self.place);
            let plots = self
                .world
                .lots_in(
                    self.district,
                    block,
                    self.place,
                    block.rect.min,
                    block.rect.max,
                )
                .collect();
            OldBlock { plots, reserved }
        })
    }
    fn keys(&self, r: Rect) -> Rect {
        exclusive_corner(
            self.district.block_at(r.min).key,
            self.district.block_at(last(r)).key,
        )
    }
    pub(super) fn vacant(&mut self, skirt: Rect, walk: Rect) -> bool {
        for r in [skirt, walk] {
            if conflicts(r, &self.protected)
                || self
                    .world
                    .farmsteads
                    .as_ref()
                    .is_some_and(|f| f.overlaps(r))
            {
                return false;
            }
            for key in points(self.keys(expand(r, 24))) {
                if conflicts(r, &self.block(key).reserved) {
                    return false;
                }
            }
        }
        true
    }
    pub(super) fn grade(&mut self, skirt: Rect) -> Option<u16> {
        let mut low = u16::MAX;
        let mut high = 0;
        for p in [
            skirt.min,
            last(skirt),
            Point::new(skirt.min.x, skirt.max.y - 1),
            Point::new(skirt.max.x - 1, skirt.min.y),
        ]
        .into_iter()
        .chain(points(skirt))
        {
            let (t, h) = self.surface(p)?;
            if !matches!(t, Terrain::Grass | Terrain::Field) {
                return None;
            }
            low = low.min(h);
            high = high.max(h);
            if high - low > 2 {
                return None;
            }
        }
        Some(high - low)
    }
    pub(super) fn neighbors(&mut self, plate: Rect, door: Point) -> (usize, usize, usize) {
        let (mut close, mut area, mut entrances) = (0, 0, 0);
        for k in points(self.keys(expand(plate, 151))) {
            for lot in &self.block(k).plots {
                let r = lot.rect();
                let dx = (r.min.x - plate.max.x).max(plate.min.x - r.max.x).max(0);
                let dy = (r.min.y - plate.max.y).max(plate.min.y - r.max.y).max(0);
                let d = dx * dx + dy * dy;
                close += usize::from(d <= 50 * 50);
                area += usize::from(d <= 150 * 150);
                entrances +=
                    usize::from(super::super::distance_squared(door, lot.door) <= 150 * 150);
            }
        }
        (close, area, entrances)
    }
    pub(super) fn curb(&mut self, axis: Point, n: Point, link: [u32; 2]) -> Option<i32> {
        if self.surface(axis)?.0 != Terrain::Road {
            return None;
        }
        let last_road = (1..=23).find(|&d| {
            self.surface(slide(axis, n, d))
                .is_none_or(|(t, _)| t != Terrain::Road)
        })? - 1;
        self.world
            .road_link_covers(link[0], link[1], slide(axis, n, last_road))
            .then_some(last_road)
    }
    pub(super) fn road_distance(
        &mut self,
        plate: Rect,
        link: [u32; 2],
        radius: i32,
    ) -> Option<i32> {
        let mut nearest = radius * radius + 1;
        for k in 1..=(radius + 1) {
            let min_ring_d = (k - 1) * (k - 1);
            if min_ring_d >= nearest {
                break;
            }
            let x0 = plate.min.x - k;
            let x1 = plate.max.x - 1 + k;
            let y0 = plate.min.y - k;
            let y1 = plate.max.y - 1 + k;
            let mut check = |p: Point| {
                let dx = (plate.min.x - p.x - 1).max(p.x - plate.max.x).max(0);
                let dy = (plate.min.y - p.y - 1).max(p.y - plate.max.y).max(0);
                let d = dx * dx + dy * dy;
                if d >= nearest {
                    return;
                }
                if self.world.road_link_covers(link[0], link[1], p)
                    && self.surface(p).is_some_and(|(t, _)| t == Terrain::Road)
                {
                    nearest = d;
                }
            };
            for x in x0..=x1 {
                check(Point::new(x, y0));
                check(Point::new(x, y1));
            }
            for y in (y0 + 1)..y1 {
                check(Point::new(x0, y));
                check(Point::new(x1, y));
            }
        }
        (nearest <= radius * radius).then_some(nearest)
    }
}
impl Corridor {
    pub(super) fn survey(
        w: &RegionalWorld,
        s: Settlement,
        other: u32,
        class: RoadClass,
        inside: i32,
        outside: i32,
        spacing: usize,
    ) -> Option<(Rect, Self)> {
        let roads = w.stitched.as_ref()?;
        let route = roads.route(s.id, other, (s.radius * 3 + outside + 60) as usize)?;
        let exit = route.iter().position(|&p| {
            super::super::distance_squared(s.center, p) >= i64::from(s.radius).pow(2)
        })?;
        let end = (exit + outside as usize).min(route.len().saturating_sub(10));
        let start = exit.saturating_sub(inside as usize).max(10);
        let mut samples = Vec::new();
        for i in (start..end).step_by(spacing) {
            let a = route[i - 8];
            let b = route[i + 8];
            let axis = route[i];
            let normal = if a.x.abs_diff(b.x) >= a.y.abs_diff(b.y) {
                Point::new(0, 1)
            } else {
                Point::new(1, 0)
            };
            samples.push(CrossSection { axis, normal });
        }
        let first = samples.first()?;
        let mut extent = enclosing(first.axis, first.axis);
        for x in &samples {
            extent.min.x = extent.min.x.min(x.axis.x);
            extent.min.y = extent.min.y.min(x.axis.y);
            extent.max.x = extent.max.x.max(x.axis.x + 1);
            extent.max.y = extent.max.y.max(x.axis.y + 1);
        }
        // Contains every tested frontage, the building, and its surrounding pedestrian space.
        Some((
            expand(extent, 100),
            Self {
                link: [s.id, other],
                class,
                samples,
            },
        ))
    }

    pub(super) fn fit(
        &self,
        w: &RegionalWorld,
        s: Settlement,
        bounds: Rect,
    ) -> (Option<HotelBuilding>, HotelSitingStats) {
        let d = w.district(s);
        let mut scan = Search::new(w, s, bounds);
        let mut stats = HotelSitingStats::default();
        let mut best = None;
        for x in &self.samples {
            for n in [x.normal, Point::new(-x.normal.x, -x.normal.y)] {
                stats.road_faces += 1;
                let street = x.axis;
                let along = Point::new(n.y.abs(), n.x.abs());
                let Some(curb) = scan.curb(street, n, self.link) else {
                    stats.unsuitable_curbs += 1;
                    continue;
                };
                if scan.curb(slide(street, along, 1), n, self.link) != Some(curb) {
                    stats.unsuitable_curbs += 1;
                    continue;
                }
                for gap in [5, 8, 12, 18, 26, 34] {
                    stats.frontages_examined += 1;
                    let entrance = slide(street, n, curb + gap + 1);
                    let site = HotelSite {
                        version: w
                            .version()
                            .min(crate::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION),
                        entrance,
                        inward: n,
                    };
                    let (min, max) = site.bounds();
                    let plate = Rect { min, max };
                    let skirt = expand(plate, 1);
                    let curb_point = slide(street, n, curb);
                    let sidewalk = slide(entrance, n, -1);
                    let walk = enclosing(slide(curb_point, n, 1), slide(sidewalk, along, 1));
                    if !scan.vacant(skirt, walk) {
                        stats.blocked_by_property += 1;
                        continue;
                    }
                    let (close, area, entrances) = scan.neighbors(plate, entrance);
                    if !(4..=17).contains(&close) || !(30..=64).contains(&area) {
                        stats.blocked_by_neighbors += 1;
                        continue;
                    }
                    let density = 4 * close.abs_diff(9) + area.abs_diff(46);
                    if best
                        .as_ref()
                        .is_some_and(|((rank, _, _, _), _)| *rank < density)
                    {
                        stats.lower_rank += 1;
                        continue;
                    }
                    let Some(distance) = scan.road_distance(plate, self.link, 13) else {
                        stats.blocked_by_ground += 1;
                        continue;
                    };
                    let score = (
                        density + 2 * distance.isqrt().abs_diff(5) as usize,
                        gap,
                        entrance,
                        n,
                    );
                    if best.as_ref().is_some_and(|(rank, _)| *rank <= score) {
                        stats.lower_rank += 1;
                        continue;
                    }
                    let Some(height) = scan.grade(skirt) else {
                        stats.blocked_by_ground += 1;
                        continue;
                    };
                    let walkable = (0..2).all(|lane| {
                        let mut prev = scan.surface(slide(curb_point, along, lane)).map(|v| v.1);
                        (1..=gap + 1).all(|k| {
                            let Some((t, h)) =
                                scan.surface(slide(slide(curb_point, along, lane), n, k))
                            else {
                                return false;
                            };
                            let ok =
                                matches!(t, Terrain::Grass | Terrain::Field | Terrain::Pavement)
                                    && prev.is_some_and(|p| h.abs_diff(p) <= 1);
                            prev = Some(h);
                            ok
                        })
                    });
                    if !walkable {
                        stats.blocked_by_ground += 1;
                        continue;
                    }
                    if overlaps_studio(w, skirt) || overlaps_studio(w, walk) {
                        stats.blocked_by_property += 1;
                        continue;
                    }
                    if best.is_some() {
                        stats.lower_rank += 1;
                    }
                    best = Some((
                        score,
                        HotelBuilding {
                            site,
                            settlement: s.id,
                            tier: s.kind,
                            block: d.block_at(entrance).key,
                            street,
                            sidewalk,
                            neighboring_entrances: entrances,
                            grade_variation_metres: height,
                            frontage: Some(HotelRoadFrontage {
                                link: self.link,
                                class: self.class,
                                curb: curb_point,
                                neighboring_plots_50m: close,
                                neighboring_plots_150m: area,
                                road_separation_squared: distance,
                            }),
                            version: w.version(),
                            seed: w.seed,
                            skirt,
                            walk,
                            plan: Default::default(),
                            service_landing: Default::default(),
                        },
                    ));
                }
            }
        }
        stats.blocks_examined = scan.blocks.len();
        stats.sites = usize::from(best.is_some());
        (best.map(|(_, b)| b), stats)
    }
}
