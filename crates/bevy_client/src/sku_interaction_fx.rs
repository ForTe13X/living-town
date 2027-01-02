//! Per-SKU Interaction FX Pool (`#660` Track C):
//!
//! Zero-VRAM, O(1) data-driven visual, acoustic, and skeletal-gesture feedback shared identically
//! by Protagonist and NPCs across all `87/87` `ItemKind`s and `58/58` HS families (`2,448` SKUs):
//! - Exhaustive `const fn sku_fx_for_item` (`87/87` `ItemKind`s) + `const fn sku_fx_for_hs_family`
//!   (`58/58` HS families) resolving onto `12` composable [`SkuFxArchetype`] profiles.
//! - Zero-VRAM ring-recycled [`SkuVfxPool`] (`MAX_INTERACTION_VFX_PARTICLES = 96`,
//!   `MAX_INTERACTION_LIGHTS = 4`, `<= 28 m` camera cull) reusing `ambient_vfx.rs` unit ico-sphere
//!   & snow/vapor KTX2 materials (`<= 2` shared meshes, `0 B` new texture VRAM).
//! - [`SkuInteractionFxPlugin`] draining `expedition.world.drain_interaction_fx()` in
//!   `SimSet::SyncViews`, emitting [`SpatialInteractionCue`] (`<= 18 m` cull, `0.35 s` per-actor
//!   debounce) and dispatching unified gesture/prop/handoff triggers to [`SkuGestureOverlayQueue`].
#![warn(clippy::unwrap_used)]

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use rustc_hash::FxHashMap;
use sandbox_world::{
    WeatherKind,
    agents::AgentId,
    interaction_fx::{InteractionVerb, SkuInteractionEvent},
    site_cast_sim::CrowdGroundingScratch,
    stock::ItemKind,
};

use crate::{
    Expedition, SimSet,
    assembly_view::{
        SyncParallelViews,
        ambient_vfx::{AmbientVfxParticle, AmbientVfxPool, build_shared_vfx_material},
        ground_rel,
        interior_light::{InteractionLightPool, MAX_INTERACTION_LIGHTS, TransientInteractionLight},
    },
    footfall_audio::{Cue, SpatialInteractionCue},
    unified_motion::{ActorSimLink, SkuGestureKind, SkuGestureOverlayQueue, UnifiedPropKind},
};

/// Hard ceiling on pooled ring-recycled per-SKU interaction VFX particles (`0` entity churn).
pub const MAX_INTERACTION_VFX_PARTICLES: usize = 96;
/// Hard ceiling on pooled transient interaction point lights (`4`, shared with `interior_light`).
pub const MAX_INTERACTION_FX_LIGHTS: usize = MAX_INTERACTION_LIGHTS;
/// Maximum distance from active camera/protagonist to emit pooled interaction VFX particles (`m`).
pub const INTERACTION_VFX_CULL_DISTANCE_M: f32 = 28.0;
/// Maximum distance from listener to emit spatialized per-SKU `48 kHz` HRTF interaction SFX (`m`).
pub const INTERACTION_SFX_CULL_DISTANCE_M: f32 = 18.0;
/// Minimum per-actor cooldown (`s`) between consecutive spatialized SKU interaction SFX cues.
pub const INTERACTION_ACTOR_DEBOUNCE_SECS: f64 = 0.35;

/// `12` composable per-SKU interaction archetypes (`11` item/commodity + `1` checkout overlay).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkuFxArchetype {
    HotCulinarySteam,
    ColdDrinkFizzPour,
    FreshBakerySnack,
    SoapLatherHygiene,
    ClinicMedicineRelief,
    RainUmbrellaCanopy,
    BookPaperMediaFlip,
    HardwareToolClink,
    ElectricalBulbGlow,
    FloraGardenPetal,
    LeisureSportCurio,
    CheckoutBagHandoff,
}

impl SkuFxArchetype {
    pub const ALL: [Self; 12] = [
        Self::HotCulinarySteam,
        Self::ColdDrinkFizzPour,
        Self::FreshBakerySnack,
        Self::SoapLatherHygiene,
        Self::ClinicMedicineRelief,
        Self::RainUmbrellaCanopy,
        Self::BookPaperMediaFlip,
        Self::HardwareToolClink,
        Self::ElectricalBulbGlow,
        Self::FloraGardenPetal,
        Self::LeisureSportCurio,
        Self::CheckoutBagHandoff,
    ];
}

/// Pooled zero-VRAM burst kinematics animated by [`SkuInteractionFxPlugin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VfxBurstKind {
    HotSteamPlume,
    FizzDropletMist,
    CrumbAromaDust,
    ColdChainMist,
    LatherBubbles,
    ClinicReliefPulse,
    UmbrellaRainDeflect,
    PaperAirFlutter,
    WorkSparkDust,
    WarmBulbPulse,
    FlowerPetalDrift,
    ReceiptCoinGlint,
}

impl VfxBurstKind {
    pub const COUNT: usize = 12;

    pub const fn slot(self) -> usize {
        match self {
            Self::HotSteamPlume => 0,
            Self::FizzDropletMist => 1,
            Self::CrumbAromaDust => 2,
            Self::ColdChainMist => 3,
            Self::LatherBubbles => 4,
            Self::ClinicReliefPulse => 5,
            Self::UmbrellaRainDeflect => 6,
            Self::PaperAirFlutter => 7,
            Self::WorkSparkDust => 8,
            Self::WarmBulbPulse => 9,
            Self::FlowerPetalDrift => 10,
            Self::ReceiptCoinGlint => 11,
        }
    }

    pub const fn particle_count(self) -> usize {
        match self {
            Self::HotSteamPlume => 5,
            Self::FizzDropletMist => 6,
            Self::CrumbAromaDust => 4,
            Self::ColdChainMist => 3,
            Self::LatherBubbles => 8,
            Self::ClinicReliefPulse => 5,
            Self::UmbrellaRainDeflect => 6,
            Self::PaperAirFlutter => 2,
            Self::WorkSparkDust => 4,
            Self::WarmBulbPulse => 4,
            Self::FlowerPetalDrift => 5,
            Self::ReceiptCoinGlint => 3,
        }
    }

    pub const fn lifetime_s(self) -> f32 {
        match self {
            Self::HotSteamPlume => 1.35,
            Self::FizzDropletMist => 0.72,
            Self::CrumbAromaDust => 0.65,
            Self::ColdChainMist => 0.95,
            Self::LatherBubbles => 1.05,
            Self::ClinicReliefPulse => 0.90,
            Self::UmbrellaRainDeflect => 0.52,
            Self::PaperAirFlutter => 0.85,
            Self::WorkSparkDust => 0.42,
            Self::WarmBulbPulse => 1.15,
            Self::FlowerPetalDrift => 1.45,
            Self::ReceiptCoinGlint => 0.60,
        }
    }

    pub const fn uses_vapor_texture(self) -> bool {
        matches!(self, Self::HotSteamPlume | Self::ColdChainMist)
    }

    pub const fn default_material_spec(self) -> (Color, LinearRgba, f32, bool) {
        match self {
            Self::HotSteamPlume => (
                Color::srgba(0.98, 0.95, 0.90, 0.34),
                LinearRgba::rgb(0.24, 0.21, 0.18),
                0.94,
                false,
            ),
            Self::FizzDropletMist => (
                Color::srgba(0.84, 0.95, 1.0, 0.62),
                LinearRgba::rgb(0.32, 0.50, 0.68),
                0.28,
                true,
            ),
            Self::CrumbAromaDust => (
                Color::srgba(0.96, 0.82, 0.52, 0.56),
                LinearRgba::rgb(0.46, 0.34, 0.14),
                0.76,
                true,
            ),
            Self::ColdChainMist => (
                Color::srgba(0.82, 0.93, 1.0, 0.32),
                LinearRgba::rgb(0.20, 0.34, 0.48),
                0.92,
                false,
            ),
            Self::LatherBubbles => (
                Color::srgba(0.86, 0.98, 1.0, 0.58),
                LinearRgba::rgb(0.36, 0.54, 0.62),
                0.18,
                true,
            ),
            Self::ClinicReliefPulse => (
                Color::srgba(0.55, 0.96, 0.84, 0.66),
                LinearRgba::rgb(0.38, 0.84, 0.66),
                0.30,
                true,
            ),
            Self::UmbrellaRainDeflect => (
                Color::srgba(0.76, 0.88, 0.98, 0.58),
                LinearRgba::rgb(0.24, 0.38, 0.56),
                0.22,
                true,
            ),
            Self::PaperAirFlutter => (
                Color::srgba(1.0, 0.94, 0.78, 0.44),
                LinearRgba::rgb(0.45, 0.40, 0.24),
                0.68,
                true,
            ),
            Self::WorkSparkDust => (
                Color::srgba(1.0, 0.76, 0.34, 0.78),
                LinearRgba::rgb(0.95, 0.54, 0.12),
                0.35,
                true,
            ),
            Self::WarmBulbPulse => (
                Color::srgba(1.0, 0.88, 0.56, 0.72),
                LinearRgba::rgb(0.98, 0.78, 0.34),
                0.25,
                true,
            ),
            Self::FlowerPetalDrift => (
                Color::srgba(0.98, 0.68, 0.76, 0.72),
                LinearRgba::rgb(0.56, 0.28, 0.34),
                0.55,
                true,
            ),
            Self::ReceiptCoinGlint => (
                Color::srgba(0.96, 0.82, 0.42, 0.72),
                LinearRgba::rgb(0.78, 0.60, 0.18),
                0.24,
                true,
            ),
        }
    }
}

