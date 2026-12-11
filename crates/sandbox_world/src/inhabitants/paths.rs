use super::plan::{Plan, offset};
use crate::Sandbox;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::Point;

#[derive(Clone, Copy, Debug)]
pub(super) enum Cell {
    Blocked,
    Unvisited,
    Reached { distance: u32, first: u8 },
}

// Local rows cover one already-filtered address. Generated private dwellings,
// disconnected islands, solid props and public hotel suites retain their holes.
#[derive(Clone, Debug)]
pub(super) struct PathGrid {
    min: Point,
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

impl PathGrid {
    pub(super) fn from_cells(points: &BTreeSet<Point>) -> Option<Self> {
        let start = *points.first()?;
        let (min, max) = points.iter().fold((start, start), |(min, max), p| {
            (
                Point::new(min.x.min(p.x), min.y.min(p.y)),
                Point::new(max.x.max(p.x), max.y.max(p.y)),
            )
        });
        let span = |low: i32, high: i32| usize::try_from(i64::from(high) - i64::from(low) + 1).ok();
        let width = span(min.x, max.x)?;
        let height = span(min.y, max.y)?;
        let area = width.checked_mul(height)?;
        // Bound dense storage by the number of real walkable cells. Widely
        // separated islands use the same flood with sparse storage instead.
        if area > points.len().saturating_mul(4) {
            return None;
        }
        let mut grid = Self {
            min,
            width,
            height,
            cells: vec![Cell::Blocked; area],
        };
        for &point in points {
            let index = grid.index(point)?;
            grid.cells[index] = Cell::Unvisited;
        }
        Some(grid)
    }

    fn index(&self, p: Point) -> Option<usize> {
        let x = usize::try_from(p.x.checked_sub(self.min.x)?).ok()?;
        let y = usize::try_from(p.y.checked_sub(self.min.y)?).ok()?;
        if x < self.width && y < self.height {
            Some(y * self.width + x)
        } else {
            None
        }
    }
}

pub(super) enum Paths {
    Grid(PathGrid),
    Sparse(BTreeMap<Point, Cell>),
}

impl Paths {
    // A decision sees the current doors, player and other residents. Record the
    // first step from the same N/E/S/W FIFO order used for every target.
    pub(super) fn from(
        world: &Sandbox,
        plan: &Plan,
        start: Point,
        occupied: &super::OccupiedGrid,
    ) -> Self {
        Self::traverse(
            &plan.cells,
            plan.path_grid.as_ref(),
            start,
            |at, p| {
                !plan.key.visitor_here(world, p)
                    && !occupied.contains(&plan.key.at(p))
                    && plan.can_cross(world, at, p)
            },
            plan.key.visitor_here(world, start),
        )
    }

    pub(super) fn traverse(
        cells: &BTreeSet<Point>,
        grid: Option<&PathGrid>,
        start: Point,
        pass: impl Fn(Point, Point) -> bool,
        start_blocked: bool,
    ) -> Self {
        let mut paths = if let Some(grid) = grid
            && grid.index(start).is_some()
        {
            Self::Grid(grid.clone())
        } else {
            Self::Sparse(BTreeMap::new())
        };
        // A restored resident can coincide with the player. Allow a route out
        // of that square, then hide the occupied square from job selection.
        *paths.entry(start).unwrap() = Cell::Reached {
            distance: 0,
            first: 0,
        };
        let mut queue = VecDeque::from([(start, 0, 0)]);
        while let Some((at, distance, first)) = queue.pop_front() {
            for side in 0..4 {
                let p = offset(at, side);
                if matches!(&paths, Self::Sparse(_)) && !cells.contains(&p) {
                    continue;
                }
                let Some(cell @ Cell::Unvisited) = paths.entry(p) else {
                    continue;
                };
                if !pass(at, p) {
                    continue;
                }
                let first = if distance == 0 { side } else { first };
                *cell = Cell::Reached {
                    distance: distance + 1,
                    first,
                };
                queue.push_back((p, distance + 1, first));
            }
        }
        if start_blocked {
            *paths.entry(start).unwrap() = Cell::Blocked;
        }
        paths
    }

