//! Work in real oblique coordinates, keep the existing cardinal movement model.
//! Each accepted obstruction must leave one connected set of usable cells.
use super::*;
use crate::geom::cardinal_step;

#[derive(Clone)]
pub(super) struct Node {
    pub point: Point,
    pub local: Local,
    neighbours: [usize; 4],
}

#[derive(Clone)]
pub(super) struct Plate {
    pub level: u8,
    pub outline: FloorPlate,
    pub nodes: Vec<Node>,
    pub entry: usize,
    pub stair: Option<usize>,
    pub shell: FloorRect,
    pub door: Local,
}

impl Plate {
    pub fn survey(b: &NonGridBuilding, tiles: &[Point], entry: Point, stair: Point) -> Self {
        let find = |p: Point| tiles.binary_search_by_key(&(p.y, p.x), |q| (q.y, q.x)).ok();
        let nodes = tiles
            .iter()
            .map(|&p| Node {
                point: p,
                local: local_point(b, p),
                neighbours: std::array::from_fn(|d| {
                    find(cardinal_step(p, d as u8)).unwrap_or(usize::MAX)
                }),
            })
            .collect();
        let outline = b.structure().ground();
        Self {
            level: 0,
            outline,
            nodes,
            entry: find(entry).unwrap(),
            stair: (b.storeys > 1).then(|| find(stair).unwrap()),
            shell: outline.main.expanded(-OUTER_WALL_MM),
            door: local_point(b, b.door_world),
        }
    }

    /// Keep the common survey's point indices. Remove both directions
    /// of any edge outside this floor, including steps across a corner.
    pub fn clip(&self, level: u8, outline: FloorPlate) -> Self {
        let mut p = self.clone();
        p.outline = outline;
        p.level = level;
        p.shell = outline.main.expanded(-OUTER_WALL_MM);
        if level > 0 {
            p.entry = p.stair.expect("upper floor has a landing");
            p.door = p.nodes[p.entry].local;
        }
        let clearance = OUTER_WALL_MM + WALK_CLEARANCE_MM;
        for (i, j, d) in self.edges() {
            let a = self.nodes[i].local;
            let b = self.nodes[j].local;
            // Only the street threshold has an opening in the outer ring.
            let threshold = level == 0 && (i == p.entry || j == p.entry);
            if !threshold && !outline.clear_segment(a, b, clearance) {
                p.nodes[i].neighbours[d] = usize::MAX;
                p.nodes[j].neighbours[d ^ 2] = usize::MAX;
            }
        }
        p
    }

    pub fn index(&self, point: Point) -> usize {
        self.nodes
            .binary_search_by_key(&(point.y, point.x), |n| (n.point.y, n.point.x))
            .expect("point on surveyed floor")
    }

    pub fn edges(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.nodes.iter().enumerate().flat_map(|(i, node)| {
            [1, 2].into_iter().filter_map(move |d| {
                let j = node.neighbours[d];
                (j != usize::MAX).then_some((i, j, d))
            })
        })
    }

    pub fn blocks_entrance(&self, rect: FloorRect) -> bool {
        let buffered = rect.expanded(WALK_CLEARANCE_MM);
        buffered.crosses(self.door, self.nodes[self.entry].local)
            || self
                .stair
                .is_some_and(|i| buffered.contains(self.nodes[i].local))
    }
}

/// A fitting trial uses scratch masks. A failed trial has no effect on
/// circulation. Success commits the reduced graph and protects the new use point.
#[derive(Clone)]
pub(super) struct Circulation<'a> {
    pub(super) plate: &'a Plate,
    pub links: Vec<u8>,
    required: Vec<bool>,
    claimed: Vec<bool>,
    openings: Vec<(usize, u8)>,
    trial: Vec<u8>,
    seen: Vec<bool>,
    queue: Vec<usize>,
}

impl<'a> Circulation<'a> {
    pub fn new(plate: &'a Plate) -> Self {
        let n = plate.nodes.len();
        let mut links = vec![0; n];
        for (i, j, d) in plate.edges() {
            links[i] |= 1 << d;
            links[j] |= 1 << (d ^ 2);
        }
        let mut required = vec![false; n];
        required[plate.entry] = true;
        if let Some(stair) = plate.stair {
            required[stair] = true;
        }
        Self {
            plate,
            links,
            claimed: required.clone(),
            required,
            openings: vec![],
            trial: Vec::with_capacity(n),
            seen: vec![false; n],
            queue: Vec::with_capacity(n),
        }
    }

    pub fn is_free(&self, i: usize) -> bool {
        self.links[i] != 0 && !self.claimed[i]
    }

    pub fn is_threshold(&self, i: usize) -> bool {
        self.required[i] && !self.claimed[i]
    }

    pub fn protect(&mut self, i: usize) -> bool {
        if !self.is_free(i) {
            return false;
        }
        self.required[i] = true;
        self.claimed[i] = true;
        true
    }

    pub fn reserve(&mut self, rect: FloorRect, use_at: Option<usize>) -> bool {
        self.reserve_all([rect], use_at)
    }

    /// Remove all affected links before a single flood fill. A disconnected
    /// component cannot become reachable by adding another obstruction.
    pub fn reserve_all(
        &mut self,
        rects: impl IntoIterator<Item = FloorRect>,
        use_at: Option<usize>,
    ) -> bool {
        let p = self.plate;
        self.trial.clone_from(&self.links);
        for rect in rects {
            if p.blocks_entrance(rect) {
                return false;
            }
            let block = rect.expanded(WALK_CLEARANCE_MM);
            for (i, j, d) in p.edges() {
                if self.trial[i] & (1 << d) != 0
                    && block.crosses(p.nodes[i].local, p.nodes[j].local)
                {
                    self.trial[i] &= !(1 << d);
                    self.trial[j] &= !(1 << (d ^ 2));
                }
            }
        }
        if self
            .openings
            .iter()
            .any(|&(i, dir)| self.trial[i] & dir == 0)
        {
            return false;
        }
        self.seen.fill(false);
        self.seen[p.entry] = true;
        self.queue.clear();
        self.queue.push(p.entry);
        let mut head = 0;
        while head < self.queue.len() {
            let i = self.queue[head];
            head += 1;
            let mut mask = self.trial[i];
            while mask != 0 {
                let j = p.nodes[i].neighbours[mask.trailing_zeros() as usize];
                mask &= mask - 1;
                if !self.seen[j] {
                    self.seen[j] = true;
                    self.queue.push(j);
                }
            }
        }
        if use_at.is_some_and(|i| !self.seen[i]) {
            return false;
        }
        for (i, reachable) in self.seen.iter().enumerate() {
            if !reachable {
                if self.required[i] {
                    return false;
                }
                self.trial[i] = 0;
            }
        }
        std::mem::swap(&mut self.links, &mut self.trial);
        if let Some(i) = use_at {
            self.required[i] = true;
            self.claimed[i] = true;
        }
        true
    }

    pub fn keep_opening(&mut self, inside: usize, outside: usize) -> bool {
        let Some(dir) = self.plate.nodes[inside]
            .neighbours
            .iter()
            .position(|&i| i == outside)
        else {
            return false;
        };
        if self.links[inside] & (1 << dir) == 0 {
            return false;
        }
        self.required[inside] = true;
        self.required[outside] = true;
        self.openings.push((inside, 1 << dir));
        true
    }
}
