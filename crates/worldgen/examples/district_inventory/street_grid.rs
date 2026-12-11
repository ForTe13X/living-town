//! Exterior cardinal walks on the shop's entire municipal block and both sides of each street.
use std::collections::{HashMap, VecDeque};
use worldgen::{
    Chunk, ChunkCoord, Point, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorPlan},
};

pub const UNREACHED: u16 = u16::MAX;
const BLOCKED: u8 = 0;
const PUBLIC: u8 = 1;
const ROAD: u8 = 2;
const HALO: i32 = 8;

pub struct StreetBlock {
    min: Point,
    max: Point,
    width: usize,
    height: usize,
    outdoor: Vec<u8>,
    roads: Vec<usize>,
    road_distance: Vec<u16>,
    curb_without_road: Vec<u16>,
}

pub struct StreetWalk {
    pub direct: u16,
    pub road_to_foot: u16,
    pub road_to_sales: u16,
    pub sales_to_foot: u16,
    pub sales_to_foot_road_free: u16,
    pub front: u16,
    pub back: u16,
    pub left: u16,
    pub right: u16,
    pub internal: u16,
    pub nearest_sides: String,
    pub nearest_road: Point,
    pub road_path: Vec<Point>,
    pub sales_path: Vec<Point>,
    pub sales_door: Point,
    pub signed_depth: Option<i32>,
}

impl StreetBlock {
    pub fn load(
        world: &RegionalWorld,
        min: Point,
        max: Point,
        chunks: &mut HashMap<ChunkCoord, Chunk>,
    ) -> Self {
        // Block bounds end at street centerlines. Eight metres on all four sides
        // cover each far curb and sidewalk across the generator's widest local street.
        let width = (max.x - min.x + 2 * HALO) as usize;
        let height = (max.y - min.y + 2 * HALO) as usize;
        let mut grid = Self {
            min,
            max,
            width,
            height,
            outdoor: vec![BLOCKED; width * height],
            roads: Vec::new(),
            road_distance: Vec::new(),
            curb_without_road: Vec::new(),
        };
        let mut pavements = Vec::new();
        for i in 0..grid.outdoor.len() {
            let p = grid.point(i);
            let chunk = chunks
                .entry(p.chunk())
                .or_insert_with(|| world.chunk(p.chunk()));
            let tile = chunk.tile(p).expect("point in streamed chunk");
            // All buildings' physical grade floors are closed for these public approaches.
            if !tile.walkable()
                || tile.terrain == Terrain::Floor
                || world.building_id_at(p).is_some()
                || world.ground_detail_blocks_at(p)
            {
                continue;
            }
            if matches!(tile.terrain, Terrain::Road | Terrain::Bridge) {
                grid.outdoor[i] = ROAD;
            } else {
                grid.outdoor[i] = PUBLIC;
                if tile.terrain == Terrain::Pavement {
                    pavements.push(i);
                }
            }
        }
        // A physical street continues across the frame around the municipal
        // block. A disconnected patch of road terrain (for example a private
        // paved yard) can be walked on, but cannot seed a public street walk.
        let network: Vec<_> = grid
            .outdoor
            .iter()
            .map(|&c| if c == ROAD { ROAD } else { BLOCKED })
            .collect();
        let ends: Vec<_> = (0..network.len())
            .filter(|&i| {
                let x = i % width;
                let y = i / width;
                network[i] == ROAD && (x == 0 || x + 1 == width || y == 0 || y + 1 == height)
            })
            .collect();
        grid.roads = grid
            .distances(&network, &ends, true)
            .into_iter()
            .enumerate()
            .filter_map(|(i, d)| (d != UNREACHED).then_some(i))
            .collect();
        grid.road_distance = grid.distances(&grid.outdoor, &grid.roads, true);
        let curbs = pavements
            .into_iter()
            .filter(|&i| grid.neighbors(i).any(|j| grid.road_distance[j] == 0))
            .collect::<Vec<_>>();
        grid.curb_without_road = grid.distances(&grid.outdoor, &curbs, false);
        grid
    }

    pub fn is_street_connected(&self, p: Point) -> bool {
        self.index(p)
            .is_some_and(|i| self.road_distance[i] != UNREACHED)
    }

    pub fn is_curb_connected_without_road(&self, p: Point) -> bool {
        self.index(p)
            .is_some_and(|i| self.curb_without_road[i] != UNREACHED)
    }

    fn point(&self, i: usize) -> Point {
        Point::new(
            self.min.x - HALO + (i % self.width) as i32,
            self.min.y - HALO + (i / self.width) as i32,
        )
    }

