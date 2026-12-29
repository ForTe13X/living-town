//! Production from paid work and physical inputs on the same premises.
//! Recipes run in whole lots. Unfinished work remains on the machine's
//! existing milliscale counter across ticks, power cuts and saves.
use super::*;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionLine {
    /// One package of each named input goes into a complete lot.
    pub inputs: &'static [SupplySkuFamily],
    pub product: ItemKind,
    pub co_products: &'static [(ItemKind, u16)],
    pub requires_water: bool,
}

impl FacilityRole {
    pub const fn production_line(self) -> Option<ProductionLine> {
        use ItemKind::*;
        use SupplySkuFamily as S;
        type Yield = &'static [(ItemKind, u16)];
        let (inputs, co_products, requires_water): (&'static [S], Yield, bool) = match self {
            Self::Farm => (
                &[],
                &[
                    (CornGrain, 4),
                    (Apple, 2),
                    (SoybeanMeal, 2),
                    (Fiber, 1),
                    (CutFlowers, 1),
                ],
                true,
            ),
            Self::Mill => (&[S::Flour, S::SoyMeal], &[], false),
            Self::Dairy => (&[S::Feed], &[], true),
            Self::Bakery => (&[S::Flour], &[(PastryBox, 2)], true),
            Self::SoapPaperWorks => (
                &[S::PlantOil, S::Fibre],
                &[(BlankPaper, 4), (Shampoo, 2), (Detergent, 2)],
                true,
            ),
            Self::TextileApparelWorks => (
                &[S::Fibre],
                &[(Spool, 2), (WinterCoat, 1), (BedLinens, 1)],
                false,
            ),
            Self::Factory => (&[S::Steel], &[], false),
            _ => return None,
        };
        Some(ProductionLine {
            inputs,
            product: self.default_output_item(),
            co_products,
            requires_water,
        })
    }
}

impl OffsiteFactoryState {
    fn earned_milli_units(&self, hours: f32) -> u64 {
        (f64::from(self.base_units_per_day) * 1000. * f64::from(hours) / 8.).round() as u64
    }

    /// Use the exact same rounding and carry as the factory. A partial lot
    /// still needs at least one recipe and somewhere to put the result.
    pub(crate) fn required_lots(&self, hours: f32) -> u64 {
        (self
            .progress_milli_units
            .saturating_add(self.earned_milli_units(hours))
            / ProductionLine::COST)
            .max(1)
    }
}

impl ProductionLine {
    pub const LOT: u16 = 4;
    const COST: u64 = Self::LOT as u64 * 1000;

    pub fn outputs(self) -> impl Iterator<Item = (ItemKind, u16)> {
        std::iter::once((self.product, Self::LOT)).chain(self.co_products.iter().copied())
    }

    /// Limit the entire run before debiting a single sack. A full downstream
    /// bin must never consume stock or overflow a smaller co-product counter.
    pub(crate) fn capacity(self, ledger: &SpoilageLedger, factory: &OffsiteFactoryState) -> u16 {
        let site = factory.site;
        if factory.workshop.is_some_and(|plan| plan.machines == 0) {
            return 0;
        }
        let ingredients = self
            .inputs
            .iter()
            .map(|s| ledger.site_qty(site, s.to_item_kind()));
        let bins = self.outputs().map(|(item, each)| {
            let space = factory.workshop.map_or(u16::MAX, |w| w.limit(self, item));
            space.saturating_sub(ledger.site_qty(site, item)) / each
        });
        ingredients.chain(bins).min().unwrap_or_default()
    }

    fn produce(
        self,
        ledger: &mut SpoilageLedger,
        factory: &OffsiteFactoryState,
        earned: u64,
    ) -> u16 {
        let site = factory.site;
        let lots = (earned / Self::COST).min(u64::from(self.capacity(ledger, factory))) as u16;
        if lots == 0 {
            return 0;
        }
        for family in self.inputs {
            let consumed = ledger.consume_from_site(site, family.to_item_kind(), lots);
            debug_assert_eq!(consumed, lots);
        }
        for (item, each) in self.outputs() {
            let chilled = SupplySkuFamily::from_item_kind(item).is_refrigerated();
            ledger.record_produced(site, item, lots * each, chilled);
        }
        lots * Self::LOT
    }
}

impl ProductionAndClinicLedger {
    /// A typed line advances only from paid hours. A delivery can unblock
    /// existing credit even if nobody clocked a second shift. This also
    /// avoids counting the health of other workers against completed work.
    pub fn step_factories(
        &mut self,
        elapsed_ticks: u64,
        agents: &AgentStore,
        ledger: &mut SpoilageLedger,
        available: impl Fn(Point, Option<ProductionLine>) -> bool,
    ) -> u64 {
        if elapsed_ticks == 0 {
            return 0;
        }
        let mut total = 0;
        let mut addresses: Vec<_> = self.factories.keys().copied().collect();
        addresses.sort_unstable();
        for site in addresses {
            let role = self.role_of(site);
            let line = role.and_then(FacilityRole::production_line);
            if role.is_some() && line.is_none() {
                continue;
            }
            let Some(factory) = self.factories.get_mut(&site) else {
                continue;
            };
            if line.is_some()
                && factory.progress_milli_units < ProductionLine::COST
                && !self.facility_work_hours.contains_key(&site)
            {
                continue;
            }
            if !available(site, line) {
                continue;
            }
            let hours = self.facility_work_hours.remove(&site).unwrap_or(0.);
            let credit = if hours > 0. {
                factory.earned_milli_units(hours)
            } else if line.is_none() {
                // Untyped historical employers run from assigned headcount.
                if factory.assigned_workers.is_empty() {
                    continue;
                }
                let ratio = Self::healthy_worker_ratio(factory, agents);
                if ratio <= 0. {
                    continue;
                }
                let rate = f64::from(factory.base_units_per_day) * 1000.;
                (rate * f64::from(ratio) * elapsed_ticks as f64 / 1440.) as u64
            } else {
                0
            };
            let earned = factory.progress_milli_units.saturating_add(credit);
            let finished = if let Some(recipe) = line {
                factory.output_item = recipe.product;
                recipe.produce(ledger, factory, earned)
            } else {
                let item = factory.output_item;
                let room = u16::MAX - ledger.site_qty(site, item);
                let units = (earned / 1000).min(u64::from(room)) as u16;
                ledger.record_produced(
                    site,
                    item,
                    units,
                    SupplySkuFamily::from_item_kind(item).is_refrigerated(),
                );
                units
            };
            factory.progress_milli_units = earned - u64::from(finished) * 1000;
            factory.total_produced = factory.total_produced.saturating_add(u64::from(finished));
            total += u64::from(finished);
        }
        total
    }
}
