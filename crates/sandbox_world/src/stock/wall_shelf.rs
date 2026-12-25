use super::{ItemKind, ItemStack, StockContainer, draw};
use std::collections::BTreeMap;
use worldgen::Point;

const SHELF_WEIGHT: u16 = 15;

impl ItemKind {
    /// Unequipped weight, expressed in hundredths for stable save and UI comparisons.
    pub const fn weight_hundredths(self) -> u16 {
        use ItemKind::*;
        match self {
            LocalNewspaper | DailyNewspaper | VideoCassette | SnowGlobe | PictureBook
            | Magazine | Paperback => 50,
            PortableCdPlayer => 80,
            PhotoBook | ReferenceBook => 100,
            MusicDisc => 30,
            // Independent commodities use their own design weights.
            DepositSlip | AdmissionTicket | Pencil | BlankPaper => 1,
            ReadingGuide => 3,
            Bandage | Spool | Igniter => 10,
            Apple | Soap | Cloth | Notebook | Popcorn => 20,
            WaterMeasure | CeramicPlate => 25,
            StonewareMug | Nails | CoinRoll | Tea | Bread => 40,
            Beans | UnfiredMug | GlazedBowl | Fiber | Antiseptic => 50,
            FruitMash | Preserves | Wrench | EarthenwareJug | FilmCan | Clay | CrudeSoyOil => 100,
            Board | RoughBoard => 200,
            Timber | CornGrain | SoybeanMeal | PelletedFeed => 300,
            SteelStock => 120,
            SteelBlank => 90,
            TurnedSleeve | BearingSleeve => 70,
            Basketball => 62,
            Ham | Bacon | SaladGreens | Mushrooms => 25,
            Egg | Orange => 15,
            CoffeeGrounds | ConvenienceSandwich => 30,
            BrewedCoffee | OrangeJuice => 35,
            PreparedBreakfast => 45,
            GamingHandheld => 35,
            Toothbrush => 4,
            MokaPot => 60,
            Milk => 100,
            Meat => 50,
            Manure => 200,
            FishFillet => 45,
            PastaPack => 50,
            CraftSoda => 40,
            PastryBox => 35,
            OliveOil => 75,
            ColdMedicine => 12,
            Shampoo => 45,
            Detergent => 120,
            WinterCoat => 150,
            RainBoots => 130,
            Umbrella => 45,
            BedLinens => 140,
            LightBulb => 10,
            BatteryPack => 25,
            CastIronPan => 220,
            CutFlowers => 30,
        }
    }

    /// Physical mass in grams for encumbrance tracking.
    pub const fn mass_g(self) -> u32 {
        use ItemKind::*;
        match self {
            DepositSlip | AdmissionTicket => 5,
            Pencil | BlankPaper => 10,
            Toothbrush => 40,
            ReadingGuide => 30,
            Bandage | Spool | Igniter => 100,
            Egg | Orange => 150,
            Apple | Soap | Cloth | Notebook | Popcorn => 200,
            WaterMeasure | CeramicPlate | Ham | Bacon | SaladGreens | Mushrooms => 250,
            MusicDisc | CoffeeGrounds | ConvenienceSandwich => 300,
            BrewedCoffee | OrangeJuice | GamingHandheld => 350,
            StonewareMug | Nails | CoinRoll | Tea | Bread => 400,
            PreparedBreakfast => 450,
            Beans | UnfiredMug | GlazedBowl | Fiber | Antiseptic | LocalNewspaper
            | DailyNewspaper | VideoCassette | SnowGlobe | PictureBook | Magazine | Paperback
            | Meat => 500,
            MokaPot => 600,
            Basketball => 620,
            TurnedSleeve | BearingSleeve => 700,
            PortableCdPlayer => 800,
            SteelBlank => 900,
            PhotoBook | ReferenceBook | FruitMash | Preserves | Wrench | EarthenwareJug
            | FilmCan | Clay | CrudeSoyOil | Milk => 1_000,
            SteelStock => 1_200,
            Board | RoughBoard | Manure => 2_000,
            Timber | CornGrain | SoybeanMeal | PelletedFeed => 3_000,
            ColdMedicine | LightBulb => 120,
            BatteryPack => 240,
            CutFlowers => 300,
            PastryBox => 350,
            CraftSoda => 400,
            FishFillet | Shampoo | Umbrella => 450,
            PastaPack => 500,
            OliveOil => 750,
            Detergent => 1_200,
            RainBoots => 1_300,
            BedLinens => 1_400,
            WinterCoat => 1_500,
            CastIronPan => 2_200,
        }
    }

