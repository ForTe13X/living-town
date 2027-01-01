//! An address is cheap to retain. Survey an outdoor waiting place only
//! when the daily routine really takes its owner there. Paid work, sleep,
//! meals and urgent needs can all override the default itinerary.
use super::*;

/// A resident's destinations. Schedules choose a place or a fitting.
/// Travel follows current passages, queues and occupancy on departure.
#[derive(Clone, Debug)]
pub struct AgentCircadianCircuit {
    pub home_slots: SmallVec<[StoreyPosition; 4]>,
    pub day_anchor: Point,
    pub errand_anchor: Point,
    outing: Option<Outing>,
    pub home_building: Point,
    pub home_bed: StoreyPosition,
    pub home_toilet: StoreyPosition,
    pub home_shower: StoreyPosition,
    pub home_vanity: StoreyPosition,
    pub home_kitchen: StoreyPosition,
    pub(super) home_approach: approach::HomeApproach,
    pub work_building: Option<Point>,
    pub work_slot: Option<StoreyPosition>,
    pub shop_slot: Option<Point>,
    pub diner_slot: Option<Point>,
    pub entertainment_slot: Option<Point>,
    pub public_restroom_slot: Option<Point>,
    pub school_slot: Option<Point>,
    pub clinic_slot: Option<Point>,
    pub library_slot: Option<Point>,
    pub civic_slot: Option<Point>,
    pub laundromat_slot: Option<Point>,
    pub clothing_shop_slot: Option<Point>,
}

