//! Fixed space for incoming materials and finished goods. Count the same
//! columns for off-site production and for the packages on the live floor.
//! Only capacities persist. All quantities still come from SpoilageLedger.
use super::{FacilityRole, ShelfLine, TownShelf, TownStock};
use crate::{
    economy::{ProductionLine, SupplySkuFamily},
    stock::ItemKind,
};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::BTreeMap;
use worldgen::{
    NonGridBuildingRole as Role,
    regional::{NonGridInteriorFixtures, town_interior::BenchUse},
    storeys::StoreyPosition,
};

/// All signed levels at a single address, including repeated upper floors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkshopCapacity {
    pub machines: u16,
    pub intake: u16,
    pub packing: u16,
    pub racks: u16,
}

#[derive(Clone, Copy, Debug)]
enum Surface {
    Scale,
    Table,
    Rack,
}

impl Surface {
    const fn columns(self) -> usize {
        match self {
            Self::Scale | Self::Table => 6,
            Self::Rack => 24,
        }
    }
}

const DEPTH: usize = 3;

fn stations(fx: &NonGridInteriorFixtures) -> impl Iterator<Item = (StoreyPosition, BenchUse)> + '_ {
    fx.workstations.iter().filter_map(|a| {
        let at = StoreyPosition {
            point: a.point,
            level: a.level,
        };
        Some((at, fx.floor(a.level)?.bench_use(a.point)?))
    })
}

/// A column is reserved for a single material at every stock level. Each
/// surface carries the same SKU order even when one line sells out.
struct Ranges {
    inputs: SmallVec<[ItemKind; 4]>,
    outputs: SmallVec<[ItemKind; 4]>,
}

impl Ranges {
    fn line(line: ProductionLine) -> Self {
        Self {
            inputs: line.inputs.iter().map(|s| s.to_item_kind()).collect(),
            outputs: line.outputs().map(|(item, _)| item).collect(),
        }
    }

    fn supplies(role: FacilityRole) -> Self {
        let inputs: SmallVec<[ItemKind; 4]> = role
            .stocked_families()
            .iter()
            .map(|f| f.to_item_kind())
            .collect();
        Self {
            outputs: inputs.clone(),
            inputs,
        }
    }

    fn bands(&self, surface: Surface) -> impl Iterator<Item = (ItemKind, usize, usize)> + '_ {
        let (a, b): (&[ItemKind], &[ItemKind]) = match surface {
            Surface::Scale => (&self.inputs, &[]),
            Surface::Table => (&self.outputs, &[]),
            Surface::Rack if self.inputs == self.outputs => (&self.inputs, &[]),
            Surface::Rack => (&self.inputs, &self.outputs),
        };
        let n = (a.len() + b.len()).max(1);
        let columns = surface.columns();
        let offset = move |i: usize| (columns / n) * i + i.min(columns % n);
        a.iter()
            .chain(b)
            .copied()
            .enumerate()
            .map(move |(i, item)| (item, offset(i), offset(i + 1) - offset(i)))
    }
}

impl WorkshopCapacity {
    pub fn survey(fx: &NonGridInteriorFixtures) -> Option<Self> {
        if fx.role != Role::WorkshopIndustrial {
            return None;
        }
        let mut plan = Self {
            racks: u16::try_from(fx.retail_shelves.len()).ok()?,
            ..Self::default()
        };
        for (_, usage) in stations(fx) {
            let count = match usage {
                BenchUse::Processing => &mut plan.machines,
                BenchUse::Intake => &mut plan.intake,
                BenchUse::Packing => &mut plan.packing,
            };
            *count = count.checked_add(1)?;
        }
        Some(plan)
    }

    pub fn limit(self, line: ProductionLine, item: ItemKind) -> u16 {
        let ranges = Ranges::line(line);
        let total = [
            (Surface::Scale, self.intake),
            (Surface::Table, self.packing),
            (Surface::Rack, self.racks),
        ]
        .into_iter()
        .map(|(surface, count)| {
            ranges
                .bands(surface)
                .find(|&(i, _, _)| i == item)
                .map_or(0, |(_, _, width)| width * DEPTH * usize::from(count))
        })
        .sum::<usize>();
        total.min(usize::from(u16::MAX)) as u16
    }

    /// Cover one eight-hour run at each installed post. Always bound
    /// opening stock and reorders by the space assigned to this input.
    pub fn target(self, role: FacilityRole, sku: SupplySkuFamily) -> Option<u16> {
        let line = role.production_line()?;
        if !line.inputs.contains(&sku) {
            return None;
        }
        let lots = role
            .default_base_units_per_day()
            .div_ceil(ProductionLine::LOT)
            .saturating_mul(self.machines);
        Some(lots.min(self.limit(line, sku.to_item_kind())))
    }
}

fn fill(
    racks: &mut [TownShelf],
    surface: Surface,
    ranges: &Ranges,
    remaining: &mut BTreeMap<ItemKind, u16>,
    layers: std::ops::Range<usize>,
    price: &impl Fn(ItemKind) -> i64,
) {
    if racks.is_empty() {
        return;
    }
    for (item, start, width) in ranges.bands(surface) {
        let Some(quantity) = remaining.get_mut(&item) else {
            continue;
        };
        if *quantity == 0 || width == 0 {
            continue;
        }
        let unit_price_cents = price(item);
        for layer in layers.clone() {
            let level_total = usize::from(*quantity).min(width * racks.len());
            let full = level_total / racks.len();
            let plus = level_total % racks.len();
            for (i, rack) in racks.iter_mut().enumerate() {
                let count = full + usize::from(i < plus);
                if count == 0 {
                    break;
                }
                rack.goods.push(ShelfLine {
                    item,
                    quantity: count as u16,
                    unit_price_cents,
                    first_slot: Some((start + layer * surface.columns()) as u8),
                });
                *quantity -= count as u16;
            }
            if *quantity == 0 {
                break;
            }
        }
    }
}

impl TownStock {
    pub(super) fn stage_workshop(
        &mut self,
        fx: &NonGridInteriorFixtures,
        role: FacilityRole,
        remaining: &mut BTreeMap<ItemKind, u16>,
        price: &impl Fn(ItemKind) -> i64,
    ) {
        let ranges = role
            .production_line()
            .map_or_else(|| Ranges::supplies(role), Ranges::line);
        let mut scales = Vec::new();
        let mut tables = Vec::new();
        for (at, usage) in stations(fx) {
            let group = match usage {
                BenchUse::Processing => continue,
                BenchUse::Intake => &mut scales,
                BenchUse::Packing => &mut tables,
            };
            group.push(TownShelf {
                at,
                public: false,
                goods: vec![],
            });
        }
        // Keep one layer at hand on each floor. Ring-fenced pallet
        // positions then take the reserve, followed by deeper table rows.
        for (group, surface) in [(&mut scales, Surface::Scale), (&mut tables, Surface::Table)] {
            group.sort_unstable_by_key(|s| (s.at.level, s.at.point));
            fill(group, surface, &ranges, remaining, 0..1, price);
        }
        fill(
            &mut self.shelves,
            Surface::Rack,
            &ranges,
            remaining,
            0..DEPTH,
            price,
        );
        for (mut group, surface) in [(scales, Surface::Scale), (tables, Surface::Table)] {
            fill(&mut group, surface, &ranges, remaining, 1..DEPTH, price);
            self.shelves.append(&mut group);
        }
        self.shelves
            .sort_unstable_by_key(|s| (s.at.level, s.at.point));
    }
}
