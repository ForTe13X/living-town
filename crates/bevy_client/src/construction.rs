//! Player controls for signed reclamation and precast workstations.
use crate::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox, WorldSource,
    construction::{ConstructionAction, ConstructionCastPhase, ConstructionStation},
};
use worldgen::regional::{ConstructionKind, ConstructionYard};

pub(crate) fn yard(world: &Sandbox) -> Option<&ConstructionYard> {
    if world.player_level() != 0 {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let (_, yard, _) = region.construction_at(world.player())?;
    Some(yard)
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<ConstructionAction> {
    let (id, station) = expedition.world.nearby_construction_station()?;
    let action = expedition.world.operate_construction(id, station);
    expedition.status = match action {
        ConstructionAction::Inspected => return Some(action),
        ConstructionAction::CrushStarted => "Screening the weighed rubble lot.".into(),
        ConstructionAction::CastStarted => "Mixing a weighed batch for two kerbs.".into(),
        ConstructionAction::Running => "The current batch is still in progress.".into(),
        ConstructionAction::InputEmpty => "The material bin needs another batch of stock.".into(),
        ConstructionAction::AuxiliaryEmpty => "The binder and water reserve is empty.".into(),
        ConstructionAction::OutputFull => {
            "The output needs a clear bay before another batch.".into()
        }
        ConstructionAction::CureReady => {
            "The forms are ready. Demould at the dispatch pallet.".into()
        }
        ConstructionAction::Demoulded => "Two cured kerbs staged on the dispatch pallet.".into(),
        ConstructionAction::NotReady => "The forms need more curing time.".into(),
        ConstructionAction::NotAtStation => return None,
    };
    match action {
        ConstructionAction::CrushStarted => {
            sound(expedition, Cue::ConstructionDrive { mixer: false })
        }
        ConstructionAction::CastStarted => {
            sound(expedition, Cue::ConstructionDrive { mixer: true })
        }
        ConstructionAction::Demoulded => sound(expedition, Cue::MetalToolClink),
        _ => {}
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let yard = yard(world)?;
    let (id, station) = world.nearby_construction_station()?;
    let status = world.construction_status(id)?;
    let now = world.inhabitant_tick();
    Some(match (yard.kind, station) {
        (ConstructionKind::Reclamation, ConstructionStation::Intake) => {
            format!("Salvage bay   /   {} rubble in reserve", status.rubble)
        }
        (ConstructionKind::Reclamation, ConstructionStation::Process)
            if let Some(run) = status.crush =>
        {
            format!(
                "Crusher and screen running   /   {} ticks remaining",
                run.due.saturating_sub(now)
            )
        }
        (ConstructionKind::Reclamation, ConstructionStation::Process) => format!(
            "Reclamation controls   /   {} rubble   /   E screen four units",
            status.rubble
        ),
        (ConstructionKind::Reclamation, ConstructionStation::Output) => format!(
            "Graded aggregate   /   {} awaiting dispatch",
            status.graded_aggregate
        ),
        (ConstructionKind::Reclamation, _) => {
            format!("Screened fines   /   {} in the separate bay", status.fines)
        }
        (ConstructionKind::Precast, ConstructionStation::Intake) => {
            format!("Aggregate receiving   /   {} available", status.aggregate)
        }
        (ConstructionKind::Precast, ConstructionStation::Auxiliary) => format!(
            "Binder and water   /   {} batches remaining",
            status.allotments
        ),
        (ConstructionKind::Precast, ConstructionStation::Process) if status.cast.is_none() => {
            format!(
                "Casting controls   /   {} aggregate   /   E start a two-kerb batch",
                status.aggregate
            )
        }
        (ConstructionKind::Precast, ConstructionStation::Output)
            if status.cast_phase == Some(ConstructionCastPhase::Ready) =>
        {
            "Cure complete   /   E demould two kerbs onto the pallet".into()
        }
        (ConstructionKind::Precast, ConstructionStation::Output) if status.cast.is_none() => {
            format!("Dispatch pallet   /   {} cured kerbs staged", status.kerbs)
        }
        (ConstructionKind::Precast, _) => match (status.cast, status.cast_phase) {
            (Some(cast), Some(ConstructionCastPhase::Mixing)) => format!(
                "Mixing and casting   /   {} ticks remaining",
                cast.mixed.saturating_sub(now)
            ),
            (Some(cast), Some(ConstructionCastPhase::Curing)) => format!(
                "Forms covered and curing   /   {} ticks remaining",
                cast.due.saturating_sub(now)
            ),
            (_, Some(ConstructionCastPhase::Ready)) => {
                "Cure complete   /   visit the dispatch pallet".into()
            }
            _ => "Curing rack empty".into(),
        },
    })
}
