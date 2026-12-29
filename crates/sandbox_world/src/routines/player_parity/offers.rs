//! Resolve the same quote for inspection and use. A sale binds one item
//! to the working side of one rack, at the current price in that shop.
use super::*;
use crate::town_business::{ShelfLine, TownService};
mod controls;
use PlayerFixtureActionKind as Action;
mod grid;

#[derive(Clone, Copy)]
pub(super) struct FixtureOffer {
    pub prompt: PlayerUsableFixture,
    pub service: AffordanceKind,
    pub sale: Option<ShelfLine>,
    pub unavailable: Option<&'static str>,
    pub base_admission: i64,
    pub shift: Option<crate::routines::employment::Shift>,
    pub room: Option<crate::hotel_reception::RoomOffer>,
    pub meal: Option<crate::routines::MealTask>,
}

struct QuoteRequest {
    from: StoreyPosition,
    kind: Action,
    at: StoreyPosition,
    site: Point,
    service: AffordanceKind,
    tenant: Option<FacilityRole>,
    sale: Option<ShelfLine>,
}

impl Action {
    pub(super) fn paid_work(self) -> bool {
        matches!(
            self,
            Self::Workstation | Self::CleanRestroom | Self::RepairUtility
        )
    }
}

impl Sandbox {
    pub(super) fn grid_work_offer(
        &self,
        agent: AgentId,
        from: StoreyPosition,
        site: Point,
        at: StoreyPosition,
        service: AffordanceKind,
    ) -> Option<FixtureOffer> {
        let role = self.economy.production.role_of(site)?;
        let kind = map_affordance_to_player_fixture(service, Some(role))?;
        if !kind.paid_work() || !self.touches_service(from, at, site) {
            return None;
        }
        Some(self.price_offer(
            agent,
            QuoteRequest {
                from,
                kind,
                at,
                site,
                service,
                tenant: Some(role),
                sale: None,
            },
        ))
    }

    /// Return the actual rate behind the current prompt. Clock-in locks
    /// it against later labor-market changes.
    pub fn shift_wage_offer(&self, fixture: PlayerUsableFixture) -> Option<i64> {
        if !fixture.kind.paid_work() {
            return None;
        }
        let id = self.active_protagonist_id();
        let offer = self.offered_job_at(id, fixture)?;
        Some(offer.shift?.wage?.cents)
    }

    pub(super) fn offered_job_at(
        &self,
        id: AgentId,
        fixture: PlayerUsableFixture,
    ) -> Option<FixtureOffer> {
        if let Some((_, fx)) = self.resolve_non_grid_at(fixture.at.point) {
            return self
                .town_offer(&fx, self.agent_position(id), fixture.at, id)
                .filter(|o| o.prompt == fixture);
        }
        self.ai_affordances()
            .at_position(fixture.at)
            .filter(|ad| {
                ad.building == fixture.building
                    && ad.is_available_at(self.inhabitant_tick(), Some(id))
            })
            .filter_map(|ad| {
                self.grid_work_offer(id, self.agent_position(id), ad.building, ad.at, ad.kind)
            })
            .find(|o| o.prompt == fixture)
    }
    pub(super) fn town_offer(
        &self,
        fx: &NonGridInteriorFixtures,
        from: StoreyPosition,
        at: StoreyPosition,
        agent: AgentId,
    ) -> Option<FixtureOffer> {
        if from.level != at.level
            || !fx.walkable(from.level, from.point)
            || !self.guest_may_cross(Some(agent), from.point, at.point, at.level)
            || (at != from && !fx.allows_step(at.level, from.point, at.point))
        {
            return None;
        }
        let service = TownService::at(fx, at)?;
        if self.ai_state.affordances.at_position(at).any(|a| {
            a.building == fx.door
                && a.kind == service.kind
                && !a.is_available_at(self.inhabitant_tick(), Some(agent))
        }) {
            return None;
        }
        let tenant = if service.use_kind == fx.role {
            self.town_tenant(fx)
        } else {
            None
        };
        let mut sale = None;
        let kind = if service.is_sale_rack() {
            let displays = self.town_stock(fx);
            let rack = displays.shelf_at(at)?;
            sale = self.selected_line(agent, at, &rack.goods);
            Action::ShopShelf
        } else {
            match service.kind {
                AffordanceKind::StockroomPallet
                | AffordanceKind::LoadingDock
                | AffordanceKind::RetailShelf => Action::Workstation,
                AffordanceKind::HotelReception => Action::HotelReception,
                AffordanceKind::Workstation if tenant == Some(FacilityRole::Clinic) => {
                    Action::Workstation
                }
                AffordanceKind::Workstation if tenant == Some(FacilityRole::ClothingShop) => {
                    Action::WardrobeChange
                }
                _ => map_affordance_to_player_fixture(service.kind, tenant)?,
            }
        };
        if kind == Action::Bed && !self.can_use_town_bed(agent, fx, at) {
            return Some(FixtureOffer {
                prompt: PlayerUsableFixture {
                    kind,
                    at,
                    building: fx.door,
                    label: "Room key required",
                    cost_cents: 0,
                },
                service: service.kind,
                sale: None,
                unavailable: Some("Check in at reception for this room"),
                base_admission: 0,
                room: None,
                shift: None,
                meal: None,
            });
        }
        Some(self.price_offer(
            agent,
            QuoteRequest {
                from,
                kind,
                at,
                site: fx.door,
                service: service.kind,
                tenant,
                sale,
            },
        ))
    }

