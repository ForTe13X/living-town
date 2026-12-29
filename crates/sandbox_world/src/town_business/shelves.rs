//! A shop has one inventory. This projection assigns a stable range to
//! each fitted rack across all floors. Sales, spoilage and deliveries
//! change the projection directly, with no second ledger to reconcile.
use crate::{Sandbox, economy::FacilityRole, stock::ItemKind};
use std::collections::BTreeMap;
use worldgen::{Point, regional::NonGridInteriorFixtures, storeys::StoreyPosition};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub struct ShelfLine {
    pub item: ItemKind,
    pub quantity: u16,
    pub unit_price_cents: i64,
    /// First occupied slot on a physical rack. Counter lists and
    /// unplaced reserve stock do not occupy any rack space.
    pub first_slot: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TownShelf {
    pub at: StoreyPosition,
    pub public: bool,
    pub goods: Vec<ShelfLine>,
}

impl TownShelf {
    pub fn facings(&self) -> impl Iterator<Item = (u8, ItemKind)> + '_ {
        self.goods.iter().flat_map(|line| {
            let start = line.first_slot.unwrap_or(0);
            let count = if line.first_slot.is_some() {
                line.quantity as u8
            } else {
                0
            };
            (start..start.saturating_add(count)).map(move |slot| (slot, line.item))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TownStock {
    pub door: Point,
    pub tenant: Option<FacilityRole>,
    pub shelves: Vec<TownShelf>,
    /// Stock held out of sight, including the balance of bulk deliveries.
    pub reserve: Vec<ShelfLine>,
}

impl TownStock {
    pub fn shelf_at(&self, at: StoreyPosition) -> Option<&TownShelf> {
        self.shelves.iter().find(|s| s.at == at)
    }
}

use ItemKind::*;

// Position is independent of stock and price. Emptying a line cannot
// silently move every other item to another fixture.
const GROCER: &[ItemKind] = &[
    Bread,
    Milk,
    Apple,
    Egg,
    SaladGreens,
    Tea,
    Soap,
    BlankPaper,
    Bandage,
    FishFillet,
    PastryBox,
    PastaPack,
    Shampoo,
    Detergent,
    LightBulb,
    CastIronPan,
    CutFlowers,
    CraftSoda,
    OliveOil,
    ColdMedicine,
    BatteryPack,
    ConvenienceSandwich,
    PreparedBreakfast,
    Orange,
    Ham,
    Meat,
];
const CLOTHIER: &[ItemKind] = &[
    WinterCoat, RainBoots, Umbrella, BedLinens, Cloth, Spool, Soap,
];
const PHARMACY: &[ItemKind] = &[Bandage, ColdMedicine, Antiseptic, Soap];
const CONCESSION: &[ItemKind] = &[Popcorn, CraftSoda, Tea, PastryBox];
const LAUNDRY: &[ItemKind] = &[Detergent, Soap];

fn range_for(tenant: Option<FacilityRole>) -> &'static [ItemKind] {
    match tenant {
        Some(FacilityRole::Grocery) => GROCER,
        Some(FacilityRole::HardwareStore) => &[LightBulb, CastIronPan, BatteryPack, BearingSleeve],
        Some(FacilityRole::Bookshop) => &[Paperback],
        Some(FacilityRole::ClothingShop) => CLOTHIER,
        Some(FacilityRole::Clinic) => PHARMACY,
        Some(FacilityRole::Entertainment) => CONCESSION,
        Some(FacilityRole::Laundromat) => LAUNDRY,
        _ => &[],
    }
}

impl Sandbox {
    /// Orders are picked by the clerk from the business reserve. Moving
    /// an object on the shop floor cannot create a second paid order.
    pub fn counter_goods(&self, site: Point) -> Vec<ShelfLine> {
        if !self.has_checkout(site) {
            return Vec::new();
        }
        range_for(self.economy.production.role_of(site))
            .iter()
            .filter_map(|&item| {
                let quantity = self.economy.spoilage.site_qty(site, item);
                (quantity > 0).then(|| ShelfLine {
                    item,
                    quantity,
                    unit_price_cents: self.economy.prices.price_cents(site, item),
                    first_slot: None,
                })
            })
            .collect()
    }

    pub fn town_stock(&self, site: &NonGridInteriorFixtures) -> TownStock {
        let tenant = self.town_tenant(site);
        let catalogue = range_for(tenant);
        let mut shelves: Vec<_> = site
            .retail_shelves
            .iter()
            .map(|a| {
                let at = StoreyPosition {
                    point: a.point,
                    level: a.level,
                };
                let public = !catalogue.is_empty()
                    && super::TownService::at(site, at)
                        .is_some_and(|service| service.is_sale_rack());
                TownShelf {
                    at,
                    public,
                    goods: vec![],
                }
            })
            .collect();
        shelves.sort_unstable_by_key(|s| (!s.public, s.at.level, s.at.point));
        let mut stock = TownStock {
            door: site.door,
            tenant,
            shelves,
            reserve: vec![],
        };
        let inventory = self.economy.spoilage.site_stocks.get(&site.door);
        let price = |item| self.economy.prices.price_cents(site.door, item);
        if site.role == worldgen::NonGridBuildingRole::WorkshopIndustrial
            && let Some(role) = tenant
        {
            let mut remaining = inventory.cloned().unwrap_or_default();
            stock.stage_workshop(site, role, &mut remaining, &price);
            stock.keep_reserve(remaining, price);
        } else if let Some(inventory) = inventory {
            stock.distribute(inventory, catalogue, price);
        }
        stock
    }
}

impl TownStock {
    fn distribute(
        &mut self,
        inventory: &BTreeMap<ItemKind, u16>,
        catalogue: &[ItemKind],
        price: impl Fn(ItemKind) -> i64,
    ) {
        let mut remaining = inventory.clone();
        let front = self.shelves.partition_point(|rack| rack.public);
        let (retail, back) = self.shelves.split_at_mut(front);
        allocate(retail, catalogue, &mut remaining, 30, &price);
        if !back.is_empty() {
            // Reserve a fixed picking location even at zero stock. A sold
            // line must not redistribute unrelated cases across the depot.
            let mut picking_list = catalogue.to_vec();
            if let Some(tenant) = self.tenant {
                picking_list.extend(
                    tenant
                        .stocked_families()
                        .iter()
                        .map(|sku| sku.to_item_kind()),
                );
                if let Some(recipe) = tenant.production_line() {
                    picking_list.extend(recipe.outputs().map(|(item, _)| item));
                } else {
                    picking_list.push(tenant.default_output_item());
                }
            }
            picking_list.sort_unstable();
            picking_list.dedup();
            allocate(back, &picking_list, &mut remaining, 72, &price);
        }
        self.keep_reserve(remaining, price);
    }

    fn keep_reserve(
        &mut self,
        remaining: BTreeMap<ItemKind, u16>,
        price: impl Fn(ItemKind) -> i64,
    ) {
        self.reserve = remaining
            .into_iter()
            .filter(|(_, qty)| *qty > 0)
            .map(|(item, quantity)| ShelfLine {
                item,
                quantity,
                unit_price_cents: price(item),
                first_slot: None,
            })
            .collect();
    }
}

/// Share a small rack among several lines or spread a popular line
/// across several racks. Assign every remainder once in stable order.
fn allocate(
    racks: &mut [TownShelf],
    range: &[ItemKind],
    remaining: &mut BTreeMap<ItemKind, u16>,
    capacity: usize,
    price: impl Fn(ItemKind) -> i64,
) {
    if racks.is_empty() || range.is_empty() {
        return;
    }
    let bays = racks.len();
    let count = range.len().min(bays * capacity);
    for (rank, &item) in range.iter().take(count).enumerate() {
        let Some(qty) = remaining.get_mut(&item) else {
            continue;
        };
        if *qty == 0 {
            continue;
        }
        let start = rank % bays;
        let repeats = (bays - start).div_ceil(count);
        let lines_per_rack = (count - start).div_ceil(bays);
        let total = usize::from(*qty).min((capacity / lines_per_rack) * repeats);
        let unit_price_cents = price(item);
        for (n, rack) in racks[start..]
            .iter_mut()
            .step_by(count)
            .take(repeats)
            .enumerate()
        {
            let quantity = (total / repeats + usize::from(n < total % repeats)) as u16;
            if quantity == 0 {
                break;
            }
            rack.goods.push(ShelfLine {
                item,
                quantity,
                unit_price_cents,
                first_slot: Some(((rank / bays) * (capacity / lines_per_rack)) as u8),
            });
            *qty -= quantity;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_full_and_bulk_racks_partition_even_the_last_unit_without_moving_other_lines() {
        for front in [0, 1, 2, 3, 7, 13, 26, 27, 39, 52, 58, 95] {
            for back in [0, 1, 25] {
                let make = |take_milk: bool| {
                    let shelves = (0..front + back)
                        .map(|i| TownShelf {
                            at: StoreyPosition {
                                point: Point::new(i, 0),
                                level: 0,
                            },
                            public: i < front,
                            goods: vec![],
                        })
                        .collect();
                    let mut stock = TownStock {
                        door: Point::new(0, 0),
                        tenant: Some(FacilityRole::Grocery),
                        shelves,
                        reserve: vec![],
                    };
                    let mut inventory: BTreeMap<_, _> = GROCER
                        .iter()
                        .enumerate()
                        .map(|(i, &item)| (item, [1, 3, 13, 29, 100, u16::MAX][i % 6]))
                        .collect();
                    assert_eq!(inventory.len(), GROCER.len());
                    inventory.insert(BlankPaper, 0);
                    inventory.insert(Timber, u16::MAX);
                    if take_milk {
                        inventory.remove(&Milk);
                    }
                    stock.distribute(&inventory, GROCER, |_| 500);
                    let mut accounted = BTreeMap::new();
                    for line in stock
                        .shelves
                        .iter()
                        .flat_map(|s| &s.goods)
                        .chain(&stock.reserve)
                    {
                        assert!(line.quantity > 0);
                        *accounted.entry(line.item).or_insert(0u32) += u32::from(line.quantity);
                    }
                    let mut placements = vec![];
                    for rack in &stock.shelves {
                        let load: u32 = rack.goods.iter().map(|l| u32::from(l.quantity)).sum();
                        let capacity = if rack.public { 30 } else { 72 };
                        let slots: BTreeMap<_, _> = rack.facings().collect();
                        assert!(load <= capacity);
                        assert_eq!(slots.len(), load as usize);
                        assert!(slots.keys().all(|&k| u32::from(k) < capacity));
                        for line in &rack.goods {
                            if rack.public {
                                assert_ne!(line.item, Timber);
                            }
                            if line.item != Milk {
                                placements.push((rack.at, *line));
                            }
                        }
                    }
                    for (item, quantity) in inventory {
                        assert_eq!(accounted.remove(&item).unwrap_or(0), u32::from(quantity));
                    }
                    assert!(accounted.is_empty());
                    placements
                };
                assert_eq!(make(false), make(true));
            }
        }
    }
}
