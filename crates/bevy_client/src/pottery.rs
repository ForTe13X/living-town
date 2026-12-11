//! Player operation and audible work at signed wheels and kilns.
use super::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox,
    pottery::{PotteryMachine, PotteryOperator, PotteryStage as Stage},
};
use worldgen::storeys::StoreyPosition;

fn in_reach(world: &Sandbox) -> Option<PotteryMachine> {
    world.pottery_machine(world.pottery_station_in_reach()?)
}

pub(super) fn hint(world: &Sandbox) -> Option<&'static str> {
    let m = in_reach(world)?;
    Some(match (m.stage, m.operator) {
        (Stage::Idle, _) if world.pottery_workshop()?.kiln.is_some_and(|k| k.at == m.at) => {
            "E to fire a carried unfired mug. The kiln needs timber and an igniter (I to inspect)."
        }
        (Stage::Idle, _) => "E to throw a mug. Bring clay and a quarter litre of water.",
        (Stage::Forming, Some(PotteryOperator::Player)) => {
            "Stay at the wheel to finish. X returns the clay and water."
        }
        (Stage::Firing, Some(PotteryOperator::Player)) => "The kiln is firing your mug.",
        (Stage::WheelReady, Some(PotteryOperator::Player)) => {
            "E to lift your unfired mug from the wheel."
        }
        (Stage::KilnReady, Some(PotteryOperator::Player)) => {
            "E to collect your fired stoneware mug."
        }
        _ => "The potter is using this station.",
    })
}

/// Returns None outside the working position, leaving E available to doors.
pub(super) fn interact(exp: &mut Expedition) -> Option<bool> {
    let m = in_reach(&exp.world)?;
    let ok = exp.world.operate_pottery(m.at);
    if ok {
        let (message, cue) = match m.stage {
            Stage::Idle if exp.world.pottery_machine(m.at)?.stage == Stage::Forming => {
                ("Centered the clay on the wheel.", Cue::WetWheel)
            }
            Stage::Idle => ("Loaded the kiln.", Cue::KilnDoor),
            Stage::WheelReady => ("Lifted the unfired mug.", Cue::ClayBoard),
            Stage::KilnReady => ("Collected the stoneware mug.", Cue::Stoneware),
            _ => return Some(false),
        };
        sound(exp, cue);
        exp.status = message.into();
    } else if let Some(hint) = hint(&exp.world) {
        exp.status = hint.into();
    }
    Some(ok)
}

pub(super) fn cancel(exp: &mut Expedition) -> bool {
    let Some(at) = exp.world.pottery_station_in_reach() else {
        return false;
    };
    if !exp.world.cancel_pottery(at) {
        return false;
    }
    exp.status = "Stopped the wheel and recovered the clay and water.".into();
    sound(exp, Cue::ClayBoard);
    true
}

/// Only the actual operator at this wheel gets the throwing pose.
pub(super) fn throwing_pose(world: &Sandbox) -> Option<(f32, f32)> {
    let m = in_reach(world)?;
    if m.stage != Stage::Forming || m.operator != Some(PotteryOperator::Player) {
        return None;
    }
    let p = world.player();
    let heading = ((m.at.point.x - p.x) as f32).atan2((m.at.point.y - p.y) as f32);
    let progress =
        (f32::from(m.total - m.remaining) + world.tick_fraction()) / f32::from(m.total.max(1));
    Some((heading, (progress * std::f32::consts::TAU * 2.).sin()))
}

#[derive(Default)]
pub(super) struct Contacts {
    prior: Vec<PotteryMachine>,
    tick: Option<u64>,
    customer: Option<(u64, bool)>,
}
impl Contacts {
    pub(super) fn observe(&mut self, exp: &mut Expedition) {
        let tick = exp.world.inhabitant_tick();
        if self.tick == Some(tick) {
            return;
        }
        let sequential = self
            .tick
            .replace(tick)
            .is_some_and(|t| t.checked_add(1) == Some(tick));
        let old = std::mem::take(&mut self.prior);
        let previous_customer = self.customer.take();
        let Some(s) = exp.world.pottery_workshop() else {
            return;
        };
        let ear = StoreyPosition {
            point: exp.world.player(),
            level: exp.world.player_level(),
        };
        if let sandbox_world::WorldSource::Region(region) = exp.world.worldgen()
            && let Some(shop) = region.pottery_shop(s.building)
            && shop.fitted_sales_displays
            && ear.level == 0
            && let Some(person) = exp
                .world
                .inhabitants()
                .into_iter()
                .find(|p| p.occupation == "Pottery customer")
        {
            self.customer = Some((person.id, person.carrying.is_some()));
            if sequential
                && previous_customer == Some((person.id, false))
                && person.carrying.is_some()
                && person.at.level == ear.level
                && person.activity == sandbox_world::inhabitants::Activity::Working
                && ear.point.x.abs_diff(person.at.point.x) + ear.point.y.abs_diff(person.at.point.y)
                    <= 6
                && shop
                    .wares
                    .iter()
                    .chain(shop.entrance_tables.iter().flatten())
                    .any(|s| worldgen::regional::PotteryShop::working_side(*s) == person.at.point)
            {
                sound(exp, Cue::ShelfHandling);
            }
        }
        self.prior = s.wheels;
        self.prior.extend(s.kiln);
        for m in &self.prior {
            if !sequential
                || ear.level != m.at.level
                || ear.point.x.abs_diff(m.at.point.x) + ear.point.y.abs_diff(m.at.point.y) > 6
            {
                continue;
            }
            let Some(prev) = old.iter().find(|s| s.at == m.at) else {
                continue;
            };
            let resident = matches!(
                m.operator.or(prev.operator),
                Some(PotteryOperator::Resident(_))
            );
            let cue = match (prev.stage, m.stage) {
                (Stage::Forming, Stage::Forming)
                    if prev.remaining != m.remaining && m.remaining % 3 == 1 =>
                {
                    Cue::WetWheel
                }
                (Stage::Idle, Stage::Forming) if resident => Cue::WetWheel,
                (Stage::Idle, Stage::Firing) if resident => Cue::KilnDoor,
                (Stage::WheelReady, Stage::Idle) if resident => Cue::ClayBoard,
                (Stage::KilnReady, Stage::Idle) if resident => Cue::Stoneware,
                _ => continue,
            };
            sound(exp, cue);
        }
    }
}