/// Complete sensory + motor + CGI prop interaction profile resolved in O(1) ROM time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkuFxProfile {
    pub archetype: SkuFxArchetype,
    pub gesture: SkuGestureKind,
    pub prop: Option<UnifiedPropKind>,
    pub cue: Cue,
    pub burst: VfxBurstKind,
    pub tint_rgb: [f32; 3],
    pub cold_chain: bool,
    pub emits_light: bool,
    pub light_color: [f32; 3],
    pub light_lumens: f32,
    pub light_duration_s: f32,
    pub trigger_handoff: bool,
    pub duration_s: f32,
}

const fn archetype_base_profile(archetype: SkuFxArchetype) -> SkuFxProfile {
    match archetype {
        SkuFxArchetype::HotCulinarySteam => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::SipTilt,
            prop: Some(UnifiedPropKind::EspressoCup),
            cue: Cue::PanSizzle,
            burst: VfxBurstKind::HotSteamPlume,
            tint_rgb: [0.96, 0.88, 0.76],
            cold_chain: false,
            emits_light: false,
            light_color: [1.0, 0.86, 0.62],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.25,
        },
        SkuFxArchetype::ColdDrinkFizzPour => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::SipTilt,
            prop: Some(UnifiedPropKind::BeverageBottle),
            cue: Cue::BottleFizzPour,
            burst: VfxBurstKind::FizzDropletMist,
            tint_rgb: [0.84, 0.95, 1.0],
            cold_chain: true,
            emits_light: false,
            light_color: [0.84, 0.95, 1.0],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.05,
        },
        SkuFxArchetype::FreshBakerySnack => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::EatBite,
            prop: Some(UnifiedPropKind::WovenMarketTote),
            cue: Cue::PaperUnwrapCrunch,
            burst: VfxBurstKind::CrumbAromaDust,
            tint_rgb: [0.95, 0.82, 0.56],
            cold_chain: false,
            emits_light: false,
            light_color: [0.95, 0.82, 0.56],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 0.95,
        },
        SkuFxArchetype::SoapLatherHygiene => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::WashScrub,
            prop: Some(UnifiedPropKind::BeverageBottle),
            cue: Cue::SoapLatherBubbles,
            burst: VfxBurstKind::LatherBubbles,
            tint_rgb: [0.82, 0.96, 1.0],
            cold_chain: false,
            emits_light: false,
            light_color: [0.82, 0.96, 1.0],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.20,
        },
        SkuFxArchetype::ClinicMedicineRelief => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::ApplyMedicine,
            prop: Some(UnifiedPropKind::MedicinePackBottle),
            cue: Cue::MedicineReliefChime,
            burst: VfxBurstKind::ClinicReliefPulse,
            tint_rgb: [0.55, 0.96, 0.84],
            cold_chain: false,
            emits_light: true,
            light_color: [0.58, 0.96, 0.86],
            light_lumens: 3_600.0,
            light_duration_s: 0.80,
            trigger_handoff: false,
            duration_s: 1.15,
        },
        SkuFxArchetype::RainUmbrellaCanopy => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::HoldUmbrella,
            prop: Some(UnifiedPropKind::UmbrellaCanopy),
            cue: Cue::UmbrellaOpenSnap,
            burst: VfxBurstKind::UmbrellaRainDeflect,
            tint_rgb: [0.34, 0.52, 0.74],
            cold_chain: false,
            emits_light: false,
            light_color: [0.76, 0.88, 0.98],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.35,
        },
        SkuFxArchetype::BookPaperMediaFlip => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::PageFlip,
            prop: Some(UnifiedPropKind::OpenBook),
            cue: Cue::PageTurn,
            burst: VfxBurstKind::PaperAirFlutter,
            tint_rgb: [0.96, 0.92, 0.82],
            cold_chain: false,
            emits_light: false,
            light_color: [1.0, 0.94, 0.78],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.10,
        },
        SkuFxArchetype::HardwareToolClink => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::WorkTool,
            prop: Some(UnifiedPropKind::UtilityWrench),
            cue: Cue::MetalToolClink,
            burst: VfxBurstKind::WorkSparkDust,
            tint_rgb: [0.96, 0.76, 0.36],
            cold_chain: false,
            emits_light: false,
            light_color: [1.0, 0.76, 0.36],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 0.95,
        },
        SkuFxArchetype::ElectricalBulbGlow => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::InstallBulb,
            prop: Some(UnifiedPropKind::BrassLantern),
            cue: Cue::SwitchClickHum,
            burst: VfxBurstKind::WarmBulbPulse,
            tint_rgb: [1.0, 0.86, 0.56],
            cold_chain: false,
            emits_light: true,
            light_color: [1.0, 0.86, 0.56],
            light_lumens: 6_500.0,
            light_duration_s: 1.20,
            trigger_handoff: false,
            duration_s: 1.20,
        },
        SkuFxArchetype::FloraGardenPetal => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::HoldBouquet,
            prop: Some(UnifiedPropKind::FlowerBouquet),
            cue: Cue::FoliagePetalRustle,
            burst: VfxBurstKind::FlowerPetalDrift,
            tint_rgb: [0.96, 0.66, 0.74],
            cold_chain: false,
            emits_light: false,
            light_color: [0.96, 0.66, 0.74],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 1.35,
        },
        SkuFxArchetype::LeisureSportCurio => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::CheckoutHandoff,
            prop: Some(UnifiedPropKind::Briefcase),
            cue: Cue::Stoneware,
            burst: VfxBurstKind::ReceiptCoinGlint,
            tint_rgb: [0.86, 0.90, 0.96],
            cold_chain: false,
            emits_light: false,
            light_color: [0.86, 0.90, 0.96],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: false,
            duration_s: 0.95,
        },
        SkuFxArchetype::CheckoutBagHandoff => SkuFxProfile {
            archetype,
            gesture: SkuGestureKind::CheckoutHandoff,
            prop: Some(UnifiedPropKind::WovenMarketTote),
            cue: Cue::TradeChime,
            burst: VfxBurstKind::ReceiptCoinGlint,
            tint_rgb: [0.96, 0.84, 0.48],
            cold_chain: false,
            emits_light: false,
            light_color: [0.96, 0.84, 0.48],
            light_lumens: 0.0,
            light_duration_s: 0.0,
            trigger_handoff: true,
            duration_s: 1.00,
        },
    }
}

const fn moving_stock(verb: InteractionVerb) -> bool {
    use InteractionVerb as V;
    matches!(verb, V::Pickup | V::Purchase | V::Sell | V::OfferHandoff)
}

impl SkuFxProfile {
    /// Lifting or passing stock uses the hands. Keep the item's
    /// material and temperature, but leave its use for another action.
    const fn for_verb(mut self, verb: InteractionVerb) -> Self {
        use InteractionVerb as V;
        if !moving_stock(verb) {
            return self;
        }
        self.gesture = SkuGestureKind::CheckoutHandoff;
        self.trigger_handoff = !matches!(verb, V::Pickup);
        self.emits_light = false;
        self.duration_s = if self.trigger_handoff { 1.0 } else { 0.78 };
        // Don't unfold an umbrella or open a book at the counter.
        if matches!(self.cue, Cue::BankPaper) {
            self.prop = None;
        } else if matches!(
            self.prop,
            Some(UnifiedPropKind::UmbrellaCanopy | UnifiedPropKind::OpenBook)
        ) {
            self.prop = Some(UnifiedPropKind::WovenMarketTote);
        }
        self.cue = match self.cue {
            Cue::WoodShelf
            | Cue::MetalToolClink
            | Cue::ClayBoard
            | Cue::Stoneware
            | Cue::ClothRustle
            | Cue::ClinicalBottle
            | Cue::ClinicalPacket
            | Cue::BankCoins
            | Cue::BankPaper
            | Cue::LiftPlanter
            | Cue::FoliagePetalRustle => self.cue,
            _ if matches!(verb, V::Pickup) => Cue::ShelfToBag,
            _ if matches!(verb, V::Purchase) => Cue::BagRustle,
            _ => Cue::ShelfHandling,
        };
        if self.cold_chain {
            self.burst = VfxBurstKind::ColdChainMist;
        }
        self
    }

