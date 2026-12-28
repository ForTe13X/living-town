//! A venue is billed at its address, but the people using it need somewhere
//! to stand. Derive those positions from the accessible side of actual
//! fittings. The street door and stair landings are circulation space.
use crate::{
    Sandbox,
    agents::AgentId,
    ai::{affordances::AffordanceKind as Service, utility::AiGoal},
};
use worldgen::{
    NonGridBuildingRole, Point,
    storeys::{FloorEdgeKind, StoreyPosition},
};

#[derive(Debug, Clone, Default)]
pub(super) struct VenueStops {
    positions: Vec<Post>,
}

/// A legacy fixture may occupy a solid tile. Preserve its identity when
/// projecting it onto a working side, so two approaches share one lease.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Post {
    pub kind: Service,
    pub at: StoreyPosition,
    pub fixture: StoreyPosition,
}

impl VenueStops {
    fn survey(world: &Sandbox, site: Point) -> Self {
        let mut positions = Vec::new();
        if let Some((_, fx)) = world.resolve_non_grid_at(site) {
            for a in &fx.anchors {
                let at = StoreyPosition {
                    point: a.point,
                    level: a.level,
                };
                if matches!(
                    fx.role.use_on_floor(a.level),
                    NonGridBuildingRole::ResidentialHouse | NonGridBuildingRole::ApartmentBlock
                ) || a.point == fx.landing(a.level)
                    || a.level == 0 && a.point == fx.entry
                {
                    continue;
                }
                if let Some(kind) = Service::town_service(&fx, at) {
                    positions.push(Post {
                        kind,
                        at,
                        fixture: at,
                    });
                }
            }
        } else {
            for ad in world.ai_affordances().affordances_in_building(site) {
                let at = ad.at;
                // Earlier furnishings publish both equipment footprints and
                // standing positions. Keep the latter, otherwise project an
                // approach on the same side of the partition.
                let valid = |p: StoreyPosition| {
                    if p.level == 0 {
                        p.point != site
                            && world.effective_building_id_at(p.point) == Some(site)
                            && world.ground_is_walkable(p.point)
                            && !world.ground_detail_blocks(p.point)
                            && world.doorway_anchor_at(p).is_none()
                    } else {
                        world
                            .with_floor_plan(p, |plan| {
                                Some(
                                    plan.id == site
                                        && world.storey_is_walkable(plan, p)
                                        && !plan
                                            .stairs
                                            .iter()
                                            .any(|s| s.upper == p || s.lower == p),
                                )
                            })
                            .unwrap_or(false)
                    }
                };
                if matches!(ad.kind, Service::ShopCounter | Service::CafeTable)
                    && world.has_checkout(site)
                {
                    // Never invent a different customer tile when the
                    // intended side is blocked.
                    if valid(at) {
                        positions.push(Post {
                            kind: ad.kind,
                            at,
                            fixture: at,
                        });
                    }
                    continue;
                }
                if valid(at) {
                    positions.push(Post {
                        kind: ad.kind,
                        at,
                        fixture: at,
                    });
                } else {
                    for (dx, dy, _) in crate::nav::DIRS {
                        let to = Point::new(at.point.x + dx, at.point.y + dy);
                        let stop = StoreyPosition { point: to, ..at };
                        if valid(stop)
                            && !matches!(
                                world.floor_edge(at.point, to, at.level).map(|e| e.kind),
                                Some(
                                    FloorEdgeKind::Wall
                                        | FloorEdgeKind::Window
                                        | FloorEdgeKind::Door { .. }
                                )
                            )
                        {
                            positions.push(Post {
                                kind: ad.kind,
                                at: stop,
                                fixture: at,
                            });
                        }
                    }
                }
            }
        }
        positions.sort_unstable_by_key(|p| (p.at.level.abs(), p.kind, p.at, p.fixture));
        positions.dedup();
        Self { positions }
    }

    fn select(&self, index: usize, goal: AiGoal) -> Option<Post> {
        use Service::*;
        let preferred: &[Service] = match goal {
            AiGoal::RestockShelf => &[
                RetailShelf,
                ApparelRack,
                StockroomPallet,
                ToiletryShelf,
                Workstation,
            ],
            AiGoal::DispatchFreight => &[StockroomPallet, LoadingDock, Workstation],
            AiGoal::WorkShift | AiGoal::TreatPatient => &[
                Workstation,
                HotelReception,
                Kiln,
                PotteryWheel,
                BarCounter,
                PostalCounter,
                UtilityPanel,
                DeskChair,
            ],
            AiGoal::CleanRestroom => &[SanitationStation, Toilet, Vanity],
            AiGoal::RepairUtility => &[UtilityPanel, Workstation],
            AiGoal::SeekMedical => &[ClinicBed, Workstation],
            AiGoal::ShopGroceries | AiGoal::ShopToiletries => {
                &[ShopCounter, RetailShelf, ToiletryShelf]
            }
            AiGoal::BuyApparel => &[ShopCounter, ApparelRack, Workstation, RetailShelf],
            AiGoal::DoLaundry => &[LaundryMachine, Workstation],
            AiGoal::DineOut => &[RestaurantTable, CafeTable, BarCounter, DiningChair],
            AiGoal::AttendSchool => &[SchoolDesk, DeskChair, LibraryDesk, Workstation],
            AiGoal::VisitLibrary => &[LibraryDesk, BookshopShelf, Bookcase, DeskChair, Workstation],
            AiGoal::CivicErrand => &[BankCounter, PostalCounter, Workstation, DeskChair],
            AiGoal::Socialize | AiGoal::SeekEntertainment(_) | AiGoal::EveningLeisure(_) => &[
                CinemaSeat,
                EntertainmentSeat,
                StageSeat,
                QuietLounge,
                ArcadeCabinet,
                CafeTable,
                ParkBench,
                RestaurantTable,
                BarCounter,
                DiningChair,
            ],
            _ => return None,
        };
        // A workplace can have several kinds of usable posts. The first
        // desk does not absorb the entire roster when shelves, equipment
        // or other desks can host the same operation.
        if matches!(
            goal,
            AiGoal::WorkShift
                | AiGoal::TreatPatient
                | AiGoal::RestockShelf
                | AiGoal::DispatchFreight
        ) {
            let mut posts = smallvec::SmallVec::<[Post; 16]>::new();
            for &kind in preferred {
                for &post in &self.positions {
                    if post.kind == kind
                        && !posts
                            .iter()
                            .any(|p| p.at == post.at || p.fixture == post.fixture)
                    {
                        posts.push(post);
                    }
                }
            }
            return (!posts.is_empty()).then(|| posts[index % posts.len()]);
        }
        for &kind in preferred {
            let mut stops = self.positions.iter().filter(|p| p.kind == kind);
            let count = stops.clone().count();
            if count > 0 {
                return stops.nth(index % count).copied();
            }
        }
        None
    }
}