impl Default for AgentCircadianCircuit {
    fn default() -> Self {
        let zero = StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        };
        Self {
            home_slots: SmallVec::new(),
            day_anchor: zero.point,
            errand_anchor: zero.point,
            outing: None,
            home_building: Point::new(0, 0),
            home_bed: zero,
            home_toilet: zero,
            home_shower: zero,
            home_vanity: zero,
            home_kitchen: zero,
            home_approach: approach::HomeApproach::ground(zero.point),
            work_building: None,
            work_slot: None,
            shop_slot: None,
            diner_slot: None,
            entertainment_slot: None,
            public_restroom_slot: None,
            school_slot: None,
            clinic_slot: None,
            library_slot: None,
            civic_slot: None,
            laundromat_slot: None,
            clothing_shop_slot: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Outing {
    anchor: Point,
    day: u32,
    surveyed_at: u64,
    place: Option<Point>,
}

#[derive(Clone, Copy)]
pub(super) enum Stop {
    Exact(StoreyPosition),
    Outside(Point),
}

impl Stop {
    pub(super) fn position(self) -> StoreyPosition {
        match self {
            Self::Exact(at) => at,
            Self::Outside(point) => StoreyPosition { point, level: 0 },
        }
    }
}

impl AgentCircadianCircuit {
    pub(super) fn scheduled_stop(
        &self,
        stage: LifeCycleStage,
        minute: u16,
        wake_min: u16,
        dinner_min: u16,
        idle_walk: Option<StoreyPosition>,
    ) -> Stop {
        use LifeCycleStage::*;
        use Stop::*;
        let home = self.home_slots[0];
        let rel = (u32::from(minute) + 1440 - u32::from(wake_min)) % 1440;
        match stage {
            MorningWakeUpHygiene if rel < 12 => Exact(self.home_toilet),
            MorningWakeUpHygiene if rel < 28 => Exact(self.home_shower),
            MorningWakeUpHygiene if self.home_vanity != self.home_toilet => Exact(self.home_vanity),
            MorningWakeUpHygiene | BreakfastAndMedia => Exact(self.home_kitchen),
            DressingAndCommute if rel < 70 => Exact(home),
            WorkdayAndReturn if rel >= 595 => Exact(self.home_kitchen),
            WorkdayAndReturn if (280..335).contains(&rel) => Outside(self.errand_anchor),
            DressingAndCommute | WorkdayAndReturn => {
                self.work_slot.map_or(Outside(self.day_anchor), Exact)
            }
            EveningLeisure if minute.abs_diff(dinner_min) <= 30 => Exact(self.home_kitchen),
            // The end of the departure window stops new walks. Continue
            // to an existing meeting place until dinner or a real errand
            // intervenes. The caller still checks its current accessibility.
            EveningLeisure
                if minute < dinner_min.saturating_sub(30)
                    && (rel < 750
                        || idle_walk.is_some_and(|to| {
                            to.level == 0
                                && self.outing.is_some_and(|plan| {
                                    plan.anchor == self.errand_anchor
                                        && plan.place == Some(to.point)
                                })
                        })) =>
            {
                Outside(self.errand_anchor)
            }
            EveningLeisure => Exact(home),
            BedtimeAndSleep => Exact(self.home_bed),
        }
    }
}

/// An occupied square removes a vertex from the footpath. Three exits
/// can still form a T junction where every trip needs that vertex.
/// Each usable corner of the surrounding ring connects two successive
/// exits. Connecting n of them requires at least n - 1 such corners.
fn leaves_a_way_around(
    p: Point,
    clear: impl Fn(Point) -> bool,
    edge: impl Fn(Point, Point) -> bool,
) -> bool {
    let exits = crate::nav::DIRS.map(|(dx, dy, _)| {
        let next = Point::new(p.x + dx, p.y + dy);
        (clear(next) && edge(p, next)).then_some(next)
    });
    let count = exits.iter().flatten().count();
    if count < 3 {
        return false;
    }
    let mut connected = 1;
    for i in 0..4 {
        if let (Some(a), Some(b)) = (exits[i], exits[(i + 1) % 4]) {
            let corner = Point::new(a.x + (b.x - p.x), a.y + (b.y - p.y));
            if clear(corner)
                && edge(a, corner)
                && edge(corner, b)
                && edge(b, corner)
                && edge(corner, a)
            {
                connected += 1;
                if connected == count {
                    return true;
                }
            }
        }
    }
    false
}

impl Sandbox {
    pub(super) fn outdoor_stop(&self, p: Point) -> bool {
        p.in_bounds()
            && !self.is_non_grid_door_or_interior(p)
            && self.effective_building_id_at(p).is_none()
            && self.ground_is_walkable(p)
            && self.tile(p).terrain != worldgen::Terrain::Floor
    }

    /// Prefer the surveyed frontage. For park and street destinations,
    /// compare the nearest patch of pavement with the closest open ground.
    fn outdoor_stop_near(&self, anchor: Point, radius: i32) -> Point {
        if let Some((_, approach)) = self.find_building_entrance_for_tile(anchor)
            && self.outdoor_stop(approach)
        {
            return approach;
        }
        let mut nearest = None;
        for r in 0..=radius {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let p = Point::new(anchor.x + dx, anchor.y + dy);
                    if !self.outdoor_stop(p) {
                        continue;
                    }
                    if self.paved_footway(p) {
                        return p;
                    }
                    nearest.get_or_insert((r, p));
                }
            }
            if let Some((distance, p)) = nearest
                && r >= distance + 2
            {
                return p;
            }
        }
        nearest.map_or(anchor, |(_, p)| p)
    }

    fn clear_of_entrances(&self, p: Point) -> bool {
        if let WorldSource::Region(r) = self.worldgen() {
            // The approach is outside the parcel. Looking up a building
            // by that tile cannot tell whether someone needs to pass.
            return !r.obstructs_entrance(
                worldgen::OrientedBox {
                    center: [f64::from(p.x), f64::from(p.y)],
                    half_extents: [0.25; 2],
                    angle_rad: 0.,
                },
                self.pinned_legacy_building(),
            );
        }
        crate::nav::DIRS.iter().all(|&(dx, dy, _)| {
            let q = Point::new(p.x + dx, p.y + dy);
            !self
                .find_building_entrance_for_tile(q)
                .is_some_and(|(door, approach)| door == q && approach == p)
        })
    }