    fn visible_burst(&self, verb: InteractionVerb) -> Option<VfxBurstKind> {
        // Loose sheets flutter as they change hands. A sealed item can
        // carry condensation. Scrub bubbles, steam and sparks require use.
        (!moving_stock(verb) || self.cold_chain || matches!(self.cue, Cue::BankPaper))
            .then_some(self.burst)
    }
}

/// Exhaustive compile-time mapping of ALL `87/87` [`ItemKind`]s + [`InteractionVerb`] + cold-chain
/// + rain state onto a [`SkuFxProfile`] (zero wildcard arm on `ItemKind`).
pub const fn sku_fx_for_item(
    item: ItemKind,
    verb: InteractionVerb,
    cold_chain: bool,
    rain: bool,
) -> SkuFxProfile {
    use InteractionVerb as V;
    use ItemKind as I;

    let mut p = match item {
        // 1. HotCulinarySteam (8 base items)
        I::BrewedCoffee => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.prop = Some(UnifiedPropKind::EspressoCup);
            b.cue = if matches!(verb, V::ConsumeDrink | V::ConsumeEat) {
                Cue::MugSip
            } else {
                Cue::CoffeeBrew
            };
            b
        }
        I::PreparedBreakfast => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.gesture = SkuGestureKind::EatBite;
            b.prop = Some(UnifiedPropKind::BreakfastPlate);
            b.cue = Cue::CutleryClink;
            b
        }
        I::MokaPot => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.prop = Some(UnifiedPropKind::MokaPot);
            b.cue = Cue::MokaPour;
            b
        }
        I::CastIronPan => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.gesture = SkuGestureKind::WorkTool;
            b.prop = Some(UnifiedPropKind::CastIronSkillet);
            b.cue = Cue::PanSizzle;
            b
        }
        I::StonewareMug | I::GlazedBowl | I::CeramicPlate => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.prop = Some(UnifiedPropKind::EspressoCup);
            b.cue = Cue::Stoneware;
            b
        }
        I::CoffeeGrounds => {
            let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
            b.prop = Some(UnifiedPropKind::WovenMarketTote);
            b.cue = Cue::CoffeeBrew;
            b
        }

        // 2. ColdDrinkFizzPour (6 items)
        I::Tea | I::WaterMeasure | I::EarthenwareJug | I::OrangeJuice | I::Milk | I::CraftSoda => {
            let mut b = archetype_base_profile(SkuFxArchetype::ColdDrinkFizzPour);
            b.cold_chain = cold_chain || matches!(item, I::Milk | I::OrangeJuice | I::CraftSoda);
            b.cue = if matches!(verb, V::ConsumeDrink) && !matches!(item, I::CraftSoda) {
                if matches!(item, I::Tea | I::EarthenwareJug) {
                    Cue::MugSip
                } else {
                    Cue::Sip
                }
            } else {
                Cue::BottleFizzPour
            };
            b
        }

        // 3. FreshBakerySnack (19 items; cookable ingredients promote to HotCulinarySteam on Cook)
        I::Ham | I::Bacon | I::Egg | I::Mushrooms | I::Meat | I::FishFillet | I::PastaPack => {
            if matches!(verb, V::Cook) {
                let mut b = archetype_base_profile(SkuFxArchetype::HotCulinarySteam);
                b.gesture = SkuGestureKind::WorkTool;
                b.prop = Some(UnifiedPropKind::CastIronSkillet);
                b.cue = Cue::PanSizzle;
                b
            } else {
                let mut b = archetype_base_profile(SkuFxArchetype::FreshBakerySnack);
                b.cold_chain =
                    cold_chain || matches!(item, I::Meat | I::FishFillet | I::Ham | I::Bacon);
                b
            }
        }
        I::Preserves | I::OliveOil => {
            let mut b = archetype_base_profile(SkuFxArchetype::FreshBakerySnack);
            b.prop = Some(UnifiedPropKind::BeverageBottle);
            b.cue = Cue::ClinicalBottle;
            b
        }
        I::Bread
        | I::Apple
        | I::Beans
        | I::FruitMash
        | I::Popcorn
        | I::Orange
        | I::SaladGreens
        | I::ConvenienceSandwich
        | I::PastryBox => {
            let mut b = archetype_base_profile(SkuFxArchetype::FreshBakerySnack);
            b.cold_chain = cold_chain;
            b
        }

        // 4. SoapLatherHygiene (4 items)
        I::Toothbrush => {
            let mut b = archetype_base_profile(SkuFxArchetype::SoapLatherHygiene);
            b.prop = Some(UnifiedPropKind::Toothbrush);
            b.cue = Cue::BrushTeeth;
            b
        }
        I::Soap | I::Shampoo | I::Detergent => {
            archetype_base_profile(SkuFxArchetype::SoapLatherHygiene)
        }

        // 5. ClinicMedicineRelief (3 items)
        I::Bandage | I::Antiseptic | I::ColdMedicine => {
            let mut b = archetype_base_profile(SkuFxArchetype::ClinicMedicineRelief);
            b.cue = match item {
                I::Bandage => Cue::ClinicalPacket,
                I::Antiseptic => Cue::ClinicalBottle,
                _ => Cue::MedicineReliefChime,
            };
            b
        }

        // 6. RainUmbrellaCanopy & Apparel (7 items)
        I::Umbrella => {
            let mut b = archetype_base_profile(SkuFxArchetype::RainUmbrellaCanopy);
            b.gesture = SkuGestureKind::HoldUmbrella;
            b.prop = Some(UnifiedPropKind::UmbrellaCanopy);
            b.cue = Cue::UmbrellaOpenSnap;
            b.burst = if rain {
                VfxBurstKind::UmbrellaRainDeflect
            } else {
                VfxBurstKind::PaperAirFlutter
            };
            b
        }
        I::Cloth | I::Spool | I::Fiber | I::WinterCoat | I::RainBoots | I::BedLinens => {
            let mut b = archetype_base_profile(SkuFxArchetype::RainUmbrellaCanopy);
            b.gesture = SkuGestureKind::CheckoutHandoff;
            b.prop = Some(UnifiedPropKind::WovenMarketTote);
            b.cue = Cue::ClothRustle;
            b.burst = VfxBurstKind::PaperAirFlutter;
            b
        }

        // 7. BookPaperMediaFlip (13 items)
        I::AdmissionTicket if matches!(verb, V::EquipUse) => {
            // Validate a ticket at entry. A spectator keeps both hands free.
            let mut b = archetype_base_profile(SkuFxArchetype::BookPaperMediaFlip);
            b.cue = Cue::BankPaper;
            b.prop = None;
            b.gesture = SkuGestureKind::None;
            b
        }
        I::BlankPaper
        | I::Notebook
        | I::Pencil
        | I::DepositSlip
        | I::AdmissionTicket
        | I::ReferenceBook
        | I::LocalNewspaper
        | I::DailyNewspaper
        | I::PictureBook
        | I::Magazine
        | I::Paperback
        | I::PhotoBook
        | I::ReadingGuide => {
            let mut b = archetype_base_profile(SkuFxArchetype::BookPaperMediaFlip);
            b.cue = match item {
                I::DepositSlip | I::AdmissionTicket | I::BlankPaper => Cue::BankPaper,
                I::Pencil => Cue::Typing,
                _ => Cue::PageTurn,
            };
            b
        }

        // 8. HardwareToolClink (11 items)
        I::Nails
        | I::Wrench
        | I::Timber
        | I::RoughBoard
        | I::Board
        | I::Clay
        | I::UnfiredMug
        | I::SteelStock
        | I::SteelBlank
        | I::TurnedSleeve
        | I::BearingSleeve => {
            let mut b = archetype_base_profile(SkuFxArchetype::HardwareToolClink);
            b.cue = match item {
                I::Timber | I::RoughBoard | I::Board => Cue::WoodShelf,
                I::Clay | I::UnfiredMug => Cue::ClayBoard,
                _ => Cue::MetalToolClink,
            };
            b
        }

        // 9. ElectricalBulbGlow (8 items)
        I::LightBulb | I::BatteryPack | I::Igniter => {
            let mut b = archetype_base_profile(SkuFxArchetype::ElectricalBulbGlow);
            b.cue = Cue::SwitchClickHum;
            b
        }
        I::GamingHandheld | I::PortableCdPlayer | I::MusicDisc | I::VideoCassette | I::FilmCan => {
            let mut b = archetype_base_profile(SkuFxArchetype::ElectricalBulbGlow);
            b.prop = Some(if matches!(item, I::GamingHandheld) {
                UnifiedPropKind::Handheld
            } else {
                UnifiedPropKind::Headphones
            });
            b.cue = if matches!(item, I::GamingHandheld) {
                Cue::HandheldBlip
            } else {
                Cue::SwitchClickHum
            };
            b.emits_light = false;
            b
        }

        // 10. FloraGardenPetal (6 items)
        I::CutFlowers => archetype_base_profile(SkuFxArchetype::FloraGardenPetal),
        I::CornGrain | I::SoybeanMeal | I::PelletedFeed | I::CrudeSoyOil | I::Manure => {
            let mut b = archetype_base_profile(SkuFxArchetype::FloraGardenPetal);
            b.prop = Some(UnifiedPropKind::SupplyCrate);
            b.cue = if matches!(verb, V::Pickup) {
                Cue::LiftPlanter
            } else {
                Cue::FoliagePetalRustle
            };
            b
        }

        // 11. LeisureSportCurio (3 items)
        I::CoinRoll => {
            let mut b = archetype_base_profile(SkuFxArchetype::LeisureSportCurio);
            b.cue = Cue::BankCoins;
            b
        }
        I::SnowGlobe => {
            let mut b = archetype_base_profile(SkuFxArchetype::LeisureSportCurio);
            b.cue = Cue::Stoneware;
            b.burst = VfxBurstKind::ColdChainMist;
            b
        }
        I::Basketball => {
            let mut b = archetype_base_profile(SkuFxArchetype::LeisureSportCurio);
            b.prop = Some(UnifiedPropKind::Dumbbell);
            b.cue = Cue::BallBounce;
            b
        }
    };

    if matches!(verb, V::ToggleLight) {
        p.emits_light = true;
        p.cue = Cue::SwitchClickHum;
        p.burst = VfxBurstKind::WarmBulbPulse;
        p.light_color = [1.0, 0.86, 0.56];
        p.light_lumens = 6_500.0;
        p.light_duration_s = 1.20;
    }
    p.for_verb(verb)
}