    fn selected_line(
        &self,
        agent: AgentId,
        at: StoreyPosition,
        goods: &[ShelfLine],
    ) -> Option<ShelfLine> {
        self.routines
            .shelf_selection
            .filter(|&(id, position, _)| id == agent && position == at)
            .and_then(|(_, _, item)| goods.iter().find(|line| line.item == item))
            .or_else(|| goods.first())
            .copied()
    }

    pub(super) fn counter_offer(&self, at: StoreyPosition, agent: AgentId) -> Option<FixtureOffer> {
        if at.level != 0 {
            return None;
        }
        let ad = self.ai_affordances().at_position(at).find(|ad| {
            matches!(
                ad.kind,
                AffordanceKind::CafeTable | AffordanceKind::ShopCounter
            ) && self.has_checkout(ad.building)
                && ad.is_available_at(self.inhabitant_tick(), Some(agent))
        })?;
        let site = ad.building;
        let tenant = self.economy.production.role_of(site)?;
        if self.effective_building_id_at(at.point) != Some(site) {
            return None;
        }
        let (kind, sale) = match (ad.kind, tenant) {
            (AffordanceKind::CafeTable, FacilityRole::Grocery) => (Action::DinerSeat, None),
            (AffordanceKind::ShopCounter, FacilityRole::ClothingShop) => {
                (Action::WardrobeChange, None)
            }
            (
                AffordanceKind::ShopCounter,
                FacilityRole::Grocery | FacilityRole::HardwareStore | FacilityRole::Bookshop,
            ) => (
                Action::ShopShelf,
                self.selected_line(agent, at, &self.counter_goods(site)),
            ),
            _ => return None,
        };
        Some(self.price_offer(
            agent,
            QuoteRequest {
                from: at,
                kind,
                at,
                site,
                service: ad.kind,
                tenant: Some(tenant),
                sale,
            },
        ))
    }

