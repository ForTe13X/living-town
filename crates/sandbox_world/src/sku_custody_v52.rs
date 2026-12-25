//! `Q-013` Conserved 4-Tier Default-Town SKU Custody Engine (`v52` Priority `2a`).
//!
//! Connects `worldgen::DefaultTownSkuAtlas` (`1`-draw `1,248`-archetype `SkuAtlasBatch` interiors
//! across ordinary `shops`, `homes`, and `civic` buildings in all `24` default `v300` towns) to a
//! strict mass- and cent-conserving 4-tier custody ledger:
//! `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry (+ VerifiedPantryConsumption)`.
//!
//! Every transfer, restock, retail purchase, and household pantry consumption event is gated BEFORE
//! state mutation by the formal BFO/DOLCE/UN `A01–A08` ontological verifier
//! ([`crate::axiomatic_ontology::verify_ontological_event`]), guaranteeing:
//! - `0` item creation or destruction leaks (`sum_all_tiers + total_consumed == total_seeded`)
//! - `0` monetary cent leaks (`sum_all_node_cents == total_seeded_cents`)
//! - `0` ungrounded `A01–A08` mutations (underflow, uncolocated purchase, closed venue, future memory)
//! - Direct 1:1 synchronization back into `1`-draw [`SkuAtlasBatch`] GPU shelf instance counts.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use worldgen::{
    ChunkCoord, CustodyTier, DefaultTownInteriorClass, SkuAtlasBatch, SkuDomainCategory,
    SkuShelfInstancePod, TownFourTierCustodyChain,
    regional::RegionalWorld,
    sku_catalog::{ItemSkuId, decode_sku},
};

use crate::{Sandbox, WorldSource};

use crate::axiomatic_ontology::{
    CoicopDivision, OntologicalAxiom, OntologicalEventSnapshot, UnClassificationQuad,
    UpperCategory, verify_ontological_event,
};
use crate::commonsense::{ActionClass, GarmentTraits, ObjectTraits, SpaceTraits};
use crate::ontology::{IcatusDivision, IsicSection};

/// Composite key identifying a physical custody node inside one of the `24` default `v300` towns.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct CustodyNodeKey {
    pub settlement_id: u32,
    pub tier: CustodyTier,
    pub building_id: u64,
}

/// Error returned when a proposed 4-tier SKU custody transition violates conservation or `A01–A08`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CustodyAxiomError {
    ZeroQuantity,
    UnknownTown(u32),
    UnknownCustodyNode(CustodyNodeKey),
    InsufficientSkuStock {
        node: CustodyNodeKey,
        sku: ItemSkuId,
        available: u32,
        requested: u32,
    },
    InsufficientLiquidityCents {
        payer: CustodyNodeKey,
        available_cents: i64,
        required_cents: i64,
    },
    OntologicalViolation(Vec<OntologicalAxiom>),
}

/// Receipt emitted after an `A01–A08`-verified conserved SKU transfer between adjacent tiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CustodyTransferReceipt {
    pub settlement_id: u32,
    pub from_node: CustodyNodeKey,
    pub to_node: CustodyNodeKey,
    pub sku_id: ItemSkuId,
    pub units_transferred: u32,
    pub settled_cents: i64,
    pub day: u16,
    pub axioms_verified: u8,
}

/// Receipt emitted after an `A01–A08`-verified household pantry consumption event.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CustodyConsumptionReceipt {
    pub settlement_id: u32,
    pub pantry_node: CustodyNodeKey,
    pub sku_id: ItemSkuId,
    pub units_consumed: u32,
    pub day: u16,
    pub axioms_verified: u8,
}

/// Daily conservation & ontological audit report across all `24` default `v300` towns.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CustodyCycleAuditReport {
    pub day: u16,
    pub towns_stepped: usize,
    pub farm_to_warehouse_units: u64,
    pub warehouse_to_retail_units: u64,
    pub retail_to_pantry_units: u64,
    pub pantry_consumed_units: u64,
    pub active_farm_units: u64,
    pub active_warehouse_units: u64,
    pub active_retail_units: u64,
    pub active_pantry_units: u64,
    pub cumulative_consumed_units: u64,
    pub total_seeded_units: u64,
    pub unit_conservation_exact: bool,
    pub cent_conservation_exact: bool,
    pub axiom_events_verified: u64,
    pub axiom_leak_count: u64,
}

/// JSON-safe deterministic snapshot of [`FourTierSkuCustodyLedger`] using sorted `Vec` entries
/// so `serde_json` never encounters non-string struct/tuple map keys.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkuCustodySnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chains: Vec<(u32, TownFourTierCustodyChain)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stocks: Vec<((CustodyNodeKey, ItemSkuId), u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub balances_cents: Vec<(CustodyNodeKey, i64)>,
    #[serde(default)]
    pub total_seeded_units: u64,
    #[serde(default)]
    pub total_seeded_cents: i64,
    #[serde(default)]
    pub total_consumed_units: u64,
    #[serde(default)]
    pub axiom_events_verified: u64,
    #[serde(default)]
    pub axiom_violations_rejected: u64,
}

/// Conserved 4-tier `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry` SKU custody ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FourTierSkuCustodyLedger {
    chains: BTreeMap<u32, TownFourTierCustodyChain>,
    stocks: BTreeMap<(CustodyNodeKey, ItemSkuId), u32>,
    balances_cents: BTreeMap<CustodyNodeKey, i64>,
    total_seeded_units: u64,
    total_seeded_cents: i64,
    total_consumed_units: u64,
    pub axiom_events_verified: u64,
    pub axiom_violations_rejected: u64,
}