/// Exhaustive compile-time mapping of ALL `58/58` HS commodity families (`0..=57`, covering all
/// `2,448` SKUs via `(sku_id.0 & 0x3F) as u8`) onto a [`SkuFxProfile`].
pub const fn sku_fx_for_hs_family(hs: u8) -> SkuFxProfile {
    let arch = match hs {
        5 | 13 | 15 | 53 => SkuFxArchetype::HotCulinarySteam,
        9 | 10 | 32 | 38 => SkuFxArchetype::ColdDrinkFizzPour,
        0 | 1 | 2 | 3 | 4 | 7 | 8 | 33 | 34 | 35 | 36 | 37 | 39 | 40 => {
            SkuFxArchetype::FreshBakerySnack
        }
        29 | 30 | 42 | 43 | 44 => SkuFxArchetype::SoapLatherHygiene,
        31 | 41 => SkuFxArchetype::ClinicMedicineRelief,
        12 | 45 | 46 | 47 | 48 => SkuFxArchetype::RainUmbrellaCanopy,
        19 => SkuFxArchetype::BookPaperMediaFlip,
        11 | 14 | 17 | 18 | 20..=28 | 49 | 52 => SkuFxArchetype::HardwareToolClink,
        16 | 50 | 51 | 54 => SkuFxArchetype::ElectricalBulbGlow,
        6 | 56 | 57 => SkuFxArchetype::FloraGardenPetal,
        55 => SkuFxArchetype::LeisureSportCurio,
        _ => SkuFxArchetype::CheckoutBagHandoff,
    };
    archetype_base_profile(arch)
}

/// Short retail category tag (`<= 8` chars) for `[I]` shelf rows (`gameplay.rs`).
pub const fn item_category_badge(item: ItemKind) -> &'static str {
    match sku_fx_for_item(item, InteractionVerb::Pickup, false, false).archetype {
        SkuFxArchetype::HotCulinarySteam => "Hot/Cook",
        SkuFxArchetype::ColdDrinkFizzPour => "Drink",
        SkuFxArchetype::FreshBakerySnack => "Grocery",
        SkuFxArchetype::SoapLatherHygiene => "Care",
        SkuFxArchetype::ClinicMedicineRelief => "Clinic",
        SkuFxArchetype::RainUmbrellaCanopy => "Apparel",
        SkuFxArchetype::BookPaperMediaFlip => "Media",
        SkuFxArchetype::HardwareToolClink => "Hardware",
        SkuFxArchetype::ElectricalBulbGlow => "Electric",
        SkuFxArchetype::FloraGardenPetal => "Flora",
        SkuFxArchetype::LeisureSportCurio => "Leisure",
        SkuFxArchetype::CheckoutBagHandoff => "Goods",
    }
}

/// Active pooled interaction VFX particle state animated by [`animate_sku_vfx_pool`].
#[derive(Component, Clone, Copy, Debug)]
pub struct SkuVfxParticle {
    pub kind: VfxBurstKind,
    pub origin: Vec3,
    pub velocity: Vec3,
    pub age_s: f32,
    pub lifetime_s: f32,
    pub base_scale: f32,
    pub phase: f32,
    pub active: bool,
}

impl Default for SkuVfxParticle {
    fn default() -> Self {
        Self {
            kind: VfxBurstKind::CrumbAromaDust,
            origin: Vec3::ZERO,
            velocity: Vec3::ZERO,
            age_s: 0.0,
            lifetime_s: 0.5,
            base_scale: 0.02,
            phase: 0.0,
            active: false,
        }
    }
}

/// Zero-VRAM bounded ring-recycled particle pool (`<= 96` particles, `<= 2` shared meshes, `0` new
/// KTX2 textures) + per-actor `0.35 s` spatial SFX debounce table.
#[derive(Resource, Default, Debug)]
pub struct SkuVfxPool {
    vapor_quad_mesh: Option<Handle<Mesh>>,
    cached_materials: [Option<Handle<StandardMaterial>>; VfxBurstKind::COUNT],
    entities: Vec<Entity>,
    cursor: usize,
    recycled_count: u64,
    bursts_emitted: u64,
    actor_last_sfx_s: FxHashMap<AgentId, f64>,
}

impl SkuVfxPool {
    pub fn pooled_particle_count(&self) -> usize {
        self.entities.len()
    }

    pub fn cached_material_count(&self) -> usize {
        self.cached_materials.iter().filter(|m| m.is_some()).count()
    }

    pub fn recycled_count(&self) -> u64 {
        self.recycled_count
    }

    pub fn bursts_emitted(&self) -> u64 {
        self.bursts_emitted
    }

    /// Returns `true` if `actor` may emit a spatial SFX cue at `now_s` (`0.35 s` debounce).
    pub fn allow_actor_sfx(&mut self, actor: AgentId, now_s: f64) -> bool {
        if let Some(&prev_s) = self.actor_last_sfx_s.get(&actor)
            && (now_s - prev_s) < INTERACTION_ACTOR_DEBOUNCE_SECS
            && now_s >= prev_s
        {
            return false;
        }
        if self.actor_last_sfx_s.len() >= 256 {
            self.actor_last_sfx_s
                .retain(|_, &mut t| (now_s - t).abs() < 4.0);
        }
        self.actor_last_sfx_s.insert(actor, now_s);
        true
    }

