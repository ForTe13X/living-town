//! Validate rail passengers at the saved clock, including the previous
//! straight-line alignment. A moving passenger's slot must stay live even
//! when the save block is many kilometres away from the active character.
use super::*;
use crate::save::SaveError;
use crate::save_binary::block_coord;
use rustc_hash::FxHashSet;

impl SurfaceTrip<'_> {
    fn old_anchor(self, clock: u64) -> Option<Point> {
        Some(SurfaceTrip::new(self.service?.original).anchor(clock))
    }

    fn restored(
        self,
        ride: SurfaceRailRide,
        position: StoreyPosition,
        clock: u64,
    ) -> Option<(SurfaceRailRide, Point)> {
        if ride.boarded_at > 1 || ride.boarded_tick > clock || position.level != 0 {
            return None;
        }
        let p = self.anchor(clock);
        if position.point != p
            && self.old_anchor(clock) != Some(position.point)
            && !(self.service.is_none()
                && clock == ride.boarded_tick
                && position.point == self.stops[ride.boarded_at])
        {
            return None;
        }
        Some((
            SurfaceRailRide {
                line: self.key(ride.line),
                ..ride
            },
            p,
        ))
    }
}

impl Sandbox {
    pub(crate) fn restore_surface_rail_rider(
        &mut self,
        ride: SurfaceRailRide,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some((ride, point)) = SurfaceTrip::resolve(self.worldgen(), ride.line)
            .and_then(|trip| trip.restored(ride, position, clock))
        else {
            return false;
        };
        self.interior = None;
        self.player = point;
        self.player_level = 0;
        self.activity = PlayerActivity::SurfaceRail(ride);
        true
    }

    pub(crate) fn rail_passenger_blocks(&self) -> FxHashSet<(i32, i32)> {
        let mut blocks = FxHashSet::default();
        let now = self.inhabitant_tick();
        for ride in self
            .npc_custody
            .surface_rails
            .values()
            .chain(self.active_surface_rail())
        {
            if let Some(trip) = SurfaceTrip::resolve(self.worldgen(), ride.line) {
                blocks.insert(block_coord(trip.anchor(now)));
                if let Some(p) = trip.old_anchor(now) {
                    blocks.insert(block_coord(p));
                }
            }
        }
        blocks
    }

    pub(crate) fn restore_rail_passengers(&mut self) -> Result<(), SaveError> {
        if self.active_surface_rail().is_some() {
            self.sync_player_to_agent();
        }
        if self.npc_custody.surface_rails.is_empty() {
            return Ok(());
        }
        let now = self.inhabitant_tick();
        let rides = std::mem::take(&mut self.npc_custody.surface_rails);
        for (agent, ride) in rides {
            let invalid = || SaveError::InvalidSurfaceRail(ride.line);
            let k = self.agents.get_kinematic(agent).ok_or_else(invalid)?;
            if self.is_active_protagonist(agent) || k.flags & FLAG_IN_TRANSIT == 0 {
                return Err(invalid());
            }
            let at = StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            };
            let (current, p) = SurfaceTrip::resolve(self.worldgen(), ride.line)
                .and_then(|t| t.restored(ride, at, now))
                .ok_or_else(invalid)?;
            if self.rail_load(current.line) >= CAPACITY {
                return Err(invalid());
            }
            let k = self.agents.get_kinematic_mut(agent).ok_or_else(invalid)?;
            k.pos_x = p.x;
            k.pos_y = p.y;
            self.npc_custody.surface_rails.insert(agent, current);
        }
        self.agents.rebuild_spatial();
        Ok(())
    }
}