    /// A vegetation tile can lie below a graded carriageway. Prefer the
    /// finished deck and street surfaces over the original terrain.
    fn waiting_surface(&self, p: Point) -> bool {
        if let WorldSource::Region(region) = self.worldgen() {
            // A sidewalk can be clipped by a second road or by the
            // approach to a junction. Keep those conflict areas moving.
            if region.rail_reserves_point(p, 0.25)
                || self.point_on_non_grid_road_surface(p)
                || self.is_crosswalk_point_uncached(p)
            {
                return false;
            }
            if let Some(deck) = region.fitted_deck_at(p) {
                return deck.promenade;
            }
            if let Some(surface) = region.street_contact(
                f64::from(p.x),
                f64::from(p.y),
                self.pinned_legacy_building(),
            ) {
                return surface.kind == worldgen::regional::streets::paving::PavingKind::Sidewalk;
            }
        }
        !matches!(
            self.base_tile(p).terrain,
            worldgen::Terrain::Road | worldgen::Terrain::Bridge
        )
    }

    // A place to wait needs lateral space for someone else to pass.
    // Door approaches and narrow lanes are travel targets only.
    pub(super) fn place_to_wait(&self, p: Point) -> bool {
        self.outdoor_stop(p)
            && self.waiting_surface(p)
            && self.clear_of_entrances(p)
            && leaves_a_way_around(
                p,
                |q| self.outdoor_stop(q) && self.waiting_surface(q),
                |a, b| self.outdoor_edge(a, b),
            )
    }

    pub(super) fn outdoor_edge(&self, from: Point, to: Point) -> bool {
        self.ground_step_plan(None, from, to, from, None, None)
            .is_some_and(|edge| edge.closed_door.is_none())
    }

    /// Prefer a different direction for each resident and day. Stop on
    /// the first usable patch instead of fitting clusters for every goal.
    fn waiting_place(&self, anchor: Point, ordinal: u32) -> Option<Point> {
        let center = self.outdoor_stop_near(anchor, 28);
        let directions = [
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ];
        if ordinal.is_multiple_of(9) && self.place_to_wait(center) {
            return Some(center);
        }
        for r in 2..=14 {
            for i in 0..directions.len() {
                let (x, y) = directions[(ordinal as usize + i) % directions.len()];
                let candidate = Point::new(center.x + x * r, center.y + y * r);
                if self.place_to_wait(candidate) {
                    return Some(candidate);
                }
            }
        }
        self.place_to_wait(center).then_some(center)
    }

    pub(super) fn meeting_place(
        &mut self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        anchor: Point,
        day: u32,
    ) -> Option<StoreyPosition> {
        let now = self.inhabitant_tick();
        let ground = |point| StoreyPosition { point, level: 0 };
        if let Some(plan) = circuit.outing
            && (plan.anchor, plan.day) == (anchor, day)
            // Changing a door on the far side of town can invalidate a
            // route. It cannot move a viable meeting place. Check the
            // actual space on every visit, and retry an empty survey
            // on the next half hour as parked vehicles move.
            && match plan.place {
                Some(p) => self.outdoor_stop(p),
                None => plan.surveyed_at / 30 == now / 30,
            }
        {
            return plan.place.map(ground);
        }
        let home = circuit.home_slots[0];
        let ordinal = (home.point.x as u32)
            .wrapping_mul(31)
            .wrapping_add(home.point.y as u32)
            .wrapping_add_signed(i32::from(home.level))
            .wrapping_add(day);
        let place = self.waiting_place(anchor, ordinal);
        if let Some(route) = self.routines.circuits.get_mut(&id) {
            route.outing = Some(Outing {
                anchor,
                day,
                surveyed_at: now,
                place,
            });
        }
        place.map(ground)
    }