    fn ensure_mesh_and_material(
        &mut self,
        kind: VfxBurstKind,
        ambient_pool: &mut AmbientVfxPool,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: Option<&AssetServer>,
    ) -> (Handle<Mesh>, Handle<StandardMaterial>) {
        let mesh = if kind.uses_vapor_texture() {
            if let Some(h) = self.vapor_quad_mesh.clone() {
                h
            } else {
                let h = meshes.add(build_crossed_vapor_quad_mesh());
                self.vapor_quad_mesh = Some(h.clone());
                h
            }
        } else {
            ambient_pool.ensure_shared_unit_mesh(meshes)
        };

        let slot = kind.slot();
        let mat = if let Some(h) = self.cached_materials[slot].clone() {
            h
        } else {
            let (base_color, emissive, roughness, unlit) = kind.default_material_spec();
            let h = build_shared_vfx_material(
                materials,
                server,
                kind.uses_vapor_texture(),
                base_color,
                emissive,
                roughness,
                unlit,
            );
            self.cached_materials[slot] = Some(h.clone());
            h
        };
        (mesh, mat)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_burst(
        &mut self,
        commands: &mut Commands,
        ambient_pool: &mut AmbientVfxPool,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: Option<&AssetServer>,
        particles: &mut Query<
            (
                &mut Mesh3d,
                &mut MeshMaterial3d<StandardMaterial>,
                &mut Transform,
                &mut Visibility,
                &mut SkuVfxParticle,
            ),
            Without<AmbientVfxParticle>,
        >,
        kind: VfxBurstKind,
        origin: Vec3,
        seed: u64,
    ) {
        let (mesh, mat) =
            self.ensure_mesh_and_material(kind, ambient_pool, meshes, materials, server);
        let count = kind.particle_count();
        let lifetime = kind.lifetime_s();
        self.bursts_emitted = self.bursts_emitted.saturating_add(1);

        for i in 0..count {
            let frac = i as f32 / count.max(1) as f32;
            let h = seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let ang = frac * TAU + ((h & 0xFF) as f32 / 255.0) * 0.6;
            let jitter = (((h >> 8) & 0xFF) as f32 / 255.0) - 0.5;
            let (spawn_off, velocity, base_scale) = burst_initial_kinematics(kind, ang, jitter);
            let spec = SkuVfxParticle {
                kind,
                origin: origin + spawn_off,
                velocity,
                age_s: 0.0,
                lifetime_s: lifetime * (0.85 + 0.30 * ((h >> 16) & 0xFF) as f32 / 255.0),
                base_scale,
                phase: ang,
                active: true,
            };
            let tf = Transform::from_translation(spec.origin).with_scale(Vec3::splat(base_scale));

            if self.entities.len() < MAX_INTERACTION_VFX_PARTICLES {
                let ent = commands
                    .spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(mat.clone()),
                        tf,
                        Visibility::Inherited,
                        bevy::light::NotShadowCaster,
                        bevy::light::NotShadowReceiver,
                        spec,
                    ))
                    .id();
                self.entities.push(ent);
            } else {
                let idx = self.cursor % MAX_INTERACTION_VFX_PARTICLES;
                self.cursor = self.cursor.wrapping_add(1);
                self.recycled_count = self.recycled_count.saturating_add(1);
                let ent = self.entities[idx];
                if let Ok((mut m3d, mut mm3d, mut ptf, mut vis, mut p)) = particles.get_mut(ent) {
                    m3d.0 = mesh.clone();
                    mm3d.0 = mat.clone();
                    *ptf = tf;
                    *vis = Visibility::Inherited;
                    *p = spec;
                } else {
                    commands.entity(ent).insert((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(mat.clone()),
                        tf,
                        Visibility::Inherited,
                        spec,
                    ));
                }
            }
        }
    }
}

fn burst_initial_kinematics(kind: VfxBurstKind, ang: f32, jitter: f32) -> (Vec3, Vec3, f32) {
    let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
    match kind {
        VfxBurstKind::HotSteamPlume => (
            dir * (0.04 + jitter.abs() * 0.05),
            Vec3::new(dir.x * 0.06, 0.28 + jitter.abs() * 0.12, dir.z * 0.06),
            0.060,
        ),
        VfxBurstKind::FizzDropletMist => (
            dir * 0.04 + Vec3::Y * 0.02,
            Vec3::new(dir.x * 0.22, 0.36 + jitter.abs() * 0.18, dir.z * 0.22),
            0.032,
        ),
        VfxBurstKind::CrumbAromaDust => (
            dir * 0.05,
            Vec3::new(dir.x * 0.18, 0.10 + jitter * 0.08, dir.z * 0.18),
            0.030,
        ),
        VfxBurstKind::ColdChainMist => (
            dir * 0.07,
            Vec3::new(dir.x * 0.10, -0.06 + jitter * 0.04, dir.z * 0.10),
            0.068,
        ),
        VfxBurstKind::LatherBubbles => (
            dir * (0.05 + jitter.abs() * 0.06),
            Vec3::new(dir.x * 0.14, 0.22 + jitter.abs() * 0.14, dir.z * 0.14),
            0.036,
        ),
        VfxBurstKind::ClinicReliefPulse => (
            dir * 0.14 + Vec3::Y * (0.06 + jitter * 0.08),
            Vec3::new(dir.x * 0.08, 0.42 + jitter.abs() * 0.12, dir.z * 0.08),
            0.042,
        ),
        VfxBurstKind::UmbrellaRainDeflect => (
            dir * 0.48 + Vec3::Y * 0.56,
            Vec3::new(dir.x * 0.58, 0.14 + jitter * 0.08, dir.z * 0.58),
            0.032,
        ),
        VfxBurstKind::PaperAirFlutter => (
            dir * 0.08 + Vec3::Y * 0.04,
            Vec3::new(dir.x * 0.14, 0.16 + jitter.abs() * 0.08, dir.z * 0.14),
            0.038,
        ),
        VfxBurstKind::WorkSparkDust => (
            dir * 0.04,
            Vec3::new(dir.x * 0.72, 0.48 + jitter.abs() * 0.25, dir.z * 0.72),
            0.028,
        ),
        VfxBurstKind::WarmBulbPulse => (
            dir * 0.06 + Vec3::Y * 0.36,
            Vec3::new(dir.x * 0.12, 0.12 + jitter * 0.06, dir.z * 0.12),
            0.045,
        ),
        VfxBurstKind::FlowerPetalDrift => (
            dir * 0.10 + Vec3::Y * 0.08,
            Vec3::new(dir.x * 0.20, 0.08 + jitter * 0.08, dir.z * 0.20),
            0.038,
        ),
        VfxBurstKind::ReceiptCoinGlint => (
            dir * 0.08 + Vec3::Y * 0.04,
            Vec3::new(dir.x * 0.16, 0.30 + jitter.abs() * 0.10, dir.z * 0.16),
            0.034,
        ),
    }
}

fn build_crossed_vapor_quad_mesh() -> Mesh {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    let s = 1.0_f32;
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-s, -s, 0.0],
            [s, -s, 0.0],
            [s, s, 0.0],
            [-s, s, 0.0],
            [0.0, -s, -s],
            [0.0, -s, s],
            [0.0, s, s],
            [0.0, s, -s],
        ],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [0.0, 1.0],
            [1.0, 1.0],
            [1.0, 0.0],
            [0.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
            [1.0, 0.0],
            [0.0, 0.0],
        ],
    );
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]));
    mesh
}

fn resolve_event_profile(ev: SkuInteractionEvent, rain: bool) -> SkuFxProfile {
    if ev.verb == InteractionVerb::Flush {
        return SkuFxProfile {
            cue: Cue::ToiletFlush,
            ..archetype_base_profile(SkuFxArchetype::SoapLatherHygiene)
        };
    }
    if let Some(item) = ev.item {
        sku_fx_for_item(item, ev.verb, false, rain)
    } else {
        ev.hs_family
            .map(sku_fx_for_hs_family)
            .unwrap_or_else(|| archetype_base_profile(SkuFxArchetype::CheckoutBagHandoff))
            .for_verb(ev.verb)
    }
}

#[derive(Default)]
struct SkuFxGroundingLocal {
    world_key: (u64, u32),
    last_origin_shifts: u32,
    scratch: CrowdGroundingScratch,
}

