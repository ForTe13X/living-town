use super::*;

#[derive(Clone, Copy)]
pub(super) struct Program<'a> {
    pub(super) screen_wall: Option<ScreenWall<'a>>,
    pub(super) cabinet: bool,
    screen: bool,
    low_stand: bool,
    coffee: bool,
    target_distance: i32,
    diagonal: bool,
    perpendicular: bool,
    side: u8,
    seed: u64,
}

impl Program<'_> {
    pub(super) fn for_room(seed: u64, building: &BuildingPlan, level: i8, anchor: Point) -> Self {
        let roll = sample(seed, 0x56aa_0961 ^ level as u64, anchor.x, anchor.y);
        let repeated = building.kind == BuildingKind::Apartment
            && building.dwellings.len() >= 3
            && building.storeys > 1;
        // Source proportions are conditional on having a sofa. A TV with a low
        // stand occupies one tile; an independent low table occupies its own tile.
        let (both, tv_only, low_only, stand_only, both_tables, end_support) = if repeated {
            (97, 1, 2, 81, 15, 5)
        } else if building.kind == BuildingKind::House {
            (87, 7, 5, 51, 41, 19)
        } else {
            (79, 9, 10, 37, 54, 15)
        };
        let category = roll % 100;
        let tables = (roll >> 8) % 100;
        let screen = category < both + tv_only;
        let has_low =
            category < both || (category >= both + tv_only && category < both + tv_only + low_only);
        Self {
            screen_wall: None,
            cabinet: (roll >> 17) % 100 < end_support,
            screen,
            low_stand: screen && has_low && tables < stand_only + both_tables,
            coffee: has_low && (!screen || tables >= stand_only),
            target_distance: if repeated || (roll >> 24) % 100 < 29 {
                2
            } else {
                3
            },
            diagonal: (roll >> 32) % 100 < if repeated { 5 } else { 10 },
            perpendicular: (roll >> 40) % 100 < 9,
            side: if (roll >> 50) & 1 == 0 { 1 } else { 3 },
            seed: roll,
        }
    }

    pub(super) fn fit_sitting_room(&mut self) {
        self.screen = true;
        self.coffee = true;
        self.low_stand = false;
        self.target_distance = 3;
    }

    pub(super) fn room_for_screen(
        self,
        row: Row,
        room: &BTreeSet<Point>,
        f: &FloorPlan,
        occupied: &BTreeMap<Point, PropRole>,
        protected: &BTreeSet<Point>,
    ) -> bool {
        self.screen
            && row.seats().any(|seat| {
                let mut p = seat;
                for depth in 1..=self.target_distance {
                    let next = step(p, row.facing);
                    if !room.contains(&next)
                        || f.edge_between(p, next).is_some()
                        || occupied.get(&next).is_some_and(|role| {
                            depth < self.target_distance || *role != PropRole::Table
                        })
                    {
                        return false;
                    }
                    p = next;
                }
                !protected.contains(&p)
            })
    }

    pub(super) fn furnish(
        self,
        f: &mut FloorPlan,
        stairs: &[StairFlight],
        room: &BTreeSet<Point>,
        main: &mut SeatingGroup,
        occupied: &mut BTreeMap<Point, PropRole>,
        protected: &mut BTreeSet<Point>,
    ) {
        let mut fit = Fit {
            program: self,
            f,
            stairs,
            room,
            occupied,
            protected,
            main,
        };
        if self.screen
            && let Some(slot) = fit.place(true)
        {
            fit.main.television = Some(TelevisionFixture {
                point: slot.point,
                facing: slot.facing,
                low_stand: self.low_stand,
            });
        }
        if self.coffee
            && let Some(slot) = fit.place(false)
        {
            fit.main.coffee_table = Some(slot);
        }
    }
}

struct Fit<'a> {
    program: Program<'a>,
    f: &'a mut FloorPlan,
    stairs: &'a [StairFlight],
    room: &'a BTreeSet<Point>,
    main: &'a mut SeatingGroup,
    occupied: &'a mut BTreeMap<Point, PropRole>,
    protected: &'a mut BTreeSet<Point>,
}