    /// Physical displacement volume in millilitres for container/bag encumbrance.
    pub const fn volume_ml(self) -> u32 {
        use ItemKind::*;
        match self {
            DepositSlip | AdmissionTicket => 5,
            Pencil | BlankPaper => 15,
            Toothbrush => 60,
            ReadingGuide => 50,
            Bandage | Spool | Igniter => 150,
            Egg | Orange | Apple => 220,
            Soap | Cloth | Notebook => 250,
            WaterMeasure | BrewedCoffee | OrangeJuice => 300,
            MusicDisc | CoffeeGrounds | Ham | Bacon | SaladGreens | Mushrooms => 350,
            StonewareMug | CeramicPlate | ConvenienceSandwich | GamingHandheld => 450,
            Popcorn | Tea | Bread | Beans | PreparedBreakfast | Meat => 550,
            MokaPot | PortableCdPlayer | Paperback | Magazine | LocalNewspaper | DailyNewspaper => {
                700
            }
            UnfiredMug | GlazedBowl | VideoCassette | SnowGlobe | PictureBook | Antiseptic
            | Nails | CoinRoll => 750,
            PhotoBook | ReferenceBook | FruitMash | Preserves | Wrench | EarthenwareJug
            | FilmCan | Clay | CrudeSoyOil | Milk => 1_100,
            Fiber | SteelBlank | TurnedSleeve | BearingSleeve => 1_200,
            SteelStock => 1_500,
            Manure => 3_500,
            Board | RoughBoard | Basketball => 5_000,
            Timber | CornGrain | SoybeanMeal | PelletedFeed => 7_500,
            ColdMedicine | BatteryPack => 180,
            LightBulb => 220,
            CraftSoda | Shampoo | FishFillet => 450,
            OliveOil | PastaPack => 700,
            PastryBox | Umbrella | CutFlowers => 900,
            Detergent => 1_400,
            CastIronPan => 1_800,
            RainBoots => 2_400,
            BedLinens => 2_800,
            WinterCoat => 3_200,
        }
    }

    pub const fn is_reading_material(self) -> bool {
        matches!(
            self,
            Self::LocalNewspaper
                | Self::DailyNewspaper
                | Self::PictureBook
                | Self::Magazine
                | Self::Paperback
                | Self::PhotoBook
                | Self::ReferenceBook
                | Self::ReadingGuide
        )
    }

    pub(crate) const fn individually_tracked(self) -> bool {
        matches!(
            self,
            Self::LocalNewspaper
                | Self::DailyNewspaper
                | Self::VideoCassette
                | Self::SnowGlobe
                | Self::PictureBook
                | Self::Magazine
                | Self::Paperback
                | Self::PortableCdPlayer
                | Self::PhotoBook
                | Self::MusicDisc
        )
    }
}

impl StockContainer {
    pub fn weight_capacity(&self) -> Option<u16> {
        self.weight_limit
            .or_else(|| self.wall_mounted.then_some(SHELF_WEIGHT))
    }

    pub fn contents_weight_hundredths(&self) -> u32 {
        self.stacks
            .iter()
            .map(|s| u32::from(s.quantity) * u32::from(s.item.weight_hundredths()))
            .sum()
    }

    pub fn can_hold_one(&self, item: ItemKind) -> bool {
        self.admits(item)
            && if let Some(limit) = self.weight_capacity() {
                self.contents_weight_hundredths() + u32::from(item.weight_hundredths())
                    <= u32::from(limit) * 100
            } else {
                self.has_space()
            }
    }

    /// Mounted ledges select a fixed arrangement family by address and a fullness class by count.
    pub fn wall_shelf_overlay(&self) -> Option<u8> {
        self.wall_mounted.then(|| {
            match self
                .stacks
                .iter()
                .map(|s| u32::from(s.quantity))
                .sum::<u32>()
            {
                0 => 0,
                1..=6 => 1,
                _ => 2,
            }
        })
    }
}

/// Two independent bays. Editions/copies can move between them without rerolling either tray.
pub(super) fn assortment(
    seed: u64,
    building: Point,
    at: Point,
    level: i8,
    bay: usize,
) -> Vec<ItemStack> {
    use ItemKind::*;
    let mut items = if bay.is_multiple_of(2) {
        vec![LocalNewspaper, DailyNewspaper, VideoCassette, SnowGlobe]
    } else {
        vec![
            PictureBook,
            Magazine,
            Magazine,
            Paperback,
            VideoCassette,
            PortableCdPlayer,
            PhotoBook,
            MusicDisc,
        ]
    };
    let family = draw(
        seed,
        &[building.x, building.y, at.x, at.y, i32::from(level)],
    ) % 4;
    if family == 1 {
        if bay.is_multiple_of(2) {
            items.push(Paperback);
        } else {
            items.push(Magazine);
        }
    } else if family == 2 {
        items.pop();
    }
    let mut stacks = BTreeMap::<ItemKind, u16>::new();
    for item in items {
        *stacks.entry(item).or_default() += 1;
    }
    stacks
        .into_iter()
        .map(|(item, quantity)| ItemStack { item, quantity })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{PropRole, RoomKind, storeys::StoreyPosition};

    #[test]
    fn wall_shelves_admit_weight_across_stack_and_count_boundaries() {
        let mut shelf = StockContainer {
            at: StoreyPosition {
                point: Point::new(5, -11),
                level: 1,
            },
            room: RoomKind::Living,
            role: PropRole::Shelf,
            facing: 1,
            stacks: vec![ItemStack {
                item: ItemKind::Magazine,
                quantity: 29,
            }],
            display_capacity: None,
            weight_limit: None,
            wall_mounted: true,
        };
        assert_eq!(shelf.contents_weight_hundredths(), 1450);
        assert!(shelf.can_hold_one(ItemKind::Magazine));
        assert!(!shelf.can_hold_one(ItemKind::PhotoBook));
        shelf.stacks[0].quantity = 30;
        assert!(!shelf.has_space() && !shelf.can_hold_one(ItemKind::Pencil));
        shelf.stacks = vec![ItemStack {
            item: ItemKind::MusicDisc,
            quantity: 49,
        }];
        assert!(shelf.can_hold_one(ItemKind::MusicDisc));
        assert!(!shelf.can_hold_one(ItemKind::Paperback));
        shelf.stacks[0].quantity = 50;
        assert_eq!(shelf.contents_weight_hundredths(), 1500);
        assert!(!shelf.can_hold_one(ItemKind::MusicDisc));
    }
}
