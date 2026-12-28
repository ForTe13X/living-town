//! Conversations with a clerk can lead to two distinct transactions.
//! A personal trade transfers a carried item between two owners. A store
//! order revalidates the selected fixture and uses its normal handoff.
use super::*;

pub const TRADE_RADIUS_M: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterOrder {
    pub site: Point,
    pub at: StoreyPosition,
    pub item: ItemKind,
    pub price_cents: i64,
}

impl DialogueOutcome {
    fn trade(accepted: bool, summary: impl Into<String>, cents_delta: i64) -> Self {
        Self {
            accepted,
            summary: summary.into(),
            cents_delta,
            reputation_delta: i16::from(accepted),
            rumors: Vec::new(),
            contract_status: None,
        }
    }
}

impl Sandbox {
    fn within_handoff_range(&self, npc: AgentId) -> bool {
        let at = self.agent_position(npc);
        if self.player_level() != at.level {
            return false;
        }
        // Earlier regional scenarios use a remote actor as the account
        // for an entire produce stand.
        if self.generation_version() < worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION {
            return true;
        }
        let start = self.player();
        if start == at.point {
            return true;
        }
        let distance = |p: Point| p.x.abs_diff(at.point.x) + p.y.abs_diff(at.point.y);
        let limit = TRADE_RADIUS_M as u32;
        if distance(start) > limit {
            return false;
        }
        let mut queue: smallvec::SmallVec<[(Point, u32); 16]> = smallvec::smallvec![(start, limit)];
        let mut cursor = 0;
        while cursor < queue.len() {
            let (p, remaining) = queue[cursor];
            cursor += 1;
            for &(dx, dy, _) in &crate::nav::DIRS {
                let to = Point::new(p.x + dx, p.y + dy);
                if distance(to) >= remaining
                    || queue.iter().any(|&(q, _)| q == to)
                    || !self.terrain_step_between(p, to)
                {
                    continue;
                }
                if to == at.point {
                    return true;
                }
                queue.push((to, remaining - 1));
            }
        }
        false
    }

    fn counter_order(&self, npc: AgentId) -> Option<(CounterOrder, crate::PlayerUsableFixture)> {
        let (offer, item) = self.selected_retail_order()?;
        if self.nearest_on_duty_staff_at(offer.building, self.active_protagonist_id()) != Some(npc)
        {
            return None;
        }
        Some((
            CounterOrder {
                site: offer.building,
                at: offer.at,
                item,
                price_cents: offer.cost_cents,
            },
            offer,
        ))
    }

    pub(super) fn trade_offers(&self, npc: AgentId, site: Point, offers: &mut Vec<DialogueOffer>) {
        if !self.within_handoff_range(npc) {
            return;
        }
        if let Some((order, _)) = self.counter_order(npc) {
            offers.push(DialogueOffer::CounterOrder(order));
        }
        let quotes: Vec<_> = self
            .agents
            .bag_of(npc)
            .iter()
            .filter(|s| s.quantity > 0)
            .map(|stack| {
                let buy = self.economy.prices.price_cents(site, stack.item);
                TradeQuote {
                    item: stack.item,
                    label: stack.item.label(),
                    buy_price_cents: buy,
                    sell_price_cents: (buy * 70 / 100).max(1),
                    stock_qty: stack.quantity,
                }
            })
            .collect();
        if !quotes.is_empty() {
            offers.push(DialogueOffer::BuySell(quotes));
        }
    }

    pub(super) fn retail_handoff(&mut self, npc: AgentId, order: CounterOrder) -> DialogueOutcome {
        let Some((_, fixture)) = self
            .counter_order(npc)
            .filter(|(live, _)| *live == order && self.within_handoff_range(npc))
        else {
            return DialogueOutcome::trade(false, "This order is no longer available.", 0);
        };
        let sale = self.start_player_fixture_action(fixture);
        DialogueOutcome::trade(sale.accepted, sale.summary, -sale.cost_cents)
    }

    pub(super) fn personal_trade(
        &mut self,
        npc: AgentId,
        item: ItemKind,
        qty: u16,
        buying: bool,
    ) -> DialogueOutcome {
        let denied = |s| DialogueOutcome::trade(false, s, 0);
        if qty == 0 {
            return denied("Quantity must be positive.");
        }
        if !self.within_handoff_range(npc) {
            return denied("Move closer to trade.");
        }
        let player = self.active_protagonist_id();
        let personal = self.protagonist_account_id();
        let peer = self.npc_account(npc);
        let price = self.economy.prices.price_cents(self.npc_site(npc), item);
        let (seller, buyer, payer, recipient, unit, verb) = if buying {
            (
                npc,
                player,
                personal,
                peer,
                price,
                InteractionVerb::Purchase,
            )
        } else {
            (
                player,
                npc,
                peer,
                personal,
                (price * 70 / 100).max(1),
                InteractionVerb::Sell,
            )
        };
        let bag = self
            .agents
            .bag_of(seller)
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity);
        let pocket = if !buying && !item.individually_tracked() {
            self.stock.pocket.get(&item).copied().unwrap_or(0)
        } else {
            0
        };
        if bag.saturating_add(pocket) < qty {
            return denied(if buying {
                "They don't carry that many."
            } else {
                "You don't carry that many."
            });
        }
        if self
            .agent_bag_item_count(buyer, item)
            .checked_add(qty)
            .is_none()
        {
            return denied("There is no room for that many.");
        }
        let Some(total) = unit.checked_mul(i64::from(qty)) else {
            return denied("Invalid total.");
        };
        if self
            .economy
            .accounts
            .transfer(payer, recipient, total)
            .is_err()
        {
            return denied(if buying {
                "Insufficient funds."
            } else {
                "They cannot afford that."
            });
        }
        let taken = self.remove_agent_bag_item(seller, item, qty);
        debug_assert_eq!(taken, qty);
        let received = self.add_agent_bag_item(buyer, item, taken);
        debug_assert!(received);
        self.sync_player_to_agent();
        let tick = self.inhabitant_tick();
        let delta = if buying { -total } else { total };
        self.push_interaction_fx(SkuInteractionEvent::for_item(
            tick,
            player,
            Some(npc),
            self.agent_position(npc),
            verb,
            item,
            SkuInteractionEvent::clamp_cents(delta),
        ));
        if buying {
            self.social.record_pair(
                self.economy_agent_id(player),
                self.economy_agent_id(npc),
                tick,
                RoleBond::MerchantCustomer,
                4,
                2,
                2,
            );
        }
        let action = if buying { "Bought" } else { "Sold" };
        DialogueOutcome::trade(
            true,
            format!("{action} {qty}x {} for {total} cents.", item.label()),
            delta,
        )
    }
}
