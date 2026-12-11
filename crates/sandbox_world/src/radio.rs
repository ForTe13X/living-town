//! Durable controls on a fitted radio in a home, kitchen, or vehicle.
//! Mirrors `TelevisionState` with station schedules, earshot radius, power, and save persistence.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use crate::{Sandbox, SaveError, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Point, PropRole, RoomKind,
    config::FixtureKind,
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadioStation {
    #[default]
    Weather,
    LocalNews,
    ClassicHits,
    Jazz,
}

impl RadioStation {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Weather => "County Weather Radio",
            Self::LocalNews => "Morning Dispatch AM",
            Self::ClassicHits => "Golden Oldies FM",
            Self::Jazz => "Late Night Jazz",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Weather => Self::LocalNews,
            Self::LocalNews => Self::ClassicHits,
            Self::ClassicHits => Self::Jazz,
            Self::Jazz => Self::Weather,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadioState {
    pub powered: bool,
    pub station: RadioStation,
    pub volume: f32,
}

impl Default for RadioState {
    fn default() -> Self {
        Self {
            powered: false,
            station: RadioStation::Weather,
            volume: 0.5,
        }
    }
}

impl RadioState {
    pub fn receiving(self, tick: u64, grid_powered: bool) -> bool {
        self.powered
            && grid_powered
            && match self.station {
                RadioStation::Weather => true,
                RadioStation::LocalNews => tick % 60 < 54,
                RadioStation::ClassicHits => true,
                RadioStation::Jazz => tick % 48 < 44,
            }
    }