    pub(crate) fn ensure_circadian_circuit(&mut self, id: AgentId) -> AgentCircadianCircuit {
        if let Some(existing) = self.routines.circuits.get(&id) {
            return existing.clone();
        }
        let pos = self.agent_position(id);
        let mut home_slots = SmallVec::<[StoreyPosition; 4]>::new();
        let mut home_building = pos.point;
        let mut wp_hint: Option<Point> = None;
        let mut third_hint: Option<Point> = None;

        if let Some(&h_idx) = self.households.agent_to_household.get(&id)
            && let Some(hh) = self.households.households.get(h_idx)
        {
            home_building = hh.building;
            let m_pos = hh.members.iter().position(|m| m.agent == id).unwrap_or(0);
            let own_slot = hh.slot_for_member(m_pos);
            home_slots.push(own_slot);
            for s in &hh.member_slots {
                if !home_slots.contains(s)
                    && (s.level != 0 || self.is_indoor_or_building_tile(s.point))
                    && home_slots.len() < 4
                {
                    home_slots.push(*s);
                }
            }
            let member_opt = hh.members.get(m_pos);
            let is_adult = member_opt.is_none_or(|m| m.bracket == AgeBracket::Adult);
            wp_hint = if is_adult {
                member_opt.and_then(|m| m.workplace)
            } else {
                None
            };
            third_hint = self
                .households
                .demographics
                .get(&hh.id)
                .and_then(|d| d.third_places.first().copied());
        }
        if home_slots.is_empty() {
            home_slots.push(pos);
        }
        if let Some(st) = self.routines.agents.get(&id) {
            if wp_hint.is_none() && self.household_of(id).is_none() && self.is_adult_worker(id) {
                wp_hint = st.chain.as_ref().and_then(|c| c.workplace);
            }
            if third_hint.is_none() {
                third_hint = st.third_place;
            }
        }

        let primary_home = home_slots[0];
        let home_pt = primary_home.point;
        let (household_home, supply) = self
            .household_of(id)
            .map_or((primary_home, primary_home), |hh| {
                (hh.home, hh.slot_for_member(0))
            });
        let lease = self.home_lease(home_building, household_home);
        for extra in lease.entry().stops() {
            if home_slots.len() >= 4 {
                break;
            }
            if !home_slots.contains(&extra) {
                home_slots.push(extra);
            }
        }
        let fixture =
            |kind, fallback| self.resolve_home_fixture(kind, home_building, &lease, fallback);
        // Slots are assigned once per household in bedroom-first order.
        // A nearest-bed query sends the entire family to the same anchor.
        let home_bed = self.assigned_rest(id).unwrap_or(primary_home);
        // Everyone uses the same reachable supply point, even when
        // the household's pantry address falls under a floor pot.
        let home_toilet = fixture(AffordanceKind::Toilet, supply);
        let home_vanity = fixture(AffordanceKind::Vanity, supply);
        let home_shower = fixture(AffordanceKind::Shower, home_vanity);
        let home_kitchen = fixture(
            AffordanceKind::Stove,
            home_slots.get(1).copied().unwrap_or(primary_home),
        );

        let school_slot = self
            .households
            .agent_to_household
            .get(&id)
            .and_then(|&hi| self.households.households.get(hi))
            .and_then(|hh| self.households.demographics.get(&hh.id))
            .and_then(|d| d.school)
            .filter(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
                    <= 180
            })
            .or_else(|| Self::find_nearest_in_list(&self.routines.venues.schools, home_pt, 180));
        let clinic_slot = Self::find_nearest_in_list(&self.routines.venues.clinics, home_pt, 220);
        let library_slot =
            Self::find_nearest_in_list(&self.routines.venues.libraries, home_pt, 180);
        let civic_slot =
            Self::find_nearest_in_list(&self.routines.venues.civic_bank_posts, home_pt, 180);
        let laundromat_slot =
            Self::find_nearest_in_list(&self.routines.venues.laundromats, home_pt, 180);
        let clothing_shop_slot =
            Self::find_nearest_in_list(&self.routines.venues.clothing_shops, home_pt, 180);

