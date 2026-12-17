//! Report 34 (`v25`): *The Bear*-Inspired Culinary Catalog, 7-Axis Flavor Chemistry,
//! Composable Burger Frontier Explorer, Specialty Beverages, Orchard Produce & Cellar Liquors.
//!
//! Pure deterministic worldgen-layer taxonomy with zero impact on frozen `v215` chunks or
//! `commonsense_v1.json` digests. Provides:
//! - 49 canonical dishes, fruits, desserts, specialty drinks & cellar liquors spanning 6 frontiers.
//! - Deterministic 7-axis [`FlavorVector`] (`salt`, `fat`, `acid`, `heat`, `sweet`, `bitter`, `umami`).
//! - Generative [`compose_custom_burger`] explorer combining bun × patty/dry-age × sear × cheese ×
//!   pickle/allium × signature sauce into a balance-scored craft burger.
//! - Deterministic [`score_flavor_pairing`] evaluating dish + beverage/liquor culinary synergy.

use serde::Serialize;

/// Six culinary frontiers spanning ordinary daily meals to Michelin-pass gastronomy.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum DishCategory {
    BurgerFrontier,
    GastronomyMain,
    OrdinaryHomeMeal,
    PastryDessert,
    OrchardFruit,
    SpecialtyBeverage,
    CellarLiquor,
}

/// Kitchen craft complexity tier required to execute a dish cleanly.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CraftTier {
    HomeCook,
    LineCook,
    SousChef,
    MichelinPass,
}

/// Primary culinary transformation technique driving flavor chemistry.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum CookingTechnique {
    MaillardSear,
    DryAge,
    Braise,
    Smoke,
    SousVide,
    Ferment,
    Emulsify,
    Laminate,
    TemperChocolate,
    DistillBarrelAge,
    EspressoPull,
    ClarifyPunch,
    RawFresh,
}

/// Classic Escoffier / *The Bear* kitchen brigade station owning execution.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum BrigadeStation {
    Grillardin,
    Saucier,
    GardeManger,
    Patissier,
    BaristaSommelier,
    Expediter,
}

/// Regional farm-to-pass agricultural or artisanal producer feeding the cold chain.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum SupplyProducerKind {
    Orchard,
    Ranch,
    Dairy,
    BakeryMill,
    Roastery,
    WineryDistillery,
    MarketGarden,
    Fishery,
}

/// Seven-axis sensory flavor vector (each axis in `0..=100`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct FlavorVector {
    pub salt: u8,
    pub fat: u8,
    pub acid: u8,
    pub heat: u8,
    pub sweet: u8,
    pub bitter: u8,
    pub umami: u8,
}

impl FlavorVector {
    pub const fn new(
        salt: u8,
        fat: u8,
        acid: u8,
        heat: u8,
        sweet: u8,
        bitter: u8,
        umami: u8,
    ) -> Self {
        Self {
            salt,
            fat,
            acid,
            heat,
            sweet,
            bitter,
            umami,
        }
    }

    /// Richness index combining lipid coating (`fat`) and savory depth (`umami`).
    pub const fn richness(self) -> u16 {
        (self.fat as u16 + self.umami as u16) / 2
    }

    /// Brightness index combining crisp acidity and subtle bitterness.
    pub const fn brightness(self) -> u16 {
        (self.acid as u16 * 3 + self.bitter as u16) / 4
    }

    /// Culinary equilibrium score (`0..=100`): rewards tension between richness and brightness/salt
    /// rather than one-note flat dishes.
    pub fn balance_score(self) -> u8 {
        let rich = self.richness() as i32;
        let bright = self.brightness() as i32;
        let spread = (rich - bright).abs();
        let active_axes = [
            self.salt,
            self.fat,
            self.acid,
            self.heat,
            self.sweet,
            self.bitter,
            self.umami,
        ]
        .into_iter()
        .filter(|&v| v >= 20)
        .count() as i32;
        let tension_bonus = if rich >= 45 && self.acid >= 25 { 16 } else { 4 };
        let sweet_acid_bonus = if self.sweet >= 45 && (self.acid >= 25 || self.bitter >= 25) {
            14
        } else {
            0
        };
        let raw = 58 + active_axes * 5 + tension_bonus + sweet_acid_bonus - (spread / 3);
        raw.clamp(35, 100) as u8
    }
}

/// Canonical dish, produce, pastry, beverage, or cellar liquor specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DishSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub category: DishCategory,
    pub tier: CraftTier,
    pub technique: CookingTechnique,
    pub station: BrigadeStation,
    pub primary_producer: SupplyProducerKind,
    pub secondary_producer: SupplyProducerKind,
    pub flavor: FlavorVector,
    /// Alcohol by volume in tenths of a percent (`0` = zero-proof; `460` = `46.0%` ABV).
    pub abv_tenths: u16,
    /// Ideal serving temperature in Celsius (`-8` sorbet, `6` chilled cider, `68` hot entree).
    pub serve_temp_c: i16,
    pub calories: u16,
    pub prep_minutes: u8,
    pub wholesale_cost_cents: u32,
    pub menu_price_cents: u32,
    pub tasting_notes: &'static str,
}

impl DishSpec {
    pub const fn is_drink(&self) -> bool {
        matches!(
            self.category,
            DishCategory::SpecialtyBeverage | DishCategory::CellarLiquor
        )
    }

    pub const fn is_alcoholic(&self) -> bool {
        self.abv_tenths > 0
    }

    /// Standard alcoholic drinks (~14 g ethanol) per single serving, in tenths (`10` = 1.0 drink).
    pub const fn standard_drinks_tenths(&self) -> u16 {
        if self.abv_tenths == 0 {
            0
        } else if self.abv_tenths >= 300 {
            // 1.5 oz / 45 ml spirit or spirit-forward cocktail
            13
        } else if self.abv_tenths >= 115 {
            // 5 oz / 150 ml wine or Champagne
            11
        } else {
            // 10-12 oz strong craft stout
            12
        }
    }
}

