//! Connect the finished public walk to the service shoulder between fitted employers.

use super::{WorksAddress, WorksAtlas, WorksDistrictKind, WorksSurface, bare};
use crate::{Point, regional::RegionalWorld};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorksPedestrianPassage {
    /// First tile of the connection to the existing public footway.
    pub public_landing: Point,
    /// From the frontage toward the service shoulder.
    pub inward: [i32; 2],
    /// Direction across one row of the passage.
    pub along: [i32; 2],
    pub width: u8,
    /// Number of new paving rows between the two existing landings.
    pub length: u8,
    /// Signed entrances of the two parcels flanking the passage.
    pub between: [Point; 2],
}

impl WorksPedestrianPassage {
    pub fn service_landing(&self) -> Point {
        translate(self.public_landing, self.inward, i32::from(self.length) + 1)
    }

    pub fn cells(&self) -> impl Iterator<Item = Point> + '_ {
        (1..=i32::from(self.length)).flat_map(move |row| {
            let start = translate(self.public_landing, self.inward, row);
            (0..i32::from(self.width)).map(move |col| translate(start, self.along, col))
        })
    }
}

struct Frontage<'a> {
    address: &'a WorksAddress,
    first: i32,
    last: i32,
    front: i32,
    back: i32,
}

struct Gap {
    column: Point,
    along: [i32; 2],
    inward: [i32; 2],
    width: u8,
    front: i32,
    back: i32,
    between: [Point; 2],
}

impl WorksAtlas {
    pub(in crate::regional) fn propose_passages(
        &self,
        world: &RegionalWorld,
    ) -> Vec<(usize, WorksPedestrianPassage)> {
        let mut proposals = Vec::new();
        for (owner, district) in self.districts.iter().enumerate() {
            if district.kind != WorksDistrictKind::ArterialBlock {
                continue;
            }
            let Some(mill) = world.industrial_site_at(district.mill) else {
                continue;
            };
            let along = mill.forward;
            let [dx, dy] = along;
            let origin = district.road;
            for inward in [[dy, -dx], [-dy, dx]] {
                let project = |p, axis| projection(origin, p, axis);
                let mut frontages = Vec::new();
                for address in district
                    .tenants
                    .iter()
                    .filter(|a| a.tenant.inward == inward)
                {
                    let Some(grade) = address
                        .plan()
                        .resolved_storeys
                        .as_ref()
                        .and_then(|s| s.floor(0))
                    else {
                        continue;
                    };
                    let Some(first_cell) = grade.cells.first() else {
                        continue;
                    };
                    let mut frontage = Frontage {
                        address,
                        first: project(first_cell.point, along),
                        last: project(first_cell.point, along),
                        front: project(first_cell.point, inward),
                        back: project(first_cell.point, inward),
                    };
                    for cell in &grade.cells[1..] {
                        let a = project(cell.point, along);
                        let b = project(cell.point, inward);
                        frontage.first = frontage.first.min(a);
                        frontage.last = frontage.last.max(a);
                        frontage.front = frontage.front.min(b);
                        frontage.back = frontage.back.max(b);
                    }
                    frontages.push(frontage);
                }
                frontages.sort_unstable_by_key(|f| (f.first, f.address.tenant.door));
                let surface = |p: Point| {
                    let chunk = self.chunks.get(&p.chunk())?;
                    let &(district, surface) = chunk.surfaces.get(&p)?;
                    (district == owner
                        && !chunk.fences.contains_key(&p)
                        && !world.ground_detail_blocks_at(p))
                    .then_some(surface)
                };
                let bare_height = |p: Point| {
                    if self.chunks.get(&p.chunk()).is_some_and(|chunk| {
                        chunk.floors.contains_key(&p)
                            || chunk.fences.contains_key(&p)
                            || chunk.surfaces.contains_key(&p)
                    }) || world.ground_detail_blocks_at(p)
                    {
                        return None;
                    }
                    bare(world, p)
                };
                let best = frontages
                    .windows(2)
                    .filter_map(|pair| {
                        let [a, b] = pair else { return None };
                        let width = b.first - a.last - 1;
                        if !(2..=4).contains(&width) {
                            return None;
                        }
                        let gap = Gap {
                            column: translate(origin, along, a.last + 1),
                            along,
                            inward,
                            width: width as u8,
                            front: a.front.min(b.front),
                            back: a.back.max(b.back),
                            between: [a.address.tenant.door, b.address.tenant.door],
                        };
                        let passage = fit_gap(gap, surface, bare_height, |p| {
                            world.atlas.sample(p).map(|s| s.elevation_m)
                        })?;
                        let by_bay =
                            a.address.loading_bay().is_some() || b.address.loading_bay().is_some();
                        Some((
                            (Reverse(by_bay), Reverse(width), passage.length, a.last),
                            passage,
                        ))
                    })
                    .min_by_key(|&(key, _)| key);
                if let Some((_, passage)) = best {
                    proposals.push((owner, passage));
                }
            }
        }
        proposals
    }