impl FourTierSkuCustodyLedger {
    /// Seed conserved 4-tier SKU custody across all `24` default `v300` towns directly from
    /// [`RegionalWorld::default_town_sku_atlas`].
    pub fn from_regional_world(world: &RegionalWorld) -> Self {
        let sku_atlas = world.default_town_sku_atlas();
        let mut ledger = Self::default();

        for chain in sku_atlas.custody_chains() {
            let sid = chain.settlement_id;
            ledger.chains.insert(sid, chain.clone());

            let farm_key = CustodyNodeKey {
                settlement_id: sid,
                tier: CustodyTier::Farm,
                building_id: chain.farm_node_id,
            };
            let wh_key = CustodyNodeKey {
                settlement_id: sid,
                tier: CustodyTier::GranaryWarehouse,
                building_id: chain.granary_warehouse_node_id,
            };
            ledger.seed_node_cents(farm_key, 250_000);
            ledger.seed_node_cents(wh_key, 420_000);

            for batch in sku_atlas.sku_batches_for_settlement(sid) {
                let node = CustodyNodeKey {
                    settlement_id: sid,
                    tier: batch.custody_tier,
                    building_id: batch.building_id,
                };
                let start_cents = match batch.interior_class {
                    DefaultTownInteriorClass::RetailShop => 320_000,
                    DefaultTownInteriorClass::ResidentialHome => 180_000,
                    DefaultTownInteriorClass::CivicInterior => 240_000,
                };
                ledger.seed_node_cents(node, start_cents);

                for slot in &batch.slots {
                    let units = u32::from(slot.stocked_units);
                    if units > 0 {
                        ledger.seed_node_sku(node, slot.sku_id, units);
                    }
                    // Upstream farm & granary buffers carry conserved reserve stock for every retail SKU!
                    if batch.interior_class == DefaultTownInteriorClass::RetailShop {
                        ledger.seed_node_sku(farm_key, slot.sku_id, 18);
                        ledger.seed_node_sku(wh_key, slot.sku_id, 24);
                    }
                }
            }
        }
        ledger
    }

    fn seed_node_cents(&mut self, node: CustodyNodeKey, cents: i64) {
        if cents <= 0 || self.balances_cents.contains_key(&node) {
            return;
        }
        self.balances_cents.insert(node, cents);
        self.total_seeded_cents += cents;
    }

    fn seed_node_sku(&mut self, node: CustodyNodeKey, sku: ItemSkuId, units: u32) {
        if units == 0 {
            return;
        }
        *self.stocks.entry((node, sku)).or_insert(0) += units;
        self.total_seeded_units += u64::from(units);
    }

    pub fn towns_count(&self) -> usize {
        self.chains.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chains.is_empty()
            && self.stocks.is_empty()
            && self.balances_cents.is_empty()
            && self.total_seeded_units == 0
            && self.total_seeded_cents == 0
            && self.total_consumed_units == 0
            && self.axiom_events_verified == 0
            && self.axiom_violations_rejected == 0
    }

    /// Capture a deterministic JSON- and `SLSAVE01`-safe snapshot of this custody ledger.
    pub fn to_snapshot(&self) -> SkuCustodySnapshot {
        SkuCustodySnapshot {
            chains: self
                .chains
                .iter()
                .map(|(&sid, chain)| (sid, chain.clone()))
                .collect(),
            stocks: self.stocks.iter().map(|(&k, &v)| (k, v)).collect(),
            balances_cents: self.balances_cents.iter().map(|(&k, &v)| (k, v)).collect(),
            total_seeded_units: self.total_seeded_units,
            total_seeded_cents: self.total_seeded_cents,
            total_consumed_units: self.total_consumed_units,
            axiom_events_verified: self.axiom_events_verified,
            axiom_violations_rejected: self.axiom_violations_rejected,
        }
    }

    /// Reconstruct a conserved custody ledger from a [`SkuCustodySnapshot`].
    pub fn from_snapshot(snap: SkuCustodySnapshot) -> Self {
        Self {
            chains: snap.chains.into_iter().collect(),
            stocks: snap.stocks.into_iter().collect(),
            balances_cents: snap.balances_cents.into_iter().collect(),
            total_seeded_units: snap.total_seeded_units,
            total_seeded_cents: snap.total_seeded_cents,
            total_consumed_units: snap.total_consumed_units,
            axiom_events_verified: snap.axiom_events_verified,
            axiom_violations_rejected: snap.axiom_violations_rejected,
        }
    }

    pub fn chain(&self, settlement_id: u32) -> Option<&TownFourTierCustodyChain> {
        self.chains.get(&settlement_id)
    }

    pub fn node_sku_units(&self, node: CustodyNodeKey, sku: ItemSkuId) -> u32 {
        self.stocks.get(&(node, sku)).copied().unwrap_or(0)
    }

    pub fn node_balance_cents(&self, node: CustodyNodeKey) -> i64 {
        self.balances_cents.get(&node).copied().unwrap_or(0)
    }

    pub fn total_seeded_units(&self) -> u64 {
        self.total_seeded_units
    }

    pub fn total_consumed_units(&self) -> u64 {
        self.total_consumed_units
    }

    pub fn total_seeded_cents(&self) -> i64 {
        self.total_seeded_cents
    }

    pub fn sum_tier_units(&self, tier: CustodyTier) -> u64 {
        self.stocks
            .iter()
            .filter(|((k, _), _)| k.tier == tier)
            .map(|(_, &u)| u64::from(u))
            .sum()
    }

    pub fn sum_active_units(&self) -> u64 {
        self.stocks.values().map(|&u| u64::from(u)).sum()
    }