/// Complete 49-item catalog covering all 6 requested frontiers.
pub const CANONICAL_CATALOG: &[DishSpec] = &[
    // =========================================================================
    // 1. BURGER FRONTIER EXPLORER (8 canonical regional & craft burgers)
    // =========================================================================
    DishSpec {
        id: "chicago_double_smash",
        title: "Chicago Double Lacy-Edge Smashburger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(72, 78, 42, 18, 24, 14, 88),
        abv_tenths: 0,
        serve_temp_c: 68,
        calories: 790,
        prep_minutes: 6,
        wholesale_cost_cents: 420,
        menu_price_cents: 1550,
        tasting_notes: "Lacy caramelized 75/25 chuck crust, steamed potato bun, American melt, crisp dill chips & tangy house sauce",
    },
    DishSpec {
        id: "oklahoma_fried_onion_burger",
        title: "Oklahoma Paper-Thin Fried Onion Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(68, 74, 34, 12, 48, 18, 86),
        abv_tenths: 0,
        serve_temp_c: 70,
        calories: 760,
        prep_minutes: 7,
        wholesale_cost_cents: 390,
        menu_price_cents: 1450,
        tasting_notes: "Shaved sweet yellow onion pressed straight into sizzling beef on cast iron, steamed bun & yellow mustard",
    },
    DishSpec {
        id: "wisconsin_butter_burger",
        title: "Wisconsin Cultured-Butter & Sharp Cheddar Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Dairy,
        secondary_producer: SupplyProducerKind::Ranch,
        flavor: FlavorVector::new(70, 92, 28, 10, 26, 10, 82),
        abv_tenths: 0,
        serve_temp_c: 66,
        calories: 880,
        prep_minutes: 7,
        wholesale_cost_cents: 460,
        menu_price_cents: 1650,
        tasting_notes: "Whipped cultured alpine butter melting under seared prime chuck and 3-year sharp cheddar on toasted brioche",
    },
    DishSpec {
        id: "green_chile_hatch_smokehouse",
        title: "Hatch Green Chile Smokehouse Brisket Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Smoke,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(70, 72, 40, 74, 28, 22, 85),
        abv_tenths: 0,
        serve_temp_c: 68,
        calories: 830,
        prep_minutes: 9,
        wholesale_cost_cents: 510,
        menu_price_cents: 1850,
        tasting_notes: "Fire-blistered New Mexico Hatch chiles, applewood-smoked brisket blend, pepper jack & chipotle lime crema",
    },
    DishSpec {
        id: "dry_aged_bistro_au_poivre",
        title: "45-Day Dry-Aged Bistro Steakhouse Au Poivre Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::DryAge,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(74, 84, 38, 44, 30, 28, 96),
        abv_tenths: 0,
        serve_temp_c: 64,
        calories: 910,
        prep_minutes: 11,
        wholesale_cost_cents: 840,
        menu_price_cents: 2650,
        tasting_notes: "45-day dry-aged prime rib-cap, Tellicherry black pepper crust, Gruyere fondue, cognac-shallot jam & demi-brioche",
    },
    DishSpec {
        id: "wagyu_truffle_umami_burger",
        title: "Seared Wagyu, Roasted Maitake & Black Garlic Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(66, 90, 36, 14, 32, 20, 98),
        abv_tenths: 0,
        serve_temp_c: 65,
        calories: 940,
        prep_minutes: 10,
        wholesale_cost_cents: 920,
        menu_price_cents: 2900,
        tasting_notes: "Marbled Wagyu short-rib patty, crisp roasted maitake mushrooms, fermented black garlic aioli & pickled shallots",
    },
    DishSpec {
        id: "korean_gochujang_kimchi_burger",
        title: "Seoul Fermented Kimchi & Gochujang Glaze Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::MarketGarden,
        secondary_producer: SupplyProducerKind::Ranch,
        flavor: FlavorVector::new(74, 68, 66, 72, 42, 16, 92),
        abv_tenths: 0,
        serve_temp_c: 66,
        calories: 780,
        prep_minutes: 8,
        wholesale_cost_cents: 490,
        menu_price_cents: 1800,
        tasting_notes: "Crunchy aged napa kimchi slaw, smoky-sweet gochujang glaze, toasted sesame kewpie & Hokkaido milk bun",
    },
    DishSpec {
        id: "alpine_venison_raclette_burger",
        title: "Alpine Peak Castle Venison & Melted Raclette Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(72, 76, 48, 22, 36, 20, 90),
        abv_tenths: 0,
        serve_temp_c: 66,
        calories: 840,
        prep_minutes: 10,
        wholesale_cost_cents: 690,
        menu_price_cents: 2350,
        tasting_notes: "Highland venison & heritage pork belly grind, scraped alpine raclette, juniper-lingonberry gastrique & pretzel bun",
    },
    // =========================================================================
    // 2. THE BEAR BRIGADE CLASSICS, FINE GASTRONOMY & ORDINARY DAILY MEALS (10)
    // =========================================================================
    DishSpec {
        id: "chicago_italian_beef",
        title: "The Original Beef — Dipped Chicago Italian Beef",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::Braise,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(80, 68, 56, 62, 18, 16, 92),
        abv_tenths: 0,
        serve_temp_c: 72,
        calories: 820,
        prep_minutes: 5,
        wholesale_cost_cents: 440,
        menu_price_cents: 1500,
        tasting_notes: "14-hour roasted oregano-garlic jus shaved thin on crusty roll, dipped wet with hot olive-oil giardiniera",
    },
    DishSpec {
        id: "family_meal_bucatini_pomodoro",
        title: "The Bear Family-Meal Bucatini Pomodoro & Basil Oil",
        category: DishCategory::OrdinaryHomeMeal,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::Emulsify,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::MarketGarden,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(62, 54, 60, 18, 38, 14, 84),
        abv_tenths: 0,
        serve_temp_c: 74,
        calories: 640,
        prep_minutes: 9,
        wholesale_cost_cents: 280,
        menu_price_cents: 1400,
        tasting_notes: "Slow-simmered San Marzano tomatoes, confit garlic butter emulsion, torn sweet basil & aged Parmigiano",
    },
    DishSpec {
        id: "seven_fishes_short_rib_risotto",
        title: "Cola-Braised Short Rib & Saffron Carnaroli Risotto",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Braise,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(70, 82, 42, 16, 36, 18, 96),
        abv_tenths: 0,
        serve_temp_c: 70,
        calories: 890,
        prep_minutes: 14,
        wholesale_cost_cents: 1050,
        menu_price_cents: 3800,
        tasting_notes: "Glossy lacquered beef short rib over wave-textured saffron risotto finished with lemon-parsley gremolata",
    },
    DishSpec {
        id: "honey_butter_parker_house_rolls",
        title: "Laminated Honey-Butter & Sea-Salt Parker House Rolls",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Laminate,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::BakeryMill,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(56, 74, 16, 0, 48, 6, 44),
        abv_tenths: 0,
        serve_temp_c: 58,
        calories: 420,
        prep_minutes: 6,
        wholesale_cost_cents: 190,
        menu_price_cents: 1100,
        tasting_notes: "Feather-light golden pull-apart brioche folds glazed warm with wildflower honey butter and Maldon salt",
    },
    DishSpec {
        id: "seared_scallop_beurre_blanc",
        title: "Hard-Seared U-10 Scallop, Champagne Beurre Blanc & Roe",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Emulsify,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::Fishery,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(66, 72, 58, 8, 34, 10, 90),
        abv_tenths: 0,
        serve_temp_c: 66,
        calories: 480,
        prep_minutes: 8,
        wholesale_cost_cents: 1280,
        menu_price_cents: 4200,
        tasting_notes: "Deep bronze Maillard crust, translucent sweet center, velvety shallot-Champagne butter & popping trout roe",
    },
    DishSpec {
        id: "duck_confit_cherry_gastrique",
        title: "Crispy Duck Leg Confit & Morello Cherry Gastrique",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::SousVide,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(68, 84, 62, 14, 46, 20, 88),
        abv_tenths: 0,
        serve_temp_c: 68,
        calories: 810,
        prep_minutes: 12,
        wholesale_cost_cents: 980,
        menu_price_cents: 3600,
        tasting_notes: "Shatteringly crisp duck skin, melting confit meat, tart-sweet Morello cherry vinegar glaze & roasted parsnip",
    },
    DishSpec {
        id: "alpine_venison_wellington",
        title: "Peak Castle Heritage Banquet Venison Wellington",
        category: DishCategory::GastronomyMain,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Laminate,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(72, 80, 34, 18, 22, 18, 94),
        abv_tenths: 0,
        serve_temp_c: 65,
        calories: 920,
        prep_minutes: 16,
        wholesale_cost_cents: 1450,
        menu_price_cents: 4800,
        tasting_notes: "Juniper-cured alpine venison loin wrapped in porcini duxelles and golden laminated puff pastry with port jus",
    },
    DishSpec {
        id: "everyday_cast_iron_shakshuka",
        title: "Weekday Home Cast-Iron Tomato & Pasture Egg Shakshuka",
        category: DishCategory::OrdinaryHomeMeal,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::Braise,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::MarketGarden,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(58, 52, 62, 46, 30, 14, 72),
        abv_tenths: 0,
        serve_temp_c: 70,
        calories: 510,
        prep_minutes: 11,
        wholesale_cost_cents: 290,
        menu_price_cents: 1350,
        tasting_notes: "Spiced cumin-paprika heirloom tomato skillet, runny jammy farm eggs, crumbled feta & grilled sourdough",
    },
    DishSpec {
        id: "corner_tonkotsu_ramen",
        title: "Corner Noodle Shop 18-Hour Tonkotsu & Black Garlic Ramen",
        category: DishCategory::OrdinaryHomeMeal,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::Braise,
        station: BrigadeStation::Saucier,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(78, 80, 26, 32, 20, 18, 96),
        abv_tenths: 0,
        serve_temp_c: 78,
        calories: 860,
        prep_minutes: 7,
        wholesale_cost_cents: 410,
        menu_price_cents: 1650,
        tasting_notes: "Silky collagen-rich pork bone broth, torched chashu belly, marinated ajitama egg, springy alkaline noodles",
    },
    DishSpec {
        id: "sunday_roast_chicken_jus",
        title: "Sunday Family Dry-Brined Roast Chicken & Tarragon Jus",
        category: DishCategory::OrdinaryHomeMeal,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(66, 66, 34, 10, 22, 10, 84),
        abv_tenths: 0,
        serve_temp_c: 72,
        calories: 710,
        prep_minutes: 14,
        wholesale_cost_cents: 480,
        menu_price_cents: 2100,
        tasting_notes: "Crisp-skinned pasture bird over schmaltz-roasted carrots & shallots with bright lemon-tarragon pan jus",
    },
    // =========================================================================
    // 3. MARCUS'S PATISSERIE & DESSERT LAB (8 craft pastries & desserts)
    // =========================================================================
    DishSpec {
        id: "copenhagen_chocolate_cake",
        title: "Marcus's Copenhagen Layered Valrhona Chocolate Cake",
        category: DishCategory::PastryDessert,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::TemperChocolate,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Dairy,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(30, 76, 20, 4, 78, 56, 32),
        abv_tenths: 0,
        serve_temp_c: 18,
        calories: 590,
        prep_minutes: 6,
        wholesale_cost_cents: 380,
        menu_price_cents: 1650,
        tasting_notes: "70% dark chocolate ganache layers, smoked Maldon chocolate feuilletine crunch & velvet espresso crema",
    },
    DishSpec {
        id: "caramelized_honey_brioche_donut",
        title: "24-Hour Cold-Ferment Burnt-Honey Brioche Donut",
        category: DishCategory::PastryDessert,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::BakeryMill,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(28, 70, 18, 0, 82, 22, 24),
        abv_tenths: 0,
        serve_temp_c: 26,
        calories: 520,
        prep_minutes: 5,
        wholesale_cost_cents: 220,
        menu_price_cents: 950,
        tasting_notes: "Cloud-soft sourdough brioche piped full of scorched wildflower-honey diplomat cream under crackled glaze",
    },
    DishSpec {
        id: "burnt_basque_cheesecake",
        title: "San Sebastian Blistered Burnt Basque Cheesecake",
        category: DishCategory::PastryDessert,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Dairy,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(32, 82, 34, 0, 72, 30, 28),
        abv_tenths: 0,
        serve_temp_c: 16,
        calories: 560,
        prep_minutes: 4,
        wholesale_cost_cents: 310,
        menu_price_cents: 1400,
        tasting_notes: "Deep mahogany caramelized top contrasting molten vanilla-bean custard center with tart berry compote",
    },
    DishSpec {
        id: "sicilian_pistachio_cannoli",
        title: "Filled-to-Order Bronte Pistachio & Ricotta Cannoli",
        category: DishCategory::PastryDessert,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Emulsify,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Dairy,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(24, 62, 26, 0, 76, 18, 22),
        abv_tenths: 0,
        serve_temp_c: 14,
        calories: 440,
        prep_minutes: 4,
        wholesale_cost_cents: 270,
        menu_price_cents: 1200,
        tasting_notes: "Blistered Marsala-dough shell piped crisp with whipped sheep-milk ricotta, roasted pistachio & candied blood orange",
    },
    DishSpec {
        id: "caramelized_tarte_tatin",
        title: "Warm Salted-Caramel Honeycrisp Tarte Tatin",
        category: DishCategory::PastryDessert,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Laminate,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(34, 66, 48, 6, 78, 24, 18),
        abv_tenths: 0,
        serve_temp_c: 48,
        calories: 530,
        prep_minutes: 7,
        wholesale_cost_cents: 290,
        menu_price_cents: 1450,
        tasting_notes: "Amber butter-caramelized alpine apples over shattering inverted puff pastry with cool cultured creme fraiche",
    },
    DishSpec {
        id: "yuzu_basil_granita_sorbet",
        title: "Chilled Yuzu, Garden Basil & Lime Leaf Granita Sorbet",
        category: DishCategory::PastryDessert,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::ClarifyPunch,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(12, 6, 86, 6, 62, 22, 10),
        abv_tenths: 0,
        serve_temp_c: -8,
        calories: 190,
        prep_minutes: 3,
        wholesale_cost_cents: 210,
        menu_price_cents: 1150,
        tasting_notes: "Electric aromatic Japanese yuzu snow layered with emerald sweet-basil oil — crisp palate reset",
    },
    DishSpec {
        id: "classic_mascarpone_tiramisu",
        title: "Single-Origin Espresso & Marsala Zabaglione Tiramisu",
        category: DishCategory::PastryDessert,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::Emulsify,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::Dairy,
        secondary_producer: SupplyProducerKind::Roastery,
        flavor: FlavorVector::new(20, 72, 18, 0, 74, 52, 24),
        abv_tenths: 25,
        serve_temp_c: 10,
        calories: 510,
        prep_minutes: 4,
        wholesale_cost_cents: 280,
        menu_price_cents: 1350,
        tasting_notes: "Espresso-drenched ladyfingers, airy Marsala-scented mascarpone zabaglione & bittersweet Dutch cocoa snow",
    },
    DishSpec {
        id: "breton_kouign_amann",
        title: "Caramelized Cultured-Butter Breton Kouign-Amann",
        category: DishCategory::PastryDessert,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Laminate,
        station: BrigadeStation::Patissier,
        primary_producer: SupplyProducerKind::BakeryMill,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(44, 84, 16, 0, 76, 18, 22),
        abv_tenths: 0,
        serve_temp_c: 32,
        calories: 470,
        prep_minutes: 4,
        wholesale_cost_cents: 180,
        menu_price_cents: 750,
        tasting_notes: "Crisp glass-caramelized sugar crust folding dozens of salted Brittany-style butter pastry layers",
    },
    // =========================================================================
    // 4. SEASONAL ORCHARD FRUITS & BOTANICAL PRODUCE (8 heirloom varieties)
    // =========================================================================
    DishSpec {
        id: "honeycrisp_alpine_apple",
        title: "Crisp Orchard-Picked Honeycrisp Apple",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(2, 2, 64, 0, 72, 10, 6),
        abv_tenths: 0,
        serve_temp_c: 10,
        calories: 95,
        prep_minutes: 1,
        wholesale_cost_cents: 65,
        menu_price_cents: 300,
        tasting_notes: "Explosive frost-sweetened crunch balancing bright malic acidity and fragrant orchard honey",
    },
    DishSpec {
        id: "sicilian_blood_orange",
        title: "Ruby Sicilian Tarocco Blood Orange",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(2, 2, 76, 0, 68, 22, 8),
        abv_tenths: 0,
        serve_temp_c: 10,
        calories: 80,
        prep_minutes: 2,
        wholesale_cost_cents: 95,
        menu_price_cents: 400,
        tasting_notes: "Crimson anthocyanin juice bursting with raspberry-citrus perfume and bittersweet zest",
    },
    DishSpec {
        id: "black_mission_fig",
        title: "Sun-Split Black Mission Figs with Flaky Salt",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(10, 8, 28, 0, 84, 14, 16),
        abv_tenths: 0,
        serve_temp_c: 16,
        calories: 115,
        prep_minutes: 2,
        wholesale_cost_cents: 160,
        menu_price_cents: 650,
        tasting_notes: "Jammy crimson interior dripping wild berry nectar with tender seeded crunch",
    },
    DishSpec {
        id: "morello_tart_cherry",
        title: "Bowl of Chilled Morello & Rainier Orchard Cherries",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(2, 2, 74, 0, 66, 20, 10),
        abv_tenths: 0,
        serve_temp_c: 8,
        calories: 90,
        prep_minutes: 1,
        wholesale_cost_cents: 145,
        menu_price_cents: 600,
        tasting_notes: "Deep ruby skin snapping into bright wine-like tart juice and subtle almond-pit aroma",
    },
    DishSpec {
        id: "sun_ripened_white_peach",
        title: "Tree-Ripened Fragrant White Orchard Peach",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(2, 4, 42, 0, 84, 8, 8),
        abv_tenths: 0,
        serve_temp_c: 14,
        calories: 75,
        prep_minutes: 1,
        wholesale_cost_cents: 110,
        menu_price_cents: 450,
        tasting_notes: "Velvet rose-blushed skin, floral jasmine perfume and melting low-acid nectar",
    },
    DishSpec {
        id: "wild_alpine_bilberry",
        title: "Foraged Wild Alpine Bilberries & Lemon Thyme",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(4, 4, 62, 0, 60, 24, 14),
        abv_tenths: 0,
        serve_temp_c: 8,
        calories: 85,
        prep_minutes: 2,
        wholesale_cost_cents: 190,
        menu_price_cents: 750,
        tasting_notes: "Intense indigo mountain berries packed with forest tannin, crisp acidity and pine-meadow brightness",
    },
    DishSpec {
        id: "alfonso_gold_mango",
        title: "Alfonso Saffron-Gold Mango with Lime & Tajin",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(20, 8, 54, 24, 86, 6, 12),
        abv_tenths: 0,
        serve_temp_c: 10,
        calories: 135,
        prep_minutes: 3,
        wholesale_cost_cents: 170,
        menu_price_cents: 650,
        tasting_notes: "Silky fiberless tropical nectar awakened by squeezed key lime and mild chili-salt spark",
    },
    DishSpec {
        id: "heirloom_brandywine_tomato",
        title: "Heirloom Brandywine Tomato, Olive Oil & Flaky Salt",
        category: DishCategory::OrchardFruit,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::GardeManger,
        primary_producer: SupplyProducerKind::MarketGarden,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(38, 34, 66, 4, 44, 12, 78),
        abv_tenths: 0,
        serve_temp_c: 18,
        calories: 145,
        prep_minutes: 3,
        wholesale_cost_cents: 150,
        menu_price_cents: 800,
        tasting_notes: "Sun-warmed ribbed pink heirloom slices glossed with grassy cold-pressed olive oil and sea salt",
    },
    // =========================================================================
    // 5. SPECIALTY NON-ALCOHOLIC BEVERAGES (7 cafe & zero-proof craft drinks)
    // =========================================================================
    DishSpec {
        id: "ethiopian_single_origin_pourover",
        title: "Washed Ethiopian Yirgacheffe V60 Pour-Over",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::EspressoPull,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Roastery,
        secondary_producer: SupplyProducerKind::Roastery,
        flavor: FlavorVector::new(2, 6, 58, 0, 26, 64, 14),
        abv_tenths: 0,
        serve_temp_c: 68,
        calories: 5,
        prep_minutes: 4,
        wholesale_cost_cents: 110,
        menu_price_cents: 650,
        tasting_notes: "Tea-like clarity bursting with bergamot blossom, white peach acidity & clean cocoa finish",
    },
    DishSpec {
        id: "velvet_double_cortado",
        title: "Velvet Double Ristretto & Microfoam Cortado",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::EspressoPull,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Roastery,
        secondary_producer: SupplyProducerKind::Dairy,
        flavor: FlavorVector::new(6, 44, 24, 0, 34, 68, 22),
        abv_tenths: 0,
        serve_temp_c: 62,
        calories: 85,
        prep_minutes: 3,
        wholesale_cost_cents: 105,
        menu_price_cents: 550,
        tasting_notes: "Syrupy caramel-hazelnut double ristretto cut 1:1 with silky textured pasture whole milk",
    },
    DishSpec {
        id: "ceremonial_uji_matcha",
        title: "Hand-Whisked Ceremonial Uji First-Harvest Matcha",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Emulsify,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Roastery,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(8, 14, 18, 0, 28, 62, 66),
        abv_tenths: 0,
        serve_temp_c: 74,
        calories: 25,
        prep_minutes: 3,
        wholesale_cost_cents: 185,
        menu_price_cents: 750,
        tasting_notes: "Jade-green bamboo-whisked foam brimming with sweet marine umami and calm grassy astringency",
    },
    DishSpec {
        id: "moroccan_cardamom_mint_tea",
        title: "Steeped Gunpowder Green Tea, Crushed Cardamom & Mint",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::ClarifyPunch,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::MarketGarden,
        secondary_producer: SupplyProducerKind::Roastery,
        flavor: FlavorVector::new(2, 2, 28, 12, 46, 38, 12),
        abv_tenths: 0,
        serve_temp_c: 76,
        calories: 45,
        prep_minutes: 4,
        wholesale_cost_cents: 90,
        menu_price_cents: 550,
        tasting_notes: "High-poured aromatic spearmint & green cardamom infusion soothing rich or spiced dishes",
    },
    DishSpec {
        id: "ginger_hibiscus_craft_shrub",
        title: "Sparkling Crushed Ginger, Hibiscus & Apple Vinegar Shrub",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(6, 0, 82, 34, 48, 28, 8),
        abv_tenths: 0,
        serve_temp_c: 4,
        calories: 95,
        prep_minutes: 3,
        wholesale_cost_cents: 135,
        menu_price_cents: 800,
        tasting_notes: "Ruby crimson zero-proof tonic with biting ginger heat and crisp fermented fruit acidity cutting burger fat",
    },
    DishSpec {
        id: "yuzu_rosemary_botanical_spritz",
        title: "Zero-Proof Yuzu, Charred Rosemary & Gentian Spritz",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::ClarifyPunch,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(8, 0, 78, 8, 34, 54, 10),
        abv_tenths: 0,
        serve_temp_c: 4,
        calories: 70,
        prep_minutes: 3,
        wholesale_cost_cents: 165,
        menu_price_cents: 950,
        tasting_notes: "Effervescent alpine botanical aperitivo balancing bitter gentian root, citrus sparkle and smoked herb",
    },
    DishSpec {
        id: "spiced_honeycrisp_orchard_cider",
        title: "Unfiltered Cold-Pressed Honeycrisp & Cinnamon Cider",
        category: DishCategory::SpecialtyBeverage,
        tier: CraftTier::HomeCook,
        technique: CookingTechnique::RawFresh,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::Orchard,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(4, 2, 62, 16, 68, 18, 8),
        abv_tenths: 0,
        serve_temp_c: 6,
        calories: 140,
        prep_minutes: 2,
        wholesale_cost_cents: 120,
        menu_price_cents: 650,
        tasting_notes: "Cloudy golden first-press orchard juice brightened with crisp apple tannin and warm clove-cinnamon",
    },
    // =========================================================================
    // 6. CELLAR WINES, CRAFT BEER & SPIRITS / LIQUOR (8 curated pours)
    // =========================================================================
    DishSpec {
        id: "islay_peated_single_malt",
        title: "16-Year Islay Maritime Peated Single-Malt Whisky",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::DistillBarrelAge,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(26, 18, 22, 58, 30, 70, 36),
        abv_tenths: 460,
        serve_temp_c: 19,
        calories: 115,
        prep_minutes: 2,
        wholesale_cost_cents: 520,
        menu_price_cents: 2200,
        tasting_notes: "Bonfire peat smoke, sea-spray brine, charred oak vanilla & dark dried-fig finish beside a castle hearth",
    },
    DishSpec {
        id: "kentucky_small_batch_bourbon",
        title: "Single-Barrel Charred-Oak Kentucky Bourbon",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::DistillBarrelAge,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor: FlavorVector::new(8, 22, 18, 54, 54, 48, 20),
        abv_tenths: 450,
        serve_temp_c: 19,
        calories: 112,
        prep_minutes: 2,
        wholesale_cost_cents: 360,
        menu_price_cents: 1600,
        tasting_notes: "Toasted caramel corn, baking-spice rye snap, dark cherry and long charred white-oak warmth",
    },
    DishSpec {
        id: "alpine_herbal_amaro",
        title: "Monastery Alpine Mountain-Herb Amaro Digestif",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::DistillBarrelAge,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::MarketGarden,
        flavor: FlavorVector::new(6, 12, 34, 24, 46, 86, 18),
        abv_tenths: 350,
        serve_temp_c: 12,
        calories: 125,
        prep_minutes: 2,
        wholesale_cost_cents: 310,
        menu_price_cents: 1450,
        tasting_notes: "42 mountain botanicals — gentian, alpine wormwood, pine bud & wildflower honey closing a heavy feast",
    },
    DishSpec {
        id: "burgundy_cote_dor_pinot_noir",
        title: "Cote d'Or Old-Vine Burgundy Pinot Noir",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(8, 10, 74, 14, 24, 54, 46),
        abv_tenths: 132,
        serve_temp_c: 15,
        calories: 125,
        prep_minutes: 2,
        wholesale_cost_cents: 580,
        menu_price_cents: 2400,
        tasting_notes: "Silky red cherry, damp forest-floor mushroom umami, vibrant acidity & gossamer fine tannin",
    },
    DishSpec {
        id: "piedmont_barolo_riserva",
        title: "Piedmont Nebbiolo Barolo Riserva",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(10, 14, 78, 18, 20, 76, 48),
        abv_tenths: 140,
        serve_temp_c: 17,
        calories: 130,
        prep_minutes: 3,
        wholesale_cost_cents: 660,
        menu_price_cents: 2700,
        tasting_notes: "Dried rose petals, tar, sour Morello cherry and sculptural gripping tannin built for marbled beef & venison",
    },
    DishSpec {
        id: "brut_champagne_premier_cru",
        title: "Premier Cru Extra-Brut Vintage Champagne",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::MichelinPass,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(12, 16, 88, 4, 20, 26, 36),
        abv_tenths: 125,
        serve_temp_c: 7,
        calories: 100,
        prep_minutes: 2,
        wholesale_cost_cents: 620,
        menu_price_cents: 2500,
        tasting_notes: "Pinpoint chalky mousse, toasted brioche lees & laser green-apple acidity slicing effortlessly through butter & fat",
    },
    DishSpec {
        id: "bourbon_barrel_aged_stout",
        title: "Imperial Bourbon-Barrel-Aged Cacao Nib Stout",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::LineCook,
        technique: CookingTechnique::Ferment,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::Roastery,
        flavor: FlavorVector::new(10, 38, 22, 16, 52, 74, 42),
        abv_tenths: 105,
        serve_temp_c: 11,
        calories: 270,
        prep_minutes: 2,
        wholesale_cost_cents: 260,
        menu_price_cents: 1200,
        tasting_notes: "Velvety roasted-espresso malt, dark chocolate bitterness & warm vanilla-oak depth made for smashburgers & cake",
    },
    DishSpec {
        id: "smoked_maple_old_fashioned",
        title: "Hickory-Smoked Maple & Angostura Old Fashioned",
        category: DishCategory::CellarLiquor,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::Smoke,
        station: BrigadeStation::BaristaSommelier,
        primary_producer: SupplyProducerKind::WineryDistillery,
        secondary_producer: SupplyProducerKind::Orchard,
        flavor: FlavorVector::new(6, 16, 20, 48, 56, 62, 16),
        abv_tenths: 320,
        serve_temp_c: 4,
        calories: 175,
        prep_minutes: 4,
        wholesale_cost_cents: 340,
        menu_price_cents: 1700,
        tasting_notes: "Stirred rye-bourbon over crystal hand-carved ice, dark amber maple, orange peel oils & aromatic bitters",
    },
];