    fn index(&self, p: Point) -> Option<usize> {
        let x = p.x - self.min.x + HALO;
        let y = p.y - self.min.y + HALO;
        (x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32)
            .then(|| y as usize * self.width + x as usize)
    }

    fn neighbors(&self, i: usize) -> impl Iterator<Item = usize> {
        let x = i % self.width;
        let y = i / self.width;
        [
            (x > 0).then(|| i - 1),
            (x + 1 < self.width).then(|| i + 1),
            (y > 0).then(|| i - self.width),
            (y + 1 < self.height).then(|| i + self.width),
        ]
        .into_iter()
        .flatten()
    }

    fn distances(&self, cells: &[u8], origins: &[usize], allow_road: bool) -> Vec<u16> {
        let mut d = vec![UNREACHED; cells.len()];
        let mut q = VecDeque::new();
        for &i in origins {
            if cells[i] != BLOCKED && (allow_road || cells[i] != ROAD) {
                d[i] = 0;
                q.push_back(i);
            }
        }
        while let Some(i) = q.pop_front() {
            for j in self.neighbors(i) {
                if d[j] == UNREACHED && cells[j] != BLOCKED && (allow_road || cells[j] != ROAD) {
                    d[j] = d[i] + 1;
                    q.push_back(j);
                }
            }
        }
        d
    }

    fn path(&self, distances: &[u16], mut i: usize) -> Vec<Point> {
        let mut path = vec![self.point(i)];
        while distances[i] > 0 {
            i = self
                .neighbors(i)
                .find(|&j| distances[j].checked_add(1) == Some(distances[i]))
                .expect("reachable cardinal predecessor");
            path.push(self.point(i));
        }
        path
    }

    fn road_continues(&self, i: usize, dx: i32, dy: i32) -> bool {
        // A street extends along its axis farther than the width of a local
        // carriageway. At a real intersection both directions qualify. This
        // keeps a flank lane near the corner out of the frontage-road count.
        let p = self.point(i);
        let mut neighbours = 0;
        for sign in [-1, 1] {
            for k in 1..=HALO * 2 {
                let q = Point::new(p.x + sign * k * dx, p.y + sign * k * dy);
                if !self.index(q).is_some_and(|j| self.outdoor[j] == ROAD) {
                    break;
                }
                neighbours += 1;
                if neighbours >= HALO * 2 {
                    return true;
                }
            }
        }
        false
    }

