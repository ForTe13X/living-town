//! The public teller position uses the ordinary E interaction.
use super::{Expedition, footfall_audio::Cue, sound};
use sandbox_world::{
    Sandbox,
    bank::{BankCustomer, BankPhase, BankService},
    stock::ItemKind,
};

fn at_window(world: &Sandbox) -> Option<BankService> {
    let s = world.bank_service()?;
    (s.customer_side.level == world.player_level() && s.customer_side.point == world.player())
        .then_some(s)
}

pub(super) fn hint(world: &Sandbox) -> Option<&'static str> {
    let s = at_window(world)?;
    Some(match (s.phase, s.customer) {
        (BankPhase::Idle, _) => {
            if world
                .inventory()
                .iter()
                .any(|stack| stack.item == ItemKind::DepositSlip)
            {
                if s.has_rolls {
                    "E to present a deposit slip."
                } else {
                    "The teller drawer is out of coin rolls."
                }
            } else {
                "Pick up a deposit slip at the forms counter (I, then T)."
            }
        }
        (BankPhase::Ready, Some(BankCustomer::Player)) => "E to collect your coin roll.",
        (BankPhase::Requested, Some(BankCustomer::Player)) => {
            "The teller is preparing your coin roll."
        }
        _ => "The teller is serving another customer.",
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Request,
    Collect,
    Wait,
}

/// Both the keyboard and native route observer enter through this function.
/// Reserve E only at the signed customer position.
pub(super) fn interact(exp: &mut Expedition) -> Option<Action> {
    let s = at_window(&exp.world)?;
    let action = match (s.phase, s.customer) {
        (BankPhase::Idle, _) if exp.world.request_bank_service() => {
            sound(exp, Cue::BankPaper);
            exp.status = "Presented a deposit slip.".into();
            Action::Request
        }
        (BankPhase::Ready, Some(BankCustomer::Player)) if exp.world.collect_bank_service() => {
            sound(exp, Cue::BankCoins);
            exp.status = "Collected one coin roll.".into();
            Action::Collect
        }
        _ => Action::Wait,
    };
    Some(action)
}