/// Look up any canonical dish/beverage by slug ID.
pub fn find_dish(id: &str) -> Option<&'static DishSpec> {
    CANONICAL_CATALOG.iter().find(|d| d.id == id)
}

/// Filter canonical dishes by category.
pub fn dishes_in_category(category: DishCategory) -> Vec<&'static DishSpec> {
    CANONICAL_CATALOG
        .iter()
        .filter(|d| d.category == category)
        .collect()
}

// =============================================================================
// COMPOSABLE BURGER FRONTIER EXPLORER GRAMMAR
// =============================================================================

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum BurgerBun {
    SteamedPotato,
    ToastedBrioche,
    PretzelRoll,
    HokkaidoMilkBun,
    SourdoughEnglishMuffin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum PattyBlend {
    ChuckBrisket75_25,
    DryAgedRibCap45Day,
    WagyuShortRib,
    AlpineVenisonPork,
    BlackBeanMaitakePlant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum SearStyle {
    LacyDoubleSmash,
    OklahomaOnionPress,
    ThickBistroMediumRare,
    ApplewoodSmoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum CheeseKind {
    ClassicAmericanMelt,
    AgedSharpCheddar,
    AlpineRaclette,
    GruyereFondue,
    SmokedPepperJack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum PickleAllium {
    CrispDillAndShavedOnion,
    CaramelizedShallotJam,
    FermentedKimchiSlaw,
    PickledJalapenoHatchChile,
    JuniperLingonberryRelish,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum SignatureSauce {
    SmokyTangyHouseSauce,
    BlackGarlicTruffleAioli,
    GochujangSesameKewpie,
    WhippedCulturedHerbButter,
    CognacPeppercornDemi,
}

/// Complete parametric recipe for a custom Burger Frontier Explorer creation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct CraftBurgerSpec {
    pub bun: BurgerBun,
    pub patty: PattyBlend,
    pub sear: SearStyle,
    pub cheese: CheeseKind,
    pub pickle_allium: PickleAllium,
    pub sauce: SignatureSauce,
}

/// Synthesized custom burger evaluation output.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ComposedBurger {
    pub display_name: String,
    pub spec: CraftBurgerSpec,
    pub flavor: FlavorVector,
    pub balance_score: u8,
    pub calories: u16,
    pub wholesale_cost_cents: u32,
    pub suggested_menu_price_cents: u32,
    pub best_non_alcoholic_pairing: &'static str,
    pub best_cellar_pairing: &'static str,
}

#[inline]
fn add_clamp(base: i32, delta: i32) -> u8 {
    (base + delta).clamp(0, 100) as u8
}

/// Deterministically synthesize a craft burger's flavor vector, calories, pricing & top pairings.
pub fn compose_custom_burger(spec: CraftBurgerSpec) -> ComposedBurger {
    let mut salt = 34_i32;
    let mut fat = 36_i32;
    let mut acid = 12_i32;
    let mut heat = 6_i32;
    let mut sweet = 14_i32;
    let mut bitter = 8_i32;
    let mut umami = 42_i32;
    let mut kcal = 310_u16;
    let mut cost = 190_u32;

    let bun_label = match spec.bun {
        BurgerBun::SteamedPotato => {
            sweet += 10;
            kcal += 150;
            cost += 45;
            "Potato-Bun"
        }
        BurgerBun::ToastedBrioche => {
            fat += 10;
            sweet += 14;
            kcal += 190;
            cost += 75;
            "Brioche"
        }
        BurgerBun::PretzelRoll => {
            salt += 12;
            bitter += 8;
            kcal += 185;
            cost += 75;
            "Pretzel"
        }
        BurgerBun::HokkaidoMilkBun => {
            fat += 8;
            sweet += 16;
            kcal += 180;
            cost += 85;
            "Milk-Bun"
        }
        BurgerBun::SourdoughEnglishMuffin => {
            acid += 10;
            bitter += 6;
            kcal += 145;
            cost += 65;
            "Sourdough"
        }
    };

    let patty_label = match spec.patty {
        PattyBlend::ChuckBrisket75_25 => {
            fat += 22;
            umami += 28;
            kcal += 220;
            cost += 180;
            "Chuck-Brisket"
        }
        PattyBlend::DryAgedRibCap45Day => {
            fat += 26;
            umami += 42;
            bitter += 10;
            kcal += 260;
            cost += 460;
            "45-Day Dry-Aged"
        }
        PattyBlend::WagyuShortRib => {
            fat += 36;
            umami += 40;
            sweet += 6;
            kcal += 310;
            cost += 540;
            "Wagyu"
        }
        PattyBlend::AlpineVenisonPork => {
            fat += 16;
            umami += 34;
            bitter += 8;
            kcal += 210;
            cost += 350;
            "Alpine Venison"
        }
        PattyBlend::BlackBeanMaitakePlant => {
            fat += 8;
            umami += 32;
            bitter += 10;
            acid += 6;
            kcal += 165;
            cost += 210;
            "Maitake-Plant"
        }
    };

    match spec.sear {
        SearStyle::LacyDoubleSmash => {
            salt += 12;
            umami += 16;
            bitter += 6;
        }
        SearStyle::OklahomaOnionPress => {
            sweet += 18;
            umami += 14;
            kcal += 35;
        }
        SearStyle::ThickBistroMediumRare => {
            fat += 8;
            umami += 12;
            kcal += 40;
        }
        SearStyle::ApplewoodSmoked => {
            bitter += 12;
            heat += 8;
            umami += 14;
            cost += 40;
        }
    }

    let cheese_label = match spec.cheese {
        CheeseKind::ClassicAmericanMelt => {
            salt += 14;
            fat += 14;
            kcal += 95;
            cost += 55;
            "American"
        }
        CheeseKind::AgedSharpCheddar => {
            salt += 16;
            fat += 14;
            acid += 6;
            umami += 10;
            kcal += 110;
            cost += 85;
            "Sharp Cheddar"
        }
        CheeseKind::AlpineRaclette => {
            salt += 14;
            fat += 18;
            umami += 14;
            kcal += 125;
            cost += 120;
            "Raclette"
        }
        CheeseKind::GruyereFondue => {
            salt += 12;
            fat += 20;
            umami += 16;
            kcal += 130;
            cost += 130;
            "Gruyere"
        }
        CheeseKind::SmokedPepperJack => {
            salt += 12;
            fat += 14;
            heat += 26;
            kcal += 105;
            cost += 75;
            "Pepper Jack"
        }
    };

    match spec.pickle_allium {
        PickleAllium::CrispDillAndShavedOnion => {
            salt += 8;
            acid += 32;
            heat += 6;
            cost += 35;
        }
        PickleAllium::CaramelizedShallotJam => {
            acid += 18;
            sweet += 22;
            umami += 8;
            kcal += 45;
            cost += 65;
        }
        PickleAllium::FermentedKimchiSlaw => {
            salt += 10;
            acid += 42;
            heat += 34;
            umami += 14;
            cost += 70;
        }
        PickleAllium::PickledJalapenoHatchChile => {
            acid += 30;
            heat += 48;
            cost += 60;
        }
        PickleAllium::JuniperLingonberryRelish => {
            acid += 34;
            sweet += 20;
            bitter += 8;
            kcal += 40;
            cost += 95;
        }
    }

    match spec.sauce {
        SignatureSauce::SmokyTangyHouseSauce => {
            acid += 14;
            fat += 8;
            sweet += 8;
            heat += 8;
            kcal += 65;
            cost += 40;
        }
        SignatureSauce::BlackGarlicTruffleAioli => {
            fat += 14;
            umami += 18;
            sweet += 6;
            kcal += 90;
            cost += 125;
        }
        SignatureSauce::GochujangSesameKewpie => {
            fat += 10;
            heat += 24;
            sweet += 12;
            umami += 12;
            kcal += 80;
            cost += 70;
        }
        SignatureSauce::WhippedCulturedHerbButter => {
            fat += 20;
            salt += 6;
            kcal += 110;
            cost += 85;
        }
        SignatureSauce::CognacPeppercornDemi => {
            salt += 8;
            heat += 18;
            umami += 18;
            bitter += 6;
            kcal += 70;
            cost += 110;
        }
    }

    let flavor = FlavorVector::new(
        add_clamp(salt, 0),
        add_clamp(fat, 0),
        add_clamp(acid, 0),
        add_clamp(heat, 0),
        add_clamp(sweet, 0),
        add_clamp(bitter, 0),
        add_clamp(umami, 0),
    );
    let temp_dish = DishSpec {
        id: "custom_burger",
        title: "Custom Frontier Burger",
        category: DishCategory::BurgerFrontier,
        tier: CraftTier::SousChef,
        technique: CookingTechnique::MaillardSear,
        station: BrigadeStation::Grillardin,
        primary_producer: SupplyProducerKind::Ranch,
        secondary_producer: SupplyProducerKind::BakeryMill,
        flavor,
        abv_tenths: 0,
        serve_temp_c: 67,
        calories: kcal,
        prep_minutes: 9,
        wholesale_cost_cents: cost,
        menu_price_cents: ((cost as f32 * 3.15).round() as u32 / 50) * 50,
        tasting_notes: "Custom Burger Frontier creation",
    };

    let best_na = CANONICAL_CATALOG
        .iter()
        .filter(|d| d.category == DishCategory::SpecialtyBeverage)
        .max_by_key(|drink| score_flavor_pairing(&temp_dish, drink).synergy_score)
        .map(|d| d.id)
        .unwrap_or("ginger_hibiscus_craft_shrub");
    let best_cellar = CANONICAL_CATALOG
        .iter()
        .filter(|d| d.category == DishCategory::CellarLiquor)
        .max_by_key(|drink| score_flavor_pairing(&temp_dish, drink).synergy_score)
        .map(|d| d.id)
        .unwrap_or("piedmont_barolo_riserva");

    ComposedBurger {
        display_name: format!("{patty_label} {cheese_label} on {bun_label}"),
        spec,
        flavor,
        balance_score: flavor.balance_score(),
        calories: kcal,
        wholesale_cost_cents: cost,
        suggested_menu_price_cents: temp_dish.menu_price_cents.max(1250),
        best_non_alcoholic_pairing: best_na,
        best_cellar_pairing: best_cellar,
    }
}

// =============================================================================
// 7-AXIS CULINARY PAIRING SYNERGY ENGINE
// =============================================================================

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PairingReport {
    pub dish_id: &'static str,
    pub drink_id: &'static str,
    /// `0..=100` holistic sommelier/barista pairing score.
    pub synergy_score: u8,
    pub palate_rationale: &'static str,
}

/// Evaluate culinary synergy between any dish and any beverage or cellar liquor.
pub fn score_flavor_pairing(dish: &DishSpec, drink: &DishSpec) -> PairingReport {
    let df = dish.flavor;
    let bf = drink.flavor;
    let mut score = 50_i32;
    let mut rationale = "Clean harmonious pairing";

    // 1. Fat-cutting acidity / effervescence (classic gastronomy pillar #1).
    if df.fat >= 65 && bf.acid >= 65 {
        score += 24;
        rationale = "Crisp acidity slices cleanly through rich lipid & Maillard crust";
    } else if df.fat >= 65 && bf.acid < 25 && bf.bitter < 50 {
        score -= 10;
    }

    // 2. Sculptural tannin/bitterness structuring red meat / high umami.
    if df.umami >= 80 && bf.bitter >= 50 && df.heat < 60 {
        score += 18;
        if rationale == "Clean harmonious pairing" {
            rationale = "Firm tannin and roasted bitterness frame deep savory umami";
        }
    }

    // 3. Chili heat tempered by chilled fruit sweetness (never clashing with harsh high-ABV burn!).
    if df.heat >= 55 {
        if bf.sweet >= 42 && drink.serve_temp_c <= 10 && drink.abv_tenths < 150 {
            score += 22;
            rationale = "Chilled fruit sweetness cools chili heat while preserving spice aroma";
        } else if drink.abv_tenths >= 350 {
            score -= 18;
            rationale = "High-proof ethanol amplifies chili heat aggressively";
        }
    }

    // 4. Dessert + roasted coffee / dark stout / alpine amaro contrast.
    if dish.category == DishCategory::PastryDessert {
        if bf.bitter >= 55 {
            score += 24;
            rationale = "Bittersweet roast & herbal structure counterbalances pastry richness";
        } else if bf.acid >= 75 && df.fat >= 60 {
            score += 16;
            rationale = "Bright acidity lifts buttery laminated pastry cleanly";
        }
    }

    // 5. Digestif/whisky hearth ritual & dessert resonance.
    if drink.id == "alpine_herbal_amaro" && df.fat >= 70 {
        score += 12;
    }
    if drink.id == "brut_champagne_premier_cru" && (df.salt >= 60 || df.fat >= 65) {
        score += 10;
    }

    // 6. Mild temperature contrast reward (warm savory food + chilled drink, or pastry + hot coffee).
    if dish.serve_temp_c >= 55 && drink.serve_temp_c <= 16 {
        score += 6;
    } else if dish.category == DishCategory::PastryDessert && drink.serve_temp_c >= 60 {
        score += 8;
    }

    PairingReport {
        dish_id: dish.id,
        drink_id: drink.id,
        synergy_score: score.clamp(15, 100) as u8,
        palate_rationale: rationale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn canonical_catalog_covers_all_six_frontiers_with_unique_ids_and_sane_economics() {
        assert_eq!(CANONICAL_CATALOG.len(), 49);
        let mut ids = BTreeSet::new();
        for dish in CANONICAL_CATALOG {
            assert!(ids.insert(dish.id), "duplicate dish id: {}", dish.id);
            assert!(
                dish.menu_price_cents > dish.wholesale_cost_cents,
                "dish {} has inverted margin",
                dish.id
            );
            assert!(dish.prep_minutes >= 1);
            assert!(!dish.tasting_notes.is_empty());
        }
        assert_eq!(dishes_in_category(DishCategory::BurgerFrontier).len(), 8);
        assert_eq!(dishes_in_category(DishCategory::GastronomyMain).len(), 6);
        assert_eq!(dishes_in_category(DishCategory::OrdinaryHomeMeal).len(), 4);
        assert_eq!(dishes_in_category(DishCategory::PastryDessert).len(), 8);
        assert_eq!(dishes_in_category(DishCategory::OrchardFruit).len(), 8);
        assert_eq!(dishes_in_category(DishCategory::SpecialtyBeverage).len(), 7);
        assert_eq!(dishes_in_category(DishCategory::CellarLiquor).len(), 8);
    }

    #[test]
    fn burger_frontier_explorer_composes_distinct_balanced_craft_burgers() {
        let smash = compose_custom_burger(CraftBurgerSpec {
            bun: BurgerBun::SteamedPotato,
            patty: PattyBlend::ChuckBrisket75_25,
            sear: SearStyle::LacyDoubleSmash,
            cheese: CheeseKind::ClassicAmericanMelt,
            pickle_allium: PickleAllium::CrispDillAndShavedOnion,
            sauce: SignatureSauce::SmokyTangyHouseSauce,
        });
        let alpine = compose_custom_burger(CraftBurgerSpec {
            bun: BurgerBun::PretzelRoll,
            patty: PattyBlend::AlpineVenisonPork,
            sear: SearStyle::ThickBistroMediumRare,
            cheese: CheeseKind::AlpineRaclette,
            pickle_allium: PickleAllium::JuniperLingonberryRelish,
            sauce: SignatureSauce::CognacPeppercornDemi,
        });
        assert_ne!(smash.display_name, alpine.display_name);
        assert!(
            smash.balance_score >= 70,
            "smash balance: {}",
            smash.balance_score
        );
        assert!(
            alpine.balance_score >= 70,
            "alpine balance: {}",
            alpine.balance_score
        );
        assert!(alpine.suggested_menu_price_cents > smash.suggested_menu_price_cents);
        assert!(find_dish(smash.best_non_alcoholic_pairing).is_some());
        assert!(find_dish(alpine.best_cellar_pairing).is_some());
    }

    #[test]
    fn sommelier_pairing_rewards_acid_vs_fat_and_penalizes_high_abv_on_spicy_burger() {
        let wagyu = find_dish("wagyu_truffle_umami_burger").expect("wagyu");
        let champagne = find_dish("brut_champagne_premier_cru").expect("champagne");
        let barolo = find_dish("piedmont_barolo_riserva").expect("barolo");
        let shrub = find_dish("ginger_hibiscus_craft_shrub").expect("shrub");
        let hatch = find_dish("green_chile_hatch_smokehouse").expect("hatch");
        let islay = find_dish("islay_peated_single_malt").expect("islay");
        let cider = find_dish("spiced_honeycrisp_orchard_cider").expect("cider");
        let cake = find_dish("copenhagen_chocolate_cake").expect("cake");
        let cortado = find_dish("velvet_double_cortado").expect("cortado");

        assert!(score_flavor_pairing(wagyu, champagne).synergy_score >= 85);
        assert!(score_flavor_pairing(wagyu, barolo).synergy_score >= 85);
        assert!(score_flavor_pairing(wagyu, shrub).synergy_score >= 80);
        assert!(
            score_flavor_pairing(hatch, cider).synergy_score
                > score_flavor_pairing(hatch, islay).synergy_score,
            "Chilled spiced cider should beat 46% ABV peated whisky on spicy Hatch chile burger"
        );
        assert!(score_flavor_pairing(cake, cortado).synergy_score >= 80);
    }
}