    fn entry(&mut self, p: Point) -> Option<&mut Cell> {
        match self {
            Self::Grid(grid) => {
                let i = grid.index(p)?;
                Some(&mut grid.cells[i])
            }
            Self::Sparse(map) => Some(map.entry(p).or_insert(Cell::Unvisited)),
        }
    }

    pub(super) fn get(&self, p: Point) -> Option<(u32, u8)> {
        let cell = match self {
            Self::Grid(grid) => &grid.cells[grid.index(p)?],
            Self::Sparse(map) => map.get(&p)?,
        };
        match *cell {
            Cell::Reached { distance, first } => Some((distance, first)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inhabitants::{Address, OccupiedGrid};
    use worldgen::regional::SiteKind;

    #[test]
    fn local_rows_handle_signed_coordinates_holes_and_sparse_extremes() {
        let min = Point::new(-10, -12);
        let far = Point::new(-8, -11);
        let points = BTreeSet::from([min, far]);
        let grid = PathGrid::from_cells(&points).unwrap();
        assert_eq!(grid.index(min), Some(0));
        assert_eq!(grid.index(far), Some(5));
        assert!(matches!(grid.cells[1], Cell::Blocked));
        for p in [
            Point::new(-7, -12),
            Point::new(-11, -11),
            Point::new(i32::MAX, i32::MIN),
        ] {
            assert_eq!(grid.index(p), None);
        }
        assert!(PathGrid::from_cells(&BTreeSet::new()).is_none());
        assert!(
            PathGrid::from_cells(&BTreeSet::from([
                Point::new(i32::MIN, i32::MIN),
                Point::new(i32::MAX, i32::MAX)
            ]))
            .is_none()
        );
    }

    fn reference(
        world: &Sandbox,
        plan: &Plan,
        start: Point,
        occupied: &OccupiedGrid,
    ) -> BTreeMap<Point, (u32, u8)> {
        let mut found = BTreeMap::from([(start, (0, 0))]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            let (distance, first) = found[&p];
            for side in 0..4 {
                let q = offset(p, side);
                if !found.contains_key(&q)
                    && q != world.player()
                    && !occupied.contains(&plan.key.at(q))
                    && plan.passable(world, p, q)
                {
                    found.insert(q, (distance + 1, if distance == 0 { side } else { first }));
                    queue.push_back(q);
                }
            }
        }
        if start == world.player() {
            found.remove(&start);
        }
        found
    }

    fn verify_address(label: &str, world: &Sandbox) {
        let key = Address::current(world).unwrap();
        let b = world.active_building_plan().unwrap();
        let floor = world.active_interior().unwrap().floor(key.level).unwrap();
        let mut plan = Plan::build(b, floor, key, world, world.active_patient_rooms());
        let start = *plan.starts.first().unwrap();
        let occupied: OccupiedGrid = plan
            .cells
            .iter()
            .nth(plan.cells.len() / 2)
            .map(|p| key.at(*p))
            .into_iter()
            .collect();
        let grid = plan.path_grid.as_ref().unwrap();
        eprintln!(
            "{label} {}x{} cells {} slots {}",
            grid.width,
            grid.height,
            plan.cells.len(),
            grid.cells.len()
        );
        for p in [start, world.player()] {
            let expected = reference(world, &plan, p, &occupied);
            let indexed = Paths::from(world, &plan, p, &occupied);
            let geometry = plan.path_grid.take();
            let sparse = Paths::from(world, &plan, p, &occupied);
            plan.path_grid = geometry;
            for &q in &plan.cells {
                assert_eq!(
                    indexed.get(q),
                    expected.get(&q).copied(),
                    "{label} dense {q:?}"
                );
                assert_eq!(sparse.get(q), indexed.get(q), "{label} sparse {q:?}");
            }
        }
    }

    #[test]
    fn generated_addresses_keep_fifo_routes_in_dense_and_sparse_storage() {
        let region = Sandbox::new_region(731).unwrap();
        for kind in SiteKind::ALL {
            let world = if kind == SiteKind::Outpost {
                Sandbox::new_site_visit(731, kind)
            } else {
                region.fresh_site_visit(kind)
            }
            .unwrap();
            verify_address(kind.slug(), &world);
        }
    }
}
