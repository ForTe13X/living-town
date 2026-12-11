//! Durable controls on a fitted television in a home or guest room. The broadcast clock belongs to the world.
use crate::{Sandbox, SaveError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Point, PropRole,
    furnishing::{lodging::GuestTvSupport, seating::TelevisionFixture},
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelevisionChannel {
    #[default]
    Weather,
    Local,
    Music,
}

impl TelevisionChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weather => "County Weather",
            Self::Local => "Local Eight",
            Self::Music => "Studio Sessions",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Weather => Self::Local,
            Self::Local => Self::Music,
            Self::Music => Self::Weather,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelevisionState {
    pub powered: bool,
    pub channel: TelevisionChannel,
    /// The device stores its normalized control as binary32, including fractional presets.
    pub volume: f32,
}

impl TelevisionState {
    /// Original repeating station schedules. Standby and gaps are visually distinct.
    pub fn receiving(self, tick: u64) -> bool {
        self.powered
            && match self.channel {
                TelevisionChannel::Weather => true,
                TelevisionChannel::Local => tick % 48 < 36,
                TelevisionChannel::Music => tick % 64 < 56,
            }
    }

    /// Indoor sound radius of a placed device, measured independently of display range.
    fn indoor_sound_range(self, base: u8) -> u8 {
        3 + (f32::from(base) * self.volume * 0.5) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TelevisionControl {
    Power,
    NextChannel,
    Louder,
    Quieter,
    SetVolume(f32),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TelevisionEdit {
    pub(crate) at: StoreyPosition,
    pub(crate) state: TelevisionState,
}

fn fitted(
    architecture: &BuildingStoreys,
    level: i8,
) -> impl Iterator<Item = TelevisionFixture> + '_ {
    architecture
        .seating
        .get(&level)
        .into_iter()
        .flatten()
        .filter_map(|group| group.television)
        .chain(
            architecture
                .lodging
                .get(&level)
                .into_iter()
                .flatten()
                .filter_map(|room| {
                    let tv = room.television.as_ref()?;
                    Some(TelevisionFixture {
                        point: tv.slot.point,
                        facing: tv.slot.facing,
                        low_stand: tv.support == GuestTvSupport::LowStand,
                    })
                }),
        )
}

pub(crate) fn screen_visible(
    floor: &FloorPlan,
    seat: Point,
    facing: u8,
    tv: TelevisionFixture,
) -> bool {
    let faces = |from: Point, direction: u8, to: Point| match direction {
        0 => to.y < from.y,
        1 => to.x > from.x,
        2 => to.y > from.y,
        3 => to.x < from.x,
        _ => false,
    };
    let Some(room @ FloorCellKind::Room(_)) = floor.cell(seat) else {
        return false;
    };
    faces(seat, facing, tv.point)
        && faces(tv.point, tv.facing, seat)
        && crate::hall_discovery::grid_sightline(seat, tv.point, |a, b| {
            floor.cell(b) == Some(room)
                && floor.edge_between(a, b).is_none()
                && (b == tv.point
                    || !floor.props.iter().any(|p| {
                        p.point == b
                            && matches!(
                                p.role,
                                PropRole::Shelf
                                    | PropRole::DepositBox
                                    | PropRole::TextileMachine
                                    | PropRole::WoodMachine
                                    | PropRole::FoodMachine
                                    | PropRole::MachineFrame
                                    | PropRole::CinemaScreen
                            )
                    }))
        })
}

impl Sandbox {
    fn initial_television(&self, at: StoreyPosition) -> TelevisionState {
        let preset = crate::stock::draw(
            self.seed(),
            &[0x5456, at.point.x, at.point.y, i32::from(at.level)],
        );
        TelevisionState {
            powered: false,
            channel: [
                TelevisionChannel::Weather,
                TelevisionChannel::Local,
                TelevisionChannel::Music,
            ][(preset % 3) as usize],
            volume: (preset >> 40) as f32 / 16_777_216.,
        }
    }
    /// Read settings for a fitted device, including its retained channel while off.
    pub fn television_state(&self, at: StoreyPosition) -> TelevisionState {
        self.televisions
            .get(&at)
            .copied()
            .unwrap_or_else(|| self.initial_television(at))
    }

    pub fn television_in_reach(&self) -> Option<StoreyPosition> {
        if !self.activity.is_free() {
            return None;
        }
        let architecture = self.active_interior()?;
        let level = self.player_level();
        let floor = architecture.floor(level)?;
        let stand = StoreyPosition {
            point: self.player(),
            level,
        };
        fitted(architecture, level)
            .filter(|tv| self.fixture_accessible(floor, tv.point, stand))
            .min_by_key(|tv| tv.point)
            .map(|tv| StoreyPosition {
                point: tv.point,
                level,
            })
    }

    pub fn control_television(&mut self, control: TelevisionControl) -> Option<TelevisionState> {
        let at = self.television_in_reach()?;
        self.control_television_for(crate::agents::AgentId(0), at, control)
    }

    pub fn control_television_for(
        &mut self,
        agent: crate::agents::AgentId,
        at: StoreyPosition,
        control: TelevisionControl,
    ) -> Option<TelevisionState> {
        if agent == crate::agents::AgentId(0) {
            if !self.activity.is_free() {
                return None;
            }
        } else if !self.agents.is_alive(agent) {
            return None;
        }
        let mut state = self.television_state(at);
        match control {
            TelevisionControl::Power => state.powered = !state.powered,
            _ if !state.powered => return None,
            TelevisionControl::NextChannel => state.channel = state.channel.next(),
            TelevisionControl::Louder => {
                state.volume = ((state.volume * 10.).floor() + 1.).min(10.) / 10.
            }
            TelevisionControl::Quieter => {
                state.volume = ((state.volume * 10.).ceil() - 1.).max(0.) / 10.
            }
            TelevisionControl::SetVolume(volume) if volume.is_finite() => {
                state.volume = volume.clamp(0., 1.)
            }
            TelevisionControl::SetVolume(_) => return None,
        }
        if state == self.initial_television(at) {
            self.televisions.remove(&at);
        } else {
            self.televisions.insert(at, state);
        }
        Some(state)
    }

    pub(crate) fn restore_television(&mut self, edit: TelevisionEdit) -> Result<(), SaveError> {
        let at = edit.at;
        if !at.point.in_bounds()
            || !edit.state.volume.is_finite()
            || !(0.0..=1.0).contains(&edit.state.volume)
            || edit.state == self.initial_television(at)
            || self.televisions.contains_key(&at)
            || !self.interior_at(at).is_some_and(|building| {
                fitted(building.storeys(), at.level).any(|tv| tv.point == at.point)
            })
        {
            return Err(SaveError::InvalidTelevision(at));
        }
        self.televisions.insert(at, edit.state);
        Ok(())
    }

    /// A seated viewer follows the picture even with the volume turned down.
    pub(crate) fn station_from_cushion(
        &self,
        seat: StoreyPosition,
        facing: u8,
        tick: u64,
    ) -> Option<TelevisionChannel> {
        if self.televisions.is_empty() || self.player_level() != seat.level {
            return None;
        }
        let architecture = self.active_interior()?;
        let seats = architecture.seating.get(&seat.level)?;
        if !seats
            .iter()
            .any(|g| g.facing == facing && g.seats.contains(&seat.point))
        {
            return None;
        }
        let floor = architecture.floor(seat.level)?;
        fitted(architecture, seat.level)
            .filter_map(|tv| {
                let state = self.televisions.get(&StoreyPosition {
                    point: tv.point,
                    level: seat.level,
                })?;
                if !state.receiving(tick) || !screen_visible(floor, seat.point, facing, tv) {
                    return None;
                }
                let distance =
                    seat.point.x.abs_diff(tv.point.x) + seat.point.y.abs_diff(tv.point.y);
                Some(((distance, tv.point), state.channel))
            })
            .min_by_key(|&(key, _)| key)
            .map(|(_, station)| station)
    }

    /// Strongest receiving station audible across open floor and doorways on the listener's storey.
    pub fn audible_television(&self) -> Option<(TelevisionChannel, u8)> {
        if self.televisions.is_empty() {
            return None;
        }
        let architecture = self.active_interior()?;
        let level = self.player_level();
        let floor = architecture.floor(level)?;
        let start = self.player();
        let devices: BTreeMap<_, _> = fitted(architecture, level)
            .filter_map(|tv| {
                let state = self.television_state(StoreyPosition {
                    point: tv.point,
                    level,
                });
                let radius = state.indoor_sound_range(if tv.low_stand { 12 } else { 15 });
                (state.receiving(self.inhabitant_tick())
                    && state.volume > 0.
                    && tv.point.x.abs_diff(start.x) + tv.point.y.abs_diff(start.y)
                        <= u32::from(radius))
                .then_some((tv.point, (state, radius)))
            })
            .collect();
        let limit = devices.values().map(|(_, radius)| *radius).max()?;
        let mut heard = None;
        let mut visited = std::collections::BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, 0u8)]);
        while let Some((p, distance)) = queue.pop_front() {
            if let Some(&(device, radius)) = devices.get(&p)
                && distance <= radius
            {
                let gain = (10. * device.volume * f32::from(radius + 1 - distance)
                    / f32::from(radius))
                .ceil()
                .clamp(1., 10.) as u8;
                if gain > 0 && heard.is_none_or(|(_, best)| gain > best) {
                    heard = Some((device.channel, gain));
                }
            }
            if distance >= limit {
                continue;
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let q = Point::new(p.x + dx, p.y + dy);
                let open = match floor.cell(q) {
                    Some(FloorCellKind::Room(_)) => true,
                    Some(FloorCellKind::Door) => {
                        self.door_open_at(StoreyPosition { point: q, level })
                    }
                    _ => false,
                };
                if !open || visited.contains(&q) {
                    continue;
                }
                let across = match floor.edge_between(p, q).map(|edge| edge.kind) {
                    None => true,
                    Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                        point: anchor,
                        level,
                    }),
                    _ => false,
                };
                if across {
                    visited.insert(q);
                    queue.push_back((q, distance + 1));
                }
            }
        }
        heard
    }
}