impl Fit<'_> {
    /// Straight ahead first, optionally shifted one tile outwards at the far end.
    /// A low coffee table may sit between sofa and screen; solid furnishings
    /// and partitions cannot hide the screen along the fitted line.
    fn ray(&self, seat: Point, depth: i32, lateral: i32) -> Option<Point> {
        let mut p = seat;
        for i in 0..depth {
            let q = step(p, self.main.facing);
            if !self.room.contains(&q)
                || self.f.edge_between(p, q).is_some()
                || ((i + 1 < depth || lateral != 0) && self.occupied.contains_key(&q))
            {
                return None;
            }
            p = q;
        }
        if lateral != 0 {
            let q = step(p, self.main.facing + if lateral > 0 { 1 } else { 3 });
            if !self.room.contains(&q) || self.f.edge_between(p, q).is_some() {
                return None;
            }
            p = q;
        }
        Some(p)
    }

    fn place(&mut self, screen: bool) -> Option<PropSlot> {
        let target = if screen {
            self.program.target_distance
        } else {
            2
        };
        let seat_facing = self.main.facing;
        let toward_sofa = (seat_facing + 2) % 4;
        let desired = if screen && self.program.perpendicular {
            (seat_facing + self.program.side) % 4
        } else {
            toward_sofa
        };
        let mut candidates = Vec::new();
        for &seat in &self.main.seats {
            for depth in 1..=5 {
                for lateral in [-1i32, 0, 1] {
                    let Some(p) = self.ray(seat, depth, lateral) else {
                        continue;
                    };
                    if self.protected.contains(&p)
                        || self.main.side_table == Some(p)
                        || self.main.television.is_some_and(|t| t.point == p)
                        || self.occupied.get(&p).is_some_and(|r| *r != PropRole::Table)
                    {
                        continue;
                    }
                    for facing in [
                        desired,
                        toward_sofa,
                        (seat_facing + 1) % 4,
                        (seat_facing + 3) % 4,
                    ] {
                        let (dx, dy) = DELTA[usize::from(facing)];
                        if screen && (seat.x - p.x) * dx + (seat.y - p.y) * dy <= 0 {
                            continue;
                        }
                        let front = step(p, facing);
                        if !self.room.contains(&front)
                            || self.occupied.contains_key(&front)
                            || self.f.edge_between(p, front).is_some()
                        {
                            continue;
                        }
                        let direct = self.main.seats.iter().any(|s| {
                            let (dx, dy) = DELTA[usize::from(seat_facing)];
                            (p.x - s.x) * dy == (p.y - s.y) * dx
                        });
                        let rank = (
                            std::cmp::Reverse(
                                self.program
                                    .screen_wall
                                    .filter(|_| screen)
                                    .and_then(|wall| wall.backing(self.f, p, (facing + 2) % 4)),
                            ),
                            direct == (screen && self.program.diagonal),
                            facing != desired,
                            (depth + lateral.abs() - target).abs(),
                            !self.occupied.contains_key(&p),
                            sample(self.program.seed, u64::from(facing), p.x, p.y),
                            p,
                        );
                        candidates.push((
                            rank,
                            PropSlot {
                                point: p,
                                role: PropRole::Table,
                                facing,
                            },
                        ));
                    }
                }
            }
        }
        candidates.sort_unstable_by_key(|(rank, _)| *rank);
        let solid: BTreeSet<_> = self.occupied.keys().copied().collect();
        let (_, slot) = candidates.into_iter().find(|(_, s)| {
            solid.contains(&s.point)
                || super::super::room_fit::contacts_connected(
                    self.f.passages(self.stairs),
                    s.point,
                    &solid,
                    &BTreeSet::from([s.point]),
                )
        })?;
        if let Some(existing) = self.f.props.iter_mut().find(|s| s.point == slot.point) {
            existing.facing = slot.facing;
        } else {
            self.f.props.push(slot);
        }
        self.occupied.insert(slot.point, slot.role);
        self.protected.insert(step(slot.point, slot.facing));
        Some(slot)
    }
}
