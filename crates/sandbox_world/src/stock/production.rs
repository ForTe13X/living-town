use super::*;
use worldgen::regional::FactoryMachineKind;

/// Each completed operation transforms one tracked batch into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    Wind,
    Weave,
    Saw,
    Plane,
    Cook,
    Fill,
    CutSteel,
    TurnSleeve,
    InspectSleeve,
}

impl Process {
    pub(crate) fn machine(kind: FactoryMachineKind) -> Self {
        match kind {
            FactoryMachineKind::Winder => Self::Wind,
            FactoryMachineKind::Loom => Self::Weave,
            FactoryMachineKind::HeadSaw => Self::Saw,
            FactoryMachineKind::Planer => Self::Plane,
            FactoryMachineKind::Kettle => Self::Cook,
            FactoryMachineKind::FillingLine => Self::Fill,
            FactoryMachineKind::MetalCutoff => Self::CutSteel,
            FactoryMachineKind::TurningCenter => Self::TurnSleeve,
            FactoryMachineKind::InspectionBench => Self::InspectSleeve,
        }
    }
    pub fn goods(self) -> (ItemKind, ItemKind) {
        use ItemKind::*;
        match self {
            Self::Wind => (Fiber, Spool),
            Self::Weave => (Spool, Cloth),
            Self::Saw => (Timber, RoughBoard),
            Self::Plane => (RoughBoard, Board),
            Self::Cook => (Apple, FruitMash),
            Self::Fill => (FruitMash, Preserves),
            Self::CutSteel => (SteelStock, SteelBlank),
            Self::TurnSleeve => (SteelBlank, TurnedSleeve),
            Self::InspectSleeve => (TurnedSleeve, BearingSleeve),
        }
    }
    pub fn first(self) -> bool {
        matches!(self, Self::Wind | Self::Saw | Self::Cook | Self::CutSteel)
    }

    pub(super) fn metalworking(self) -> bool {
        matches!(
            self,
            Self::CutSteel | Self::TurnSleeve | Self::InspectSleeve
        )
    }
}

impl Stock {
    pub(crate) fn for_generator(source: &crate::WorldSource) -> Self {
        let recipe = match source {
            crate::WorldSource::Region(w) => RecipeVersion::for_version(w.version()),
            crate::WorldSource::Expedition(_) => RecipeVersion::Departments,
        };
        Self {
            recipe,
            ..Self::default()
        }
    }
}

impl Sandbox {
    pub fn production_totals(&self) -> &BTreeMap<Process, u32> {
        &self.stock.production
    }
    pub(crate) fn runs_production(&self) -> bool {
        self.stock.recipe.has_factory_logistics()
    }
    pub(crate) fn operate_machine(
        &mut self,
        process: Process,
        parcel: &mut Option<ItemKind>,
    ) -> bool {
        let (input, output) = process.goods();
        if *parcel != Some(input) {
            return false;
        }
        let n = self.stock.production.entry(process).or_default();
        let Some(next) = n.checked_add(1) else {
            return false;
        };
        *n = next;
        *parcel = Some(output);
        true
    }
}
