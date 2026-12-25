//! Guest beds and a conserved linen run share the actual room and corridor geometry.
mod gallery;
use gallery::GallerySupply;

use super::{
    Activity, Address, Person,
    paths::{PathGrid, Paths},
    plan::{Duties, PATRON_REST_TICKS, offset},
};
use crate::{Sandbox, WorldSource, stock::ItemKind};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingPlan, Point, PropSlot,
    furnishing::lodging::{GuestBed, guest_rooms},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Post {
    Guest(GuestBed),
    Attendant,
}
impl Post {
    pub(super) fn bed(self) -> Option<GuestBed> {
        if let Self::Guest(bed) = self {
            Some(bed)
        } else {
            None
        }
    }
}

#[derive(Debug)]
struct Suite {
    entrance: Point,
    bed: GuestBed,
    shared_room: bool,
    idle: Point,
    gallery_waiting: Vec<Point>,
    destination: Point,
    stands: Vec<Point>,
    source: Point,
    stock_stands: Vec<Point>,
}
#[derive(Debug)]
pub(super) struct HotelFloor {
    key: Address,
    suites: Vec<Suite>,
    gallery_supply: Option<GallerySupply>,
    staff_rest: Point,
    cells: BTreeSet<Point>,
    grid: Option<PathGrid>,
    edges: BTreeMap<(Point, Point), FloorEdgeKind>,
    doors: BTreeSet<Point>,
    private: BTreeSet<Point>,
    initial_locks: BTreeSet<Point>,
    bedrooms: BTreeMap<Point, Point>,
    overnight_stays: bool,
}

