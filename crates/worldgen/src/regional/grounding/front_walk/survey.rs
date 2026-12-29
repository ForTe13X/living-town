//! Fit the exterior connection from the actual wall opening to the
//! first public surface. The unit of work is a threshold and its site,
//! independent of the building's use, district or architectural style.
use super::{
    platform::{self, Opening},
    *,
};
use crate::regional::{TerrainSurface, contact_chunk, streets::paving::PavingKind};
use std::cell::RefCell;

const MAX_RISER: f32 = 0.18;
const TREAD: f64 = 0.30;
const BED: f32 = 0.026;

struct Patch {
    coord: ChunkCoord,
    terrain: Option<Arc<TerrainSurface>>,
    street: Arc<StreetSurface>,
}

struct Plot<'a> {
    world: &'a RegionalWorld,
    pinned: Option<Point>,
    approach: [f64; 2],
    patches: RefCell<Vec<Patch>>,
    neighbours: Vec<OrientedBox>,
    entries: Vec<[f64; 2]>,
    rail: bool,
    floor: f32,
}

impl Plot<'_> {
    // Read the subgrade directly. A ground patch itself contains these
    // walks, so fitting one cannot query a finished ground patch.
    fn grade(&self, p: [f64; 2]) -> (f32, bool, bool) {
        let coord = contact_chunk(p[0], p[1]);
        let mut patches = self.patches.borrow_mut();
        let patch = if let Some(i) = patches.iter().position(|v| v.coord == coord) {
            &patches[i]
        } else {
            patches.push(Patch {
                coord,
                terrain: self.world.terrain_surface(coord),
                street: self.world.street_surface(coord, self.pinned),
            });
            &patches[patches.len() - 1]
        };
        let (x, z) = super::super::local(coord.origin(), p[0], p[1]);
        let y = patch.terrain.as_deref().map_or(0., |s| s.elevation_m(x, z));
        let contact = patch.street.contact_local(x, z);
        (
            y + contact.map_or(0., |c| c.height_m),
            contact.is_some_and(|c| c.kind != PavingKind::Sidewalk)
                || patch.street.near_lane(p[0], p[1], 0.025),
            contact.is_some(),
        )
    }

    fn fits(&self, deck: &WalkCourse) -> bool {
        let slab = deck.footprint();
        if self
            .neighbours
            .iter()
            .any(|n| crate::obb_overlaps_sat(*n, slab, -0.001))
        {
            return false;
        }
        let across = (deck.width_m / 0.22).ceil() as usize;
        let deep = (deck.run_m / 0.30).ceil() as usize;
        for i in 0..=across {
            for j in 0..=deep {
                let p = deck.point(
                    (i as f64 / across as f64 - 0.5) * deck.width_m,
                    deck.run_m * j as f64 / deep as f64,
                );
                if (0..2).any(|k| (p[k] - self.approach[k]).abs() >= f64::from(REACH))
                    || self.grade(p).1
                    || (self.rail && self.world.rail_space_reserved(p, 0.035))
                {
                    return false;
                }
            }
        }
        true
    }

    fn landing(&self, deck: WalkCourse) -> Option<Vec<WalkCourse>> {
        let [x, z] = self.approach;
        let mut pads = vec![deck];
        for &other in &self.neighbours {
            // The near edge lies on the wall itself. Allow only the
            // rounding of integer millimetre wall coordinates.
            if crate::obb_overlaps_sat(other, deck.footprint(), -0.001) {
                pads = pads
                    .into_iter()
                    .flat_map(|part| platform::cut(part, other))
                    .collect();
            }
        }
        let index = pads.iter().position(|c| c.height(x, z).is_some())?;
        pads.swap(0, index);
        let mut connected = 1;
        while let Some(i) = pads[connected..].iter().position(|pad| {
            pads[..connected]
                .iter()
                .any(|prev| crate::obb_overlaps_sat(pad.footprint(), prev.footprint(), 0.0001))
        }) {
            pads.swap(connected, connected + i);
            connected += 1;
        }
        pads.truncate(connected);
        for c in &mut pads {
            if !self.fits(c) {
                return None;
            }
            self.lay(c);
        }
        Some(pads)
    }

    fn lay(&self, deck: &mut WalkCourse) {
        let mut y = deck.top_y[0].min(deck.top_y[1]);
        for side in [-0.5, 0.5] {
            for t in [0., deck.run_m] {
                y = y.min(self.grade(deck.point(side * deck.width_m, t)).0);
            }
        }
        deck.underside_y = y - 0.32;
    }

    /// A diagonal curb can be higher than the sidewalk sampled on
    /// the centreline. Survey the full width, including both ends.
    fn width(&self, c: &WalkCourse, along: f64) -> (f32, f32, bool) {
        let n = (c.width_m / 0.15).ceil() as usize;
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        let mut paved = false;
        for i in 0..=n {
            let across = (i as f64 / n as f64 - 0.5) * c.width_m;
            let (y, _, street) = self.grade(c.point(across, along));
            low = low.min(y);
            high = high.max(y);
            paved |= street;
        }
        (low, high, paved)
    }

    fn flight(
        &self,
        landing: WalkCourse,
        side: i8,
        returns: &[WalkCourse],
    ) -> Option<Vec<WalkCourse>> {
        let [x, z] = landing.direction;
        let sign = f64::from(side);
        let straight = side == 0;
        let axis = WalkCourse {
            start: if straight {
                landing.point(0., landing.run_m)
            } else {
                landing.point(sign * landing.width_m * 0.5, landing.run_m * 0.5)
            },
            direction: if straight {
                [x, z]
            } else {
                [sign * z, -sign * x]
            },
            width_m: if straight {
                landing.width_m.min(1.92)
            } else {
                landing.run_m - 0.06
            },
            finish: WalkFinish::Tread,
            ..landing
        };
        let mut previous = f64::INFINITY;
        for limit in [1.92_f64, 1.16, 0.82, 0.54] {
            let width_m = axis.width_m.min(limit);
            if width_m >= previous || width_m < 0.48 {
                continue;
            }
            previous = width_m;
            let flight = WalkCourse { width_m, ..axis };
            if let Some(mut stairs) = self.treads(flight, returns) {
                if straight {
                    let last = stairs.last().unwrap_or(&landing);
                    let foot = last.point(0., last.run_m);
                    self.extend(&mut stairs, flight, foot, returns);
                }
                return Some(stairs);
            }
        }
        None
    }

    fn treads(&self, mut flight: WalkCourse, returns: &[WalkCourse]) -> Option<Vec<WalkCourse>> {
        for steps in 0..=12 {
            flight.run_m = TREAD * f64::from(steps);
            let (grade, blocked, _) = self.grade(flight.point(0., flight.run_m + 0.001));
            let rise = (self.floor - grade) / (steps + 1) as f32;
            if rise > MAX_RISER {
                continue;
            }
            if blocked || (steps > 0 && (!self.fits(&flight) || overlaps(flight, returns))) {
                return None;
            }
            let mut treads = Vec::new();
            for k in 0..steps {
                let height = self.floor - rise * (k + 1) as f32;
                let mut step = WalkCourse {
                    start: flight.point(0., TREAD * f64::from(k)),
                    run_m: TREAD,
                    top_y: [height; 2],
                    ..flight
                };
                if [0., TREAD * 0.5, TREAD]
                    .into_iter()
                    .any(|z| self.width(&step, z).1 > height - 0.006)
                {
                    // Retry with a narrower flight before changing its direction.
                    return None;
                }
                self.lay(&mut step);
                treads.push(step);
            }
            return Some(treads);
        }
        None
    }

    fn extend(
        &self,
        stairs: &mut Vec<WalkCourse>,
        flight: WalkCourse,
        mut foot: [f64; 2],
        returns: &[WalkCourse],
    ) {
        for _ in 0..4 {
            let mut pad = WalkCourse {
                finish: WalkFinish::Path,
                start: foot,
                width_m: flight.width_m.min(1.52),
                run_m: 0.85,
                ..flight
            };
            let (low, head, paved) = self.width(&pad, 0.);
            if paved || head - low > 0.075 {
                return;
            }
            let mut last = 0.;
            let mut end = head;
            for d in [0.17, 0.34, 0.51, 0.68, 0.85] {
                let (lo, hi, street) = self.width(&pad, d);
                if street || hi - lo > 0.075 || (head - hi).abs() > d as f32 * 0.12 {
                    break;
                }
                last = d;
                end = hi;
            }
            if last == 0. {
                return;
            }
            pad.run_m = last;
            pad.top_y = [head + BED, end + BED];
            // End decorative paving at the boundary with the next
            // entrance, before it can cover that neighbour's stair.
            if !self.fits(&pad)
                || overlaps(pad, returns)
                || [-0.5, 0.5].into_iter().any(|sign| {
                    let [x, z] = pad.point(sign * pad.width_m, pad.run_m);
                    let reach = (x - self.approach[0]).hypot(z - self.approach[1]);
                    self.entries
                        .iter()
                        .any(|q| (x - q[0]).hypot(z - q[1]) < reach + 0.01)
                })
            {
                return;
            }
            for i in 1..=4 {
                let t = i as f64 * 0.2;
                let y = pad.top_y[0] + (end - head) * t as f32;
                let (_, highest, paved) = self.width(&pad, t * last);
                if paved || highest > y - 0.004 {
                    return;
                }
            }
            self.lay(&mut pad);
            stairs.push(pad);
            if last < 0.85 {
                return;
            }
            foot = pad.point(0., pad.run_m);
        }
    }
}