    pub fn sum_all_node_cents(&self) -> i64 {
        self.balances_cents.values().copied().sum()
    }

    /// True iff zero items and zero cents have been created or destroyed across all 24 towns.
    pub fn conservation_holds_exact(&self) -> bool {
        self.sum_active_units() + self.total_consumed_units == self.total_seeded_units
            && self.sum_all_node_cents() == self.total_seeded_cents
    }

    /// Record conserved farm crop harvest yield into a town's `CustodyTier::Farm` intake node,
    /// updating `total_seeded_units` transparently so agricultural production enters at Stage 0 only.
    pub fn record_farm_crop_harvest(
        &mut self,
        settlement_id: u32,
        sku_id: ItemSkuId,
        harvested_units: u32,
    ) -> Result<CustodyNodeKey, CustodyAxiomError> {
        if harvested_units == 0 {
            return Err(CustodyAxiomError::ZeroQuantity);
        }
        let chain = self
            .chains
            .get(&settlement_id)
            .ok_or(CustodyAxiomError::UnknownTown(settlement_id))?;
        let farm_key = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::Farm,
            building_id: chain.farm_node_id,
        };
        self.seed_node_sku(farm_key, sku_id, harvested_units);
        Ok(farm_key)
    }

    /// Stage `0 -> 1`: Conserved transfer `Farm -> GranaryWarehouse` gated by `A01–A08`.
    pub fn ship_farm_to_warehouse(
        &mut self,
        settlement_id: u32,
        sku_id: ItemSkuId,
        units: u32,
        day: u16,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let chain = self
            .chains
            .get(&settlement_id)
            .ok_or(CustodyAxiomError::UnknownTown(settlement_id))?;
        let from_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::Farm,
            building_id: chain.farm_node_id,
        };
        let to_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::GranaryWarehouse,
            building_id: chain.granary_warehouse_node_id,
        };
        let unit_cents = (i64::from(decode_sku(sku_id).wholesale_price_cents) * 70 / 100).max(25);
        self.execute_verified_transfer(
            from_node,
            to_node,
            sku_id,
            units,
            unit_cents,
            day,
            true,
            true,
            day,
            "farmstead_harvest_dock_2k",
            "AgriculturalCustody:FarmToGranaryTransfer",
        )
    }

    /// Stage `1 -> 2`: Conserved wholesale restock `GranaryWarehouse -> RetailShop` gated by `A01–A08`.
    pub fn restock_warehouse_to_retail(
        &mut self,
        settlement_id: u32,
        retail_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
        day: u16,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let chain = self
            .chains
            .get(&settlement_id)
            .ok_or(CustodyAxiomError::UnknownTown(settlement_id))?;
        let from_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::GranaryWarehouse,
            building_id: chain.granary_warehouse_node_id,
        };
        let to_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::RetailShop,
            building_id: retail_building_id,
        };
        let unit_cents = i64::from(decode_sku(sku_id).wholesale_price_cents).max(35);
        self.execute_verified_transfer(
            from_node,
            to_node,
            sku_id,
            units,
            unit_cents,
            day,
            true,
            true,
            day,
            "granary_warehouse_restock_bay_2k",
            "WholesaleDistribution:GranaryToRetailRestock",
        )
    }

    /// Stage `2 -> 3`: Conserved retail purchase `RetailShop -> HouseholdPantry` gated by `A01–A08`.
    #[allow(clippy::too_many_arguments)]
    pub fn purchase_retail_to_household_pantry(
        &mut self,
        settlement_id: u32,
        retail_building_id: u64,
        home_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
        day: u16,
        actor_colocated: bool,
        venue_open_now: bool,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let from_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::RetailShop,
            building_id: retail_building_id,
        };
        let to_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::HouseholdPantry,
            building_id: home_building_id,
        };
        // Retail price = 125% of wholesale landed basis.
        let unit_cents = (i64::from(decode_sku(sku_id).wholesale_price_cents) * 125 / 100).max(45);
        self.execute_verified_transfer(
            from_node,
            to_node,
            sku_id,
            units,
            unit_cents,
            day,
            actor_colocated,
            venue_open_now,
            day,
            "default_town_mercantile_retail_gondola_2k",
            "MercantileExchange:RetailPurchaseToHouseholdPantry",
        )
    }

    /// Terminal Stage `3`: Conserved household pantry consumption (`HouseholdPantry -> VerifiedConsumed`)
    /// gated by `A01–A08` (`0` unbacked ex-nihilo consumption).
    pub fn consume_household_pantry_sku(
        &mut self,
        settlement_id: u32,
        home_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
        day: u16,
        actor_colocated: bool,
    ) -> Result<CustodyConsumptionReceipt, CustodyAxiomError> {
        if units == 0 {
            return Err(CustodyAxiomError::ZeroQuantity);
        }
        let pantry_node = CustodyNodeKey {
            settlement_id,
            tier: CustodyTier::HouseholdPantry,
            building_id: home_building_id,
        };
        if !self.balances_cents.contains_key(&pantry_node) {
            return Err(CustodyAxiomError::UnknownCustodyNode(pantry_node));
        }
        let avail = self.node_sku_units(pantry_node, sku_id);
        let hs_chapter = parse_wco_hs_chapter(decode_sku(sku_id).hs_code_6);

        let ev = OntologicalEventSnapshot {
            day,
            actor_id: (home_building_id as u32).max(1),
            space_tag: "default_town_domestic_pantry_hearth_2k".to_string(),
            expression_tag: "HouseholdSubsistence:ConservedPantryConsumption".to_string(),
            upper_category: UpperCategory::OccurrentProcess,
            un_quad: UnClassificationQuad {
                isic: IsicSection::T,
                icatus: IcatusDivision::OwnUseProduction,
                coicop: CoicopDivision::FoodAndNonAlcoholicBeverages,
                wco_hs_chapter: hs_chapter,
            },
            spend_usd: 0.0,
            available_liquidity_usd: self.node_balance_cents(pantry_node) as f32 / 100.0,
            supply_units_consumed: units as f32,
            supply_units_available: avail as f32,
            actor_colocated_with_target: actor_colocated,
            venue_open_now: true,
            actor_incapacitated: false,
            action_requires_healthy: false,
            icatus_day_hours: [7.8, 8.0, 1.5, 2.2, 3.0, 1.5],
            action_name: "EatAtTable".to_string(),
            action_class: ActionClass::ConsumeMeal,
            space_traits: SpaceTraits::ENCLOSED_INDOOR
                | SpaceTraits::HOME_DWELLING
                | SpaceTraits::TABLE_SUPPORT
                | SpaceTraits::SEAT_SUPPORT,
            object_traits: ObjectTraits::PLATED_MEAL,
            garment_traits: GarmentTraits::OUTDOOR_ACCEPTABLE,
            actor_seated: true,
            minute_of_day: 18 * 60 + 30,
            temp_c_tenths: 205,
            max_memory_day: day,
            sleep_debt_h: 1.4,
            burnout_01: 0.18,
            immune_01: 0.90,
            conatus_01: 0.82,
            bac_hp: 0,
        };

        let verdict = verify_ontological_event(&ev);
        if !verdict.is_valid() {
            self.axiom_violations_rejected += 1;
            return Err(CustodyAxiomError::OntologicalViolation(verdict.violations));
        }
        if avail < units {
            self.axiom_violations_rejected += 1;
            return Err(CustodyAxiomError::InsufficientSkuStock {
                node: pantry_node,
                sku: sku_id,
                available: avail,
                requested: units,
            });
        }

        let entry = self.stocks.entry((pantry_node, sku_id)).or_insert(0);
        *entry -= units;
        self.total_consumed_units += u64::from(units);
        self.axiom_events_verified += 1;

        Ok(CustodyConsumptionReceipt {
            settlement_id,
            pantry_node,
            sku_id,
            units_consumed: units,
            day,
            axioms_verified: verdict.axioms_checked,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_verified_transfer(
        &mut self,
        from_node: CustodyNodeKey,
        to_node: CustodyNodeKey,
        sku_id: ItemSkuId,
        units: u32,
        unit_price_cents: i64,
        day: u16,
        actor_colocated: bool,
        venue_open_now: bool,
        max_memory_day: u16,
        space_tag: &str,
        expression_tag: &str,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        if units == 0 {
            return Err(CustodyAxiomError::ZeroQuantity);
        }
        if !self.balances_cents.contains_key(&from_node) {
            return Err(CustodyAxiomError::UnknownCustodyNode(from_node));
        }
        if !self.balances_cents.contains_key(&to_node) {
            return Err(CustodyAxiomError::UnknownCustodyNode(to_node));
        }

        let avail_units = self.node_sku_units(from_node, sku_id);
        let buyer_cents = self.node_balance_cents(to_node);
        // Cap unit settlement price in high-value industrial families so local town shops/homes
        // settle realistic retail/wholesale parcel lots cleanly without overflowing town liquidity.
        let capped_unit_cents = unit_price_cents.clamp(25, 4_500);
        let total_cents = capped_unit_cents.saturating_mul(i64::from(units));
        let hs_chapter = parse_wco_hs_chapter(decode_sku(sku_id).hs_code_6);

        let ev = OntologicalEventSnapshot {
            day,
            actor_id: (to_node.building_id as u32).max(1),
            space_tag: space_tag.to_string(),
            expression_tag: expression_tag.to_string(),
            upper_category: UpperCategory::OccurrentProcess,
            un_quad: UnClassificationQuad {
                isic: IsicSection::G,
                icatus: IcatusDivision::Employment,
                coicop: CoicopDivision::FoodAndNonAlcoholicBeverages,
                wco_hs_chapter: hs_chapter,
            },
            spend_usd: total_cents as f32 / 100.0,
            available_liquidity_usd: buyer_cents as f32 / 100.0,
            supply_units_consumed: units as f32,
            supply_units_available: avail_units as f32,
            actor_colocated_with_target: actor_colocated,
            venue_open_now,
            actor_incapacitated: false,
            action_requires_healthy: true,
            icatus_day_hours: [7.5, 8.5, 1.5, 2.0, 3.0, 1.5],
            action_name: "WorkShift".to_string(),
            action_class: ActionClass::Work,
            space_traits: SpaceTraits::ENCLOSED_INDOOR
                | SpaceTraits::PUBLIC_ZONE
                | SpaceTraits::WORKPLACE_ZONE,
            object_traits: ObjectTraits::CARRY_BAG,
            garment_traits: GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::WORK_APPROPRIATE,
            actor_seated: false,
            minute_of_day: 11 * 60,
            temp_c_tenths: 195,
            max_memory_day,
            sleep_debt_h: 1.2,
            burnout_01: 0.20,
            immune_01: 0.92,
            conatus_01: 0.85,
            bac_hp: 0,
        };

        let verdict = verify_ontological_event(&ev);
        if !verdict.is_valid() {
            self.axiom_violations_rejected += 1;
            return Err(CustodyAxiomError::OntologicalViolation(verdict.violations));
        }
        if avail_units < units {
            self.axiom_violations_rejected += 1;
            return Err(CustodyAxiomError::InsufficientSkuStock {
                node: from_node,
                sku: sku_id,
                available: avail_units,
                requested: units,
            });
        }
        if buyer_cents < total_cents {
            self.axiom_violations_rejected += 1;
            return Err(CustodyAxiomError::InsufficientLiquidityCents {
                payer: to_node,
                available_cents: buyer_cents,
                required_cents: total_cents,
            });
        }

        // Atomic conserved double-entry mutation: `-units` at `from_node`, `+units` at `to_node`,
        // `-total_cents` at `to_node` (buyer), `+total_cents` at `from_node` (seller).
        *self.stocks.entry((from_node, sku_id)).or_insert(0) -= units;
        *self.stocks.entry((to_node, sku_id)).or_insert(0) += units;
        *self.balances_cents.entry(to_node).or_insert(0) -= total_cents;
        *self.balances_cents.entry(from_node).or_insert(0) += total_cents;
        self.axiom_events_verified += 1;

        Ok(CustodyTransferReceipt {
            settlement_id: from_node.settlement_id,
            from_node,
            to_node,
            sku_id,
            units_transferred: units,
            settled_cents: total_cents,
            day,
            axioms_verified: verdict.axioms_checked,
        })
    }

    /// Synchronize an ordinary building's `1`-draw [`SkuAtlasBatch`] shelf slots directly from this
    /// conserved custody ledger so rendered shelf facings match real stock 1:1.
    pub fn sync_live_sku_atlas_batch(&self, batch: &mut SkuAtlasBatch) {
        let node = CustodyNodeKey {
            settlement_id: batch.settlement_id,
            tier: batch.custody_tier,
            building_id: batch.building_id,
        };
        let mut total = 0_u32;
        let mut distinct = std::collections::BTreeSet::new();
        for slot in &mut batch.slots {
            let have = self
                .node_sku_units(node, slot.sku_id)
                .min(u32::from(slot.capacity_units)) as u16;
            slot.stocked_units = have;
            if have > 0 {
                distinct.insert(slot.sku_id);
                total += u32::from(have);
            }
        }
        batch.distinct_sku_count = distinct.len();
        batch.total_stocked_units = total;
    }

    /// Execute one deterministic daily 4-tier custody cycle (`Farm -> GranaryWarehouse -> RetailShop
    /// -> HouseholdPantry -> PantryConsumption`) across all `24` default `v300` towns and audit
    /// exact unit & cent conservation (`0` leaks).
    pub fn step_24town_daily_conserved_cycle(&mut self, day: u16) -> CustodyCycleAuditReport {
        let settlement_ids: Vec<u32> = self.chains.keys().copied().collect();
        let mut farm_to_wh = 0_u64;
        let mut wh_to_retail = 0_u64;
        let mut retail_to_pantry = 0_u64;
        let mut pantry_consumed = 0_u64;

        for (idx, sid) in settlement_ids.iter().copied().enumerate() {
            let Some(chain) = self.chains.get(&sid).cloned() else {
                continue;
            };
            let Some(&shop_id) = chain
                .retail_shop_building_ids
                .get((usize::from(day) + idx) % chain.retail_shop_building_ids.len().max(1))
            else {
                continue;
            };
            let Some(&home_id) = chain
                .household_pantry_building_ids
                .get((usize::from(day) + idx) % chain.household_pantry_building_ids.len().max(1))
            else {
                continue;
            };

            let shop_node = CustodyNodeKey {
                settlement_id: sid,
                tier: CustodyTier::RetailShop,
                building_id: shop_id,
            };
            let candidate_sku = self
                .stocks
                .iter()
                .find_map(|(&(k, sku), &u)| (k == shop_node && u >= 2).then_some(sku));

            if let Some(sku) = candidate_sku {
                if let Ok(r1) = self.ship_farm_to_warehouse(sid, sku, 2, day) {
                    farm_to_wh += u64::from(r1.units_transferred);
                }
                if let Ok(r2) = self.restock_warehouse_to_retail(sid, shop_id, sku, 2, day) {
                    wh_to_retail += u64::from(r2.units_transferred);
                }
                if let Ok(r3) = self.purchase_retail_to_household_pantry(
                    sid, shop_id, home_id, sku, 2, day, true, true,
                ) {
                    retail_to_pantry += u64::from(r3.units_transferred);
                }
                if let Ok(r4) = self.consume_household_pantry_sku(sid, home_id, sku, 1, day, true) {
                    pantry_consumed += u64::from(r4.units_consumed);
                }
            }
        }

        let active_farm = self.sum_tier_units(CustodyTier::Farm);
        let active_wh = self.sum_tier_units(CustodyTier::GranaryWarehouse);
        let active_retail = self.sum_tier_units(CustodyTier::RetailShop);
        let active_pantry = self.sum_tier_units(CustodyTier::HouseholdPantry);
        let unit_ok =
            active_farm + active_wh + active_retail + active_pantry + self.total_consumed_units
                == self.total_seeded_units;
        let cent_ok = self.sum_all_node_cents() == self.total_seeded_cents;

        CustodyCycleAuditReport {
            day,
            towns_stepped: settlement_ids.len(),
            farm_to_warehouse_units: farm_to_wh,
            warehouse_to_retail_units: wh_to_retail,
            retail_to_pantry_units: retail_to_pantry,
            pantry_consumed_units: pantry_consumed,
            active_farm_units: active_farm,
            active_warehouse_units: active_wh,
            active_retail_units: active_retail,
            active_pantry_units: active_pantry,
            cumulative_consumed_units: self.total_consumed_units,
            total_seeded_units: self.total_seeded_units,
            unit_conservation_exact: unit_ok,
            cent_conservation_exact: cent_ok,
            axiom_events_verified: self.axiom_events_verified,
            axiom_leak_count: u64::from(!unit_ok || !cent_ok),
        }
    }

    /// Return domain distribution across the shared `1,248`-archetype SKU catalog.
    pub fn catalog_domain_counts(world: &RegionalWorld) -> BTreeMap<SkuDomainCategory, usize> {
        let mut map = BTreeMap::new();
        for entry in world.default_town_sku_atlas().catalog() {
            *map.entry(entry.domain).or_insert(0) += 1;
        }
        map
    }
}

impl Sandbox {
    /// Read-only access to the live 4-tier SKU custody ledger when initialized (`None` while lazy).
    pub fn sku_custody(&self) -> Option<&FourTierSkuCustodyLedger> {
        self.sku_custody.as_ref()
    }

    /// Idempotently seed the 4-tier SKU custody ledger from the regional world's `DefaultTownSkuAtlas`
    /// and return an immutable reference.
    pub fn ensure_sku_custody_seeded(&mut self) -> &FourTierSkuCustodyLedger {
        self.sku_custody_mut()
    }

    /// Idempotently seed the 4-tier SKU custody ledger if uninitialized and return mutable access.
    pub fn sku_custody_mut(&mut self) -> &mut FourTierSkuCustodyLedger {
        if self.sku_custody.is_none() {
            let seeded = match self.worldgen() {
                WorldSource::Region(region) => {
                    FourTierSkuCustodyLedger::from_regional_world(region)
                }
                WorldSource::Expedition(_) => FourTierSkuCustodyLedger::default(),
            };
            self.sku_custody = Some(seeded);
        }
        self.sku_custody
            .get_or_insert_with(FourTierSkuCustodyLedger::default)
    }

    /// Synchronize a `SkuAtlasBatch`'s stocked shelf counts against live SKU custody state when active.
    pub fn sync_live_sku_atlas_batch(&self, batch: &mut SkuAtlasBatch) {
        if let Some(ledger) = self.sku_custody.as_ref() {
            ledger.sync_live_sku_atlas_batch(batch);
        }
    }

    /// Compile all stocked `Q-013` SKU shelf GPU instances in `coord`, synchronized against live
    /// `FourTierSkuCustodyLedger` stock when seeded (or the generated `DefaultTownSkuAtlas` baseline).
    pub fn compile_live_sku_chunk_gpu_instances(
        &self,
        coord: ChunkCoord,
    ) -> Vec<SkuShelfInstancePod> {
        let WorldSource::Region(region) = self.worldgen() else {
            return Vec::new();
        };
        let atlas = region.default_town_sku_atlas();
        if let Some(ledger) = self.sku_custody.as_ref() {
            let catalog = atlas.catalog();
            let mut out = Vec::new();
            for batch in atlas.sku_batches_in_chunk(coord) {
                let mut synced = batch.clone();
                ledger.sync_live_sku_atlas_batch(&mut synced);
                out.extend(synced.compile_gpu_instances(catalog));
            }
            out
        } else {
            atlas.compile_chunk_merged_gpu_instances(coord)
        }
    }

    /// Live shelf fill ratio (`0.0..=1.0`) for a custody building inside `settlement_id`.
    pub fn sku_shelf_fill_ratio(
        &self,
        settlement_id: u32,
        tier: CustodyTier,
        building_id: u64,
    ) -> Option<f32> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let atlas = region.default_town_sku_atlas();
        let batch = atlas
            .sku_batches_for_settlement(settlement_id)
            .into_iter()
            .find(|b| b.custody_tier == tier && b.building_id == building_id)?;
        let mut total_cap = 0_u32;
        let mut total_stocked = 0_u32;
        let node = CustodyNodeKey {
            settlement_id,
            tier,
            building_id,
        };
        for slot in &batch.slots {
            let cap = u32::from(slot.capacity_units);
            total_cap = total_cap.saturating_add(cap);
            let stocked = match self.sku_custody.as_ref() {
                Some(ledger) => ledger.node_sku_units(node, slot.sku_id).min(cap),
                None => u32::from(slot.stocked_units).min(cap),
            };
            total_stocked = total_stocked.saturating_add(stocked);
        }
        if total_cap == 0 {
            return Some(0.0);
        }
        Some((total_stocked as f32 / total_cap as f32).clamp(0.0, 1.0))
    }

    #[inline]
    fn sku_custody_day(&self) -> u16 {
        self.gameplay_loop
            .days_elapsed
            .clamp(1, u32::from(u16::MAX)) as u16
    }

    /// Execute one conserved daily 4-tier custody cycle across all seeded towns on this sandbox.
    pub fn step_sku_custody_daily_cycle(&mut self) -> CustodyCycleAuditReport {
        let day = self.sku_custody_day();
        self.sku_custody_mut()
            .step_24town_daily_conserved_cycle(day)
    }

    /// Stage `0`: record harvested farm units into a town's `CustodyTier::Farm` intake node.
    pub fn record_sku_custody_farm_harvest(
        &mut self,
        settlement_id: u32,
        sku_id: ItemSkuId,
        harvested_units: u32,
    ) -> Result<CustodyNodeKey, CustodyAxiomError> {
        self.sku_custody_mut()
            .record_farm_crop_harvest(settlement_id, sku_id, harvested_units)
    }

    /// Stage `0 -> 1`: conserved `A01–A08`-verified shipment `Farm -> GranaryWarehouse`.
    pub fn ship_sku_custody_farm_to_warehouse(
        &mut self,
        settlement_id: u32,
        sku_id: ItemSkuId,
        units: u32,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let day = self.sku_custody_day();
        self.sku_custody_mut()
            .ship_farm_to_warehouse(settlement_id, sku_id, units, day)
    }

    /// Stage `1 -> 2`: conserved `A01–A08`-verified wholesale restock `GranaryWarehouse -> RetailShop`.
    pub fn restock_sku_custody_warehouse_to_retail(
        &mut self,
        settlement_id: u32,
        retail_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let day = self.sku_custody_day();
        self.sku_custody_mut().restock_warehouse_to_retail(
            settlement_id,
            retail_building_id,
            sku_id,
            units,
            day,
        )
    }

    /// Stage `2 -> 3`: conserved `A01–A08`-verified retail purchase `RetailShop -> HouseholdPantry`.
    #[allow(clippy::too_many_arguments)]
    pub fn purchase_sku_custody_retail_to_pantry(
        &mut self,
        settlement_id: u32,
        retail_building_id: u64,
        home_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
        actor_colocated: bool,
        venue_open_now: bool,
    ) -> Result<CustodyTransferReceipt, CustodyAxiomError> {
        let day = self.sku_custody_day();
        self.sku_custody_mut().purchase_retail_to_household_pantry(
            settlement_id,
            retail_building_id,
            home_building_id,
            sku_id,
            units,
            day,
            actor_colocated,
            venue_open_now,
        )
    }

    /// Terminal Stage `3`: conserved `A01–A08`-verified household pantry consumption.
    pub fn consume_sku_custody_pantry(
        &mut self,
        settlement_id: u32,
        home_building_id: u64,
        sku_id: ItemSkuId,
        units: u32,
        actor_colocated: bool,
    ) -> Result<CustodyConsumptionReceipt, CustodyAxiomError> {
        let day = self.sku_custody_day();
        self.sku_custody_mut().consume_household_pantry_sku(
            settlement_id,
            home_building_id,
            sku_id,
            units,
            day,
            actor_colocated,
        )
    }

    /// Synchronize a live retail purchase or wholesale restock into [`FourTierSkuCustodyLedger`]
    /// when initialized (`None` remains lazy so unseeded snapshots stay zero-cost). Preserves
    /// exact unit & cent conservation (`0` leaks) and bumps `stock.revision` when a matching SKU
    /// transitions.
    pub fn sync_economy_trade_to_sku_custody(
        &mut self,
        building_pt: worldgen::Point,
        item: crate::stock::ItemKind,
        qty: u16,
        is_restock: bool,
    ) -> bool {
        if qty == 0 || self.sku_custody.is_none() {
            return false;
        }
        let target_hs = crate::economy::SupplySkuFamily::from_item_kind(item).hs_family_id();
        let day = self.sku_custody_day();
        let Some(ledger) = self.sku_custody.as_mut() else {
            return false;
        };
        let building_hash =
            ((u64::from(building_pt.x as u32)) << 32) | u64::from(building_pt.y as u32);
        let chain_keys: Vec<u32> = ledger.chains.keys().copied().collect();
        if chain_keys.is_empty() {
            return false;
        }
        let sid = chain_keys[(building_hash as usize) % chain_keys.len()];
        let Some(chain) = ledger.chains.get(&sid).cloned() else {
            return false;
        };
        let Some(&shop_id) = chain
            .retail_shop_building_ids
            .get((building_hash as usize) % chain.retail_shop_building_ids.len().max(1))
        else {
            return false;
        };
        let Some(&home_id) = chain
            .household_pantry_building_ids
            .get((building_hash as usize) % chain.household_pantry_building_ids.len().max(1))
        else {
            return false;
        };
        let units = u32::from(qty);
        let source_node = if is_restock {
            CustodyNodeKey {
                settlement_id: sid,
                tier: CustodyTier::GranaryWarehouse,
                building_id: chain.granary_warehouse_node_id,
            }
        } else {
            CustodyNodeKey {
                settlement_id: sid,
                tier: CustodyTier::RetailShop,
                building_id: shop_id,
            }
        };
        let matched_sku = ledger
            .stocks
            .iter()
            .find_map(|(&(node, sku), &avail)| {
                (node == source_node && avail >= units && sku.hs_family() == target_hs)
                    .then_some(sku)
            })
            .or_else(|| {
                ledger.stocks.iter().find_map(|(&(node, sku), &avail)| {
                    (node == source_node && avail >= units).then_some(sku)
                })
            });
        let Some(sku) = matched_sku else {
            return false;
        };
        let ok = if is_restock {
            ledger
                .restock_warehouse_to_retail(sid, shop_id, sku, units, day)
                .is_ok()
        } else {
            ledger
                .purchase_retail_to_household_pantry(
                    sid, shop_id, home_id, sku, units, day, true, true,
                )
                .is_ok()
        };
        if ok {
            self.stock.revision = self.stock.revision.wrapping_add(1);
        }
        ok
    }
}

fn parse_wco_hs_chapter(hs_code_6: &str) -> u8 {
    hs_code_6
        .get(0..2)
        .and_then(|s| s.parse::<u8>().ok())
        .map_or(19, |ch| ch.clamp(1, 99))
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::Q013_MAX_SKU_ATLAS_VRAM_MIB;

    #[test]
    fn q013_24_town_1draw_1248_sku_interiors_xpbd_cloth_and_a01_a08_conserved_custody() {
        let world = RegionalWorld::new_v2(42).expect("v300 RegionalWorld::new_v2(42)");
        let summary = world.q013_default_town_sku_summary();

        assert!(summary.enabled);
        assert_eq!(summary.towns_covered, 24);
        assert!(
            summary.distinct_canonical_sku_archetypes >= 1_152,
            "expected >= 1,152 SKU archetypes, got {}",
            summary.distinct_canonical_sku_archetypes
        );
        assert_eq!(
            summary.distinct_canonical_sku_archetypes,
            worldgen::Q013_TOTAL_DISTINCT_SKU_ARCHETYPES
        );
        assert!(
            summary.distinct_stocked_skus_across_towns >= 1_152,
            "expected >= 1,152 distinct SKUs stocked across 24 towns, got {}",
            summary.distinct_stocked_skus_across_towns
        );
        assert_eq!(summary.domains_covered, 6);
        assert!(summary.shared_sku_atlas_vram_mib <= Q013_MAX_SKU_ATLAS_VRAM_MIB);
        assert!(summary.within_vram_budget);
        assert!(summary.all_batches_single_draw);
        assert!(summary.retail_shop_batches >= 24);
        assert!(summary.residential_home_batches >= 24);
        assert!(summary.civic_interior_batches >= 24);
        assert!(summary.xpbd_cloth_anchor_count >= 72);
        assert!(summary.min_awning_head_clearance_m >= 2.15);
        assert_eq!(summary.max_socket_error_mm, 0.0);
        assert_eq!(summary.conserved_four_tier_town_chains, 24);
        assert!(summary.within_ring3_draw_budget);

        let domain_counts = FourTierSkuCustodyLedger::catalog_domain_counts(&world);
        assert_eq!(domain_counts.len(), 6);
        for dom in SkuDomainCategory::ALL {
            assert_eq!(
                domain_counts.get(&dom).copied(),
                Some(worldgen::Q013_SKUS_PER_DOMAIN)
            );
        }

        // Verify conserved 4-tier custody across 14 simulated days + strict A01-A08 rejection!
        let mut ledger = FourTierSkuCustodyLedger::from_regional_world(&world);
        assert_eq!(ledger.towns_count(), 24);
        assert!(ledger.conservation_holds_exact());

        let first_chain = world.default_town_sku_atlas().custody_chains()[0].clone();
        let sid = first_chain.settlement_id;
        let shop_id = first_chain.retail_shop_building_ids[0];
        let home_id = first_chain.household_pantry_building_ids[0];
        let mut live_batch = world
            .sku_atlas_batches_for_settlement(sid)
            .into_iter()
            .find(|b| b.building_id == shop_id)
            .expect("shop batch")
            .clone();
        let test_sku = live_batch.slots[0].sku_id;
        let before_units = ledger.total_seeded_units();
        let before_cents = ledger.total_seeded_cents();

        // Attempted uncolocated purchase MUST be rejected by A02 without mutating stock or cents!
        let err_uncolocated = ledger
            .purchase_retail_to_household_pantry(sid, shop_id, home_id, test_sku, 1, 1, false, true)
            .expect_err("uncolocated purchase must fail A02");
        assert!(matches!(
            err_uncolocated,
            CustodyAxiomError::OntologicalViolation(ref v)
                if v.contains(&OntologicalAxiom::A02SpatialColocation)
        ));
        assert!(ledger.conservation_holds_exact());

        // Attempted closed-hours purchase MUST be rejected by A03/A05 without mutating stock or cents!
        let err_closed = ledger
            .purchase_retail_to_household_pantry(sid, shop_id, home_id, test_sku, 1, 1, true, false)
            .expect_err("closed shop purchase must fail A03");
        assert!(matches!(
            err_closed,
            CustodyAxiomError::OntologicalViolation(ref v)
                if v.contains(&OntologicalAxiom::A03InstitutionalAuthorization)
        ));
        assert!(ledger.conservation_holds_exact());

        // Attempted ex-nihilo over-consumption MUST be rejected by A01 without mutating stock!
        let err_ex_nihilo = ledger
            .consume_household_pantry_sku(sid, home_id, test_sku, 99_999, 1, true)
            .expect_err("ex-nihilo pantry consumption must fail A01");
        assert!(matches!(
            err_ex_nihilo,
            CustodyAxiomError::OntologicalViolation(ref v)
                if v.contains(&OntologicalAxiom::A01MassAndBudgetConservation)
        ));
        assert!(ledger.conservation_holds_exact());

        for day in 1..=14 {
            let rep = ledger.step_24town_daily_conserved_cycle(day);
            assert_eq!(rep.towns_stepped, 24);
            assert!(rep.farm_to_warehouse_units > 0);
            assert!(rep.warehouse_to_retail_units > 0);
            assert!(rep.retail_to_pantry_units > 0);
            assert!(rep.pantry_consumed_units > 0);
            assert!(rep.unit_conservation_exact);
            assert!(rep.cent_conservation_exact);
            assert_eq!(rep.axiom_leak_count, 0);
        }

        assert_eq!(ledger.total_seeded_units(), before_units);
        assert_eq!(ledger.total_seeded_cents(), before_cents);
        assert!(ledger.conservation_holds_exact());

        ledger.sync_live_sku_atlas_batch(&mut live_batch);
        let pods = live_batch.compile_gpu_instances(world.default_town_sku_atlas().catalog());
        assert!(!pods.is_empty());
        assert_eq!(live_batch.draw_calls, 1);

        // Frozen v215 world leaves Q-013 disabled (`0` perturbation to G6 = 3717faedb8f96c1d).
        let v215 = RegionalWorld::load_or_build_cached(42, 215).expect("v215");
        assert!(!v215.q013_default_town_sku_summary().enabled);
    }
}