    pub(in crate::regional) fn add_passages(
        &mut self,
        proposals: Vec<(usize, WorksPedestrianPassage)>,
    ) {
        for (owner, passage) in proposals {
            // Another accepted strip may have taken the same cells. Keep the
            // earlier district's claim and leave the entire new proposal open.
            if passage.cells().any(|p| {
                self.chunks
                    .get(&p.chunk())
                    .is_some_and(|chunk| chunk.surfaces.contains_key(&p))
            }) {
                continue;
            }
            let index = self.districts[owner].passages.len();
            for p in passage.cells() {
                let chunk = self.chunks.entry(p.chunk()).or_default();
                chunk
                    .surfaces
                    .insert(p, (owner, WorksSurface::PedestrianPassage));
                chunk.passages.insert(p, (owner, index));
            }
            self.districts[owner].passages.push(passage);
        }
    }
}

fn fit_gap(
    gap: Gap,
    surface: impl Fn(Point) -> Option<WorksSurface>,
    bare_height: impl Fn(Point) -> Option<u16>,
    height: impl Fn(Point) -> Option<u16>,
) -> Option<WorksPedestrianPassage> {
    let Gap {
        column,
        along,
        inward,
        width,
        front,
        back,
        between,
    } = gap;
    let row = |depth| {
        let first = translate(column, inward, depth);
        (0..i32::from(width)).map(move |col| translate(first, along, col))
    };
    let start = (front - 4..front)
        .rev()
        .find(|&depth| row(depth).all(|p| surface(p) == Some(WorksSurface::Footway)))?;
    let mut previous = row(start).map(&height).collect::<Option<Vec<_>>>()?;
    if !even_row(&previous) {
        return None;
    }
    for depth in start + 1..=back + 16 {
        let shoulder =
            depth > back && row(depth).all(|p| surface(p) == Some(WorksSurface::ServiceLane));
        let heights = if shoulder {
            row(depth).map(&height).collect::<Option<Vec<_>>>()?
        } else {
            row(depth).map(&bare_height).collect::<Option<Vec<_>>>()?
        };
        if !even_row(&heights) || heights.iter().zip(previous).any(|(h, p)| h.abs_diff(p) > 1) {
            return None;
        }
        if shoulder {
            return Some(WorksPedestrianPassage {
                public_landing: translate(column, inward, start),
                along,
                inward,
                width,
                length: (depth - start - 1).try_into().ok()?,
                between,
            });
        }
        previous = heights;
    }
    None
}

fn even_row(heights: &[u16]) -> bool {
    heights
        .windows(2)
        .all(|pair| pair[0].abs_diff(pair[1]) <= 1)
}

fn projection(origin: Point, at: Point, [dx, dy]: [i32; 2]) -> i32 {
    (at.x - origin.x) * dx + (at.y - origin.y) * dy
}

fn translate(p: Point, [dx, dy]: [i32; 2], distance: i32) -> Point {
    Point::new(p.x + dx * distance, p.y + dy * distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_passage_requires_two_whole_landings_and_clear_level_rows() {
        let gap = || Gap {
            column: Point::new(-20, -32),
            along: [0, -1],
            inward: [-1, 0],
            width: 2,
            front: 5,
            back: 15,
            between: [Point::new(-25, -30), Point::new(-25, -35)],
        };
        let surface = |p: Point| match p.x {
            -23 => Some(WorksSurface::Footway),
            -39 => Some(WorksSurface::ServiceLane),
            _ => None,
        };
        let clear = |_| Some(103);
        let passage = fit_gap(gap(), surface, clear, clear).unwrap();
        assert_eq!(passage.public_landing, Point::new(-23, -32));
        assert_eq!(passage.service_landing(), Point::new(-39, -32));
        assert_eq!((passage.width, passage.length), (2, 15));
        let obstacle = Point::new(-31, -33);
        assert!(fit_gap(gap(), surface, |p| (p != obstacle).then_some(103), clear).is_none());
        assert!(
            fit_gap(
                gap(),
                surface,
                |p| Some(if p == obstacle { 105 } else { 103 }),
                clear
            )
            .is_none()
        );
        let single_sided = |p: Point| {
            if p == Point::new(-39, -33) {
                None
            } else {
                surface(p)
            }
        };
        assert!(
            fit_gap(
                gap(),
                single_sided,
                |p| surface(p).is_none().then_some(103),
                clear
            )
            .is_none()
        );
    }
}