fn overlaps(c: WalkCourse, others: &[WalkCourse]) -> bool {
    others
        .iter()
        .any(|o| crate::obb_overlaps_sat(c.footprint(), o.footprint(), -1e-5))
}

pub(super) fn fit(
    world: &RegionalWorld,
    doors: &[NonGridBuilding],
    pinned: Option<Point>,
) -> FrontWalk {
    let b = &doors[0];
    let approach = [b.approach_world.x, b.approach_world.y].map(f64::from);
    let mut neighbours = Vec::new();
    let mut entries = Vec::new();
    world
        .non_grid_towns
        .for_each_building_near(b.approach_world, REACH + 2, |other| {
            if other.use_kind == ParcelUse::PocketPark
                || pinned.is_some_and(|id| world.non_grid_building_overlaps_legacy(other, id))
            {
                return;
            }
            if other.approach_world != b.approach_world {
                entries.push([other.approach_world.x, other.approach_world.y].map(f64::from));
                if let Some(limit) = platform::divider(b, other) {
                    neighbours.push(limit);
                }
            }
            if (0..2).any(|i| {
                (other.obb.center[i] - approach[i]).abs()
                    > f64::from(REACH) + other.obb.half_extents[0].hypot(other.obb.half_extents[1])
            }) {
                return;
            }
            neighbours.extend(
                other
                    .structure()
                    .ground()
                    .slabs()
                    .map(|r| other.survey_box(r)),
            );
        });
    neighbours.extend_from_slice(&world.street_exclusions(b.approach_world.chunk(), pinned));
    let floor = world.town_section(b).finish(0);
    let plot = Plot {
        world,
        pinned,
        approach,
        patches: RefCell::new(Vec::new()),
        neighbours,
        entries,
        rail: world.rail_space_reserved(approach, f64::from(REACH) * 1.5),
        floor,
    };

    let mut fallback = None;
    // At a common stoop the most accessible door can lend its run
    // to its neighbours. Include their flat returns before fitting
    // the shared flight, never on top of an already finished tread.
    for door in doors {
        let Some(opening) = Opening::at(door) else {
            continue;
        };
        for mut courses in opening.options(floor).filter_map(|c| plot.landing(c)) {
            let landing = courses[0];
            for other in doors {
                if other.id != door.id
                    && let Some(wings) = Opening::at(other)
                        .and_then(|o| o.options(floor).find_map(|c| plot.landing(c)))
                {
                    for wing in wings {
                        platform::add_return(&mut courses, wing);
                    }
                }
            }
            for side in [0, 1, -1] {
                if let Some(stairs) = plot.flight(landing, side, &courses[1..]) {
                    courses.extend(stairs);
                    return FrontWalk::fitted(b.id, courses);
                }
            }
            fallback.get_or_insert(courses);
        }
    }
    FrontWalk::fitted(b.id, fallback.unwrap_or_default())
}
