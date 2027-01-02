//! A fixture has both the people using it and people walking to it. Only
//! the former hold claims. Rebuild the short approach list from live
//! journeys at each decision boundary. No timeouts or tickets to save.
use super::*;
use crate::ai::affordances::AdvertisedAffordance;
use worldgen::NonGridBuildingRole;

type Arrivals = SmallVec<[Arrival; 2]>;

#[derive(Clone, Copy)]
struct Arrival {
    actor: AgentId,
    steps: u32,
    clear: u32,
}

impl Arrival {
    /// Use a short estimate for the next arrival and a longer one for
    /// the person who must walk in, finish and vacate the working side.
    /// Only budget a gap for actions with a known duration.
    fn new(
        actor: AgentId,
        from: StoreyPosition,
        at: StoreyPosition,
        task: Option<AtomicKind>,
    ) -> Self {
        let clear = task.map_or(u32::MAX, |action| {
            approach::fixture_ticks(from, at)
                .saturating_add(u32::from(atomic_spec(action).fixture_ticks()))
                .saturating_add(1)
        });
        Self {
            actor,
            steps: steps(from, at),
            clear,
        }
    }

    fn key(self) -> (u32, u32) {
        (self.steps, self.actor.0)
    }
}

fn wash_task(kind: AffordanceKind) -> Option<AtomicKind> {
    match kind {
        AffordanceKind::Toilet => Some(AtomicKind::UseToilet),
        AffordanceKind::Shower => Some(AtomicKind::TakeShower),
        // The same basin serves both a short drink and a hand wash.
        AffordanceKind::Vanity => Some(AtomicKind::WashHands),
        _ => None,
    }
}

/// Several controls can share one working square, including controls
/// mounted opposite one another. Independent stops have their own
/// capacities even when their footprints coincide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    Work(StoreyPosition),
    Stop(u64),
}

fn place(ad: &AdvertisedAffordance) -> Place {
    // A rotated bed includes the occupant's position inside its cell.
    // All other free standing places in the room use the same address space.
    if ad.kind == AffordanceKind::Bed {
        return Place::Work(ad.destination());
    }
    ad.standing().map_or(Place::Stop(ad.id), Place::Work)
}

pub(super) fn requested(goal: AiGoal, service: AffordanceKind) -> bool {
    use AffordanceKind as A;
    matches!(
        (goal, service),
        (AiGoal::UseRestroom, A::Toilet)
            | (AiGoal::WashUp, A::Vanity | A::Shower)
            | (AiGoal::DrinkWater, A::Vanity)
            | (
                AiGoal::DoLaundry,
                A::Vanity | A::LaundryMachine | A::Workstation
            )
    )
}

#[derive(Default)]
pub(super) struct FixtureTraffic {
    incoming: FxHashMap<Place, Arrivals>,
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

fn steps(a: StoreyPosition, b: StoreyPosition) -> u32 {
    distance(a.point, b.point) + u32::from(a.level.abs_diff(b.level)) * 5
}

impl FixtureTraffic {
    pub(super) fn survey(world: &Sandbox) -> Self {
        let mut traffic = Self::default();
        for (&id, path) in &world.routines.journeys {
            if !world.agents.is_alive(id) || world.is_active_protagonist(id) {
                continue;
            }
            let Some(state) = world.agent_routine(id) else {
                continue;
            };
            if state.active_atomic.is_some() || state.active_procedure.is_some() {
                continue;
            }
            let Some(goal) = state.active_goal else {
                continue;
            };
            traffic.approach(world, id, path.destination, goal);
        }
        traffic
    }

    /// Keep walking order stable across hash iteration and refresh an
    /// existing trip after its owner has moved during this tick.
    pub(super) fn announce(
        &mut self,
        ad: &AdvertisedAffordance,
        id: AgentId,
        from: StoreyPosition,
    ) {
        self.join(place(ad), Arrival::new(id, from, ad.destination(), None));
    }

    fn join(&mut self, place: Place, arrival: Arrival) {
        let line = self.incoming.entry(place).or_default();
        if let Some(rank) = line.iter().position(|q| q.actor == arrival.actor) {
            line.remove(rank);
        }
        let at = line.partition_point(|q| q.key() < arrival.key());
        line.insert(at, arrival);
    }

