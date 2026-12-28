//! A personal vehicle carries its driver until a complete parking and exit
//! transaction succeeds. A destination inside a building is approached on
//! the drive network, then on foot from an actual, reachable stopping place.
use crate::{
    DriveStepResult, Sandbox,
    agents::AgentId,
    nav::{self, ParkedVehicle, VehicleKind},
};
use smallvec::SmallVec;
use worldgen::{Point, geom::facing_between};

#[derive(Clone, Debug)]
pub(super) struct DriveLeg {
    vehicle: u32,
    at: Point,
    goal: Option<Point>,
    steps: SmallVec<[Point; 16]>,
    cursor: usize,
    queued: u8,
    retry_at: u64,
}

impl DriveLeg {
    fn new(car: ParkedVehicle, goal: Option<Point>, steps: SmallVec<[Point; 16]>) -> Self {
        Self {
            vehicle: car.id,
            at: car.parked_at,
            goal,
            steps,
            cursor: 0,
            queued: 0,
            retry_at: 0,
        }
    }
}

impl Sandbox {
    fn parking_heading(&self, p: Point, kind: VehicleKind, direction: u8) -> Option<u8> {
        let bay = self.parking.index().bay_at(p, kind);
        let facing = bay
            .and_then(|i| self.parking.bays.get(&i))
            .map_or(direction, |b| b.facing);
        self.parking_exit(p, kind, facing, bay.is_some())
            .map(|_| facing)
    }

    fn plan_drive_leg(&self, car: ParkedVehicle, goal: Point) -> Option<DriveLeg> {
        let at = car.parked_at;
        let distance = |p: Point| p.x.abs_diff(goal.x) + p.y.abs_diff(goal.y);
        if distance(at) < 8 {
            return None;
        }
        let mut steps =
            nav::local_astar_toward_weighted(at, goal, false, None, 512, 6, None, |a, b| {
                self.drive_step_cost_at_ground(a, b, car.kind).ok()
            })?;
        // Choose a legal stop on the actual path. A walk may finish the
        // trip when a road turns away from the destination.
        while let Some(&dest) = steps.last() {
            let source = steps.iter().rev().nth(1).copied().unwrap_or(at);
            let direction = facing_between(source, dest)?;
            if distance(dest) < distance(at)
                && self.parking_heading(dest, car.kind, direction).is_some()
            {
                return Some(DriveLeg::new(car, Some(goal), steps));
            }
            steps.pop();
        }
        None
    }

    fn finish_drive_leg(&mut self, id: AgentId, car: ParkedVehicle, now: u64) -> bool {
        let bay = self.parking.index().bay_at(car.parked_at, car.kind);
        if !self.alight_vehicle_for(id, bay) {
            return false;
        }
        self.routines.drives.remove(&id);
        self.routines
            .agents
            .entry(id)
            .or_default()
            .vehicle_board_cooldown_until = now.saturating_add(90);
        true
    }

    /// Once a lane closes or another driver takes the planned bay,
    /// finding a legal stop matters more than improving distance to the
    /// venue. A reverse step or a detour is often the only way to clear a
    /// blocked frontage. Search traversable edges, including the heading on
    /// arrival, and recheck the actual exit when the vehicle gets there.
    fn pull_over(&self, id: AgentId, car: ParkedVehicle) -> Option<DriveLeg> {
        let origin = car.parked_at;
        let mut reached = rustc_hash::FxHashMap::default();
        let mut queue = std::collections::VecDeque::from([origin]);
        reached.insert(origin, origin);
        while let Some(from) = queue.pop_front() {
            for (dx, dy, _) in nav::grid::DIRS {
                let to = Point::new(from.x + dx, from.y + dy);
                if to == origin
                    || !to.in_bounds()
                    || self.traffic_occupied(to, id)
                    || self.drive_step_cost_at_ground(from, to, car.kind).is_err()
                {
                    continue;
                }
                let heading = facing_between(from, to)?;
                let bay = self.parking.index().bay_at(to, car.kind);
                let facing = bay
                    .and_then(|b| self.parking.bays.get(&b))
                    .map_or(heading, |b| b.facing);
                if self
                    .parking_exit(to, car.kind, facing, bay.is_some())
                    .is_some_and(|exit| !self.traffic_occupied(exit, id))
                {
                    let mut steps = SmallVec::new();
                    steps.push(to);
                    let mut p = from;
                    while p != origin {
                        steps.push(p);
                        p = reached[&p];
                    }
                    steps.reverse();
                    return Some(DriveLeg::new(car, None, steps));
                }
                if let std::collections::hash_map::Entry::Vacant(e) = reached.entry(to) {
                    e.insert(from);
                    queue.push_back(to);
                    if reached.len() >= 96 {
                        return None;
                    }
                }
            }
        }
        None
    }

    pub(super) fn drive_commute(&mut self, id: AgentId, car: ParkedVehicle, goal: Point, now: u64) {
        let previous = self
            .routines
            .drives
            .remove(&id)
            .filter(|leg| leg.vehicle == car.id && leg.at == car.parked_at);
        let mut drive = match previous {
            Some(leg) if leg.retry_at > now => {
                self.routines.drives.insert(id, leg);
                return;
            }
            // A changed need never abandons the vehicle in a lane.
            // Complete an ongoing pull-over even if the goal changes again.
            Some(leg) if leg.goal.is_some_and(|p| p != goal) => {
                DriveLeg::new(car, None, SmallVec::new())
            }
            Some(leg) => leg,
            None => self
                .plan_drive_leg(car, goal)
                .unwrap_or_else(|| DriveLeg::new(car, None, SmallVec::new())),
        };
        let mut blocked = false;
        for _ in 0..car.kind.speed_tiles_per_tick().min(2) {
            let Some(&to) = drive.steps.get(drive.cursor) else {
                break;
            };
            if !matches!(
                self.drive_vehicle_step_for(id, to.x - drive.at.x, to.y - drive.at.y),
                DriveStepResult::Moved { .. }
            ) {
                blocked = true;
                drive.queued = drive.queued.saturating_add(1);
                break;
            }
            drive.at = to;
            drive.cursor += 1;
            drive.queued = 0;
        }
        if let Some(k) = self.agents.get_kinematic_mut(id) {
            k.goal_x = k.pos_x;
            k.goal_y = k.pos_y;
            k.blocked_ticks = 0;
            if car.parked_at == drive.at {
                k.vel_x = 0;
                k.vel_y = 0;
            }
        }
        if drive.cursor < drive.steps.len() && (!blocked || drive.queued < 3) {
            self.routines.drives.insert(id, drive);
            return;
        }

        let current = self.parking.vehicles[&car.id];
        if self.finish_drive_leg(id, current, now) {
            return;
        }
        let recovery = self.pull_over(id, current).unwrap_or_else(|| {
            let mut wait = DriveLeg::new(current, None, SmallVec::new());
            // A crowd may temporarily surround the vehicle. Keep custody
            // and yield the lane until another local search is worthwhile.
            wait.retry_at = now.saturating_add(4);
            wait
        });
        self.routines.drives.insert(id, recovery);
    }
}
