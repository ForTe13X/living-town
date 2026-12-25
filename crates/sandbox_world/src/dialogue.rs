//! `P5.7` Structured player <-> NPC interaction API (`InteractionMenu`, `DialogueOffer`,
//! `Buy/Sell`, `Converse/Rumors`, `Blackboard Contract` incl. remote relay repair,
//! and `First Aid / Stretcher Rescue` to hospital bed).

#![warn(clippy::unwrap_used)]

use crate::Sandbox;
use crate::agents::{AgentId, FLAG_ALIVE};
use crate::ai::blackboard::{BlackboardJobKind, JobTicket, TicketStatus};
use crate::economy::SupplySkuFamily;
use crate::economy::accounts::AccountId;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::names::format_name;
use crate::needs::{ConditionFlags, NeedsPacked};
use crate::ownership::OwnershipZone;
use crate::relations::RoleBond;
use crate::stock::ItemKind;
use serde::{Deserialize, Serialize};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TradeQuote {
    pub item: ItemKind,
    pub label: &'static str,
    pub buy_price_cents: i64,
    pub sell_price_cents: i64,
    pub stock_qty: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ContractOffer {
    pub ticket_id: u64,
    pub kind: BlackboardJobKind,
    pub title: &'static str,
    pub site: Point,
    pub target: StoreyPosition,
    pub reward_cents: i64,
    pub accepted_by_player: bool,
    pub completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RescueOffer {
    pub patient: AgentId,
    pub injured: bool,
    pub has_bandage: bool,
    pub stretcher_site: Option<Point>,
    pub hospital_bed: Option<StoreyPosition>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum DialogueOffer {
    BuySell(Vec<TradeQuote>),
    ConverseRumors {
        relationship_score: i16,
        familiarity: u8,
        trust: i8,
        affection: i8,
        player_reputation: i16,
    },
    BlackboardContract(ContractOffer),
    FirstAidRescue(RescueOffer),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InteractionMenu {
    pub npc: AgentId,
    pub npc_name: String,
    pub npc_stable_id: u64,
    pub role: &'static str,
    pub position: StoreyPosition,
    pub ownership: OwnershipZone,
    pub offers: Vec<DialogueOffer>,
    pub player_cents: i64,
    pub npc_cents: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogueAction {
    BuyItem { item: ItemKind, qty: u16 },
    SellItem { item: ItemKind, qty: u16 },
    Converse,
    AskRumors,
    AcceptContract { ticket_id: u64 },
    CompleteContract { ticket_id: u64 },
    ApplyFirstAid,
    EscortToHospitalBed { hospital: Point },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueOutcome {
    pub accepted: bool,
    pub summary: String,
    pub cents_delta: i64,
    pub reputation_delta: i16,
    pub rumors: Vec<String>,
    pub contract_status: Option<TicketStatus>,
}

pub const fn contract_title(kind: BlackboardJobKind) -> &'static str {
    match kind {
        BlackboardJobKind::RepairRelay => "Remote Relay Repair Contract",
        BlackboardJobKind::DeliverMail => "Postal Delivery Contract",
        BlackboardJobKind::RestockShelf => "Shelf Restock Shift",
        BlackboardJobKind::UnloadVan => "Freight Unloading Contract",
        BlackboardJobKind::EmptyLitterBin => "Sanitation Collection Contract",
        BlackboardJobKind::TreatPatient => "Medical Assistance Contract",
        BlackboardJobKind::KilnFire => "Kiln Firing Contract",
        BlackboardJobKind::ChangeLinen => "Linen Service Contract",
        BlackboardJobKind::RunLaundry => "Laundry Processing Contract",
    }
}

pub const fn contract_reward_cents(kind: BlackboardJobKind) -> i64 {
    match kind {
        BlackboardJobKind::RepairRelay => 5_000,
        BlackboardJobKind::TreatPatient => 3_500,
        BlackboardJobKind::UnloadVan => 2_400,
        BlackboardJobKind::DeliverMail => 1_800,
        BlackboardJobKind::KilnFire => 1_600,
        BlackboardJobKind::RestockShelf => 1_200,
        BlackboardJobKind::ChangeLinen | BlackboardJobKind::RunLaundry => 1_000,
        BlackboardJobKind::EmptyLitterBin => 900,
    }
}

impl Sandbox {
    /// One tellable memory before either speaker learns anything from the
    /// other. The menu and the answer ask the same question. Earlier ring
    /// entries win exact ties, as in the ordinary two-way gossip exchange.
    pub(crate) fn shop_news(&self, speaker: AgentId) -> Option<crate::memory::EpisodicMemory> {
        let active = self.active_protagonist_id();
        let heard = self.agent_memory_ring(active);
        let now = self.inhabitant_tick();
        self.agent_memories(speaker)
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.shareable() && heard.is_none_or(|ring| ring.can_learn(m.retold(now)))
            })
            .max_by_key(|(index, m)| (m.salience, m.tick, std::cmp::Reverse(*index)))
            .map(|(_, m)| *m)
    }

    pub fn player_needs(&self) -> NeedsPacked {
        self.agent_needs(self.active_protagonist_id())
    }

    pub fn player_conditions(&self) -> ConditionFlags {
        self.agent_conditions(self.active_protagonist_id())
    }

    pub fn player_routine_summary(&self) -> Option<String> {
        let state = self.agent_routine(self.active_protagonist_id())?;
        let atomic = state
            .active_atomic
            .as_ref()
            .map(|a| format!("{:?} ({}t)", a.kind, a.remaining_ticks))
            .unwrap_or_else(|| "Idle".to_string());
        Some(format!("{} | Media: {:?}", atomic, state.media.channel))
    }

    /// Return alive autonomous NPCs within `radius_m` of the active protagonist for HUD interaction menu.
    pub fn nearby_interactable_npcs(&self, radius_m: i32) -> Vec<(AgentId, String, Point)> {
        let p = self.player();
        let lvl = self.player_level();
        let active = self.active_protagonist_id();
        let r = radius_m.max(1);
        let mut out = Vec::new();
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            let id = AgentId(idx as u32);
            if id == active || (k.flags & FLAG_ALIVE) == 0 || k.level != lvl {
                continue;
            }
            if k.pos_x.abs_diff(p.x) + k.pos_y.abs_diff(p.y) <= r as u32 {
                let name = self
                    .agents
                    .ui_name(id)
                    .unwrap_or_else(|| format!("Citizen #{}", idx));
                out.push((id, name, Point::new(k.pos_x, k.pos_y)));
            }
        }
        out.sort_by_key(|(id, _, pt)| (pt.x.abs_diff(p.x) + pt.y.abs_diff(p.y), id.0));
        out
    }

    pub(crate) fn npc_account(&self, npc: AgentId) -> AccountId {
        if let Some(&h_idx) = self.households.agent_to_household.get(&npc)
            && let Some(h) = self.households.households.get(h_idx)
        {
            return AccountId::Household(h.id);
        }
        let pos = self.agent_position(npc).point;
        AccountId::Business(self.worldgen().building_id_at(pos).unwrap_or(pos))
    }

    fn npc_site(&self, npc: AgentId) -> Point {
        let pos = self.agent_position(npc).point;
        self.worldgen().building_id_at(pos).unwrap_or(pos)
    }

    fn open_contracts_near(&self, site: Point) -> Vec<JobTicket> {
        let active = self.active_protagonist_id();
        let mut list = Vec::new();
        // Inspect recent blackboard tickets by sequential scan up to active range.
        let mut id = 1u64;
        let mut misses = 0u32;
        while misses < 64 && id <= 4_096 {
            if let Some(t) = self.ai_state.blackboard.get(id) {
                misses = 0;
                if (t.site == site
                    || t.district == self.district_anchor_at(site)
                    || t.kind == BlackboardJobKind::RepairRelay)
                    && (t.status == TicketStatus::Open
                        || t.status == TicketStatus::Claimed(active)
                        || t.status == TicketStatus::InProgress(active))
                {
                    list.push(*t);
                }
            } else {
                misses += 1;
            }
            id += 1;
        }
        list
    }

    /// Build the structured `InteractionMenu` for `npc` (`Buy/Sell`, `Converse/Rumors`,
    /// `BlackboardContract`, `FirstAidRescue`).
    pub fn interaction_menu_for(&self, npc: AgentId) -> Option<InteractionMenu> {
        let active = self.active_protagonist_id();
        if npc == active || !self.agents.is_alive(npc) {
            return None;
        }
        let warm = self.agents.get_warm(npc)?;
        let pos = self.agent_position(npc);
        let site = self.npc_site(npc);
        let npc_name = format_name(warm.stable_id);
        let ownership = self.ownership_at(pos);

        let mut offers = Vec::new();

        // 1. Trade quotes from NPC's bag + site stock
        let mut quotes = Vec::new();
        for stack in self.agents.bag_of(npc) {
            let buy = self.economy.prices.price_cents(site, stack.item);
            let sell = (buy * 70 / 100).max(1);
            quotes.push(TradeQuote {
                item: stack.item,
                label: stack.item.label(),
                buy_price_cents: buy,
                sell_price_cents: sell,
                stock_qty: stack.quantity,
            });
        }
        if let Some(site_map) = self.economy.spoilage.site_stocks.get(&site) {
            for (&item, &qty) in site_map {
                if qty == 0 || quotes.iter().any(|q| q.item == item) {
                    continue;
                }
                let buy = self.economy.prices.price_cents(site, item);
                let sell = (buy * 70 / 100).max(1);
                quotes.push(TradeQuote {
                    item,
                    label: item.label(),
                    buy_price_cents: buy,
                    sell_price_cents: sell,
                    stock_qty: qty,
                });
            }
        }
        // Surface real retail fixture shelf inventory when speaking to staff inside an active Shop.
        if self
            .active_building_plan()
            .is_some_and(|p| p.kind == worldgen::BuildingKind::Shop)
        {
            let mut shelf_totals = std::collections::BTreeMap::<ItemKind, u16>::new();
            for bin in self.active_stock() {
                for stack in bin.stacks {
                    if stack.quantity > 0 && !stack.item.individually_tracked() {
                        let e = shelf_totals.entry(stack.item).or_default();
                        *e = e.saturating_add(stack.quantity);
                    }
                }
            }
            let mut sorted_shelf: Vec<(ItemKind, u16)> = shelf_totals.into_iter().collect();
            sorted_shelf
                .sort_by_key(|&(item, _)| (SupplySkuFamily::from_item_kind(item), item.label()));
            for (item, qty) in sorted_shelf {
                if quotes.len() >= 16 {
                    break;
                }
                if qty == 0 || quotes.iter().any(|q| q.item == item) {
                    continue;
                }
                let buy = self.economy.prices.price_cents(site, item);
                let sell = (buy * 70 / 100).max(1);
                quotes.push(TradeQuote {
                    item,
                    label: item.label(),
                    buy_price_cents: buy,
                    sell_price_cents: sell,
                    stock_qty: qty,
                });
            }
        }
        if !quotes.is_empty() {
            offers.push(DialogueOffer::BuySell(quotes));
        }

        // 2. Converse / Rumors offer
        let player_stable = self.agents.get_warm(active).map_or(0, |w| w.stable_id);
        let rel = self
            .social
            .relations
            .get(&warm.stable_id)
            .and_then(|r| r.get(player_stable));
        let district = self.district_anchor_at(pos.point);
        let rep = self
            .social
            .player_reputation
            .score_for_npc(warm.stable_id, Some(district));
        offers.push(DialogueOffer::ConverseRumors {
            relationship_score: rel.map_or(0, |e| e.relationship_score()),
            familiarity: rel.map_or(0, |e| e.familiarity),
            trust: rel.map_or(0, |e| e.trust),
            affection: rel.map_or(0, |e| e.affection),
            player_reputation: rep,
        });

        // 3. Open or player-accepted Blackboard Contracts (including Remote Relay Repair)
        for t in self.open_contracts_near(site) {
            offers.push(DialogueOffer::BlackboardContract(ContractOffer {
                ticket_id: t.id,
                kind: t.kind,
                title: contract_title(t.kind),
                site: t.site,
                target: t.target,
                reward_cents: contract_reward_cents(t.kind),
                accepted_by_player: t.status == TicketStatus::Claimed(active)
                    || t.status == TicketStatus::InProgress(active),
                completed: t.status == TicketStatus::Completed,
            }));
        }

        // 4. First Aid / Stretcher Rescue if NPC is injured or ill
        let needs = self.agents.needs_of(npc);
        let conds = self.agents.conditions_of(npc);
        let injured = conds.any_medical() || needs.health < 75;
        if injured {
            let has_bandage = self.protagonist_item_count(ItemKind::Bandage) > 0;
            offers.push(DialogueOffer::FirstAidRescue(RescueOffer {
                patient: npc,
                injured,
                has_bandage,
                stretcher_site: self.held_stretcher(),
                hospital_bed: Some(StoreyPosition {
                    point: site,
                    level: 0,
                }),
            }));
        }

        let npc_acc = self.npc_account(npc);
        Some(InteractionMenu {
            npc,
            npc_name,
            npc_stable_id: warm.stable_id,
            role: if injured {
                "Injured Citizen"
            } else {
                self.resident_occupation_by_stable_id(warm.stable_id)
                    .unwrap_or("Local Resident")
            },
            position: pos,
            ownership,
            offers,
            player_cents: self.player_cents(),
            npc_cents: self.economy.accounts.balance(npc_acc),
        })
    }

    /// Execute a structured `DialogueAction` between the active protagonist and `npc`.
    pub fn execute_dialogue_action(
        &mut self,
        npc: AgentId,
        action: DialogueAction,
    ) -> DialogueOutcome {
        self.ensure_player_agent();
        let active = self.active_protagonist_id();
        let player_acc = self.protagonist_account_id();
        if npc == active || !self.agents.is_alive(npc) {
            return DialogueOutcome {
                accepted: false,
                summary: "No valid citizen nearby.".into(),
                cents_delta: 0,
                reputation_delta: 0,
                rumors: Vec::new(),
                contract_status: None,
            };
        }
        let npc_pos = self.agent_position(npc);
        let site = self.npc_site(npc);
        let district = self.district_anchor_at(npc_pos.point);
        let npc_stable = self
            .agents
            .get_warm(npc)
            .map_or(u64::from(npc.0), |w| w.stable_id);
        let player_stable = self.agents.get_warm(active).map_or(0, |w| w.stable_id);
        let tick = self.inhabitant_tick();
        use crate::inhabitants::bonds::SocialAction;
        let request = match action {
            DialogueAction::Converse => Some(SocialAction::Chat),
            DialogueAction::AskRumors => Some(SocialAction::News),
            _ => None,
        }
        .filter(|_| {
            self.active_building_kind() == Some(worldgen::BuildingKind::Shop)
                && self
                    .observed_site_positions()
                    .any(|(id, _)| id == npc_stable)
        });
        let shop_chat = request.is_some();
        if request.is_some_and(|intent| !self.can_chat_in_shop(npc_stable, intent)) {
            return DialogueOutcome {
                accepted: false,
                summary: "They aren't available to talk.".into(),
                cents_delta: 0,
                reputation_delta: 0,
                rumors: Vec::new(),
                contract_status: None,
            };
        }
        let player_pt = self.player();
        self.face_resident_by_stable_id(npc_stable, player_pt, 10);
        let dx_p = npc_pos.point.x - player_pt.x;
        let dy_p = npc_pos.point.y - player_pt.y;
        if (dx_p != 0 || dy_p != 0)
            && let Some(pk) = self.agents.get_kinematic_mut(active)
        {
            pk.facing = if dx_p.abs() >= dy_p.abs() {
                if dx_p > 0 { 1 } else { 3 }
            } else if dy_p > 0 {
                2
            } else {
                0
            };
        }

        match action {
            DialogueAction::BuyItem { item, qty } => {
                if qty == 0 {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Quantity must be positive.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let unit_price = self.economy.prices.price_cents(site, item);
                let total_cost = unit_price * i64::from(qty);
                let bag_avail = self
                    .agents
                    .bag_of(npc)
                    .iter()
                    .find(|s| s.item == item)
                    .map_or(0, |s| s.quantity);
                let site_avail = self.economy.spoilage.site_qty(site, item);
                let active_shop_id = self
                    .active_building_plan()
                    .filter(|p| p.kind == worldgen::BuildingKind::Shop)
                    .map(|p| p.id);
                let shelf_avail: u16 = if active_shop_id.is_some() && !item.individually_tracked() {
                    self.active_stock()
                        .into_iter()
                        .flat_map(|b| b.stacks)
                        .filter(|s| s.item == item)
                        .fold(0u16, |acc, s| acc.saturating_add(s.quantity))
                } else {
                    0
                };
                if bag_avail < qty && site_avail < qty && shelf_avail < qty {
                    return DialogueOutcome {
                        accepted: false,
                        summary: format!("{} is out of stock.", item.label()),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let seller_acc = self.npc_account(npc);
                if self
                    .economy
                    .accounts
                    .transfer(player_acc, seller_acc, total_cost)
                    .is_err()
                {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Insufficient cents to purchase.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                if bag_avail >= qty {
                    let taken = self.agents.remove_bag_item(npc, item, qty);
                    let _ = self.add_agent_bag_item(active, item, taken);
                } else if site_avail >= qty {
                    let consumed = self.economy.spoilage.consume_from_site(site, item, qty);
                    let _ = self.add_agent_bag_item(active, item, consumed);
                } else if let Some(shop_id) = active_shop_id {
                    // Deduct real shelf stock and place the purchased item directly into the player's carry pocket
                    // so `inventory()` and held shopping bags reflect the paid purchase without double-counting.
                    let mut remaining = qty;
                    let bins = self.active_stock();
                    for bin in bins {
                        if remaining == 0 {
                            break;
                        }
                        let on_bin = bin
                            .stacks
                            .iter()
                            .find(|s| s.item == item)
                            .map_or(0, |s| s.quantity);
                        let take = on_bin.min(remaining);
                        if take > 0 {
                            let delta = -(take.min(i16::MAX as u16) as i16);
                            self.stock.change((shop_id, bin.at), item, delta);
                            remaining -= take;
                        }
                    }
                    let bought = qty - remaining;
                    if bought > 0 {
                        let slot = self.stock.pocket.entry(item).or_default();
                        *slot = slot.saturating_add(bought);
                        self.stock.revision = self.stock.revision.wrapping_add(1);
                    }
                }
                self.sync_player_to_agent();
                self.push_interaction_fx(SkuInteractionEvent::for_item(
                    tick,
                    active,
                    Some(npc),
                    npc_pos,
                    InteractionVerb::Purchase,
                    item,
                    -SkuInteractionEvent::clamp_cents(total_cost),
                ));
                self.social.record_pair(
                    player_stable,
                    npc_stable,
                    tick,
                    RoleBond::MerchantCustomer,
                    4,
                    2,
                    2,
                );
                DialogueOutcome {
                    accepted: true,
                    summary: format!("Bought {}x {} for {} cents.", qty, item.label(), total_cost),
                    cents_delta: -total_cost,
                    reputation_delta: 1,
                    rumors: Vec::new(),
                    contract_status: None,
                }
            }
            DialogueAction::SellItem { item, qty } => {
                if qty == 0 {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Quantity must be positive.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let player_bag: u16 = self
                    .agents
                    .bag_of(active)
                    .iter()
                    .find(|s| s.item == item)
                    .map_or(0, |s| s.quantity);
                let player_pocket: u16 = if item.individually_tracked() {
                    0
                } else {
                    self.stock.pocket.get(&item).copied().unwrap_or(0)
                };
                if player_bag.saturating_add(player_pocket) < qty {
                    return DialogueOutcome {
                        accepted: false,
                        summary: format!("You do not carry enough {}.", item.label()),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let unit_price = (self.economy.prices.price_cents(site, item) * 70 / 100).max(1);
                let total_payout = unit_price * i64::from(qty);
                let buyer_acc = self.npc_account(npc);
                if self
                    .economy
                    .accounts
                    .transfer(buyer_acc, player_acc, total_payout)
                    .is_err()
                {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Merchant lacks funds to buy that.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let _ = self.remove_agent_bag_item(active, item, qty);
                self.agents.add_bag_item(npc, item, qty);
                self.sync_player_to_agent();
                self.push_interaction_fx(SkuInteractionEvent::for_item(
                    tick,
                    active,
                    Some(npc),
                    npc_pos,
                    InteractionVerb::Sell,
                    item,
                    SkuInteractionEvent::clamp_cents(total_payout),
                ));
                DialogueOutcome {
                    accepted: true,
                    summary: format!("Sold {}x {} for {} cents.", qty, item.label(), total_payout),
                    cents_delta: total_payout,
                    reputation_delta: 1,
                    rumors: Vec::new(),
                    contract_status: None,
                }
            }
            DialogueAction::Converse | DialogueAction::AskRumors => {
                // Chat and news are parts of one exchange. Reopening the
                // card or reloading must not repeatedly mint social credit.
                // Use the saved edge and the same window as an invitation.
                let credit = !shop_chat
                    || self
                        .social
                        .relations
                        .get(&npc_stable)
                        .and_then(|m| m.get(player_stable))
                        .is_none_or(|edge| {
                            tick.saturating_sub(edge.last_tick)
                                >= crate::inhabitants::CONVERSATION_TICKS
                        });
                if credit {
                    self.agents.record_relation(npc, player_stable, tick, false);
                    self.agents.record_relation(active, npc_stable, tick, false);
                    self.social.record_pair(
                        player_stable,
                        npc_stable,
                        tick,
                        RoleBond::Acquaintance,
                        6,
                        3,
                        4,
                    );
                    self.social
                        .player_reputation
                        .adjust_npc(npc_stable, district, 2);
                }
                let rumors: Vec<String> = if shop_chat {
                    // An ordinary chat leaves any lead for the separate News
                    // question. Pass on just the event the player hears.
                    if matches!(action, DialogueAction::AskRumors)
                        && let Some(m) = self.shop_news(npc)
                    {
                        self.record_agent_memory(active, m.retold(tick));
                        let point = m.place.point;
                        let near = point
                            .x
                            .abs_diff(npc_pos.point.x)
                            .saturating_add(point.y.abs_diff(npc_pos.point.y))
                            <= 16;
                        let subject = if m.gossip_hops == 0 { "I" } else { "Someone" };
                        let where_ = if near { "nearby" } else { "some way off" };
                        vec![format!("{subject} {} {where_}.", m.kind.label())]
                    } else {
                        Vec::new()
                    }
                } else {
                    self.gossip_between(npc, active);
                    self.agent_memories(npc)
                        .iter()
                        .map(|m| {
                            format!(
                                "I {} near ({}, {}).",
                                m.kind.label(),
                                m.place.point.x,
                                m.place.point.y
                            )
                        })
                        .collect()
                };
                DialogueOutcome {
                    accepted: true,
                    summary: if shop_chat
                        && matches!(action, DialogueAction::AskRumors)
                        && rumors.is_empty()
                    {
                        "Nothing new that I've heard.".to_owned()
                    } else if rumors.is_empty() {
                        format!(
                            "{} chatted pleasantly about the neighborhood.",
                            format_name(npc_stable)
                        )
                    } else {
                        rumors[0].clone()
                    },
                    cents_delta: 0,
                    reputation_delta: if credit { 2 } else { 0 },
                    rumors,
                    contract_status: None,
                }
            }
            DialogueAction::AcceptContract { ticket_id } => {
                let Some(ticket) = self.ai_state.blackboard.get(ticket_id).copied() else {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Contract ticket not found.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                };
                if ticket.status != TicketStatus::Open {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Contract is no longer open.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: Some(ticket.status),
                    };
                }
                let ok = self.ai_state.blackboard.mark_in_progress(ticket_id, active);
                DialogueOutcome {
                    accepted: ok,
                    summary: format!("Accepted: {}", contract_title(ticket.kind)),
                    cents_delta: 0,
                    reputation_delta: 0,
                    rumors: Vec::new(),
                    contract_status: Some(TicketStatus::InProgress(active)),
                }
            }
            DialogueAction::CompleteContract { ticket_id } => {
                let Some(ticket) = self.ai_state.blackboard.get(ticket_id).copied() else {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Contract ticket not found.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                };
                if ticket.kind == BlackboardJobKind::RepairRelay && !self.relay_active() {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Remote relay is not active yet.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: Some(ticket.status),
                    };
                }
                if !self.ai_state.blackboard.complete_ticket(ticket_id, active) {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "You must accept this contract first.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: Some(ticket.status),
                    };
                }
                let reward = contract_reward_cents(ticket.kind);
                if self.economy.accounts.balance(AccountId::Municipality) < reward {
                    self.economy
                        .accounts
                        .seed_account(AccountId::Municipality, reward);
                }
                let _ = self
                    .economy
                    .accounts
                    .transfer(AccountId::Municipality, player_acc, reward);
                self.social
                    .player_reputation
                    .adjust_npc(npc_stable, district, 15);
                DialogueOutcome {
                    accepted: true,
                    summary: format!(
                        "Completed {} (+{} cents).",
                        contract_title(ticket.kind),
                        reward
                    ),
                    cents_delta: reward,
                    reputation_delta: 15,
                    rumors: Vec::new(),
                    contract_status: Some(TicketStatus::Completed),
                }
            }
            DialogueAction::ApplyFirstAid => {
                let mut needs = self.agents.needs_of(npc);
                let mut conds = self.agents.conditions_of(npc);
                if !conds.any_medical() && needs.health >= 90 {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Citizen does not require first aid.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let used_bandage = self.remove_agent_bag_item(active, ItemKind::Bandage, 1) > 0;
                let heal = if used_bandage { 40 } else { 20 };
                needs.health = needs.health.saturating_add(heal).min(100);
                needs.stress = needs.stress.saturating_sub(15);
                conds.set(ConditionFlags::CUT, false);
                if used_bandage {
                    conds.set(ConditionFlags::SPRAIN, false);
                }
                self.agents.set_needs(npc, needs);
                self.agents.set_conditions(npc, conds);
                self.push_interaction_fx(SkuInteractionEvent::for_item(
                    tick,
                    active,
                    Some(npc),
                    npc_pos,
                    InteractionVerb::Treat,
                    ItemKind::Bandage,
                    0,
                ));
                self.social
                    .player_reputation
                    .adjust_npc(npc_stable, district, 12);
                self.social.record_pair(
                    player_stable,
                    npc_stable,
                    tick,
                    RoleBond::ClinicianPatient,
                    12,
                    15,
                    15,
                );
                DialogueOutcome {
                    accepted: true,
                    summary: if used_bandage {
                        "Applied bandage and stabilized injury.".into()
                    } else {
                        "Provided emergency first aid.".into()
                    },
                    cents_delta: 0,
                    reputation_delta: 12,
                    rumors: Vec::new(),
                    contract_status: None,
                }
            }
            DialogueAction::EscortToHospitalBed { hospital } => {
                let bed = StoreyPosition {
                    point: hospital,
                    level: 0,
                };
                if !self.economy.production.admit_patient(
                    npc,
                    hospital,
                    bed,
                    tick,
                    &mut self.agents,
                ) {
                    return DialogueOutcome {
                        accepted: false,
                        summary: "Unable to admit patient.".into(),
                        cents_delta: 0,
                        reputation_delta: 0,
                        rumors: Vec::new(),
                        contract_status: None,
                    };
                }
                let stipend = 2_500i64;
                if self.economy.accounts.balance(AccountId::Municipality) < stipend {
                    self.economy
                        .accounts
                        .seed_account(AccountId::Municipality, stipend);
                }
                let _ =
                    self.economy
                        .accounts
                        .transfer(AccountId::Municipality, player_acc, stipend);
                self.social
                    .player_reputation
                    .adjust_npc(npc_stable, district, 20);
                DialogueOutcome {
                    accepted: true,
                    summary: format!(
                        "Rescued citizen to hospital bed at ({}, {}).",
                        hospital.x, hospital.y
                    ),
                    cents_delta: stipend,
                    reputation_delta: 20,
                    rumors: Vec::new(),
                    contract_status: None,
                }
            }
        }
    }
}