fn dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
impl HotelFloor {
    pub(super) fn build(
        building: &BuildingPlan,
        floor: &FloorPlan,
        key: Address,
        world: &Sandbox,
        starts: &mut Vec<Point>,
        posts: &mut Vec<Duties>,
        primary: Duties,
    ) -> Option<Self> {
        let rooms = guest_rooms(building, key.level);
        if rooms.is_empty() || key.home.is_some() {
            return None;
        }
        let solid: BTreeSet<_> = floor.props.iter().map(|p| p.point).collect();
        let mut cells: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|c| c.kind.walkable() && !solid.contains(&c.point))
            .map(|c| c.point)
            .collect();
        if let WorldSource::Region(region) = world.worldgen()
            && key.level == 0
            && let Some(motel) = region.motel_building_on(key.building, key.level)
        {
            let (min, max) = motel.site.bounds();
            for y in min.y - 1..=max.y {
                for x in min.x - 1..=max.x {
                    let p = Point::new(x, y);
                    if motel.paving_at(p).is_some() && floor.cell(p).is_none() {
                        cells.insert(p);
                    }
                }
            }
        }
        let sides = |slot: PropSlot| -> Vec<Point> {
            (0..4)
                .map(|n| offset(slot.point, (slot.facing + n) % 4))
                .filter(|&p| {
                    cells.contains(&p)
                        && matches!(floor.cell(p), Some(FloorCellKind::Room(_)))
                        && floor.edge_between(p, slot.point).is_none()
                })
                .collect()
        };
        let private: BTreeSet<_> = rooms
            .iter()
            .flat_map(|r| [r.entrance, r.bath_door])
            .collect();
        let edges: BTreeMap<_, _> = floor.edges.iter().map(|e| ((e.a, e.b), e.kind)).collect();
        let doors: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Door)
            .map(|c| c.point)
            .collect();
        let initial_locks: BTreeSet<_> = private
            .iter()
            .copied()
            .filter(|p| {
                world
                    .generated_private_lock(key.at(*p))
                    .is_some_and(|(_, locked)| locked)
            })
            .collect();
        let mut bedrooms = BTreeMap::new();
        let mut candidates = Vec::new();
        for room in rooms {
            let Some(&bed) = room.beds.first() else {
                continue;
            };
            let bedroom = floor.room_region(bed.head, |_| true);
            bedrooms.extend(bedroom.iter().map(|&p| (p, room.entrance)));
            if initial_locks.contains(&room.entrance) {
                continue;
            }
            let twin = room.shared_twin_surface().is_some();
            let Some(bin) = (if twin {
                room.nightstand
            } else {
                room.wardrobe.or(room.nightstand).or(room.desk)
            }) else {
                continue;
            };
            let Some(shelf) = room.service else { continue };
            let stands = sides(bin);
            let stock_stands = sides(shelf);
            if stands.is_empty() || stock_stands.is_empty() || !cells.contains(&bed.approach) {
                continue;
            }
            let gallery = room.access == worldgen::furnishing::lodging::GuestAccess::OutdoorGallery;
            if twin {
                let beds = room.beds.as_slice();
                let [a, b] = beds else { continue };
                let shared = room.shared_twin_surface().unwrap();
                let shared_sides = sides(shared);
                let parking: Vec<_> = bedroom
                    .iter()
                    .copied()
                    .filter(|p| {
                        cells.contains(p)
                            && *p != room.entrance
                            && *p != room.bath_approach
                            && beds.iter().all(|bed| bed.approach != *p)
                            && Some(p) != stands.first()
                            && Some(p) != shared_sides.first()
                    })
                    .collect();
                // Choose both waiting positions together. Each idle guest leaves their
                // roommate a route between door, mattress, storage and private bath.
                let pair = parking
                    .iter()
                    .enumerate()
                    .flat_map(|(i, &x)| parking[i + 1..].iter().map(move |&y| (x, y)))
                    .filter_map(|(x, y)| {
                        let free = floor
                            .room_region(room.entrance, |p| cells.contains(&p) && p != x && p != y);
                        (free.contains(&room.bath_approach)
                            && beds.iter().all(|bed| free.contains(&bed.approach))
                            && stands.first().is_some_and(|p| free.contains(p))
                            && shared_sides.first().is_some_and(|p| free.contains(p)))
                        .then_some((free.len(), dist(x, y), x, y))
                    })
                    .max();
                if let Some((_, _, x, y)) = pair {
                    for (bed, idle) in [(*a, x), (*b, y)] {
                        candidates.push((
                            dist(room.entrance, shelf.point),
                            room.entrance,
                            room.outside,
                            Suite {
                                entrance: room.entrance,
                                bed,
                                shared_room: true,
                                idle,
                                gallery_waiting: vec![idle],
                                destination: bin.point,
                                stands: stands.clone(),
                                source: shelf.point,
                                stock_stands: stock_stands.clone(),
                            },
                        ));
                    }
                    continue;
                }
            }
            let mut waiting: Vec<_> = bedroom
                .iter()
                .copied()
                .filter(|p| {
                    cells.contains(p)
                        && *p != bed.approach
                        && *p != room.entrance
                        && !stands.contains(p)
                })
                .collect();
            if gallery {
                // A stationary guest should leave the bedroom–bath crossing, the mattress
                // approach and as many other floor squares as possible accessible.
                let ranked: Vec<_> = waiting
                    .iter()
                    .map(|&idle| {
                        let free =
                            floor.room_region(room.entrance, |p| p != idle && cells.contains(&p));
                        let reach = (
                            free.contains(&room.bath_approach),
                            free.contains(&bed.approach),
                            free.len(),
                        );
                        (idle, reach)
                    })
                    .collect();
                if let Some(best) = ranked.iter().map(|(_, reach)| *reach).max() {
                    waiting = ranked
                        .into_iter()
                        .filter_map(|(p, reach)| (reach == best).then_some(p))
                        .collect();
                }
            }
            let Some(idle) = waiting
                .iter()
                .copied()
                .max_by_key(|&p| (dist(p, bin.point), dist(p, room.entrance), p))
            else {
                continue;
            };
            let suite = Suite {
                entrance: room.entrance,
                bed,
                shared_room: false,
                idle,
                gallery_waiting: if gallery { waiting } else { Vec::new() },
                destination: bin.point,
                stands,
                source: shelf.point,
                stock_stands,
            };
            candidates.push((
                dist(room.entrance, shelf.point),
                room.entrance,
                room.outside,
                suite,
            ));
        }
        candidates.sort_by_key(|(d, p, _, s)| (!s.shared_room, *d, *p));
        let mut suites = Vec::new();
        for (_, _, outside, suite) in candidates {
            // Assign the attendant at most two nearby occupied suites on this floor.
            let start = [outside, suite.entrance, suite.idle, suite.bed.approach]
                .into_iter()
                .find(|p| cells.contains(p) && !starts.contains(p));
            let Some(start) = start else { continue };
            starts.push(start);
            posts.push(Duties {
                lodging: Some(Post::Guest(suite.bed)),
                household: false,
                support: false,
                ..primary
            });
            suites.push(suite);
            if suites.len() == 2 {
                break;
            }
        }
        let first = suites.first()?;
        // Step away from the stock working side during an idle shift, so a visitor can take linen.
        let front = first.stock_stands[0];
        let staff_rest = cells
            .iter()
            .copied()
            .filter(|p| {
                !bedrooms.contains_key(p)
                    && !first.stock_stands.contains(p)
                    && !doors.contains(p)
                    && !starts.contains(p)
                    && dist(*p, front) <= 3
                    && matches!(floor.cell(*p), Some(FloorCellKind::Room(_)))
            })
            .min_by_key(|&p| (floor.cell(p) != floor.cell(first.source), dist(p, front), p))
            .unwrap_or(front);
        let worker = first
            .stock_stands
            .iter()
            .copied()
            .chain((0..4).map(|f| offset(first.stock_stands[0], f)))
            .find(|p| cells.contains(p) && !starts.contains(p) && !bedrooms.contains_key(p));
        if let Some(start) = worker {
            starts.push(start);
            posts.push(Duties {
                lodging: Some(Post::Attendant),
                household: false,
                support: false,
                ..primary
            });
        }
        let gallery_supply = GallerySupply::build(building, floor, world);
        Some(Self {
            key,
            suites,
            gallery_supply,
            staff_rest,
            grid: PathGrid::from_cells(&cells),
            cells,
            edges,
            doors,
            private,
            initial_locks,
            bedrooms,
            overnight_stays: world.generation_version()
                >= worldgen::regional::TWIN_GUEST_REGION_GENERATOR_VERSION
                && world.is_gallery_motel(key.building),
        })
    }

    fn crossing(&self, a: Point, b: Point) -> Result<Option<Point>, ()> {
        match self.edges.get(&(a.min(b), a.max(b))).copied() {
            Some(FloorEdgeKind::Door { anchor }) => Ok(Some(anchor)),
            Some(_) => Err(()),
            None => Ok(self.doors.contains(&b).then_some(b)),
        }
    }

    // Take a single cardinal step, or spend the tick operating the next unlocked door.
    fn walk(
        &self,
        world: &mut Sandbox,
        key: Address,
        p: &mut Person,
        occupied: &super::OccupiedGrid,
        suite: Point,
        goals: &[Point],
    ) -> bool {
        if goals.contains(&p.point) {
            return true;
        }
        let paths = Paths::traverse(
            &self.cells,
            self.grid.as_ref(),
            p.point,
            |a, b| {
                if key.visitor_here(world, b)
                    || occupied.contains(&key.at(b))
                    || self.bedrooms.get(&b).is_some_and(|&room| room != suite)
                {
                    return false;
                }
                match self.crossing(a, b) {
                    Err(()) => false,
                    Ok(None) => true,
                    Ok(Some(door)) => {
                        (!self.private.contains(&door) || door == suite)
                            && (world.door_open_at(key.at(door))
                                || !(self.initial_locks.contains(&door)
                                    ^ world.changed_door_locks.contains(&key.at(door))))
                    }
                }
            },
            false,
        );
        let best = goals
            .iter()
            .filter_map(|&g| paths.get(g).map(|(d, f)| (d, g, f)))
            .min();
        let Some((_, _, facing)) = best else {
            p.activity = Activity::Waiting;
            return false;
        };
        let next = offset(p.point, facing);
        if let Ok(Some(anchor)) = self.crossing(p.point, next)
            && !world.door_open_at(key.at(anchor))
        {
            if key.level == 0 {
                world.opened_doors.insert(anchor);
            } else {
                world.opened_storey_doors.insert(key.at(anchor));
            }
            world.bump_scenery_revision();
            world.update_hall_sight(true);
            p.facing = facing;
            p.activity = Activity::Working;
            return false;
        }
        p.point = next;
        p.facing = facing;
        p.activity = Activity::Walking;
        false
    }

    pub(super) fn advance(
        &self,
        world: &mut Sandbox,
        post: Post,
        p: &mut Person,
        occupied: &super::OccupiedGrid,
        used: &mut BTreeSet<Point>,
        tick: u64,
    ) {
        let key = self.key;
        if p.hold > 0 {
            p.hold -= 1;
            return;
        }
        match post {
            Post::Guest(bed) => {
                let suite = self.suites.iter().find(|s| s.bed == bed).unwrap();
                if p.point == bed.head {
                    if !key.visitor_here(world, bed.approach)
                        && !occupied.contains(&key.at(bed.approach))
                    {
                        p.point = bed.approach;
                        p.activity = Activity::Walking;
                    }
                    return;
                }
                // A guest does not start another stay in the same night merely
                // because housekeeping finished their linen before the room next door.
                let night = tick / 128;
                let rests = !world.player_resting_on(key.at(bed.head))
                    && (p.jobs == 0
                        || (!used.contains(&bed.head)
                            && tick % 128 < 40
                            && p.lodging_night != Some(night)));
                if rests {
                    if self.walk(world, key, p, occupied, suite.entrance, &[bed.approach])
                        && !occupied.contains(&key.at(bed.head))
                    {
                        p.point = bed.head;
                        p.facing = bed.facing;
                        p.activity = Activity::Resting;
                        p.hold = PATRON_REST_TICKS;
                        p.jobs = p.jobs.saturating_add(1);
                        p.lodging_night = self.overnight_stays.then_some(night);
                        used.insert(bed.head);
                    } else if self.gallery_supply.is_some()
                        && p.activity == Activity::Waiting
                        && !suite.gallery_waiting.contains(&p.point)
                    {
                        // A visitor can stand beside the mattress. Wait inside the assigned
                        // suite so another guest or the attendant can still pass on the deck.
                        self.walk(
                            world,
                            key,
                            p,
                            occupied,
                            suite.entrance,
                            &suite.gallery_waiting,
                        );
                    }
                } else if self.walk(world, key, p, occupied, suite.entrance, &[suite.idle]) {
                    p.activity = Activity::Waiting;
                }
            }
            Post::Attendant => {
                // Rotate turns between roommates when a previously serviced bed is used again.
                let next_bed = if self.suites[0].shared_room {
                    p.deliveries as usize % self.suites.len()
                } else {
                    0
                };
                let source = |s: &Suite| {
                    self.gallery_supply
                        .as_ref()
                        .map_or(key.at(s.source), |g| g.shelf)
                };
                let assigned = p.linen_for.and_then(|entrance| {
                    self.suites.iter().find(|s| {
                        s.entrance == entrance && s.shared_room.then_some(s.bed.head) == p.linen_bed
                    })
                });
                if let Some(suite) = assigned {
                    if p.parcel.is_some() {
                        if self.attendant_walk(world, p, occupied, suite, false)
                            && !occupied.contains(&key.at(suite.bed.head))
                            && !world.player_resting_on(key.at(suite.bed.head))
                            && used.contains(&suite.bed.head)
                            && world.deposit_stock(
                                key.building,
                                key.at(suite.destination),
                                p.at(key),
                                ItemKind::Cloth,
                            )
                        {
                            p.parcel = None;
                            p.deliveries = p.deliveries.saturating_add(1);
                            p.jobs = p.jobs.saturating_add(1);
                            p.activity = Activity::Working;
                            used.remove(&suite.bed.head);
                        }
                    } else if self.attendant_walk(world, p, occupied, suite, true) {
                        p.linen_for = None;
                        p.linen_bed = None;
                        p.activity = Activity::Waiting;
                    }
                } else if let Some(suite) = self.suites[next_bed..]
                    .iter()
                    .chain(&self.suites[..next_bed])
                    .find(|s| {
                        used.contains(&s.bed.head)
                            && !world.player_resting_on(key.at(s.bed.head))
                            && world.fixture_has_item(source(s), ItemKind::Cloth)
                    })
                {
                    if self.attendant_walk(world, p, occupied, suite, true)
                        && world.withdraw_stock(
                            key.building,
                            source(suite),
                            p.at(key),
                            ItemKind::Cloth,
                        )
                    {
                        p.linen_for = Some(suite.entrance);
                        p.linen_bed = suite.shared_room.then_some(suite.bed.head);
                        p.parcel = Some(ItemKind::Cloth);
                        p.activity = Activity::Working;
                    }
                } else if let Some(gallery) = &self.gallery_supply {
                    if gallery.travel(
                        world,
                        p,
                        occupied,
                        self,
                        self.suites[0].entrance,
                        (0, &gallery.rest),
                    ) {
                        p.activity = Activity::Waiting;
                    }
                } else if self.walk(
                    world,
                    key,
                    p,
                    occupied,
                    self.suites[0].entrance,
                    &[self.staff_rest],
                ) {
                    p.activity = Activity::Waiting;
                }
            }
        }
    }

    fn attendant_walk(
        &self,
        world: &mut Sandbox,
        p: &mut Person,
        occupied: &super::OccupiedGrid,
        suite: &Suite,
        to_supply: bool,
    ) -> bool {
        if let Some(gallery) = &self.gallery_supply {
            let (level, goals) = if to_supply {
                (0, &gallery.stands)
            } else {
                (self.key.level, &suite.stands)
            };
            return gallery.travel(world, p, occupied, self, suite.entrance, (level, goals));
        }
        let goals = if to_supply {
            &suite.stock_stands
        } else {
            &suite.stands
        };
        self.walk(world, self.key, p, occupied, suite.entrance, goals)
    }

    pub(super) fn valid_person(&self, post: Post, p: &Person, used: &BTreeSet<Point>) -> bool {
        if p.lounge_seated {
            return false;
        }
        if p.away_level.is_some_and(|level| {
            level != 0
                || !matches!(post, Post::Attendant)
                || self
                    .gallery_supply
                    .as_ref()
                    .is_none_or(|g| !g.contains(p.at(self.key)))
        }) {
            return false;
        }
        match post {
            Post::Guest(bed) => {
                p.parcel.is_none()
                    && p.linen_for.is_none()
                    && p.linen_bed.is_none()
                    && (p.lodging_night.is_some() == (self.overnight_stays && p.jobs > 0))
                    && p.deliveries == 0
                    && if p.point == bed.head {
                        p.activity == Activity::Resting
                            && p.facing == bed.facing
                            && used.contains(&bed.head)
                    } else {
                        p.activity != Activity::Resting
                            && (p.hold == 0 || p.activity == Activity::Eating && p.hold <= 3)
                            && self.cells.contains(&p.point)
                            && self.bedrooms.get(&p.point).is_none_or(|room| {
                                self.suites
                                    .iter()
                                    .any(|s| s.bed == bed && s.entrance == *room)
                            })
                    }
            }
            Post::Attendant => {
                (p.hold == 0 || p.activity == Activity::Eating && p.hold <= 3)
                    && p.activity != Activity::Resting
                    && (p.away_level.is_some() || self.cells.contains(&p.point))
                    && match p.linen_for {
                        None => {
                            p.parcel.is_none()
                                && p.linen_bed.is_none()
                                && (p.away_level.is_some() || !self.bedrooms.contains_key(&p.point))
                        }
                        Some(entrance) => {
                            self.suites.iter().any(|s| {
                                s.entrance == entrance
                                    && s.shared_room.then_some(s.bed.head) == p.linen_bed
                                    && match p.parcel {
                                        None => p.deliveries > 0,
                                        Some(ItemKind::Cloth) => used.contains(&s.bed.head),
                                        Some(_) => false,
                                    }
                            }) && (p.away_level.is_some()
                                || self.bedrooms.get(&p.point).is_none_or(|r| *r == entrance))
                        }
                    }
            }
        }
    }
}

impl Sandbox {
    pub(super) fn is_gallery_motel(&self, building: Point) -> bool {
        if self.generation_version() < worldgen::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION {
            return false;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        region
            .motel_building_on(building, 0)
            .is_some_and(|b| b.gallery().is_some())
    }

    pub(crate) fn lodging_court_address(&self) -> Option<Point> {
        if self.generation_version()
            < worldgen::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION
            || self.player_level() != 0
        {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let motel = region.motel_parcel_at(self.player())?;
        motel
            .site
            .paving_at(self.player())
            .map(|_| motel.site.entrance)
            .filter(|&id| !self.is_suppressed_legacy_building_id(id))
    }
    /// A room remains used until a real linen parcel reaches its assigned guest storage.
    pub fn lodging_bed_used(&self, plan: &BuildingPlan, level: i8, head: Point) -> bool {
        let key = Address {
            building: plan.id,
            level,
            home: None,
        };
        self.life
            .index(key)
            .is_ok_and(|i| self.life.sites[i].used_beds.contains(&head))
    }
}
