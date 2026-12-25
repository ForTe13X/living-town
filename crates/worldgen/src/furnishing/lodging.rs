//! Fitted bedroom, bathroom and service fixtures for a single numbered lodging unit.
use crate::{BuildingPlan, Point, PropSlot};
mod fit;
mod public;
mod public_light;
mod reception;
mod suite;
pub(crate) use GuestRoomStyle as Property;
pub(crate) use fit::{fit, motel_guest};
pub use public::public_waiting;
pub(crate) use public::{LobbyZone, fit_public_waiting};
pub use public_light::{HotelLight, HotelLightKind, public_lights};
pub use reception::{HotelReception, HotelReceptionKind, reception};
pub use suite::{
    GuestDecor, GuestDecorKind, GuestFinishTier, GuestSuiteLayout, GuestSuitePlan, GuestSuiteZone,
    GuestZoneKind,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestAccess {
    Corridor,
    OutdoorGrade,
    OutdoorGallery,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestBed {
    pub head: Point,
    pub foot: Point,
    /// Lateral head and foot of the same double bed. Both squares are solid.
    pub companion: Option<[Point; 2]>,
    /// Direction from the head to the foot. The approach lies beside the head.
    pub facing: u8,
    pub approach: Point,
}

impl GuestBed {
    pub fn occupied(&self) -> impl Iterator<Item = Point> {
        [self.head, self.foot]
            .into_iter()
            .chain(self.companion.into_iter().flatten())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestTvSupport {
    LowStand,
    Drawers,
    WritingTable,
    FloorConsole,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestRoomStyle {
    MotorCourt,
    MixedHotel,
    CompactRoadside,
    /// Drawer-mounted receivers and bedside lamps drawn from a separate tower property.
    CompactTowerVariant,
    DiningHotel,
    GalleryLampCourt,
    GalleryWritingCourt,
    GalleryPrintCourt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestTelevision {
    pub slot: PropSlot,
    pub support: GuestTvSupport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestBathKind {
    Sink,
    Toilet,
    Tub,
    Shower,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestBathFixture {
    pub slot: PropSlot,
    pub kind: GuestBathKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestWall {
    /// Room-side anchor, with the solid wall directly behind the inward normal.
    pub point: Point,
    pub facing: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestAdornment {
    WaterSet,
    MiniatureTree,
    Pottery,
}

/// Outcome of the property's parallel single-bed allocation for this suite.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuestTwinFit {
    NotRequested,
    /// The property requested a pair but the footprint or its approaches did not fit.
    Unavailable,
    SharedDrawers,
    SharedWritingTable,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestRoom {
    /// Building, signed floor and guest-side entrance identify the suite.
    pub entrance: Point,
    pub outside: Point,
    pub bath_door: Point,
    pub bath_approach: Point,
    pub access: GuestAccess,
    pub style: GuestRoomStyle,
    pub twin_fit: GuestTwinFit,
    pub beds: Vec<GuestBed>,
    pub nightstand: Option<PropSlot>,
    pub has_lamp: bool,
    pub wardrobe: Option<PropSlot>,
    pub bookshelf: Option<PropSlot>,
    /// Contiguous bedroom cabinets, ordered along their common working face.
    pub counters: Vec<PropSlot>,
    pub television: Option<GuestTelevision>,
    pub chair: Option<PropSlot>,
    pub desk: Option<PropSlot>,
    /// A writing-table lamp stands on the registered desk independently of the bedside light.
    pub desk_lamp: bool,
    pub bath: Vec<GuestBathFixture>,
    pub painting: Option<GuestWall>,
    pub mirror: Option<GuestWall>,
    pub adornment: Option<(PropSlot, GuestAdornment)>,
    /// Shared stock fixture reached from this storey's public route.
    pub service: Option<PropSlot>,
    /// Functional areas and finish package fitted to this suite's signed floor.
    pub suite: Option<GuestSuitePlan>,
}

impl GuestRoom {
    pub fn decorations(&self) -> &[GuestDecor] {
        self.suite.as_ref().map_or(&[], |suite| &suite.decorations)
    }

    /// A single fixed display leaves the other work surfaces free for supplies.
    pub fn counter_dressing(&self) -> Option<(PropSlot, GuestAdornment)> {
        let end = *self.counters.last()?;
        let kind = match crate::sample(0x60b4, 0x239, self.entrance.x, self.entrance.y) % 8 {
            0 => GuestAdornment::MiniatureTree,
            1..=3 => GuestAdornment::Pottery,
            _ => GuestAdornment::WaterSet,
        };
        Some((end, kind))
    }

    /// Physical support between the heads, with its clear working face.
    pub fn shared_twin_surface(&self) -> Option<PropSlot> {
        match self.twin_fit {
            GuestTwinFit::SharedDrawers => self.nightstand,
            GuestTwinFit::SharedWritingTable => self.desk,
            _ => None,
        }
    }
}

pub fn guest_rooms(building: &BuildingPlan, level: i8) -> &[GuestRoom] {
    building
        .resolved_storeys
        .as_ref()
        .and_then(|s| s.lodging.get(&level))
        .map(Vec::as_slice)
        .unwrap_or_default()
}
