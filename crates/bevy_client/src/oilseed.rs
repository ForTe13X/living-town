//! Player controls for the signed oilseed stations.
use crate::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox, WorldSource,
    oilseed::{OilseedAction, OilseedStation},
    stock::ItemKind,
};

pub(crate) fn interact(expedition: &mut Expedition) -> Option<OilseedAction> {
    let (id, station) = expedition.world.nearby_oilseed_station()?;
    let action = expedition.world.operate_oilseed(id, station);
    let status = expedition.world.oilseed_status(id)?;
    expedition.status = match action {
        OilseedAction::Inspected if station == OilseedStation::Raw => {
            format!("Receiving hopper holds {} units of soybeans.", status.raw)
        }
        OilseedAction::Inspected => format!(
            "Meal deck holds {} units. {} units dispatched to the feed mill.",
            status.meal, status.meal_dispatched
        ),
        OilseedAction::Started => "The expeller starts a four-unit soybean batch.".into(),
        OilseedAction::Running => "The expeller is pressing a batch.".into(),
        OilseedAction::ReserveEmpty => "The receiving hopper has less than one batch left.".into(),
        OilseedAction::OutputFull => {
            "Clear the meal deck or oil packout before starting the press.".into()
        }
        OilseedAction::OilCollected => "Collected a can of crude soybean oil.".into(),
        OilseedAction::OilEmpty => "The oil packout is empty.".into(),
        OilseedAction::PocketFull => "Your pack is full.".into(),
        OilseedAction::NotAtStation => return None,
    };
    if action == OilseedAction::Started {
        sound(expedition, Cue::OilseedDrive);
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (id, station) = world.nearby_oilseed_station()?;
    let stock = world.oilseed_status(id)?;
    Some(match station {
        OilseedStation::Raw => format!("Soybean receiving   /   {} raw   /   E inspect", stock.raw),
        OilseedStation::Press if let Some(batch) = stock.batch => format!(
            "Expeller running   /   {} ticks remaining",
            batch.due.saturating_sub(world.inhabitant_tick())
        ),
        OilseedStation::Press => format!(
            "Expeller controls   /   E press four units   /   {} raw, {} meal, {} oil",
            stock.raw, stock.meal, stock.oil
        ),
        OilseedStation::Meal => format!("Meal deck   /   {} ready   /   E inspect", stock.meal),
        OilseedStation::Oil => {
            let packed = world
                .inventory()
                .iter()
                .find(|item| item.item == ItemKind::CrudeSoyOil)
                .map_or(0, |item| item.quantity);
            format!(
                "Crude oil packout   /   {} ready   /   {} in pack   /   E collect",
                stock.oil, packed
            )
        }
    })
}

pub(crate) fn yard_inward(world: &Sandbox) -> Option<[i32; 2]> {
    if world.player_level() != 0 {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let (site, role) = region.oilseed_at(world.player())?;
    (!role.is_building()
        || world
            .active_building_plan()
            .is_some_and(|plan| plan.id == site.id))
    .then_some(site.inward)
}