    pub(super) fn first_at(&self, at: StoreyPosition, id: AgentId) -> bool {
        self.incoming
            .get(&Place::Work(at))
            .and_then(|q| q.first())
            .is_none_or(|q| q.actor == id)
    }

    pub(super) fn approach(
        &mut self,
        world: &Sandbox,
        id: AgentId,
        at: StoreyPosition,
        goal: AiGoal,
    ) {
        if goal == AiGoal::Sleep {
            self.join(
                Place::Work(at),
                Arrival::new(id, world.agent_position(id), at, None),
            );
            return;
        }
        if !matches!(
            goal,
            AiGoal::UseRestroom | AiGoal::WashUp | AiGoal::DrinkWater | AiGoal::DoLaundry
        ) {
            return;
        }
        if let Some(ad) = world
            .ai_affordances()
            .at_destination(at)
            .find(|ad| requested(goal, ad.kind))
        {
            let task = match goal {
                AiGoal::DrinkWater => Some(AtomicKind::DrinkWater),
                AiGoal::DoLaundry => None,
                _ => wash_task(ad.kind),
            };
            self.join(
                place(ad),
                Arrival::new(id, world.agent_position(id), at, task),
            );
        }
    }

    /// A short use need not send a neighbour across town just because
    /// someone else has set off. Keep both approaches when the first
    /// user can be clear before the other reaches this control.
    fn can_visit(
        &self,
        ad: &AdvertisedAffordance,
        id: AgentId,
        now: u64,
        from: StoreyPosition,
    ) -> bool {
        if self.can_approach(ad, id, now) {
            return true;
        }
        let Some(line) = self.incoming.get(&place(ad)) else {
            return false;
        };
        let visitor = Arrival::new(id, from, ad.destination(), wash_task(ad.kind));
        line.iter()
            .filter(|q| q.actor != id && q.steps <= visitor.clear)
            .count()
            + ad.users_at(now)
            < usize::from(ad.max_users.max(1))
    }

    /// A later traveller keeps their route across a short intervening
    /// use. Only the claim check on arrival grants access to the fitting.
    pub(super) fn can_approach(&self, ad: &AdvertisedAffordance, id: AgentId, now: u64) -> bool {
        if ad.held_at(id, now) {
            return true;
        }
        let slots = usize::from(ad.max_users.max(1));
        let arrivals = self
            .incoming
            .get(&place(ad))
            .map_or(&[][..], |list| list.as_slice());
        if let Some(rank) = arrivals.iter().position(|q| q.actor == id) {
            let arrival = arrivals[rank].steps;
            return arrivals[..rank]
                .iter()
                .filter(|q| q.clear >= arrival)
                .count()
                < slots;
        }
        arrivals.len() + ad.users_at(now) < slots
    }
}

impl AgentCircadianCircuit {
    fn wash_stop(&self, kind: AffordanceKind) -> StoreyPosition {
        match kind {
            AffordanceKind::Toilet => self.home_toilet,
            AffordanceKind::Shower => self.home_shower,
            _ => self.home_vanity,
        }
    }
}

impl Sandbox {
    /// Installed visitor services within a walking radius. A caller
    /// still needs a route and a free working side at the time of use.
    pub fn public_washrooms_near(
        &self,
        kind: AffordanceKind,
        from: Point,
        radius: u16,
    ) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.ai_affordances()
            .nearby(kind, from, radius)
            .filter(|a| self.public_washroom(a))
    }

    /// Check a visitor's access to the actual service, independently of
    /// whether another person currently holds its working side.
    pub fn public_washroom(&self, ad: &AdvertisedAffordance) -> bool {
        let site = ad.building;
        if !self.routines.venues.public_restrooms.contains(&site)
            || self.register_closed(site)
            || ad.requires_water && !self.building_has_water(site)
            || ad.requires_power && !self.building_has_power(site)
        {
            return false;
        }
        self.visitor_plumbing(ad)
    }