    pub fn indoor_sound_range(self, base: u8) -> u8 {
        3 + (f32::from(base) * self.volume.clamp(0.0, 1.0) * 0.5) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadioControl {
    Power,
    NextStation,
    Louder,
    Quieter,
    SetVolume(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadioFixture {
    pub at: StoreyPosition,
    pub facing: u8,
    pub battery_backed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RadioEdit {
    pub(crate) at: StoreyPosition,
    pub(crate) state: RadioState,
}

fn fitted_radios(source: &WorldSource, storeys: &BuildingStoreys, level: i8) -> Vec<RadioFixture> {
    let mut out = Vec::new();
    let Some(floor) = storeys.floor(level) else {
        return out;
    };
    if let WorldSource::Region(region) = source {
        let mut chunk_buildings = region.buildings_in_chunk(storeys.id.chunk());
        if let Some(plan) = chunk_buildings.iter().find(|b| b.id == storeys.id) {
            for slot in region.building_fixtures(plan) {
                if slot.kind == FixtureKind::Radio && level == 0 {
                    out.push(RadioFixture {
                        at: StoreyPosition {
                            point: slot.point,
                            level: 0,
                        },
                        facing: slot.facing,
                        battery_backed: false,
                    });
                }
            }
        } else {
            let _ = chunk_buildings.drain(..);
        }
    }
    if out.is_empty() {
        for prop in &floor.props {
            if prop.role == PropRole::Table
                && matches!(
                    floor.cell(prop.point),
                    Some(FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Living))
                )
            {
                out.push(RadioFixture {
                    at: StoreyPosition {
                        point: prop.point,
                        level,
                    },
                    facing: prop.facing,
                    battery_backed: false,
                });
            }
        }
    }
    out.sort_by_key(|f| f.at);
    out.dedup_by_key(|f| f.at);
    out
}

impl Sandbox {
    fn initial_radio(&self, at: StoreyPosition) -> RadioState {
        let preset = crate::stock::draw(
            self.seed(),
            &[0x5241_4449, at.point.x, at.point.y, i32::from(at.level)],
        );
        RadioState {
            powered: false,
            station: [
                RadioStation::Weather,
                RadioStation::LocalNews,
                RadioStation::ClassicHits,
                RadioStation::Jazz,
            ][(preset % 4) as usize],
            volume: ((preset >> 40) as f32 / 16_777_216.0).clamp(0.25, 0.85),
        }
    }

    pub fn radio_state(&self, at: StoreyPosition) -> RadioState {
        self.radios
            .get(&at)
            .copied()
            .unwrap_or_else(|| self.initial_radio(at))
    }

    pub fn radio_in_reach(&self) -> Option<StoreyPosition> {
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
        fitted_radios(self.worldgen(), architecture, level)
            .into_iter()
            .filter(|r| r.at == stand || self.fixture_accessible(floor, r.at.point, stand))
            .min_by_key(|r| r.at)
            .map(|r| r.at)
    }

    pub fn control_radio(&mut self, control: RadioControl) -> Option<RadioState> {
        let at = self.radio_in_reach()?;
        self.control_radio_at(AgentId(0), at, control)
    }

    /// Unified radio control executable by both player (`AgentId(0)`) and autonomous NPCs.
    pub fn control_radio_at(
        &mut self,
        _agent: AgentId,
        at: StoreyPosition,
        control: RadioControl,
    ) -> Option<RadioState> {
        if !at.point.in_bounds() {
            return None;
        }
        let mut state = self.radio_state(at);
        match control {
            RadioControl::Power => state.powered = !state.powered,
            _ if !state.powered => return None,
            RadioControl::NextStation => state.station = state.station.next(),
            RadioControl::Louder => {
                state.volume = ((state.volume * 10.0).floor() + 1.0).min(10.0) / 10.0;
            }
            RadioControl::Quieter => {
                state.volume = ((state.volume * 10.0).ceil() - 1.0).max(0.0) / 10.0;
            }
            RadioControl::SetVolume(volume) if volume.is_finite() => {
                state.volume = volume.clamp(0.0, 1.0);
            }
            RadioControl::SetVolume(_) => return None,
        }
        if state == self.initial_radio(at) {
            self.radios.remove(&at);
        } else {
            self.radios.insert(at, state);
        }
        Some(state)
    }

    pub(crate) fn restore_radio(&mut self, edit: RadioEdit) -> Result<(), SaveError> {
        let at = edit.at;
        if !at.point.in_bounds()
            || !edit.state.volume.is_finite()
            || !(0.0..=1.0).contains(&edit.state.volume)
            || edit.state == self.initial_radio(at)
            || self.radios.contains_key(&at)
        {
            return Err(SaveError::InvalidRadio(at));
        }
        self.radios.insert(at, edit.state);
        Ok(())
    }

    pub(crate) fn radio_edits(&self) -> Vec<RadioEdit> {
        self.radios
            .iter()
            .map(|(&at, &state)| RadioEdit { at, state })
            .collect()
    }

    /// Strongest receiving radio audible across open floor and doorways from `listener`.
    pub fn audible_radio_at(&self, listener: StoreyPosition) -> Option<(RadioStation, u8)> {
        if self.radios.is_empty() || !self.utility_power_available() {
            return None;
        }
        let loaded_interior;
        let architecture = match self.active_interior() {
            Some(arch) => arch,
            None => {
                loaded_interior = self.interior_at(listener)?;
                loaded_interior.storeys()
            }
        };
        let floor = architecture.floor(listener.level)?;
        let start = listener.point;
        let tick = self.inhabitant_tick();
        let devices: BTreeMap<Point, (RadioState, u8)> = self
            .radios
            .iter()
            .filter(|(pos, state)| {
                pos.level == listener.level
                    && state.receiving(tick, true)
                    && state.volume > 0.0
                    && pos.point.x.abs_diff(start.x) + pos.point.y.abs_diff(start.y) <= 16
            })
            .map(|(pos, &state)| (pos.point, (state, state.indoor_sound_range(14))))
            .collect();
        let limit = devices.values().map(|(_, r)| *r).max()?;
        let mut heard = None;
        let mut visited = std::collections::BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, 0u8)]);
        while let Some((p, distance)) = queue.pop_front() {
            if let Some(&(device, radius)) = devices.get(&p)
                && distance <= radius
            {
                let gain = (10.0 * device.volume * f32::from(radius + 1 - distance)
                    / f32::from(radius))
                .ceil() as u8;
                if heard.is_none_or(|(_, best)| gain > best) {
                    heard = Some((device.station, gain));
                }
            }
            if distance == limit {
                continue;
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let next = Point::new(p.x + dx, p.y + dy);
                if visited.contains(&next) {
                    continue;
                }
                let edge_open = match floor.edge_between(p, next).map(|e| e.kind) {
                    None => true,
                    Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                        point: anchor,
                        level: listener.level,
                    }),
                    _ => false,
                };
                if edge_open
                    && matches!(
                        floor.cell(next),
                        Some(FloorCellKind::Room(_)) | Some(FloorCellKind::Door)
                    )
                {
                    visited.insert(next);
                    queue.push_back((next, distance + 1));
                }
            }
        }
        heard
    }

    pub fn audible_radio(&self) -> Option<(RadioStation, u8)> {
        self.audible_radio_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }
}
