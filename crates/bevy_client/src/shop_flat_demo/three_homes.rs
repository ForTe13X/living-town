use super::*;

#[derive(Clone, Copy)]
pub(super) struct CommonGate {
    pub door: At,
    pub outside: Point,
}

pub(super) struct ThreeHomes {
    pub doors: [At; 3],
    pub approaches: [Point; 3],
    pub gate: Option<CommonGate>,
    pub bath: Vec<Point>,
    pub private_route_start: usize,
    landing: Point,
    legs: [Vec<Point>; 3],
}

impl ThreeHomes {
    pub fn from_floor(
        access: &ShopAccess,
        landing: Point,
        floor: &FloorPlan,
        apartment: &[Point],
        private: &[Point],
        bounds: [i32; 4],
    ) -> Option<Self> {
        let doors: [At; 3] = access
            .dwelling_doors()
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        let approaches: [Point; 3] = doors
            .iter()
            .map(|&door| {
                let side = access.gallery_latch_side(door)?;
                Some(offset(
                    door.point,
                    door.point.x - side.x,
                    door.point.y - side.y,
                ))
            })
            .collect::<Option<Vec<_>>>()?
            .try_into()
            .ok()?;
        let public = |p| {
            (access.gallery_hall_door.is_some_and(|door| door.point == p)
                || (floor.cell(p) == Some(Cell::Room(RoomKind::Circulation))
                    && (access.is_exterior_stair_cell(p, 1) || access.is_gallery_hall_cell(p, 1))))
                && !floor.props.iter().any(|s| s.point == p)
        };
        let legs = [
            path::path(landing, approaches[0], bounds, public)?,
            path::path(approaches[0], approaches[1], bounds, public)?,
            path::path(approaches[1], approaches[2], bounds, public)?,
        ];
        let gate = if let Some(door) = access.gallery_hall_door {
            let passage = legs[0].windows(3).find(|run| run[1] == door.point)?;
            if !access.is_exterior_stair_cell(passage[0], 1)
                || !access.is_gallery_hall_cell(passage[2], 1)
            {
                return None;
            }
            Some(CommonGate {
                door,
                outside: passage[0],
            })
        } else {
            None
        };
        let private_route_start = apartment.iter().position(|&p| p == doors[2].point)?;
        if apartment.get(private_route_start.checked_sub(1)?) != Some(&approaches[2]) {
            return None;
        }
        let bed = *apartment.last()?;
        let free_private = |p| {
            private.binary_search(&p).is_ok()
                && floor.cell(p).is_some_and(|c| c.walkable())
                && !floor.props.iter().any(|s| s.point == p)
        };
        let bath = private
            .iter()
            .copied()
            .filter(|&p| floor.cell(p) == Some(Cell::Room(RoomKind::Bath)) && free_private(p))
            .filter_map(|p| path::path(bed, p, bounds, free_private))
            .min_by_key(|r| (r.len(), *r.last().unwrap()))?;
        Some(Self {
            doors,
            approaches,
            gate,
            bath,
            private_route_start,
            landing,
            legs,
        })
    }

    pub fn route_to_first(&self) -> Vec<Point> {
        self.legs[0].clone()
    }

    pub fn approach(&self, ops: &mut VecDeque<Stop>) {
        ops.push_back(Stop::PublicAccess(self.gate.is_none()));
        for (i, leg) in self.legs.iter().enumerate() {
            for (j, &p) in leg.iter().enumerate() {
                if j > 0 {
                    ops.push_back(Stop::Walk(at(p, 1)));
                }
                if self.gate.is_some() && i == 1 && j == leg.len() / 2 {
                    ops.push_back(Stop::Frame(Frame::CommonHall));
                }
                if i == 0 && self.gate.is_some_and(|g| p == g.outside) {
                    ops.extend([
                        Stop::Frame(Frame::HallEntrance),
                        Stop::CommonDoor(true),
                        Stop::PublicAccess(true),
                    ]);
                }
            }
            ops.push_back(Stop::CheckPrivate(i));
            if i == 1 {
                ops.push_back(Stop::Frame(Frame::ThreeEntrances));
            }
            if i == 2 && self.gate.is_some() {
                ops.extend([
                    Stop::Frame(Frame::ClosedThreshold),
                    Stop::OpenVisited,
                    Stop::Frame(Frame::OpenThreshold),
                ]);
            }
        }
    }

    pub fn neighbors_shut(&self, w: &Sandbox) -> bool {
        self.doors[..2]
            .iter()
            .all(|&d| !w.door_open_at(d) && !w.door_locked_at(d))
    }
    pub fn checkpoint(&self, w: &Sandbox) -> bool {
        self.neighbors_shut(w)
            && w.occupied_dwelling()
                .is_some_and(|unit| unit.entrance == self.doors[2])
            && self
                .gate
                .is_none_or(|g| w.door_open_at(g.door) && !w.door_locked_at(g.door))
    }
    pub fn states(&self, w: &Sandbox) -> Value {
        let read = |d: At| json!({"door":d,"open":w.door_open_at(d),"locked":w.door_locked_at(d)});
        json!({"common":self.gate.map(|g|read(g.door)),"private":self.doors.map(read)})
    }

