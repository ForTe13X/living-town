//! Operating the factory dispatch and signed dry-grocery counters.
use crate::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox, WorldSource,
    preserves_market::{
        PreservesMarketAction as Action, PreservesMarketHeld as Held,
        PreservesMarketStation as Station,
    },
};
use worldgen::regional::PreservesMarket;

pub(crate) fn active(world: &Sandbox) -> Option<&PreservesMarket> {
    if world.player_level() != 0 {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let at = world.player();
    if let Some(plan) = world.active_building_plan()
        && let Some(market) = region.preserves_market(plan.id)
        && plan.id == market.grocer
    {
        return Some(market);
    }
    region.preserves_markets().find(|market| {
        market.delivery.unload_route.contains(&at)
            || market.delivery.bay_cells.binary_search(&at).is_ok()
    })
}

pub(crate) fn display(world: &Sandbox) -> Option<(String, String)> {
    let market = active(world)?;
    let status = world.preserves_market_status(market.converter)?;
    let count = format!(
        "Receiving {} sealed  /  Sales shelf {} jars",
        status.sealed_receiver, status.shelf_jars
    );
    let hand = match status.held {
        Some(Held::SealedCase) => "\nCarrying a sealed case",
        Some(Held::JarTray) => "\nCarrying two jars",
        None => "",
    };
    Some(("Grocer / Prairie Orchard preserves".into(), count + hand))
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (id, station) = world.nearby_preserves_market_station()?;
    let status = world.preserves_market_status(id)?;
    let text = match (station, status.held) {
        (Station::Dispatch, _) => format!(
            "Preserves dispatch  /  {} at packout  /  E send a case",
            status.on_pallet
        ),
        (Station::Receiver, Some(Held::SealedCase)) => "Dry receiving  /  E open the case".into(),
        (Station::Receiver, Some(Held::JarTray)) => "Carry the jar tray to the sales shelf".into(),
        (Station::Receiver, None) => format!(
            "Dry receiving  /  {} sealed  /  E lift one",
            status.sealed_receiver
        ),
        (Station::Sales, Some(Held::JarTray)) => "Preserves shelf  /  E stock both jars".into(),
        (Station::Sales, _) => format!(
            "Preserves shelf  /  {} jars  /  I inventory, T take",
            status.shelf_jars
        ),
    };
    Some(text)
}

pub(crate) fn interact(exp: &mut Expedition) -> Option<Action> {
    let (id, station) = exp.world.nearby_preserves_market_station()?;
    let result = exp.world.operate_preserves_market(id, station);
    let text = match result {
        Action::Dispatched => "A sealed case left the factory for the grocer.",
        Action::PickedUp => "Lifted one sealed preserves case.",
        Action::Unpacked => "Opened the case. Carry the two jars to the sales shelf.",
        Action::Stocked => "Stocked two jars of apple preserves.",
        Action::NoCase => "Pack a sealed case before dispatch.",
        Action::ReceiverFull => "The grocer needs a free dry receiving space.",
        Action::CarrierBusy => "The delivery vehicle is already working.",
        Action::NoDelivery => "No sealed cases are waiting at this bench.",
        Action::HandsFull => "Put down your current load first.",
        Action::NeedTray => "Open a delivered case at dry receiving first.",
        Action::ShelfFull => "The shelf needs room for both jars.",
        Action::NotAtStation => return None,
    };
    exp.status = text.into();
    match result {
        Action::Dispatched | Action::Unpacked => sound(exp, Cue::BankPaper),
        Action::PickedUp | Action::Stocked => sound(exp, Cue::ShelfHandling),
        _ => {}
    }
    Some(result)
}