        let local_wp = wp_hint.filter(|&w| {
            let d =
                w.x.abs_diff(home_pt.x)
                    .saturating_add(w.y.abs_diff(home_pt.y));
            (12..=160).contains(&d)
        });
        let day_anchor = local_wp
            .or(school_slot.filter(|_| {
                self.households
                    .member_of_agent(id)
                    .is_some_and(|m| m.bracket == AgeBracket::Youth)
            }))
            .or(library_slot.or(civic_slot).filter(|_| {
                self.households
                    .member_of_agent(id)
                    .is_some_and(|m| m.bracket == AgeBracket::Retiree)
            }))
            .or_else(|| {
                self.economy
                    .grocery_sites
                    .iter()
                    .copied()
                    .filter(|&s| {
                        let d =
                            s.x.abs_diff(home_pt.x)
                                .saturating_add(s.y.abs_diff(home_pt.y));
                        (12..=160).contains(&d)
                    })
                    .min_by_key(|&s| s.x.abs_diff(home_pt.x) + s.y.abs_diff(home_pt.y))
            })
            .unwrap_or_else(|| {
                let hash = u64::from(id.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let dx = if (hash & 1) == 0 { 42 } else { -42 };
                let dy = if (hash & 2) == 0 { 36 } else { -36 };
                Point::new(home_pt.x + dx, home_pt.y + dy)
            });

        let work_slot = wp_hint.and_then(|wp| {
            let task = self
                .routines
                .facility_roles
                .get(&wp)
                .copied()
                .map_or(AiGoal::WorkShift, employment::duty);
            self.venue_stop(id, wp, task)
        });

        let shop_slot = self
            .economy
            .grocery_sites
            .iter()
            .copied()
            .filter(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
                    <= 160
            })
            .min_by_key(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
            });
        let diner_slot = self
            .routines
            .venues
            .diners
            .iter()
            .copied()
            .filter(|&d| {
                d.x.abs_diff(day_anchor.x)
                    .saturating_add(d.y.abs_diff(day_anchor.y))
                    <= 140
            })
            .min_by_key(|&d| {
                d.x.abs_diff(day_anchor.x)
                    .saturating_add(d.y.abs_diff(day_anchor.y))
            });
        let entertainment_slot = self
            .routines
            .venues
            .entertainment_venues
            .iter()
            .copied()
            .filter(|&v| {
                v.x.abs_diff(home_pt.x)
                    .saturating_add(v.y.abs_diff(home_pt.y))
                    <= 140
            })
            .min_by_key(|&v| {
                v.x.abs_diff(home_pt.x)
                    .saturating_add(v.y.abs_diff(home_pt.y))
            })
            .or_else(|| {
                third_hint.filter(|&t| {
                    t.x.abs_diff(home_pt.x)
                        .saturating_add(t.y.abs_diff(home_pt.y))
                        <= 140
                })
            });
        let public_restroom_slot =
            Self::find_nearest_in_list(&self.routines.venues.public_restrooms, day_anchor, 96);

        let errand_anchor = diner_slot
            .or(entertainment_slot)
            .or(third_hint)
            .or(shop_slot)
            .filter(|&p| {
                let d_home = p.x.abs_diff(home_pt.x) + p.y.abs_diff(home_pt.y);
                let d_day = p.x.abs_diff(day_anchor.x) + p.y.abs_diff(day_anchor.y);
                (12..=280).contains(&d_home) && d_day >= 10
            })
            .unwrap_or_else(|| {
                let mut dx = (day_anchor.y - home_pt.y).clamp(-48, 48);
                let mut dy = -(day_anchor.x - home_pt.x).clamp(-48, 48);
                if dx.abs() + dy.abs() < 24 {
                    dx = 28;
                    dy = -24;
                }
                Point::new(home_pt.x + dx, home_pt.y + dy)
            });
        let circuit = AgentCircadianCircuit {
            home_slots,
            day_anchor,
            errand_anchor,
            outing: None,
            home_building,
            home_bed,
            home_toilet,
            home_shower,
            home_vanity,
            home_kitchen,
            home_approach: approach::HomeApproach::survey(self, home_kitchen, home_building),
            work_building: wp_hint,
            work_slot,
            shop_slot,
            diner_slot,
            entertainment_slot,
            public_restroom_slot,
            school_slot,
            clinic_slot,
            library_slot,
            civic_slot,
            laundromat_slot,
            clothing_shop_slot,
        };
        self.routines.circuits.insert(id, circuit.clone());
        circuit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_keeps_the_other_pedestrians_connected() {
        let p = Point::new(-12, 33);
        let north = Point::new(p.x, p.y - 1);
        let sw = Point::new(p.x - 1, p.y + 1);
        let se = Point::new(p.x + 1, p.y + 1);
        let pavement = |q: Point| q != north;
        let open = |_: Point, _: Point| true;
        assert!(leaves_a_way_around(p, pavement, open));
        // A T junction can have exactly the same exits as a wide pavement.
        assert!(!leaves_a_way_around(
            p,
            |q| pavement(q) && q != sw && q != se,
            open
        ));
        // A grade break, closed gate or one-way edge also cuts the bypass.
        assert!(!leaves_a_way_around(p, pavement, |from, _| from != sw));
        assert!(leaves_a_way_around(p, |_| true, |from, _| from != sw));
        assert!(!leaves_a_way_around(
            p,
            |_| true,
            |from, _| from != sw && from != se
        ));
    }

    #[test]
    fn a_calendar_is_lazy_and_a_parked_bike_displaces_only_its_waiting_place() {
        use crate::nav::VehicleKind;
        for seed in [42, 573114, 99173] {
            let mut world = Sandbox::new_region_version(seed, 400).expect("generated town");
            world.populate_regional_living_world(96);
            let actors = world
                .households()
                .iter()
                .flat_map(|h| h.members.iter().map(|m| m.agent))
                .take(24)
                .collect::<Vec<_>>();
            let mut picked = Vec::new();
            for id in actors {
                let circuit = world.ensure_circadian_circuit(id);
                assert!(circuit.outing.is_none());
                let anchor = circuit.errand_anchor;
                if let Some(stop) = world.meeting_place(id, &circuit, anchor, 1) {
                    assert_eq!(stop.level, 0);
                    assert!(world.place_to_wait(stop.point));
                    assert!(world.clear_of_entrances(stop.point));
                    assert!(!world.point_on_non_grid_road_surface(stop.point));
                    let saved = world.ensure_circadian_circuit(id);
                    assert_eq!(world.meeting_place(id, &saved, anchor, 1), Some(stop));
                    let evening = |time, trip| {
                        saved.scheduled_stop(LifeCycleStage::EveningLeisure, time, 240, 1170, trip)
                    };
                    assert!(matches!(evening(989, None), Stop::Outside(_)));
                    assert!(matches!(evening(990, None), Stop::Exact(_)));
                    assert!(matches!(evening(990, Some(stop)), Stop::Outside(a) if a == anchor));
                    assert!(
                        matches!(evening(1140, Some(stop)), Stop::Exact(at) if at == saved.home_kitchen)
                    );
                    picked.push((id, stop));
                }
            }
            assert!(
                picked.len() >= 20,
                "{seed} found only {} waiting places",
                picked.len()
            );
            // Force a new route epoch and move the clock. The earlier
            // survey still names a clear place, so no second search.
            world.nav_grid.bump_epoch();
            world.life.elapse_outdoors(1);
            for &(id, position) in &picked {
                let saved = world.ensure_circadian_circuit(id);
                let at = saved.outing.expect("outing").surveyed_at;
                assert!(world.inhabitant_tick() > at);
                assert_eq!(
                    world.meeting_place(id, &saved, saved.errand_anchor, 1),
                    Some(position)
                );
                assert_eq!(
                    world
                        .ensure_circadian_circuit(id)
                        .outing
                        .expect("same outing")
                        .surveyed_at,
                    at
                );
            }
            let blocked = picked[0].1;
            world
                .parking
                .spawn_vehicle(VehicleKind::Bicycle, None, None, blocked.point);
            for &(id, position) in &picked {
                let circuit = world.ensure_circadian_circuit(id);
                let next = world.meeting_place(id, &circuit, circuit.errand_anchor, 1);
                if position == blocked {
                    assert_ne!(next, Some(blocked));
                } else {
                    assert_eq!(next, Some(position));
                }
            }
            eprintln!(
                "{seed} {} waiting places, moved from {:?}",
                picked.len(),
                blocked.point
            );
        }
    }
}
