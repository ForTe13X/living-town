//! The last part of an interaction is smaller than a navigation tile.
//! Survey a route from the actor's reachable cell to the face of a
//! counter or the inside of a tray, in the floor's own millimetres.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkingSide {
    /// Position on the public side of the fitting, clear of its front.
    pub approach: [i32; 2],
    /// Where the user's feet come to rest. Differs for a walk-in fitting.
    pub standing: [i32; 2],
}

impl FixturePlacement {
    /// Front access is independent of tenant and room. Seats and beds
    /// have a different contact surface and can be approached side-on.
    pub fn needs_working_side(&self) -> bool {
        use NonGridFixtureKind::*;
        match self.kind {
            Shower | Vanity | Fridge | Stove | Workstation | RetailShelf | BookshopShelf
            | ArcadeCabinet => true,
            Bed | Toilet | DiningSeat | StageSeat | EntertainmentSeat => false,
        }
    }

    /// Convert (right, forward) distances in the model to floor coordinates.
    pub fn on_floor(&self, lateral: i32, forward: i32) -> [i32; 2] {
        let [x, z] = self.bounds.center();
        let [u, v] = rotate([lateral, forward], self.quarter_turns);
        [x + u, z + v]
    }

    pub fn front_depth_mm(&self) -> i32 {
        self.bounds.size()[1 - (self.quarter_turns as usize & 1)] / 2
    }
}

impl TownFloor {
    pub fn working_side(&self, b: &NonGridBuilding, at: Point) -> Option<WorkingSide> {
        let f = self.fitting_at(at)?;
        self.fit_side(f, b.interior_point_mm(at), None)
    }

    pub(super) fn fit_side(
        &self,
        f: &FixturePlacement,
        a: Local,
        extra: Option<FloorRect>,
    ) -> Option<WorkingSide> {
        if !f.needs_working_side() {
            return None;
        }
        let walk_in = f.kind == NonGridFixtureKind::Shower;
        let depth = f.front_depth_mm();
        let free = |a, b| {
            self.plate
                .clear_segment(a, b, OUTER_WALL_MM + WALK_CLEARANCE_MM)
                && self
                    .obstacles()
                    .chain(extra)
                    .all(|r| r == f.bounds || !r.expanded(WALK_CLEARANCE_MM).crosses(a, b))
        };
        // Prefer the centre of the controls. A nearby partition can
        // require a small lateral offset. A walk-in tray additionally
        // has a lip and two jambs, so keep its entry close to centre.
        for (gap, offset) in [
            (260, 0),
            (242, 0),
            (286, 0),
            (316, 0),
            (260, 50),
            (242, 55),
            (260, 100),
            (242, 105),
            (260, 144),
            (242, 150),
        ] {
            for side in [1, -1] {
                if side < 0 && offset == 0 {
                    continue;
                }
                let approach = f.on_floor(side * offset, depth + gap);
                if f.bounds.expanded(WALK_CLEARANCE_MM).crosses(a, approach) || !free(a, approach) {
                    continue;
                }
                let standing = if walk_in {
                    let inside = f.on_floor(0, 55);
                    if !free(approach, inside) {
                        continue;
                    }
                    inside
                } else {
                    approach
                };
                return Some(WorkingSide { approach, standing });
            }
        }
        None
    }

    /// During fitting, check only existing paths which the new body
    /// could actually obstruct. A different valid approach is allowed.
    pub(super) fn keeps_working_sides(&self, plate: &Plate, added: FloorRect) -> bool {
        let area = added.expanded(WALK_CLEARANCE_MM);
        self.fixtures.iter().all(|f| {
            if !f.needs_working_side() {
                return true;
            }
            let at = plate.nodes[plate.index(f.point)].local;
            let zone = f.bounds.expanded(316);
            let reach = FloorRect {
                min: [zone.min[0].min(at[0]), zone.min[1].min(at[1])],
                max: [zone.max[0].max(at[0]), zone.max[1].max(at[1])],
            };
            !area.expanded(1).intersects(reach) || self.fit_side(f, at, Some(added)).is_some()
        })
    }
}

#[cfg(test)]
mod tests;
