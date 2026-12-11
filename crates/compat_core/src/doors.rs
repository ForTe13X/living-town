//! Constructor lock decisions given the two bounded draws from the installed sprite path.

#[derive(Debug, PartialEq, Eq)]
pub struct InitialLock {
    pub locked: bool,
    pub keyed: bool,
    pub used_percent: bool,
    pub used_third: bool,
}

pub fn sprite_door_lock(
    option: i32,
    percent: u8,
    third: u8,
    forced: bool,
    open: bool,
) -> InitialLock {
    let chance = match option {
        1 => None,
        2 => Some(5),
        3 => Some(10),
        4 => Some(50),
        5 => Some(60),
        6 => Some(70),
        _ => Some(69),
    };
    let random_lock = chance.is_some_and(|limit| percent < limit);
    InitialLock {
        locked: !open && (forced || random_lock),
        keyed: !open && (forced || random_lock && third == 0),
        used_percent: chance.is_some(),
        used_third: random_lock,
    }
}