    /// A directory survives a utility outage. A lease, room assignment
    /// or missing installation instead changes what it may advertise.
    pub(crate) fn visitor_plumbing(&self, ad: &AdvertisedAffordance) -> bool {
        if !ad.kind.washroom() {
            return false;
        }
        if ad.working.is_some() {
            // Upper grid floors can be private flats and hotel suites.
            return ad.at.level == 0 && ad.wash_fitting().is_some();
        }
        self.resolve_non_grid_at(ad.building)
            .is_some_and(|(_, fx)| {
                fx.door == ad.building
                    && !matches!(
                        fx.role.use_on_floor(ad.at.level),
                        NonGridBuildingRole::ResidentialHouse | NonGridBuildingRole::ApartmentBlock
                    )
                    && AffordanceKind::town_service(&fx, ad.at) == Some(ad.kind)
            })
    }

    fn washroom_at(
        &self,
        at: StoreyPosition,
        kind: AffordanceKind,
    ) -> Option<&AdvertisedAffordance> {
        self.ai_affordances()
            .at_destination(at)
            .find(|ad| ad.kind == kind && self.public_washroom(ad))
    }

    /// Reuse the normal service when it is free. If its working
    /// square is busy, look for an independent one inside this lease.
    /// A queue is a destination too, so the lack of an alternative
    /// never grants access to a neighbouring unit.
    pub(super) fn home_wash_stop(
        &self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        kind: AffordanceKind,
        traffic: &FixtureTraffic,
    ) -> StoreyPosition {
        let normal = circuit.wash_stop(kind);
        let registry = self.ai_affordances();
        let now = self.inhabitant_tick();
        let Some(primary) = registry
            .at_destination(normal)
            .find(|ad| ad.building == circuit.home_building && ad.kind == kind)
        else {
            return normal;
        };
        let free = |ad: &AdvertisedAffordance| {
            registry.available(ad, now, Some(id))
                && traffic.can_visit(ad, id, now, self.agent_position(id))
        };
        if free(primary) {
            return normal;
        }
        let here = self.agent_position(id);
        self.home_services(id, kind)
            .filter(|ad| {
                ad.destination() != normal
                    && self.resident_at_home(id, ad.destination())
                    && free(ad)
            })
            .min_by_key(|ad| (steps(here, ad.destination()), ad.id))
            .map_or(normal, AdvertisedAffordance::destination)
    }

    pub(super) fn home_wash_at(
        &self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        kind: AffordanceKind,
        at: StoreyPosition,
    ) -> bool {
        let primary = circuit.wash_stop(kind);
        at == primary
            || (self.resident_at_home(id, at)
                && self
                    .ai_affordances()
                    .at_destination(at)
                    .any(|ad| ad.building == circuit.home_building && ad.kind == kind))
    }

    pub(super) fn wash_supply(
        &self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        home: Point,
        chosen: StoreyPosition,
    ) -> Point {
        if self.home_wash_at(id, circuit, AffordanceKind::Toilet, chosen) {
            home
        } else {
            self.restroom_address(chosen)
        }
    }

    pub(super) fn committed_bathroom(
        &self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        blocked: &[Point],
        traffic: &FixtureTraffic,
    ) -> Option<StoreyPosition> {
        let at = self.agent_routine(id)?.committed_restroom?;
        if self.home_wash_at(id, circuit, AffordanceKind::Toilet, at) {
            return self.building_has_water(circuit.home_building).then_some(at);
        }
        self.keep_wet_service(id, at, AffordanceKind::Toilet, blocked, traffic)
            .then_some(at)
    }

    fn keep_wet_service(
        &self,
        id: AgentId,
        at: StoreyPosition,
        kind: AffordanceKind,
        blocked: &[Point],
        traffic: &FixtureTraffic,
    ) -> bool {
        self.washroom_at(at, kind).is_some_and(|ad| {
            !blocked.contains(&at.point)
                && !blocked.contains(&ad.building)
                && traffic.can_approach(ad, id, self.inhabitant_tick())
        })
    }

    /// Costs estimated via front doors are discontinuous at thresholds.
    /// Keep the selected supply through that crossing while it still works.
    pub(super) fn continuing_wash(
        &self,
        id: AgentId,
        at: StoreyPosition,
        circuit: &AgentCircadianCircuit,
        blocked: &[Point],
        traffic: &FixtureTraffic,
    ) -> bool {
        if self.home_wash_at(id, circuit, AffordanceKind::Vanity, at)
            || self.home_wash_at(id, circuit, AffordanceKind::Shower, at)
        {
            return self.building_has_water(circuit.home_building);
        }
        self.keep_wet_service(id, at, AffordanceKind::Vanity, blocked, traffic)
    }