impl Sandbox {
    /// An appliance can occupy a solid cell. Its customer stays in the
    /// aisle and must be able to touch it without crossing a partition.
    /// In fitted towns the advertised cell is already a standing position.
    pub(crate) fn touches_service(
        &self,
        here: StoreyPosition,
        at: StoreyPosition,
        site: Point,
    ) -> bool {
        if here == at {
            return true;
        }
        if here.level != at.level || !crate::cardinal_neighbors(here.point, at.point) {
            return false;
        }
        if let Some((_, fx)) = self.resolve_non_grid_at(at.point) {
            return fx.door == site && fx.allows_step(here.level, here.point, at.point);
        }
        if self
            .door_on_step(here, at)
            .is_some_and(|gate| !self.door_open_at(gate))
            || matches!(
                self.floor_edge(here.point, at.point, at.level)
                    .map(|e| e.kind),
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
            )
        {
            return false;
        }
        if here.level == 0 {
            return self.effective_building_id_at(here.point) == Some(site)
                && self.effective_building_id_at(at.point) == Some(site)
                && self.base_tile(at.point).feature != Some(worldgen::Feature::Wall);
        }
        self.with_floor_plan(here, |floor| Some(floor.id == site))
            .unwrap_or(false)
            && self
                .with_floor_plan(at, |floor| Some(floor.id == site))
                .unwrap_or(false)
    }

    pub(super) fn available_service(
        &self,
        id: AgentId,
        kind: Service,
        now: u64,
    ) -> Result<Option<(u64, StoreyPosition)>, crate::actions::ActionRejectReason> {
        let here = self.agent_position(id);
        let mut busy = false;
        let preferred = self
            .routines
            .agents
            .get(&id)
            .and_then(|a| a.claimed_affordance);
        let mut best = None;
        for (dx, dy) in [(0, 0), (0, -1), (1, 0), (0, 1), (-1, 0)] {
            let at = StoreyPosition {
                point: Point::new(here.point.x + dx, here.point.y + dy),
                ..here
            };
            for ad in self.ai_state.affordances.at_position(at) {
                if ad.kind != kind || !self.touches_service(here, at, ad.building) {
                    continue;
                }
                if !ad.is_available_at(now, Some(id)) {
                    busy = true;
                    continue;
                }
                let key = (preferred != Some(ad.id), at != here, ad.id, at);
                if best.is_none_or(|prior| key < prior) {
                    best = Some(key);
                }
            }
        }
        if let Some((_, _, key, at)) = best {
            Ok(Some((key, at)))
        } else if busy {
            Err(crate::actions::ActionRejectReason::Unavailable)
        } else {
            // Portable actions and older plans without a typed fitting
            // have no fixture to claim. No lease may be taken remotely.
            Ok(None)
        }
    }

    pub(super) fn restroom_address(&self, at: StoreyPosition) -> Point {
        self.ai_state
            .affordances
            .at_position(at)
            .find(|ad| {
                ad.kind == Service::Toilet
                    && self.routines.venues.public_restrooms.contains(&ad.building)
            })
            .map_or(at.point, |ad| ad.building)
    }

    pub(crate) fn has_checkout(&self, site: Point) -> bool {
        self.ai_affordances()
            .has_kind(Service::ShopCounter, Some(site))
    }

    pub(super) fn venue_stop(
        &mut self,
        id: AgentId,
        site: Point,
        goal: AiGoal,
    ) -> Option<StoreyPosition> {
        if matches!(goal, AiGoal::ShopGroceries | AiGoal::ShopToiletries)
            && self.resolve_non_grid_at(site).is_some()
        {
            return self.retail_stop(id, site, goal).map(|(at, _)| at);
        }
        let post = self.venue_post(id, site, goal)?;
        if self.has_checkout(site)
            && matches!(
                goal,
                AiGoal::BuyApparel | AiGoal::ShopGroceries | AiGoal::ShopToiletries
            )
            && post.kind != Service::ShopCounter
        {
            return None;
        }
        Some(post.at)
    }

    pub(super) fn venue_post(&mut self, id: AgentId, site: Point, goal: AiGoal) -> Option<Post> {
        if !self.routines.venue_stops.contains_key(&site) {
            let positions = VenueStops::survey(self, site);
            self.routines.venue_stops.insert(site, positions);
        }
        let index = self
            .households
            .workplace_rosters
            .get(&site)
            .filter(|roster| roster.contains(&id))
            .map_or(id.0 as usize, |roster| {
                roster.iter().filter(|other| other.0 < id.0).count()
            });
        self.routines.venue_stops.get(&site)?.select(index, goal)
    }
}
