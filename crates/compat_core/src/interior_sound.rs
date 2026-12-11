//! Local sound exposure from sampled indoor membership and directional wall transmission.
//! The center is the listener. An 18-square side includes a one-square neighbor margin.

pub const SIDE: usize = 18;
pub const CELLS: usize = SIDE * SIDE;
const CENTER: usize = 9 * SIDE + 9;
const INDOOR: u8 = 1;
const OUTSIDE: u8 = 2;
const NORTH_OPEN: u8 = 4;
const WEST_OPEN: u8 = 8;

fn neighbors(at: usize, grid: &[u8; CELLS]) -> [(usize, bool); 4] {
    [
        (at - SIDE, grid[at] & NORTH_OPEN != 0),
        (at + SIDE, grid[at + SIDE] & NORTH_OPEN != 0),
        (at - 1, grid[at] & WEST_OPEN != 0),
        (at + 1, grid[at + 1] & WEST_OPEN != 0),
    ]
}

struct Survey<'a> {
    grid: &'a [u8; CELLS],
    visited: [bool; CELLS],
    rim: [bool; CELLS],
}

impl Survey<'_> {
    /// Discover the rim even when a wall stops sound at its exterior neighbor.
    fn accessible(&mut self, from: usize, to: usize) -> bool {
        let within = (1..SIDE - 1).contains(&(to % SIDE)) && (1..SIDE - 1).contains(&(to / SIDE));
        if !within || self.visited[to] {
            return false;
        }
        if self.grid[to] & OUTSIDE != 0 {
            self.rim[from] = true;
            return false;
        }
        let axis = if from.abs_diff(to) == 1 {
            WEST_OPEN
        } else {
            NORTH_OPEN
        };
        self.grid[to] & INDOOR != 0 && self.grid[from.max(to)] & axis != 0
    }
}

/// Nibbles encode present indoor (1) or exterior (2), and passing north (4) and west (8).
/// Zero means unloaded. A queued column may be entered twice where scan lines meet.
/// Both visits contribute to the reference parameter's perimeter weighting.
pub fn inside_fraction(grid: &[u8; CELLS]) -> f32 {
    if grid[CENTER] & INDOOR == 0 {
        return 0.0;
    }
    let mut scan = Survey {
        grid,
        visited: [false; CELLS],
        rim: [false; CELLS],
    };
    let mut visits = Vec::new();
    let mut pending = vec![CENTER];
    while let Some(mut at) = pending.pop() {
        while scan.accessible(at, at - SIDE) {
            at -= SIDE;
        }
        let mut previous_run = [false; 2];
        loop {
            scan.visited[at] = true;
            visits.push(at);
            for (neighbor, in_run) in [at - 1, at + 1].into_iter().zip(&mut previous_run) {
                if scan.accessible(at, neighbor) {
                    if !*in_run || !scan.accessible(neighbor, neighbor - SIDE) {
                        pending.push(neighbor);
                    }
                    *in_run = true;
                } else {
                    *in_run = false;
                }
            }
            if !scan.accessible(at, at + SIDE) {
                break;
            }
            at += SIDE;
        }
    }
    let (mut rim, mut leaking) = (0_u32, 0_u32);
    for at in visits.into_iter().filter(|at| scan.rim[*at]) {
        rim += 1;
        if neighbors(at, grid)
            .iter()
            .any(|&(next, passes)| passes && grid[next] & OUTSIDE != 0)
        {
            leaking += 1;
        }
    }
    if rim == 0 {
        1.0
    } else {
        1.0 - leaking as f32 / rim as f32
    }
}
