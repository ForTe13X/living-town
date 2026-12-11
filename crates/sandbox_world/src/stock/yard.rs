//! Mill yard shifts use one porter and one cart per mill. The empty cart must come home
//! before that porter can dispatch another local batch.
use super::*;

const HANDLING: u64 = 4;
const TICKS_PER_TILE: u64 = 2;
const BAY_CLEARANCE: u64 = 2 * TICKS_PER_TILE;

pub(super) fn local_duration(route: &[Point]) -> u64 {
    HANDLING * 2 + route.len().saturating_sub(1) as u64 * TICKS_PER_TILE
}

fn bay_approach(due: u64) -> u64 {
    due.saturating_sub(HANDLING + BAY_CLEARANCE)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CartReturn {
    pub(super) origin: Point,
    customer: Point,
    departed: u64,
    unloaded: u64,
    pub(super) home: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alternate_receiver: Option<Point>,
}
impl CartReturn {
    pub(super) fn new(s: &Shipment, unloaded: u64, route: &[Point], primary: Point) -> Self {
        Self {
            origin: s.origin,
            customer: s.customer,
            departed: s.departed,
            unloaded,
            home: unloaded.saturating_add((route.len() - 1) as u64 * TICKS_PER_TILE),
            alternate_receiver: (s.receiver.point != primary).then_some(s.receiver.point),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorksFreightCart {
    pub origin: Point,
    pub receiver: Point,
    pub departed: u64,
    pub position: [f32; 2],
    pub direction: [i32; 2],
    pub quantity: u16,
    pub porter_id: u64,
    pub porter_name: String,
    pub walking: bool,
    pub walk_phase: f32,
    /// A loaded cart is in final approach or waiting to unload at a fitted bay.
    pub at_receiving: bool,
    /// Canonical door anchor for the loading bay this cart serves, if fitted.
    pub bay: Option<Point>,
}

impl Sandbox {
    fn freight_bay_anchor(
        &self,
        origin: Point,
        customer: Point,
        receiver: Option<Point>,
    ) -> Option<Point> {
        let (_, lane) = self.local_freight_route(origin, customer, receiver)?;
        lane.bay.map(|bay| bay.anchor)
    }

    pub(super) fn open_approaching_loading_bays(&mut self, first: u64, clock: u64) {
        // Outdoors can advance past the entire approach in one batch. A
        // stalled order stays in the ledger but no longer crosses the bay.
        let anchors: Vec<_> = self
            .stock
            .freight
            .iter()
            .filter(|s| first <= s.due && bay_approach(s.due) <= clock)
            .filter_map(|s| self.freight_bay_anchor(s.origin, s.customer, Some(s.receiver.point)))
            .collect();
        self.opened_doors.extend(anchors);
    }

    /// Protect the signed threshold during the loaded approach, unloading and
    /// the empty cart's departure from the bay.
    pub(crate) fn loading_bay_freight_busy(&self, anchor: Point) -> bool {
        let now = self.inhabitant_tick();
        self.stock.freight.iter().any(|s| {
            (bay_approach(s.due)..s.due).contains(&now)
                && self.freight_bay_anchor(s.origin, s.customer, Some(s.receiver.point))
                    == Some(anchor)
        }) || self.stock.returning.iter().any(|r| {
            (r.unloaded..r.unloaded.saturating_add(BAY_CLEARANCE)).contains(&now)
                && self.freight_bay_anchor(r.origin, r.customer, r.alternate_receiver)
                    == Some(anchor)
        })
    }

    pub(super) fn porter_busy(&self, origin: Point) -> bool {
        self.stock.returning.iter().any(|r| r.origin == origin)
            || self
                .stock
                .freight
                .iter()
                .any(|s| s.origin == origin && self.local_address(s.origin, s.customer).is_some())
    }
    pub(super) fn valid_yard_shifts(&self, stock: &Stock, now: u64) -> bool {
        let mut active = std::collections::BTreeSet::new();
        for s in &stock.freight {
            if self.local_address(s.origin, s.customer).is_some() && !active.insert(s.origin) {
                return false;
            }
        }
        stock.returning.iter().all(|r| {
            let Some((a, lane)) =
                self.local_freight_route(r.origin, r.customer, r.alternate_receiver)
            else {
                return false;
            };
            let duration = local_duration(lane.route);
            active.insert(r.origin)
                && r.alternate_receiver != Some(a.tenant.receiving_rack())
                && a.tenant.kind != worldgen::regional::WorksTenantKind::Office
                && stock
                    .delivered
                    .get(&ItemKind::Board)
                    .copied()
                    .unwrap_or_default()
                    >= 2
                && r.departed.saturating_add(duration) <= r.unloaded
                && r.unloaded <= now
                && now < r.home
                && r.home == r.unloaded.saturating_add(duration - HANDLING * 2)
        })
    }
    pub fn works_freight_carts(&self) -> Vec<WorksFreightCart> {
        let outbound = self.stock.freight.iter().map(|s| {
            (
                s.origin,
                s.customer,
                s.departed,
                s.departed.saturating_add(HANDLING),
                s.quantity,
                Some(s.receiver.point),
            )
        });
        let empty = self.stock.returning.iter().map(|r| {
            (
                r.origin,
                r.customer,
                r.departed,
                r.unloaded,
                0,
                r.alternate_receiver,
            )
        });
        outbound
            .chain(empty)
            .filter_map(|(origin, receiver, departed, starts, quantity, rack)| {
                let (_, lane) = self.local_freight_route(origin, receiver, rack)?;
                let route = lane.route;
                let last = route.len().checked_sub(2)?;
                let now = self.inhabitant_tick();
                let elapsed = if now < starts {
                    0.
                } else {
                    now.saturating_sub(starts) as f32 + self.tick_fraction()
                };
                let mut phase = (elapsed / TICKS_PER_TILE as f32).min((last + 1) as f32);
                let mut walking = now >= starts && phase < (last + 1) as f32;
                let mut at_receiving = false;
                let bay = lane.bay.map(|bay| bay.anchor);
                if bay.is_some() {
                    let due = departed.saturating_add(local_duration(route));
                    at_receiving = quantity > 0 && now >= bay_approach(due);
                    if quantity > 0 && now >= due {
                        // A full rack leaves the loaded cart on the apron,
                        // clear of the threshold until there is room again.
                        phase = last as f32;
                        walking = false;
                    } else if quantity == 0 && starts > due && phase < 1. {
                        // A delayed unload starts the empty return at the same
                        // apron square, retaining the existing cart schedule.
                        phase = 1.;
                        walking = false;
                    }
                }
                let index = (phase as usize).min(last);
                let t = phase - index as f32;
                let (a, b) = if quantity == 0 {
                    (route[last + 1 - index], route[last - index])
                } else {
                    (route[index], route[index + 1])
                };
                let direction = [b.x - a.x, b.y - a.y];
                let (porter_id, porter_name) = crate::inhabitants::yard_porter(self.seed(), origin);
                Some(WorksFreightCart {
                    origin,
                    receiver,
                    departed,
                    quantity,
                    direction,
                    porter_id,
                    porter_name,
                    walking,
                    at_receiving,
                    bay,
                    walk_phase: if walking { (phase * 0.72).fract() } else { 0. },
                    position: [
                        a.x as f32 + direction[0] as f32 * t,
                        a.y as f32 + direction[1] as f32 * t,
                    ],
                })
            })
            .collect()
    }
}