    pub(super) fn find_washroom(
        &self,
        id: AgentId,
        cur: StoreyPosition,
        circuit: &AgentCircadianCircuit,
        kind: AffordanceKind,
        traffic: &FixtureTraffic,
    ) -> Option<StoreyPosition> {
        let now = self.world_clock().total_ticks;
        let blocked = self
            .routines
            .agents
            .get(&id)
            .map(|s| s.collect_active_blocked_venues(now))
            .unwrap_or_default();
        // A fitting just across a party wall can be a block away on
        // foot. Compare trips via both front doors unless already inside.
        let door = match self.worldgen() {
            WorldSource::Region(region) if region.features().non_grid_towns => region
                .active_town_building_at(cur.point, self.pinned_legacy_building())
                .map(|b| b.door_world),
            _ => None,
        }
        .or_else(|| self.effective_building_id_at(cur.point));
        let walk = |at: StoreyPosition, site: Point| {
            let floors = u32::from(cur.level.abs_diff(at.level));
            if door == Some(site) || at == cur {
                return distance(cur.point, at.point) + floors * 5;
            }
            let exit = door.unwrap_or(cur.point);
            distance(cur.point, exit)
                + distance(exit, site)
                + distance(site, at.point)
                + (u32::from(cur.level.unsigned_abs()) + u32::from(at.level.unsigned_abs())) * 5
        };
        let urgent = self.agents.drives_of(id).bladder >= 65;
        let penalty = |site| {
            let (paper, soap) = self.venue_toiletry_units(site);
            let clean = self.restroom_cleanliness_at(site);
            let dirt = if clean < 0.45 {
                36
            } else if clean < 0.70 {
                10
            } else {
                0
            };
            let penalty = dirt + u32::from(paper == 0) * 16 + u32::from(soap == 0) * 8;
            if urgent { penalty.min(6) } else { penalty }
        };
        let home = self.home_wash_stop(id, circuit, kind, traffic);
        let home_site = self
            .household_of(id)
            .map_or(circuit.home_building, |h| h.home.point);
        // An unserved home cannot win a short walk or keep a stale
        // commitment. If the entire catchment is off, other needs and
        // a technician's repair shift have to remain executable.
        let mut best = self
            .building_has_water(circuit.home_building)
            .then(|| (walk(home, circuit.home_building) + penalty(home_site), home));
        if best.is_some_and(|(cost, _)| cost <= 6) {
            return Some(home);
        }
        for fixture in self.public_washrooms_near(
            kind,
            cur.point,
            best.map_or(140, |(d, _)| d.min(140)) as u16,
        ) {
            let at = fixture.destination();
            let site = fixture.building;
            let walk = walk(at, site);
            if best.is_some_and(|(d, _)| walk > d)
                || blocked.contains(&at.point)
                || blocked.contains(&site)
                || !traffic.can_visit(fixture, id, now, cur)
                || !self.ai_affordances().available(fixture, now, Some(id))
            {
                continue;
            }
            let offer = (walk + penalty(site), at);
            best = Some(best.map_or(offer, |prior| prior.min(offer)));
        }
        best.map(|(_, at)| at)
    }

    pub(super) fn basin_trip(
        &self,
        id: AgentId,
        cur: StoreyPosition,
        circuit: &AgentCircadianCircuit,
        home: Point,
        traffic: &FixtureTraffic,
    ) -> Option<(StoreyPosition, Option<Point>)> {
        let at = self.find_washroom(id, cur, circuit, AffordanceKind::Vanity, traffic)?;
        let site = if self.home_wash_at(id, circuit, AffordanceKind::Vanity, at) {
            home
        } else {
            self.washroom_at(at, AffordanceKind::Vanity)
                .map_or(home, |a| a.building)
        };
        Some((at, Some(site)))
    }
}

#[cfg(test)]
mod promenade;
#[cfg(test)]
mod tests;