    pub fn measure(&self, grade: &FloorPlan, foot: Point) -> Option<StreetWalk> {
        let mut public = self.outdoor.clone();
        // Reopen only physically walkable circulation of this shop. Sales,
        // stock, other buildings and every ordinary grade door stay closed.
        for c in &grade.cells {
            if c.kind == FloorCellKind::Room(RoomKind::Circulation)
                && !grade.props.iter().any(|p| p.point == c.point)
            {
                public[self.index(c.point)?] = PUBLIC;
            }
        }
        let toe = self.index(foot)?;
        let d = self.distances(&public, &[toe], true);
        let nearest = *self
            .roads
            .iter()
            .filter(|&&i| d[i] != UNREACHED)
            .min_by_key(|&&i| (d[i], i))?;
        let direct = self
            .roads
            .iter()
            .map(|&i| {
                let r = self.point(i);
                (r.x.abs_diff(foot.x) + r.y.abs_diff(foot.y)) as u16
            })
            .min()?;
        // Use every genuine exterior sales swing. Its normal points into the
        // retail cell directly across the doorway, matching the installed study.
        let mut sales = Vec::new();
        for c in grade.cells.iter().filter(|c| c.kind == FloorCellKind::Door) {
            for (x, y) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                let out = Point::new(c.point.x - x, c.point.y - y);
                let inside = Point::new(c.point.x + x, c.point.y + y);
                if grade.cell(out).is_some()
                    || grade.cell(inside) != Some(FloorCellKind::Room(RoomKind::Retail))
                {
                    continue;
                }
                let j = self.index(out)?;
                if self.road_distance[j] != UNREACHED {
                    sales.push((j, c.point, Point::new(x, y)));
                }
            }
        }
        let road_to_sales = sales.iter().map(|s| self.road_distance[s.0]).min()?;
        let sales_to_foot = sales.iter().map(|s| d[s.0]).min()?;
        if sales_to_foot == UNREACHED {
            return None;
        }
        let best = sales
            .iter()
            .filter(|s| self.road_distance[s.0] == road_to_sales)
            .collect::<Vec<_>>();
        let &(_, sales_door, inward) = best[0];
        let sale = sales.iter().find(|s| d[s.0] == sales_to_foot)?.0;
        let mut depths = best
            .iter()
            .map(|s| (foot.x - s.1.x) * s.2.x + (foot.y - s.1.y) * s.2.y)
            .collect::<Vec<_>>();
        depths.sort_unstable();
        depths.dedup();
        let signed_depth = (depths.len() == 1).then_some(depths[0]);
        let dry = self.distances(&public, &[toe], false);
        let sales_to_foot_road_free = sales.iter().map(|s| dry[s.0]).min()?;
        let mut sides = [UNREACHED; 5];
        // A road inside the parcel away from all four eight-metre street
        // bands is recorded separately. Corner tiles can belong to two bands.
        for &i in &self.roads {
            let p = self.point(i);
            let north = (p.y - self.min.y).abs() <= HALO && self.road_continues(i, 1, 0);
            let south = (p.y - self.max.y).abs() <= HALO && self.road_continues(i, 1, 0);
            let west = (p.x - self.min.x).abs() <= HALO && self.road_continues(i, 0, 1);
            let east = (p.x - self.max.x).abs() <= HALO && self.road_continues(i, 0, 1);
            let world_sides = match (inward.x, inward.y) {
                (0, 1) => [north, south, west, east],
                (0, -1) => [south, north, east, west],
                (1, 0) => [west, east, south, north],
                (-1, 0) => [east, west, north, south],
                _ => unreachable!(),
            };
            for (at, includes) in world_sides
                .into_iter()
                .chain([!(north || south || west || east)])
                .enumerate()
            {
                if includes {
                    sides[at] = sides[at].min(d[i]);
                }
            }
        }
        let nearest_sides = ["front", "rear", "left", "right", "interior"]
            .into_iter()
            .zip(sides)
            .filter_map(|(s, n)| (n == d[nearest]).then_some(s))
            .collect::<Vec<_>>()
            .join("|");
        Some(StreetWalk {
            direct,
            road_to_foot: d[nearest],
            road_to_sales,
            sales_to_foot,
            sales_to_foot_road_free,
            front: sides[0],
            back: sides[1],
            left: sides[2],
            right: sides[3],
            internal: sides[4],
            nearest_sides,
            nearest_road: self.point(nearest),
            road_path: self.path(&d, nearest),
            sales_path: self.path(&d, sale),
            sales_door,
            signed_depth,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    fn block() -> StreetBlock {
        let (width, height) = (56, 56);
        let mut b = StreetBlock {
            min: Point::new(0, 0),
            max: Point::new(40, 40),
            width,
            height,
            outdoor: vec![PUBLIC; width * height],
            roads: Vec::new(),
            road_distance: Vec::new(),
            curb_without_road: Vec::new(),
        };
        for i in 0..width * height {
            let p = b.point(i);
            if p.y == 0 || p.x == 0 {
                b.outdoor[i] = ROAD;
                b.roads.push(i);
            }
        }
        b.road_distance = b.distances(&b.outdoor, &b.roads, true);
        b
    }

    #[test]
    fn deeper_toe_can_remain_next_to_a_different_real_street() {
        let mut b = block();
        let grade = FloorPlan {
            level: 0,
            edges: vec![],
            props: vec![],
            cells: vec![
                FloorCell {
                    point: Point::new(12, 3),
                    kind: FloorCellKind::Door,
                },
                FloorCell {
                    point: Point::new(12, 4),
                    kind: FloorCellKind::Room(RoomKind::Retail),
                },
            ],
        };
        for c in &grade.cells {
            let i = b.index(c.point).unwrap();
            b.outdoor[i] = BLOCKED;
        }
        b.road_distance = b.distances(&b.outdoor, &b.roads, true);
        let w = b.measure(&grade, Point::new(3, 16)).unwrap();
        assert_eq!(
            (w.signed_depth, w.road_to_foot, w.front, w.left),
            (Some(13), 3, 16, 3)
        );
        assert_eq!(w.road_to_sales, 2);
        assert_eq!(w.nearest_sides, "left");
        assert_eq!(w.sales_to_foot, w.sales_to_foot_road_free);
        assert_eq!(w.sales_path.len(), w.sales_to_foot as usize + 1);
    }

    #[test]
    fn closing_road_cells_can_disconnect_two_walkable_banks() {
        let b = block();
        let start = b.index(Point::new(-1, 10)).unwrap();
        let end = b.index(Point::new(1, 10)).unwrap();
        assert_eq!(b.distances(&b.outdoor, &[start], true)[end], 2);
        assert_eq!(b.distances(&b.outdoor, &[start], false)[end], UNREACHED);
    }
}
