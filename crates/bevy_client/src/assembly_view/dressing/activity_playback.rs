//! The CRT responds to the real desk user; the eight key levers mirror the audible note.
use super::*;
use sandbox_world::home_activity::HomeActivityUse;
use worldgen::furnishing::activity::ActivityKind;

pub(super) struct Terminal {
    pub at: StoreyPosition,
    pub chair: Point,
    pub display: Entity,
    pub active: bool,
}

pub(super) struct Keyboard {
    pub at: StoreyPosition,
    pub keys: [Entity; 8],
    pub note: Option<u8>,
}

pub(super) fn key_transform(index: usize, down: bool) -> Transform {
    // The piano mesh leaves the eight middle pitches free at this hinge line.
    let x = 0.794 - (1.588 / 52.) * (23.5 + index as f32);
    Transform::from_xyz(x, 0.743, -0.1805).with_rotation(Quat::from_rotation_x(if down {
        -0.096
    } else {
        0.
    }))
}

#[derive(Default)]
pub(super) struct Playback {
    pub keyboards: Vec<Keyboard>,
    pub terminals: Vec<Terminal>,
    last: Option<(u64, Point, Option<HomeActivityUse>, u64)>,
    doors: BTreeSet<StoreyPosition>,
}

impl Playback {
    pub(super) fn refresh(&mut self, cmd: &mut Commands, world: &Sandbox, restore: u64) {
        if self.keyboards.is_empty() && self.terminals.is_empty() {
            return;
        }
        let player = world.player_home_activity();
        let key = (world.inhabitant_tick(), world.player(), player, restore);
        if self.last == Some(key) && self.doors == *world.open_storey_doors() {
            return;
        }
        self.last = Some(key);
        self.doors.clone_from(world.open_storey_doors());
        if !self.terminals.is_empty() {
            let occupied: BTreeSet<_> = world
                .inhabitants()
                .into_iter()
                .filter(|r| r.home_activity == Some(ActivityKind::Study))
                .filter_map(|r| r.seated_at)
                .collect();
            for terminal in &mut self.terminals {
                let active = player
                    .is_some_and(|p| p.kind == ActivityKind::Study && p.fixture == terminal.at)
                    || occupied.contains(&StoreyPosition {
                        point: terminal.chair,
                        level: terminal.at.level,
                    });
                if active != terminal.active {
                    cmd.entity(terminal.display).insert(if active {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                    terminal.active = active;
                }
            }
        }
        if !self.keyboards.is_empty() {
            let sounding = world.audible_home_piano();
            for keyboard in &mut self.keyboards {
                let next = sounding
                    .filter(|(at, _, _)| *at == keyboard.at)
                    .map(|(_, n, _)| n);
                if next != keyboard.note {
                    if let Some(end) = keyboard.note {
                        let i = usize::from(end);
                        cmd.entity(keyboard.keys[i]).insert(key_transform(i, false));
                    }
                    if let Some(start) = next {
                        let i = usize::from(start);
                        cmd.entity(keyboard.keys[i]).insert(key_transform(i, true));
                    }
                    keyboard.note = next;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eight_white_levers_move_their_front_edge_down_and_keep_the_hinges_seated() {
        for i in 0..8 {
            let rest = key_transform(i, false);
            let down = key_transform(i, true);
            assert_eq!(rest.translation, down.translation);
            let tip = Vec3::new(0., 0., -0.208);
            assert!(rest.transform_point(tip).y - down.transform_point(tip).y > 0.018);
            if i != 0 {
                assert!(rest.translation.x < key_transform(i - 1, false).translation.x);
            }
        }
    }
}
