//! Projection surfaces in the building's millimetre frame. Survey the
//! completed room including stair cores, courts, entrances and tall stock.
//! The same sightlines are used for seat selection and for the moving image.
use super::{
    FloorRect, Local, NonGridBuildingRole as Role, NonGridFixtureKind as F, OUTER_WALL_MM, Point,
    TownDepartment, TownFloor, WALK_CLEARANCE_MM, rotate,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub room: usize,
    /// Outer frame. The viewer-facing surface is positive local Z.
    pub bounds: FloorRect,
    pub quarter_turns: u8,
    pub bottom_mm: i32,
    pub top_mm: i32,
    pub suspended: bool,
}

impl Screen {
    pub fn width_mm(self) -> i32 {
        self.bounds.size()[usize::from(self.quarter_turns & 1)]
    }

    pub fn face_mm(self) -> Local {
        let offset = rotate([0, DEPTH / 2], self.quarter_turns);
        let centre = self.bounds.center();
        [centre[0] + offset[0], centre[1] + offset[1]]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatView {
    pub seat: Point,
    pub screen: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auditorium {
    pub screens: Vec<Screen>,
    pub views: Vec<SeatView>,
}

impl Auditorium {
    pub fn screen_at(&self, seat: Point) -> Option<Screen> {
        let view = self.views.iter().find(|v| v.seat == seat)?;
        self.screens.get(view.screen).copied()
    }
}

const DEPTH: i32 = 64;
const EYE: i32 = 1280;

pub(super) fn plan(
    floor: &TownFloor,
    entry: Option<Local>,
    height: i32,
    paths: &[(Local, Local)],
) -> Auditorium {
    let mut show = Auditorium::default();
    for room in 0..floor.rooms.len() {
        if floor.department(Role::CinemaEntertainment, room) != Some(TownDepartment::Auditorium) {
            continue;
        }
        let Some(first) = floor
            .fixtures
            .iter()
            .find(|f| f.room == room && f.kind == F::StageSeat)
        else {
            continue;
        };
        let hall = Hall::survey(floor, room, first.quarter_turns, entry, height, paths);
        hall.install(&mut show);
    }
    show
}

/// Work with all seats facing increasing depth, independent of the
/// parcel bearing, installed row orientation and distance from origin.
fn aligned(r: FloorRect, turn: u8) -> FloorRect {
    let a = rotate(r.min, turn);
    let b = rotate(r.max, turn);
    FloorRect {
        min: [a[0].min(b[0]), a[1].min(b[1])],
        max: [a[0].max(b[0]), a[1].max(b[1])],
    }
}

struct Hall {
    room: usize,
    turn: u8,
    bounds: FloorRect,
    height: i32,
    seats: Vec<(Point, Local)>,
    walls: Vec<FloorRect>,
    clear: Vec<FloorRect>,
    tall: Vec<FloorRect>,
    lintels: Vec<FloorRect>,
    paths: Vec<(Local, Local)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Panel {
    x: i32,
    at: i32,
    width: i32,
    height: i32,
    hanging: bool,
}

impl Panel {
    fn top(self, height: i32) -> i32 {
        if self.hanging {
            height - 90
        } else {
            (height - 90).min(1820 + self.height / 2)
        }
    }
    fn bounds(self) -> FloorRect {
        FloorRect {
            min: [self.x - self.width / 2, self.at - DEPTH],
            max: [self.x + self.width / 2, self.at],
        }
    }

    fn face(self) -> Local {
        [self.x, self.at - DEPTH]
    }

    fn reaches(self, eye: Local, obstacle: FloorRect) -> bool {
        // A wall may fit entirely between the two sight rays. At each
        // end of its depth interval, project both image edges onto X.
        let [x, z] = self.face();
        let [u, v] = eye;
        let near = obstacle.min[1].max(v);
        let far = obstacle.max[1].min(z);
        if near > far {
            return false;
        }
        let offset = x - u;
        let span = self.width / 2 - 35;
        let left = offset - span;
        let right = offset + span;
        let lo = near - v;
        let hi = far - v;
        let low = left * if left < 0 { hi } else { lo };
        let high = right * if right < 0 { lo } else { hi };
        low <= (obstacle.max[0] - u) * (z - v) && high >= (obstacle.min[0] - u) * (z - v)
    }
}

fn subtract(spans: &mut Vec<(i32, i32)>, lo: i32, hi: i32) {
    let n = spans.len();
    for i in 0..n {
        let (a, b) = spans[i];
        if a >= hi || b <= lo {
            continue;
        }
        spans[i].1 = lo.min(b);
        if hi < b {
            spans.push((hi, b));
        }
    }
    spans.retain(|&(a, b)| b > a);
}

impl Hall {
    fn survey(
        floor: &TownFloor,
        room: usize,
        turn: u8,
        entry: Option<Local>,
        height: i32,
        paths: &[(Local, Local)],
    ) -> Self {
        let turn = turn & 3;
        let project = |p| rotate(p, (4 - turn) & 3);
        let rect = |r| aligned(r, (4 - turn) & 3);
        let r = floor.rooms[room];
        let walls = r
            .cutouts()
            .chain(floor.plate.court().map(|c| c.expanded(OUTER_WALL_MM)))
            .chain(floor.core.map(|c| c.bounds))
            .chain(floor.partitions.iter().copied())
            .map(rect)
            .collect::<Vec<_>>();
        let mut seats = Vec::new();
        let mut tall = Vec::new();
        let mut clear = Vec::new();
        for f in &floor.fixtures {
            if f.room != room {
                continue;
            }
            if f.kind == F::StageSeat {
                if f.quarter_turns & 3 == turn {
                    seats.push((f.point, project(f.bounds.center())));
                }
            } else if !matches!(f.kind, F::EntertainmentSeat | F::DiningSeat) {
                tall.push(rect(f.bounds));
            }
            clear.push(rect(f.bounds));
        }
        let lintels: Vec<_> = floor
            .openings
            .iter()
            .map(|p| rect(p.gap).expanded(90))
            .collect();
        clear.extend(&lintels);
        // The open (+Z) end of a stair has no wall to mount against.
        // Keep both treads and the full width of the landing available.
        if let Some(core) = floor.core
            && core.quarter_turns == (turn + 2) & 3
        {
            let mut end = rect(core.bounds);
            end.max[1] = end.min[1];
            end.min[1] -= 400;
            clear.push(end);
        }
        if let Some([x, z]) = entry.map(project) {
            clear.push(FloorRect {
                min: [x - 1370, z - 1370],
                max: [x + 1370, z + 1370],
            });
        }
        Self {
            room,
            turn,
            paths: paths
                .iter()
                .map(|&(a, b)| (project(a), project(b)))
                .collect(),
            bounds: rect(r.bounds),
            height,
            seats,
            walls,
            lintels,
            clear,
            tall,
        }
    }

    fn candidates(&self) -> Vec<Panel> {
        let mut panels = Vec::new();
        let edge = self.bounds.max[1];
        let front = (self.bounds.min[0], self.bounds.max[0], edge);
        let supports =
            std::iter::once(front).chain(self.walls.iter().map(|w| (w.min[0], w.max[0], w.min[1])));
        for (a, b, at) in supports {
            if at > edge || at <= self.bounds.min[1] + 700 {
                continue;
            }
            let a = a.max(self.bounds.min[0]) + 58;
            let b = b.min(self.bounds.max[0]) - 58;
            if b - a < 700 {
                continue;
            }
            let mut spans = vec![(a, b)];
            for r in self.walls.iter().chain(&self.clear) {
                if r.min[1] < at && r.max[1] >= at - DEPTH - 12 {
                    subtract(&mut spans, r.min[0] - 48, r.max[0] + 48);
                }
            }
            // Restrict the entire frame, including its front lip, to the
            // spare strip outside the swept envelope of each walking edge.
            for &(a, b) in &self.paths {
                let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
                let near = a[1].max(at - DEPTH - WALK_CLEARANCE_MM);
                let far = b[1].min(at + WALK_CLEARANCE_MM);
                if near > far {
                    continue;
                }
                let (x, y) = if a[1] == b[1] {
                    (a[0], b[0])
                } else {
                    let at_depth = |z| a[0] + (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]);
                    (at_depth(near), at_depth(far))
                };
                subtract(
                    &mut spans,
                    x.min(y) - WALK_CLEARANCE_MM - 2,
                    x.max(y) + WALK_CLEARANCE_MM + 2,
                );
            }
            for (lo, hi) in spans {
                let limit = (hi - lo).min((self.height - 1020) * 2);
                for width in [limit, 2320, 1640, 1140, 780] {
                    let width = width & !1;
                    if width > limit || width < 700 {
                        continue;
                    }
                    let left = lo + width / 2;
                    let right = hi - width / 2;
                    let height = (width / 2).min(self.height - 1020);
                    let mut add = |x: i32| {
                        panels.push(Panel {
                            x: x.clamp(left, right),
                            at,
                            width,
                            height,
                            hanging: false,
                        })
                    };
                    add((left + right) / 2);
                    add(left);
                    add(right);
                    for (_, pos) in &self.seats {
                        add(pos[0]);
                    }
                }
            }
        }
        panels.sort_unstable();
        panels.dedup();
        panels
    }

    fn quality(&self, p: Panel, eye: Local) -> Option<i32> {
        let [x, z] = p.face();
        let d = z - eye[1];
        let off = (x - eye[0]).abs();
        if d < 900 || 10 * off > 11 * d || p.width > 3 * d || p.width * 7 < d {
            return None;
        }
        if self
            .walls
            .iter()
            .chain(&self.tall)
            .any(|&r| p.reaches(eye, r))
        {
            return None;
        }
        // Prefer a large picture seen close to its axis.
        Some(2000 + (p.width * 1000 / d).min(970) - off * 1000 / d)
    }

    fn visible(&self, p: Panel, eye: Local, installed: &[Panel]) -> Option<i32> {
        let score = self.quality(p, eye)?;
        (!installed
            .iter()
            .any(|&other| p != other && self.blocks(other, p, eye)))
        .then_some(score)
    }

    fn blocks(&self, other: Panel, p: Panel, eye: Local) -> bool {
        if !p.reaches(eye, other.bounds()) {
            return false;
        }
        // Test the uppermost sight ray at the far edge of the obstruction.
        // A ceiling monitor above it does not mask a distant screen.
        let up = p.top(self.height) - EYE;
        let lower = other.top(self.height) - other.height - EYE;
        up * (other.at - eye[1]) >= lower * (p.face()[1] - eye[1])
    }

    fn relays(&self, unserved: &[usize]) -> Vec<Panel> {
        let mut out = Vec::new();
        let maximum = ((self.height - 2190) * 2).min(1840);
        for &i in unserved {
            let (_, [u, v]) = self.seats[i];
            for d in [2450, 1650, 3500, 1150, 4450] {
                let at = v + d + DEPTH;
                for width in [maximum, 1160, 820, 620] {
                    if width > maximum || width < 560 {
                        continue;
                    }
                    for shift in [0, 4, -4, 8, -8] {
                        let p = Panel {
                            x: u + shift * d / 10,
                            at,
                            width,
                            height: width / 2,
                            hanging: true,
                        };
                        let footprint = p.bounds().expanded(36);
                        if self.bounds.encloses(footprint)
                            && !self
                                .walls
                                .iter()
                                .chain(&self.tall)
                                .chain(&self.lintels)
                                .any(|r| r.intersects(footprint))
                        {
                            out.push(p);
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn install(&self, show: &mut Auditorium) {
        let mut installed = Vec::new();
        let mut assigned = vec![None; self.seats.len()];
        for hanging in [false, true] {
            let waiting: Vec<_> = (0..assigned.len())
                .filter(|&i| assigned[i].is_none())
                .collect();
            if waiting.is_empty() {
                break;
            }
            let panels = if hanging {
                self.relays(&waiting)
            } else {
                self.candidates()
            };
            let mut candidates: Vec<_> = panels
                .into_iter()
                .filter_map(|p| {
                    let views: Vec<_> = waiting
                        .iter()
                        .filter_map(|&i| self.quality(p, self.seats[i].1).map(|score| (i, score)))
                        .collect();
                    (!views.is_empty()).then_some((p, views))
                })
                .collect();
            loop {
                // Once a seat has a view, a new panel may not cover it.
                if !installed.is_empty() {
                    candidates.retain(|(p, views)| {
                        !installed
                            .iter()
                            .any(|q: &Panel| p.bounds().expanded(36).intersects(q.bounds()))
                            && views.iter().any(|&(i, _)| assigned[i].is_none())
                            && !self
                                .seats
                                .iter()
                                .zip(&assigned)
                                .any(|(&(_, eye), &target)| {
                                    target.is_some_and(|ix: usize| {
                                        self.blocks(*p, installed[ix], eye)
                                    })
                                })
                    });
                }
                let mut best = (0, 0, 0);
                let mut choice = None;
                for (p, views) in &candidates {
                    let mut count = 0;
                    let mut score = 0;
                    for &(i, q) in views {
                        if assigned[i].is_none()
                            && !installed
                                .iter()
                                .any(|&a| self.blocks(a, *p, self.seats[i].1))
                        {
                            count += 1;
                            score += q;
                        }
                    }
                    let key = (count, score, p.width);
                    if count > 0 && key > best {
                        best = key;
                        choice = Some(*p);
                    }
                }
                let Some(chosen) = choice else { break };
                installed.push(chosen);
                for ((_, eye), t) in self.seats.iter().zip(assigned.iter_mut()) {
                    *t = installed
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &p)| {
                            self.visible(p, *eye, &installed).map(|score| (score, i))
                        })
                        .max()
                        .map(|(_, i)| i);
                }
                if assigned.iter().all(Option::is_some) {
                    break;
                }
            }
        }
        for (ix, &p) in installed.iter().enumerate() {
            let screen = show.screens.len();
            for (&(seat, _), &target) in self.seats.iter().zip(&assigned) {
                if target == Some(ix) {
                    show.views.push(SeatView { seat, screen });
                }
            }
            if !assigned.contains(&Some(ix)) {
                continue;
            }
            let top_mm = p.top(self.height);
            show.screens.push(Screen {
                room: self.room,
                bounds: aligned(p.bounds(), self.turn),
                quarter_turns: (self.turn + 2) & 3,
                bottom_mm: top_mm - p.height,
                top_mm,
                suspended: p.hanging,
            });
        }
    }
}
