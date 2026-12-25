//! Ground-level operation of the fitted emergency transfer stretcher.

use super::{ChunkCoord, PlayerActivity, Point, Sandbox, SaveError, StoreyPosition, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::regional::MedicalStretcherTransfer;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StretcherPose {
    pub site: Point,
    pub at: Point,
    /// N/E/S/W, independent of the direction of travel.
    pub heading: u8,
    pub step: u16,
    pub steps: u16,
    pub held: bool,
    pub finished: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StretcherMove {
    Moved(StretcherPose),
    NotHeld,
    NeedContact,
    DoorClosed(Point),
    Blocked,
    EndOfRoute,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StretcherEdit {
    site: Point,
    step: u16,
    held: bool,
}

#[derive(Default)]
pub(super) struct Stretchers {
    edits: BTreeMap<Point, u16>,
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

impl Sandbox {
    fn stretchers(&self) -> impl Iterator<Item = (Point, &MedicalStretcherTransfer)> {
        let campuses = match self.worldgen() {
            WorldSource::Region(region) => region.medical_campuses(),
            WorldSource::Expedition(_) => &[],
        };
        campuses.iter().filter_map(|campus| {
            Some((
                campus.entrance,
                campus.emergency.as_ref()?.transfer.as_ref()?,
            ))
        })
    }

    fn stretcher_transfer(&self, site: Point) -> Option<&MedicalStretcherTransfer> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.medical_stretcher_transfer_at(site)
    }

    fn stretcher_step(&self, site: Point) -> u16 {
        self.stretchers
            .edits
            .get(&site)
            .copied()
            .unwrap_or_default()
    }

    /// Signed current pose for the transfer owned by a hospital's public entrance.
    pub fn stretcher_pose(&self, site: Point) -> Option<StretcherPose> {
        let transfer = self.stretcher_transfer(site)?;
        let step = self.stretcher_step(site);
        let pose = transfer.steps.get(usize::from(step))?;
        let steps = u16::try_from(transfer.steps.len()).ok()?;
        Some(StretcherPose {
            site,
            at: pose.at,
            heading: pose.heading,
            step,
            steps,
            held: self.held_stretcher() == Some(site),
            finished: usize::from(step) + 1 == transfer.steps.len(),
        })
    }

    /// Return each stretcher only from its current pose anchor's chunk.
    pub fn stretchers_in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = StretcherPose> {
        self.stretchers()
            .filter_map(|(site, _)| self.stretcher_pose(site))
            .filter(move |pose| pose.at.chunk() == chunk)
    }

    pub fn held_stretcher(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::CarryingStretcher(site) => Some(site),
            _ => None,
        }
    }

    /// Find the stretcher whose signed operating contact the player occupies.
    pub fn stretcher_in_reach(&self) -> Option<StretcherPose> {
        if self.player_level != 0 || !self.activity.is_free() {
            return None;
        }
        self.stretchers()
            .find(|(site, transfer)| {
                transfer
                    .contacts_at(usize::from(self.stretcher_step(*site)))
                    .contains(&self.player)
            })
            .and_then(|(site, _)| self.stretcher_pose(site))
    }

    pub fn take_stretcher(&mut self, site: Point) -> bool {
        if !self.activity.is_free()
            || self
                .stretcher_in_reach()
                .is_none_or(|pose| pose.site != site)
        {
            return false;
        }
        self.activity = PlayerActivity::CarryingStretcher(site);
        true
    }

    pub fn release_stretcher(&mut self) -> bool {
        if matches!(self.activity, PlayerActivity::CarryingStretcher(_)) {
            self.activity = PlayerActivity::Free;
            true
        } else {
            false
        }
    }

    pub fn take_stretcher_for(&mut self, agent: crate::agents::AgentId, site: Point) -> bool {
        if self.is_active_protagonist(agent) {
            return self.take_stretcher(site);
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return false;
        };
        if k.level != 0 || self.npc_custody.stretchers.contains_key(&agent) {
            return false;
        }
        if self.held_stretcher() == Some(site)
            || self.npc_custody.stretchers.values().any(|&s| s == site)
        {
            return false;
        }
        let Some(transfer) = self.stretcher_transfer(site) else {
            return false;
        };
        let pt = Point::new(k.pos_x, k.pos_y);
        if !transfer
            .contacts_at(usize::from(self.stretcher_step(site)))
            .contains(&pt)
        {
            return false;
        }
        self.npc_custody.stretchers.insert(agent, site);
        true
    }

    pub fn release_stretcher_for(&mut self, agent: crate::agents::AgentId) -> bool {
        if self.is_active_protagonist(agent) {
            self.release_stretcher()
        } else {
            self.npc_custody.stretchers.remove(&agent).is_some()
        }
    }

    pub fn drive_stretcher_for(
        &mut self,
        agent: crate::agents::AgentId,
        advance: bool,
    ) -> StretcherMove {
        if self.is_active_protagonist(agent) {
            return self.drive_stretcher(advance);
        }
        let Some(&site) = self.npc_custody.stretchers.get(&agent) else {
            return StretcherMove::NotHeld;
        };
        let Some(k) = self.agents.get_kinematic(agent) else {
            return StretcherMove::NotHeld;
        };
        let agent_pt = Point::new(k.pos_x, k.pos_y);
        let agent_level = k.level;
        let Some(transfer) = self.stretcher_transfer(site) else {
            return StretcherMove::NotHeld;
        };
        let step = self.stretcher_step(site);
        let next = if advance {
            step.checked_add(1)
        } else {
            step.checked_sub(1)
        };
        let Some(next) = next.filter(|&index| usize::from(index) < transfer.steps.len()) else {
            return StretcherMove::EndOfRoute;
        };
        let link = &transfer.steps[usize::from(step.max(next))];
        let destination = &transfer.steps[usize::from(next)];
        let mut from_current_contact = link
            .controls
            .iter()
            .map(|pair| if advance { *pair } else { [pair[1], pair[0]] })
            .filter(|pair| pair[0] == agent_pt)
            .peekable();
        if agent_level != 0 || from_current_contact.peek().is_none() {
            return StretcherMove::NeedContact;
        }
        if let Some(&door) = link.doors.iter().find(|&&p| !self.door_open_at(grade(p))) {
            return StretcherMove::DoorClosed(door);
        }
        let free = |p| {
            self.ground_is_walkable_without_stretcher(p)
                && !self.resident_at(grade(p))
                && !self.stretcher_occupies(Some(site), p)
        };
        let footprint = destination.footprint_cells();
        if link
            .swept_cells()
            .iter()
            .chain(footprint)
            .any(|&p| !free(p))
        {
            return StretcherMove::Blocked;
        }
        let Some([from, operator]) = from_current_contact.find(|&[from, to]| {
            !footprint.contains(&to)
                && free(to)
                && (to == from || self.terrain_step_without_stretcher(from, to))
        }) else {
            return StretcherMove::Blocked;
        };
        if next == 0 {
            self.stretchers.edits.remove(&site);
        } else {
            self.stretchers.edits.insert(site, next);
        }
        if operator != from
            && let Some(km) = self.agents.get_kinematic_mut(agent)
        {
            km.pos_x = operator.x;
            km.pos_y = operator.y;
        }
        match self.stretcher_pose(site) {
            Some(pose) => StretcherMove::Moved(pose),
            None => StretcherMove::NotHeld,
        }
    }

    fn stretcher_occupies(&self, except: Option<Point>, point: Point) -> bool {
        self.stretchers().any(|(site, transfer)| {
            except != Some(site)
                && transfer.steps[usize::from(self.stretcher_step(site))]
                    .footprint_cells()
                    .contains(&point)
        })
    }

    pub(super) fn stretcher_blocks_ground(&self, point: Point) -> bool {
        self.stretcher_occupies(None, point)
    }

    /// Attempt one authored link. Reverse travel reuses the same swept body and
    /// operates its contact pair in reverse. Closed doors require ordinary use.
    pub fn drive_stretcher(&mut self, advance: bool) -> StretcherMove {
        let Some(site) = self.held_stretcher() else {
            return StretcherMove::NotHeld;
        };
        let Some(transfer) = self.stretcher_transfer(site) else {
            return StretcherMove::NotHeld;
        };
        let step = self.stretcher_step(site);
        let next = if advance {
            step.checked_add(1)
        } else {
            step.checked_sub(1)
        };
        let Some(next) = next.filter(|&index| usize::from(index) < transfer.steps.len()) else {
            return StretcherMove::EndOfRoute;
        };
        let link = &transfer.steps[usize::from(step.max(next))];
        let destination = &transfer.steps[usize::from(next)];
        let mut from_current_contact = link
            .controls
            .iter()
            .map(|pair| if advance { *pair } else { [pair[1], pair[0]] })
            .filter(|pair| pair[0] == self.player)
            .peekable();
        if self.player_level != 0 || from_current_contact.peek().is_none() {
            return StretcherMove::NeedContact;
        }
        if let Some(&door) = link.doors.iter().find(|&&p| !self.door_open_at(grade(p))) {
            return StretcherMove::DoorClosed(door);
        }
        let free = |p| {
            self.ground_is_walkable_without_stretcher(p)
                && !self.resident_at(grade(p))
                && !self.stretcher_occupies(Some(site), p)
        };
        let footprint = destination.footprint_cells();
        if link
            .swept_cells()
            .iter()
            .chain(footprint)
            .any(|&p| !free(p))
        {
            return StretcherMove::Blocked;
        }
        let Some([from, operator]) = from_current_contact.find(|&[from, to]| {
            !footprint.contains(&to)
                && free(to)
                && (to == from || self.terrain_step_without_stretcher(from, to))
        }) else {
            return StretcherMove::Blocked;
        };
        if next == 0 {
            self.stretchers.edits.remove(&site);
        } else {
            self.stretchers.edits.insert(site, next);
        }
        if operator != from {
            self.move_player_to(operator);
        }
        match self.stretcher_pose(site) {
            Some(pose) => StretcherMove::Moved(pose),
            None => StretcherMove::NotHeld,
        }
    }

    pub(super) fn stretcher_edits(&self) -> Vec<StretcherEdit> {
        let mut edits = self.stretchers.edits.clone();
        if let Some(held) = self.held_stretcher() {
            edits.entry(held).or_default();
        }
        edits
            .into_iter()
            .map(|(site, step)| StretcherEdit {
                site,
                step,
                held: self.held_stretcher() == Some(site),
            })
            .collect()
    }

    pub(super) fn restore_stretcher_edits(
        &mut self,
        edits: Vec<StretcherEdit>,
        player: StoreyPosition,
        otherwise_engaged: bool,
    ) -> Result<(), SaveError> {
        for edit in edits {
            let invalid = || SaveError::InvalidStretcher(edit.site);
            let transfer = self.stretcher_transfer(edit.site).ok_or_else(invalid)?;
            let step = usize::from(edit.step);
            let pose = transfer.steps.get(step).ok_or_else(invalid)?;
            if (edit.step == 0 && !edit.held)
                || self.stretchers.edits.contains_key(&edit.site)
                || self.held_stretcher() == Some(edit.site)
                || pose.footprint_cells().iter().any(|&p| {
                    !self.ground_is_walkable_without_stretcher(p)
                        || self.stretcher_occupies(Some(edit.site), p)
                })
                || (edit.held
                    && (self.held_stretcher().is_some()
                        || otherwise_engaged
                        || player.level != 0
                        || !transfer.contacts_at(step).contains(&player.point)))
            {
                return Err(invalid());
            }
            if edit.step != 0 {
                self.stretchers.edits.insert(edit.site, edit.step);
            }
            if edit.held {
                self.activity = PlayerActivity::CarryingStretcher(edit.site);
            }
        }
        Ok(())
    }
}
