//! One stay covers the whole keyed room until explicit checkout.
//! Prepare a clean set for each bed once, even in a shared twin.
use super::{AccountId, FacilityRole, ItemKind, Sandbox, SupplySkuFamily};
use worldgen::Point;

impl Sandbox {
    pub(crate) fn room_rate(&self, hotel: Point, beds: usize) -> Result<i64, &'static str> {
        if self.economy.production.role_of(hotel) != Some(FacilityRole::Hotel)
            || self.register_closed(hotel)
        {
            return Err("Hotel closed");
        }
        if !self.building_has_power(hotel) {
            return Err("Reception terminal offline");
        }
        let clean = self.economy.spoilage.site_qty(hotel, ItemKind::BedLinens);
        if beds == 0 || usize::from(clean) < beds {
            return Err("Waiting for clean linens");
        }
        // The base room charge is two sets at the local price. Each
        // prepared bed adds one set to the quote.
        let linen_price = self.economy.prices.price_cents(hotel, ItemKind::BedLinens);
        Ok(linen_price * (2 + beds as i64))
    }

    pub(crate) fn post_room_bill(
        &mut self,
        hotel: Point,
        guest: u64,
        beds: usize,
        expected: i64,
    ) -> Result<(), &'static str> {
        let price = self.room_rate(hotel, beds)?;
        if price != expected {
            return Err("Room rate changed");
        }
        let payer = self
            .resolve_payer_account(guest, price)
            .ok_or("Insufficient funds")?;
        self.economy
            .accounts
            .transfer(payer, AccountId::Business(hotel), price)
            .map_err(|_| "Room charge declined")?;
        let linens =
            self.economy
                .spoilage
                .consume_from_site(hotel, ItemKind::BedLinens, beds as u16);
        debug_assert_eq!(usize::from(linens), beds);
        let day = self.current_economy_day();
        self.economy
            .venue_demand
            .record_visit(hotel, FacilityRole::Hotel, day, price);
        let sku = SupplySkuFamily::Bedding;
        if self.economy.spoilage.site_qty(hotel, sku.to_item_kind())
            < FacilityRole::Hotel.reorder_threshold(sku)
        {
            let _ = self.maybe_enqueue_replenishment(hotel, FacilityRole::Hotel, sku);
        }
        Ok(())
    }
}