fn resolve_grounded_sku_fx_fallback_pos(
    world: &sandbox_world::Sandbox,
    render_origin: worldgen::Point,
    pos: worldgen::storeys::StoreyPosition,
    grounding: &mut CrowdGroundingScratch,
) -> Vec3 {
    let mut p = ground_rel(pos.point, render_origin);
    let (surface_y, walkable) =
        grounding.resolve_world_surface_y(world, [pos.point.x as f32, pos.point.y as f32]);
    let base_y = if walkable {
        surface_y
    } else {
        grounding.sample_cached_terrain_y(world, pos.point.x as f32, pos.point.y as f32)
    };
    p.y = base_y + f32::from(pos.level) * 3.0 + 1.12;
    p
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drain_and_dispatch_sku_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut expedition: ResMut<Expedition>,
    mut vfx_pool: ResMut<SkuVfxPool>,
    mut ambient_pool: ResMut<AmbientVfxPool>,
    mut light_pool: ResMut<InteractionLightPool>,
    mut gesture_queue: Option<ResMut<SkuGestureOverlayQueue>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Option<Res<AssetServer>>,
    mut spatial_cues: Option<MessageWriter<SpatialInteractionCue>>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    actor_links: Query<(&ActorSimLink, &GlobalTransform)>,
    mut grounding_local: Local<SkuFxGroundingLocal>,
    mut particles: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Transform,
            &mut Visibility,
            &mut SkuVfxParticle,
        ),
        Without<AmbientVfxParticle>,
    >,
    mut lights: Query<
        (
            &mut PointLight,
            &mut Transform,
            &mut Visibility,
            &mut TransientInteractionLight,
        ),
        (
            Without<crate::assembly_view::ambient_vfx::AmbientFlickerLight>,
            Without<SkuVfxParticle>,
        ),
    >,
) {
    // Drain up to 128 Copy events with zero heap allocation.
    let mut events_buf = [None; 128];
    let mut event_count = 0usize;
    for ev in expedition.world.drain_interaction_fx() {
        if event_count < events_buf.len() {
            events_buf[event_count] = Some(ev);
            event_count += 1;
        }
    }
    if event_count == 0 {
        return;
    }

    let world_key = (
        expedition.world.seed(),
        expedition.world.generation_version(),
    );
    if grounding_local.world_key != world_key {
        grounding_local.world_key = world_key;
        grounding_local.scratch.clear();
    }
    let rebased_this_frame = grounding_local.last_origin_shifts != expedition.origin_shifts;
    grounding_local.last_origin_shifts = expedition.origin_shifts;

    let render_origin = expedition.render_origin;
    let rain = matches!(
        expedition.world.weather().kind,
        WeatherKind::Rain | WeatherKind::Storm
    );
    let inside_enclosure =
        (expedition.world.is_indoors() && !expedition.world.on_service_roof()).then_some(0.75_f32);
    let protagonist = expedition.world.active_protagonist_id();
    let player_pt = expedition.world.player();
    let player_fallback_listener = {
        let mut p = ground_rel(player_pt, render_origin);
        let (surface_y, walkable) = grounding_local
            .scratch
            .resolve_world_surface_y(&expedition.world, [player_pt.x as f32, player_pt.y as f32]);
        p.y = if walkable {
            surface_y
        } else {
            grounding_local.scratch.sample_cached_terrain_y(
                &expedition.world,
                player_pt.x as f32,
                player_pt.y as f32,
            )
        } + f32::from(expedition.world.player_level()) * 3.0
            + 1.55;
        p
    };
    let listener_pos = if rebased_this_frame {
        player_fallback_listener
    } else {
        camera_q
            .single()
            .ok()
            .map(GlobalTransform::translation)
            .unwrap_or(player_fallback_listener)
    };
    let now_s = time.elapsed_secs_f64();

    for ev in events_buf[..event_count].iter().flatten().copied() {
        // These settlements confirm stock changes after the player heard
        // the actual tap, drawer, hob or spoon. Nearby residents have no
        // first-person contact track and still make their own sounds.
        if ev.actor == protagonist
            && ev.settled_service
            && matches!(
                ev.verb,
                InteractionVerb::Pickup
                    | InteractionVerb::Cook
                    | InteractionVerb::ConsumeEat
                    | InteractionVerb::Wash
            )
        {
            continue;
        }
        let profile = resolve_event_profile(ev, rain);
        // A receipt can have a sound without a physical action. In particular,
        // validating admission leaves a seated person free of props and paper.
        let handling = !ev.settled_service
            && (profile.gesture != SkuGestureKind::None
                || profile.prop.is_some()
                || profile.trigger_handoff);
        let reached = expedition
            .shelf_reach
            .as_ref()
            .is_some_and(|reach| reach.presents(ev));
        if handling
            && !reached
            && let Some(queue) = gesture_queue.as_deref_mut()
        {
            queue.push_sku_interaction(
                ev.actor,
                ev.target_actor,
                profile.gesture,
                profile.prop,
                profile.duration_s,
                profile.tint_rgb,
                profile.trigger_handoff,
            );
        }

        // Compute post-rebase grounded fallback via `CrowdGroundingScratch` so missing `actor_links`
        // or stale pre-rebase `GlobalTransform`s on rebase frames never shift VFX/SFX by 96 m.
        let fallback_pos = resolve_grounded_sku_fx_fallback_pos(
            &expedition.world,
            render_origin,
            ev.pos,
            &mut grounding_local.scratch,
        );
        // The lever and tank stay at the claimed address as the operator walks away.
        let actor_pos = if rebased_this_frame || ev.verb == InteractionVerb::Flush {
            fallback_pos
        } else {
            actor_links
                .iter()
                .find_map(|(link, gtf)| {
                    if link.agent_id() != ev.actor {
                        return None;
                    }
                    let cand = gtf.translation() + Vec3::Y * 1.12;
                    let dx = cand.x - fallback_pos.x;
                    let dz = cand.z - fallback_pos.z;
                    (dx * dx + dz * dz <= 6.0 * 6.0).then_some(cand)
                })
                .unwrap_or(fallback_pos)
        };
        let dist_sq = actor_pos.distance_squared(listener_pos);

        if !ev.settled_service
            && (handling || profile.emits_light)
            && dist_sq <= INTERACTION_VFX_CULL_DISTANCE_M * INTERACTION_VFX_CULL_DISTANCE_M
            && let Some(burst) = profile.visible_burst(ev.verb)
        {
            let seed = ev
                .tick
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(u64::from(ev.actor.0));
            vfx_pool.emit_burst(
                &mut commands,
                &mut ambient_pool,
                &mut meshes,
                &mut materials,
                server.as_deref(),
                &mut particles,
                burst,
                actor_pos,
                seed,
            );
            if profile.emits_light {
                light_pool.trigger(
                    &mut commands,
                    &mut lights,
                    actor_pos + Vec3::Y * 0.25,
                    Color::srgb(
                        profile.light_color[0],
                        profile.light_color[1],
                        profile.light_color[2],
                    ),
                    profile.light_lumens,
                    4.5,
                    profile.light_duration_s,
                );
            }
        }

        // The display track sounds at the grip. Keep material effects
        // (e.g. condensation) above, but don't double the lift here.
        if reached {
            continue;
        }

        // Audio follows the protagonist, even with a detached camera.
        // The mixer puts ear height at 1.55 m above a local zero. Preserve
        // the difference in elevation and storeys, not absolute DEM height.
        let source = actor_pos.with_y(fallback_pos.y);
        if source.distance_squared(player_fallback_listener)
            > INTERACTION_SFX_CULL_DISTANCE_M * INTERACTION_SFX_CULL_DISTANCE_M
        {
            continue;
        }
        let Some(writer) = spatial_cues.as_mut() else {
            continue;
        };
        // The elevation here includes terrain. Only the actual floor
        // addresses tell us how many intervening slabs to charge.
        let listener = worldgen::storeys::StoreyPosition {
            point: player_pt,
            level: expedition.world.player_level(),
        };
        let loss_db = expedition.world.sound_barrier_db(ev.pos, listener);
        // Drop paths already below half a percent before distance loss.
        // A masked sound must not use a voice or start the actor's timer.
        if loss_db < 46.0 && vfx_pool.allow_actor_sfx(ev.actor, now_s) {
            writer.write(SpatialInteractionCue {
                cue: profile.cue,
                world_pos: source - Vec3::Y * (player_fallback_listener.y - 1.55),
                enclosure: inside_enclosure,
                transmission: 10f32.powf(-loss_db / 20.),
            });
        }
    }
}