    pub fn apply(&self, exp: &mut Expedition, op: Stop, v: &Visit) -> Result<Value, &'static str> {
        let h = here(&exp.world);
        if h.level != 1 || !self.neighbors_shut(&exp.world) {
            return Err("neighbor changed outside the selected flat");
        }
        Ok(match op {
            Stop::PublicAccess(reachable) => {
                let walks = self.approaches.map(|p| {
                    route_in_rectangle(self.landing, p, false, v.bounds, |a, b| {
                        exp.world.can_step_between(a, b)
                    })
                    .map(|r| r.len())
                });
                if walks.iter().any(|r| r.is_some() != reachable) {
                    return Err("unexpected public reachability to a private approach");
                }
                json!({"type":"public-access","at":h,"reachable":reachable,"stepsFromLanding":walks,"doors":self.states(&exp.world)})
            }
            Stop::CommonDoor(open) => {
                let gate = self.gate.ok_or("indoor gate missing")?;
                if h.point != gate.outside
                    || exp.world.toggle_door_lock(gate.door.point).is_some()
                    || interact(exp, gate.door.point)
                        != if open {
                            ActionResult::DoorOpened
                        } else {
                            ActionResult::DoorClosed
                        }
                    || exp.world.can_step_between(h.point, gate.door.point) != open
                {
                    return Err("shared hall door failed normal public interaction");
                }
                json!({"type":"common-door","at":h,"open":open,"doors":self.states(&exp.world)})
            }
            Stop::CheckPrivate(i) => {
                let door = self.doors[i];
                if exp.world.occupied_dwelling().is_some()
                    || h.point != self.approaches[i]
                    || exp.world.door_open_at(door)
                    || exp.world.can_step_between(h.point, door.point)
                    || exp.world.toggle_door_lock(door.point).is_some()
                {
                    return Err(
                        "public threshold must block a closed private door and deny the latch",
                    );
                }
                json!({"type":"closed-private-entrance","unit":i+1,"at":h,"door":door,"publicLatchDenied":true})
            }
            Stop::OpenVisited => {
                if h.point != self.approaches[2]
                    || exp.world.occupied_dwelling().is_some()
                    || interact(exp, self.doors[2].point) != ActionResult::DoorOpened
                    || !exp.world.can_step_between(h.point, self.doors[2].point)
                {
                    return Err("third door failed to open from the common hall");
                }
                json!({"type":"third-flat-opened-from-hall","at":h,"doors":self.states(&exp.world)})
            }
            Stop::CloseVisited => {
                if h.point != self.approaches[2]
                    || interact(exp, self.doors[2].point) != ActionResult::DoorClosed
                    || exp.world.can_step_between(h.point, self.doors[2].point)
                {
                    return Err("third flat failed to reclose on returning to the hall");
                }
                json!({"type":"third-flat-reclosed","at":h,"doors":self.states(&exp.world)})
            }
            _ => return Err("unexpected three-flat operation"),
        })
    }

    pub fn camera(
        &self,
        f: Frame,
        actor: Vec3,
        street: Vec3,
        bed: Vec3,
        level: f32,
    ) -> Option<(Vec3, Vec3, f32)> {
        let p = |q| ground(q) + Vec3::Y * level;
        let tangent = (p(self.approaches[2]) - p(self.approaches[0])).normalize_or(Vec3::X);
        let eye = -street * 13. + tangent * 5. + Vec3::Y * 8.;
        Some(match f {
            Frame::ClosedThreshold | Frame::OpenThreshold | Frame::ReclosedThreshold => (
                -street * 12. - tangent * 4. + Vec3::Y * 10.,
                actor.lerp(p(self.doors[2].point), 0.9) + Vec3::Y * 0.64,
                0.36,
            ),
            Frame::HallEntrance => (
                -tangent * 18. - street * 8. + Vec3::Y * 11.,
                actor.midpoint(p(self.gate?.door.point)) + Vec3::Y * 0.83,
                0.45,
            ),
            Frame::CommonHall => {
                let ahead = p(self.approaches[1]);
                (
                    -street * 11. - tangent * 6. + Vec3::Y * 10.,
                    actor.lerp(ahead, 0.28) + Vec3::Y * 0.7,
                    0.62,
                )
            }
            Frame::ThreeEntrances => (
                eye,
                p(self.approaches[0]).midpoint(p(self.approaches[2])) + Vec3::Y * 0.8,
                (self.approaches[0].x.abs_diff(self.approaches[2].x) as f32 * 0.055)
                    .clamp(0.66, 1.19),
            ),
            Frame::PrivateBath => (
                street * 12. + tangent * 8. + Vec3::Y * 14.,
                actor + Vec3::Y * 0.45,
                0.39,
            ),
            Frame::Flat | Frame::Restored => (
                street * 14. + tangent * 10. + Vec3::Y * 13.,
                actor.midpoint(bed + Vec3::Y * level) + Vec3::Y * 0.52,
                0.49,
            ),
            _ => return None,
        })
    }
}