    fn price_offer(&self, agent: AgentId, request: QuoteRequest) -> FixtureOffer {
        let QuoteRequest {
            from,
            kind,
            at,
            site,
            service,
            tenant,
            sale,
        } = request;
        let customer = self.economy_agent_id(agent);
        let mut base_admission = 0;
        let mut room = None;
        let mut shift = None;
        let mut meal = None;
        let quote = match kind {
            Action::Stove
            | Action::Toaster
            | Action::Fridge
            | Action::DiningChair
            | Action::CoffeeMachine => {
                self.meal_offer(agent, from, site, at, service).map(|task| {
                    meal = Some(task);
                    (task.prompt(), 0)
                })
            }
            Action::Workstation | Action::CleanRestroom | Action::RepairUtility => {
                if self
                    .agent_routine(agent)
                    .is_some_and(|s| s.active_shift.is_some())
                {
                    Err("Already on shift")
                } else if !tenant
                    .is_some_and(|r| r.is_open_at_minute(self.world_clock().minute_of_day))
                {
                    Err("Workplace closed")
                } else {
                    self.job_offer(agent, from, site, at, service).map(|job| {
                        shift = Some(job);
                        (job.label(), 0)
                    })
                }
            }
            Action::HotelReception => self.reception_offer(agent, site).map(|offer| {
                room = Some(offer);
                let label = if offer.returning {
                    "Return room key"
                } else {
                    "Check in"
                };
                (label, offer.charge)
            }),
            Action::ShopShelf => sale
                .map(|line| (line.item.label(), line.unit_price_cents))
                .ok_or("Sold out"),
            Action::EntertainmentSeat
                if tenant != Some(FacilityRole::Entertainment)
                    || service == AffordanceKind::QuietLounge =>
            {
                Ok(("Take a break", 0))
            }
            Action::EntertainmentSeat => {
                base_admission = default_fixture_cost_cents(kind, tenant);
                if self.register_closed(site) {
                    Err("Venue closed")
                } else if matches!(
                    service,
                    AffordanceKind::CinemaSeat | AffordanceKind::ArcadeCabinet
                ) && !self.venue_equipment_running(site)
                {
                    Err("Venue power is off")
                } else if self.has_venue_ticket(agent, site) {
                    Ok(("Use day ticket", 0))
                } else {
                    let label = match service {
                        AffordanceKind::CinemaSeat => "Watch show · day ticket",
                        AffordanceKind::ArcadeCabinet => "Play · day ticket",
                        _ => "Venue day ticket",
                    };
                    Ok((label, self.admission_price(site, base_admission)))
                }
            }
            Action::DinerSeat => self
                .meal_price(site, 2)
                .map(|bill| ("Order two courses", bill))
                .ok_or("Kitchen unavailable"),
            Action::ClinicTreatment => self
                .treatment_offer(site, customer)
                .map(|bill| ("Receive care", bill.copay))
                .ok_or("Clinic staff or supplies unavailable"),
            Action::WardrobeChange if tenant == Some(FacilityRole::ClothingShop) => {
                let weather = self.weather();
                let outfit = self.outfit_offer(
                    site,
                    customer,
                    weather.ambient_temp_c_tenths < 80,
                    matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm),
                );
                (self.economy.spoilage.site_qty(site, outfit.item) >= outfit.units)
                    .then_some(("Replace outfit", outfit.total))
                    .ok_or("Clothing unavailable")
            }
            Action::LaundryWash if !self.building_has_power(site) => Err("Laundry has no power"),
            Action::LaundryWash if !self.building_has_water(site) => Err("Laundry has no water"),
            _ => Ok((
                kind.prompt_label(),
                default_fixture_cost_cents(kind, tenant),
            )),
        };
        let (label, cost_cents) = quote.unwrap_or_else(|reason| (reason, 0));
        FixtureOffer {
            prompt: PlayerUsableFixture {
                kind,
                at,
                building: site,
                label,
                cost_cents,
            },
            service,
            sale,
            base_admission,
            unavailable: quote.err(),
            room,
            shift,
            meal,
        }
    }

    /// A clerk quotes the selected line at the player's working side.
    pub(crate) fn selected_retail_order(&self) -> Option<(PlayerUsableFixture, ItemKind)> {
        let customer = self.active_protagonist_id();
        let here = self.agent_position(customer);
        let prompt = self.player_usable_fixture_at_storey(here)?;
        if prompt.kind != Action::ShopShelf || self.register_closed(prompt.building) {
            return None;
        }
        let offer = if let Some((_, fx)) = self.resolve_non_grid_at(here.point) {
            self.town_offer(&fx, here, prompt.at, customer)?
        } else {
            self.counter_offer(here, customer)?
        };
        if offer.unavailable.is_some() || offer.prompt != prompt {
            return None;
        }
        Some((prompt, offer.sale?.item))
    }

    /// Change only the player's selection. Browsing cannot reserve a rack,
    /// touch stock, alter RNG or start an action.
    pub fn cycle_player_shelf(&mut self) -> Option<PlayerUsableFixture> {
        let prompt = self.player_usable_fixture_at(self.player())?;
        if prompt.kind != Action::ShopShelf {
            return None;
        }
        let goods = if let Some((_, fx)) = self.resolve_non_grid_at(prompt.at.point) {
            self.town_stock(&fx)
                .shelves
                .into_iter()
                .find(|s| s.at == prompt.at && s.public)?
                .goods
        } else {
            self.counter_goods(prompt.building)
        };
        let index = goods
            .iter()
            .position(|line| line.item.label() == prompt.label)?;
        let next = goods[(index + 1) % goods.len()];
        self.routines.shelf_selection = Some((self.active_protagonist_id(), prompt.at, next.item));
        Some(PlayerUsableFixture {
            label: next.item.label(),
            cost_cents: next.unit_price_cents,
            ..prompt
        })
    }
}