fn animate_sku_vfx_pool(
    time: Res<Time>,
    mut particles: Query<
        (&mut Transform, &mut Visibility, &mut SkuVfxParticle),
        Without<AmbientVfxParticle>,
    >,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    for (mut tf, mut vis, mut p) in &mut particles {
        if !p.active {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        p.age_s += dt;
        if p.age_s >= p.lifetime_s {
            p.active = false;
            tf.scale = Vec3::splat(0.0001);
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let u = (p.age_s / p.lifetime_s.max(0.05)).clamp(0.0, 1.0);
        let env = (u * PI).sin().clamp(0.05, 1.0);
        let t = p.age_s;
        let (pos, scale, rot) = match p.kind {
            VfxBurstKind::HotSteamPlume | VfxBurstKind::ColdChainMist => {
                let sway = Vec3::new(
                    (u * TAU + p.phase).sin() * 0.06 * u,
                    0.0,
                    (u * TAU * 0.8 + p.phase).cos() * 0.05 * u,
                );
                let expand = 0.65 + u * 1.35;
                (
                    p.origin + p.velocity * t + sway,
                    Vec3::splat(p.base_scale * expand * env),
                    Quat::from_rotation_y(p.phase + u * 0.8),
                )
            }
            VfxBurstKind::FizzDropletMist | VfxBurstKind::UmbrellaRainDeflect => {
                let gravity = -1.85_f32;
                let disp = p.velocity * t + Vec3::Y * (0.5 * gravity * t * t);
                (
                    p.origin + disp,
                    Vec3::splat(p.base_scale * env),
                    Quat::IDENTITY,
                )
            }
            VfxBurstKind::CrumbAromaDust | VfxBurstKind::WorkSparkDust => {
                let gravity = if matches!(p.kind, VfxBurstKind::WorkSparkDust) {
                    -3.2
                } else {
                    -1.4
                };
                let disp = p.velocity * t + Vec3::Y * (0.5 * gravity * t * t);
                (
                    p.origin + disp,
                    Vec3::splat(p.base_scale * (1.0 - 0.65 * u)),
                    Quat::IDENTITY,
                )
            }
            VfxBurstKind::LatherBubbles => {
                let swell = 0.50 + 1.05 * (u * PI * 0.85).sin().max(0.0);
                let bob = Vec3::new(
                    (t * 5.0 + p.phase).sin() * 0.03,
                    0.0,
                    (t * 4.2 + p.phase).cos() * 0.03,
                );
                (
                    p.origin + p.velocity * t + bob,
                    Vec3::splat(p.base_scale * swell),
                    Quat::IDENTITY,
                )
            }
            VfxBurstKind::ClinicReliefPulse | VfxBurstKind::WarmBulbPulse => {
                let orbit = Vec3::new(
                    (t * 3.0 + p.phase).cos() * 0.05 * u,
                    0.0,
                    (t * 3.0 + p.phase).sin() * 0.05 * u,
                );
                (
                    p.origin + p.velocity * t + orbit,
                    Vec3::splat(p.base_scale * (0.7 + 0.8 * env)),
                    Quat::IDENTITY,
                )
            }
            VfxBurstKind::PaperAirFlutter | VfxBurstKind::FlowerPetalDrift => {
                let sway = Vec3::new(
                    (t * 3.6 + p.phase).sin() * 0.14 * u,
                    -0.18 * t * t,
                    (t * 2.9 + p.phase).cos() * 0.12 * u,
                );
                (
                    p.origin + p.velocity * t + sway,
                    Vec3::new(
                        p.base_scale * 1.4 * env,
                        p.base_scale * 0.35 * env,
                        p.base_scale * 0.9 * env,
                    ),
                    Quat::from_euler(EulerRot::XYZ, t * 2.4 + p.phase, t * 1.7, t * 3.1),
                )
            }
            VfxBurstKind::ReceiptCoinGlint => (
                p.origin + p.velocity * t + Vec3::Y * (-0.9 * t * t),
                Vec3::splat(p.base_scale * (0.5 + 0.9 * env)),
                Quat::from_rotation_y(t * 6.0 + p.phase),
            ),
        };
        tf.translation = pos;
        tf.scale = scale.max(Vec3::splat(0.001));
        tf.rotation = rot;
        vis.set_if_neq(Visibility::Inherited);
    }
}

/// Plugin draining `Sandbox::drain_interaction_fx()` at the start of `SimSet::SyncViews`
/// (strictly AFTER `SimSet::Rebase` / `SimSet::Stream` and BEFORE `follow_explorer` /
/// `SyncParallelViews`, preserving `0` Bevy schedule ambiguities and zero rebase displacement)
/// and animating the zero-VRAM pooled per-SKU VFX bursts in `PostUpdate`.
pub struct SkuInteractionFxPlugin;

impl Plugin for SkuInteractionFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkuVfxPool>()
            .init_resource::<AmbientVfxPool>()
            .init_resource::<InteractionLightPool>()
            .init_resource::<SkuGestureOverlayQueue>()
            .add_systems(
                Update,
                drain_and_dispatch_sku_fx
                    .in_set(SimSet::SyncViews)
                    .before(crate::follow_explorer)
                    .before(SyncParallelViews)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(PostUpdate, animate_sku_vfx_pool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::{Sandbox, commonsense::traits::ALL_ITEMS};
    use worldgen::{Point, storeys::StoreyPosition};

    #[test]
    fn all_87_items_and_58_hs_families_resolve_valid_sku_fx_profiles() {
        assert_eq!(ALL_ITEMS.len(), 87);
        let mut seen_archetypes = std::collections::BTreeSet::new();
        for &item in &ALL_ITEMS {
            let p_pick = sku_fx_for_item(item, InteractionVerb::Pickup, false, false);
            let p_buy = sku_fx_for_item(item, InteractionVerb::Purchase, true, true);
            assert!(p_pick.duration_s > 0.0);
            assert!(p_buy.trigger_handoff);
            for (verb, p) in [
                (InteractionVerb::Pickup, p_pick),
                (InteractionVerb::Purchase, p_buy),
            ] {
                assert_eq!(
                    p.gesture,
                    SkuGestureKind::CheckoutHandoff,
                    "{verb:?} {item:?}"
                );
                assert!(!p.emits_light);
                assert_eq!(
                    p.visible_burst(verb),
                    if matches!(
                        item,
                        ItemKind::BlankPaper | ItemKind::DepositSlip | ItemKind::AdmissionTicket
                    ) {
                        assert_eq!(p.prop, None);
                        assert_eq!(p.cue, Cue::BankPaper);
                        Some(VfxBurstKind::PaperAirFlutter)
                    } else {
                        p.cold_chain.then_some(VfxBurstKind::ColdChainMist)
                    }
                );
                assert!(!matches!(
                    p.cue,
                    Cue::BottleFizzPour
                        | Cue::PanSizzle
                        | Cue::Sip
                        | Cue::MugSip
                        | Cue::SwitchClickHum
                        | Cue::BrushTeeth
                        | Cue::SoapLatherBubbles
                        | Cue::UmbrellaOpenSnap
                        | Cue::PageTurn
                        | Cue::PaperUnwrapCrunch
                ));
            }
            assert!(!item_category_badge(item).is_empty());
            seen_archetypes.insert(format!("{:?}", p_pick.archetype));
        }
        assert!(
            seen_archetypes.len() >= 11,
            "all 11 item archetypes should be represented across the 87 ItemKinds (got {})",
            seen_archetypes.len()
        );

        let umb_rain = sku_fx_for_item(ItemKind::Umbrella, InteractionVerb::EquipUse, false, true);
        assert_eq!(umb_rain.archetype, SkuFxArchetype::RainUmbrellaCanopy);
        assert_eq!(umb_rain.prop, Some(UnifiedPropKind::UmbrellaCanopy));
        assert_eq!(umb_rain.burst, VfxBurstKind::UmbrellaRainDeflect);
        assert_eq!(umb_rain.cue, Cue::UmbrellaOpenSnap);

        for (item, cue) in [
            (ItemKind::Tea, Cue::MugSip),
            (ItemKind::Milk, Cue::Sip),
            (ItemKind::WaterMeasure, Cue::Sip),
        ] {
            assert_eq!(
                sku_fx_for_item(item, InteractionVerb::ConsumeDrink, false, false).cue,
                cue
            );
        }

        let cold_fish = sku_fx_for_item(ItemKind::FishFillet, InteractionVerb::Pickup, true, false);
        assert_eq!(cold_fish.burst, VfxBurstKind::ColdChainMist);
        let cook_fish = sku_fx_for_item(ItemKind::FishFillet, InteractionVerb::Cook, false, false);
        assert_eq!(cook_fish.archetype, SkuFxArchetype::HotCulinarySteam);
        assert_eq!(cook_fish.burst, VfxBurstKind::HotSteamPlume);

        for hs in 0u8..58u8 {
            let prof = sku_fx_for_hs_family(hs);
            for verb in [InteractionVerb::OfferHandoff, InteractionVerb::Sell] {
                let pass = prof.for_verb(verb);
                assert_eq!(pass.gesture, SkuGestureKind::CheckoutHandoff);
                assert!(pass.trigger_handoff && !pass.emits_light);
                assert_eq!(
                    pass.visible_burst(verb),
                    pass.cold_chain.then_some(VfxBurstKind::ColdChainMist)
                );
            }
            assert_ne!(
                prof.archetype,
                SkuFxArchetype::CheckoutBagHandoff,
                "HS family {hs} must resolve to a specific non-fallback commodity archetype"
            );
        }
    }

    #[test]
    fn settling_a_service_keeps_resident_and_ticket_cues_without_replaying_the_players_action() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_message::<SpatialInteractionCue>()
            .add_plugins(SkuInteractionFxPlugin);
        let mut w = Sandbox::new(42);
        let player = w.active_protagonist_id();
        let event = SkuInteractionEvent::for_item(
            1,
            player,
            None,
            StoreyPosition {
                point: w.player(),
                level: 0,
            },
            InteractionVerb::Cook,
            ItemKind::Egg,
            0,
        );
        w.push_interaction_fx(SkuInteractionEvent {
            settled_service: true,
            ..event
        });
        // The distant action is within the radial search but separated
        // by three storeys. It cannot suppress the same actor coming near.
        for (offset, level) in [(1, 3), (3, -1), (4, 1), (5, -4)] {
            w.push_interaction_fx(SkuInteractionEvent {
                actor: AgentId(player.0 + offset),
                pos: StoreyPosition { level, ..event.pos },
                settled_service: true,
                ..event
            });
        }
        w.push_interaction_fx(SkuInteractionEvent {
            actor: AgentId(player.0 + 1),
            settled_service: true,
            ..event
        });
        // An admission uses the same paper category as a book. Validation
        // should neither interrupt a seated pose nor emit a page turn.
        let ticket = SkuInteractionEvent {
            actor: AgentId(player.0 + 2),
            item: Some(ItemKind::AdmissionTicket),
            verb: InteractionVerb::EquipUse,
            cents_delta: -600,
            ..event
        };
        w.push_interaction_fx(ticket);
        w.push_interaction_fx(SkuInteractionEvent {
            verb: InteractionVerb::Flush,
            item: None,
            hs_family: None,
            settled_service: true,
            ..event
        });
        app.insert_resource(Expedition::test_instance(w));
        app.update();
        assert!(
            app.world()
                .resource::<SkuGestureOverlayQueue>()
                .pending
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SkuVfxPool>().pooled_particle_count(),
            0
        );
        let cues = app.world().resource::<Messages<SpatialInteractionCue>>();
        assert_eq!(cues.len(), 5);
        assert_eq!(
            cues.iter_current_update_messages()
                .filter(|e| e.cue == Cue::ToiletFlush)
                .count(),
            1
        );
        let mut levels = [0; 3];
        for e in cues.iter_current_update_messages() {
            let dy = e.world_pos.y - 1.12;
            let level = (dy / 3.).round();
            assert!((dy - level * 3.).abs() < 0.005);
            levels[(level as i32 + 1) as usize] += 1;
            let expected = if level == 0. { 1. } else { 0.12589254 };
            assert!((e.transmission - expected).abs() < 1e-5);
        }
        assert_eq!(levels, [1, 3, 1]);
        assert!(
            cues.iter_current_update_messages()
                .any(|s| s.cue == Cue::BankPaper)
        );
        app.world_mut()
            .resource_mut::<Expedition>()
            .world
            .push_interaction_fx(event);
        app.world_mut()
            .resource_mut::<Expedition>()
            .world
            .push_interaction_fx(SkuInteractionEvent {
                verb: InteractionVerb::Purchase,
                ..ticket
            });
        app.update();
        assert_eq!(
            app.world()
                .resource::<SkuGestureOverlayQueue>()
                .pending
                .len(),
            2
        );
        assert_eq!(app.world().resource::<SkuVfxPool>().bursts_emitted(), 2);
    }

    #[test]
    fn sku_vfx_pool_caps_at_96_particles_4_lights_and_zero_steady_state_asset_growth() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_message::<SpatialInteractionCue>()
            .add_plugins(SkuInteractionFxPlugin);

        let mut world = Sandbox::new(42);
        let pos = StoreyPosition {
            point: world.player(),
            level: 0,
        };
        let burst_items = [
            (ItemKind::BrewedCoffee, InteractionVerb::ConsumeDrink),
            (ItemKind::CraftSoda, InteractionVerb::ConsumeDrink),
            (ItemKind::PastryBox, InteractionVerb::ConsumeEat),
            (ItemKind::FishFillet, InteractionVerb::Pickup),
            (ItemKind::Shampoo, InteractionVerb::Wash),
            (ItemKind::ColdMedicine, InteractionVerb::Treat),
            (ItemKind::Umbrella, InteractionVerb::EquipUse),
            (ItemKind::Paperback, InteractionVerb::ReadFlip),
            (ItemKind::Wrench, InteractionVerb::WorkTool),
            (ItemKind::LightBulb, InteractionVerb::ToggleLight),
            (ItemKind::CutFlowers, InteractionVerb::OfferHandoff),
        ];
        // Push 32 events (~150+ particles requested, 8+ light triggers) to prove ring capping.
        for i in 0..32u64 {
            let (item, verb) = burst_items[(i as usize) % burst_items.len()];
            world.push_interaction_fx(SkuInteractionEvent {
                tick: i,
                actor: AgentId(i as u32 % 4),
                target_actor: (verb == InteractionVerb::OfferHandoff).then_some(AgentId(2)),
                pos,
                verb,
                item: Some(item),
                hs_family: None,
                settled_service: false,
                cents_delta: 0,
            });
        }
        app.insert_resource(Expedition::test_instance(world));
        app.update();

        let meshes_warm = app.world().resource::<Assets<Mesh>>().len();
        let mats_warm = app.world().resource::<Assets<StandardMaterial>>().len();
        assert!(
            meshes_warm <= 2,
            "SkuVfxPool must reuse <= 2 shared meshes (got {meshes_warm})"
        );
        assert!(
            mats_warm <= VfxBurstKind::COUNT,
            "SkuVfxPool material cache bounded (got {mats_warm})"
        );
        assert!(
            app.world().resource::<SkuVfxPool>().pooled_particle_count()
                <= MAX_INTERACTION_VFX_PARTICLES
        );
        assert!(
            app.world()
                .resource::<InteractionLightPool>()
                .pooled_count()
                <= MAX_INTERACTION_FX_LIGHTS
        );

        // Run 120 steady-state frames with repeated bursts: zero Assets<Mesh>/<StandardMaterial> growth.
        for frame in 0..120u64 {
            let (item, verb) = burst_items[(frame as usize) % burst_items.len()];
            let p = StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            };
            app.world_mut()
                .resource_mut::<Expedition>()
                .world
                .push_interaction_fx(SkuInteractionEvent {
                    tick: 100 + frame,
                    actor: AgentId(0),
                    target_actor: None,
                    pos: p,
                    verb,
                    item: Some(item),
                    hs_family: None,
                    settled_service: false,
                    cents_delta: 0,
                });
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), meshes_warm);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            mats_warm
        );
        assert_eq!(
            app.world().resource::<SkuVfxPool>().pooled_particle_count(),
            MAX_INTERACTION_VFX_PARTICLES
        );
        assert!(
            app.world()
                .resource::<InteractionLightPool>()
                .pooled_count()
                <= MAX_INTERACTION_FX_LIGHTS
        );
    }

    #[test]
    fn sku_fx_particle_scales_are_taa_legible_and_drain_runs_post_rebase_in_sync_views() {
        // 1. All micro-particle burst kinds stay in crisp TAA-legible range (`>= 0.028 m`).
        let micro_kinds = [
            VfxBurstKind::FizzDropletMist,
            VfxBurstKind::CrumbAromaDust,
            VfxBurstKind::LatherBubbles,
            VfxBurstKind::ClinicReliefPulse,
            VfxBurstKind::UmbrellaRainDeflect,
            VfxBurstKind::PaperAirFlutter,
            VfxBurstKind::WorkSparkDust,
            VfxBurstKind::WarmBulbPulse,
            VfxBurstKind::FlowerPetalDrift,
            VfxBurstKind::ReceiptCoinGlint,
        ];
        for kind in micro_kinds {
            let (_, _, scale) = burst_initial_kinematics(kind, 0.5, 0.0);
            assert!(
                (0.028..=0.045).contains(&scale),
                "{kind:?} micro-particle base_scale {scale} m outside TAA-legible [0.028, 0.045] m"
            );
        }
        for plume in [VfxBurstKind::HotSteamPlume, VfxBurstKind::ColdChainMist] {
            let (_, _, scale) = burst_initial_kinematics(plume, 0.5, 0.0);
            assert!(
                scale >= 0.055,
                "{plume:?} plume scale {scale} m unexpectedly small"
            );
        }

        // 2. Scheduling after `SimSet::Rebase` prevents REBASE_DISTANCE VFX displacement.
        let mut app = App::new();
        crate::configure_sim_sets(&mut app);
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_message::<SpatialInteractionCue>()
            .add_plugins(SkuInteractionFxPlugin)
            .add_systems(
                Update,
                crate::streaming::rebase_origin
                    .in_set(SimSet::Rebase)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            );

        let mut world = Sandbox::new(42);
        let player = world.player();
        world.push_interaction_fx(SkuInteractionEvent {
            tick: 1,
            actor: AgentId(0),
            target_actor: None,
            pos: StoreyPosition {
                point: player,
                level: 0,
            },
            verb: InteractionVerb::ConsumeDrink,
            item: Some(ItemKind::CraftSoda),
            hs_family: None,
            settled_service: false,
            cents_delta: 0,
        });
        let mut exp = Expedition::test_instance(world);
        // Force `rebase_origin` to fire in `SimSet::Rebase` on the same frame as the FX event.
        exp.render_origin = Point::new(player.x - (crate::REBASE_DISTANCE as i32 + 24), player.y);
        app.insert_resource(exp);
        app.update();

        let exp_after = app.world().resource::<Expedition>();
        assert_eq!(exp_after.origin_shifts, 1);
        let expected_rel = ground_rel(player, exp_after.render_origin);
        let mut particle_q = app.world_mut().query::<(&Transform, &SkuVfxParticle)>();
        let mut active_count = 0usize;
        for (tf, p) in particle_q.iter(app.world()) {
            if !p.active {
                continue;
            }
            active_count += 1;
            let horiz_err =
                (tf.translation.x - expected_rel.x).hypot(tf.translation.z - expected_rel.z);
            assert!(
                horiz_err < 2.0,
                "post-rebase VFX particle shifted by {horiz_err:.2} m (got {:?}, expected near {:?})",
                tf.translation,
                expected_rel
            );
        }
        assert!(
            active_count > 0,
            "post-rebase SKU FX event must spawn particles at the rebased origin"
        );
    }
}
