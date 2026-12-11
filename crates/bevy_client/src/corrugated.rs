//! Player controls and stock read-outs for fitted carton supplies.
use crate::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox, WorldSource,
    corrugated::{CorrugatedAction, CorrugatedStation, CorrugatedStatus},
};
use worldgen::{
    Point,
    regional::{CorrugatedLink, CorrugatedTier},
};

pub(crate) fn site(world: &Sandbox) -> Option<(&CorrugatedLink, Point, [i32; 2])> {
    if world.player_level() != 0 {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let site = region.industrial_site_at(world.player())?;
    Some((region.corrugated_link(site.id)?, site.id, site.forward))
}

pub(crate) fn display(world: &Sandbox) -> Option<(String, String)> {
    let (link, id, _) = site(world)?;
    let status = world.corrugated_status(link.converter)?;
    let title = if id == link.converter {
        match link.tier {
            CorrugatedTier::Compact => "Prairie Carton Works / Compact line",
            CorrugatedTier::Extended => "Prairie Carton Works / Extended line",
        }
    } else {
        "Preserves factory / Carton packing"
    };
    let counts = if id == link.converter {
        format!(
            "Board {}   Flat cartons {}   Trim {}",
            status.sheets, status.flat_cases, status.trim
        )
    } else {
        format!(
            "Delivered {}   Empty cartons {}   Sealed {}",
            status.received_cases,
            status.available_cases,
            staged_cases(world, &status)
        )
    };
    let movement = if status.hand_case {
        "Carrying one empty carton"
    } else if status.shipment.is_some() {
        "Cartons in transit"
    } else if status.returning {
        "Truck returning empty"
    } else {
        "Carton service"
    };
    Some((title.into(), format!("{counts}\n{movement}")))
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<CorrugatedAction> {
    let (id, station) = expedition.world.nearby_corrugated_station()?;
    let action = expedition.world.operate_corrugated(id, station);
    expedition.status = match action {
        CorrugatedAction::Inspected => return Some(action),
        CorrugatedAction::Started => "Feeding corrugated board through the converting line.",
        CorrugatedAction::Running => "A batch is already moving through the line.",
        CorrugatedAction::NoSheets => "This batch needs four units of corrugated board.",
        CorrugatedAction::OutputFull => "The staging pallet needs space.",
        CorrugatedAction::NoDelivery => "No delivered cartons are ready to carry.",
        CorrugatedAction::HandsFull => "Carry the empty carton to its packing contact.",
        CorrugatedAction::PickedUp => "Picked up one delivered carton for the packing bench.",
        CorrugatedAction::NeedCase => "Bring an empty carton from the receiving pallet.",
        CorrugatedAction::NeedPreserves => "The finished preserves rack needs two jars.",
        CorrugatedAction::Packed => "Two preserves jars packed into one sealed case.",
        CorrugatedAction::NotAtStation => return None,
    }
    .into();
    match action {
        CorrugatedAction::Started => sound(expedition, Cue::OilseedDrive),
        CorrugatedAction::PickedUp => sound(expedition, Cue::BankPaper),
        CorrugatedAction::Packed => sound(expedition, Cue::ShelfHandling),
        _ => {}
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (id, station) = world.nearby_corrugated_station()?;
    let stock = world.corrugated_status(id)?;
    Some(station_hint(
        station,
        stock,
        world.inhabitant_tick(),
        staged_cases(world, &stock),
    ))
}

fn staged_cases(world: &Sandbox, status: &CorrugatedStatus) -> u16 {
    world
        .preserves_market_status(status.converter)
        .map_or(status.packed_cases, |market| market.on_pallet)
}

fn station_hint(
    station: CorrugatedStation,
    stock: CorrugatedStatus,
    now: u64,
    staged: u16,
) -> String {
    match station {
        CorrugatedStation::Intake => {
            format!("Board intake   /   {} sheets available", stock.sheets)
        }
        CorrugatedStation::Line => match stock.cycle {
            Some(cycle) => format!(
                "Printing, slotting and gluing   /   {} ticks",
                cycle.due.saturating_sub(now)
            ),
            None => format!(
                "Converting line   /   {} sheets   /   E feed four",
                stock.sheets
            ),
        },
        CorrugatedStation::Dispatch => format!(
            "Flat carton pallet   /   {} ready for dispatch",
            stock.flat_cases
        ),
        CorrugatedStation::Trim => format!("Separated board trim   /   {} units", stock.trim),
        CorrugatedStation::Receiver => format!(
            "Carton receiving   /   {} available   /   E take one",
            stock.available_cases
        ),
        CorrugatedStation::Packing if stock.hand_case => {
            "Packing bench   /   E pack two preserves jars".into()
        }
        CorrugatedStation::Packing => format!("Packing bench   /   {} sealed cases staged", staged),
    }
}
