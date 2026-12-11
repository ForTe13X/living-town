//! Pure math helpers inlined from `compat_core` so `sandbox_world` and
//! `sandbox` carry zero dependency edges on `compat_core`, `java_compat`, or
//! `pz_formats`.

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

/// Local sound exposure from sampled indoor membership and directional wall transmission.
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

/// Spatial audio value given the west, east, north and south distances from a
/// listener tile to the near sides of the walls found on its storey.
pub fn wall_distance(gaps: [Option<u8>; 4], outside: bool, exterior_only: bool) -> u16 {
    let [west, east, north, south] = gaps;
    let span =
        |a: Option<u8>, b: Option<u8>| a.zip(b).map(|(a, b)| u16::from(a) + 1 + u16::from(b));

    if !exterior_only {
        let across = [span(west, east), span(north, south)];
        if let Some(shorter) = across.into_iter().flatten().min() {
            return shorter;
        }
        if !outside {
            return 127;
        }
    }
    u16::from(gaps.into_iter().flatten().min().unwrap_or(127))
}

fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn lerp(start: f32, end: f32, along: f32) -> f32 {
    start + (end - start) * along
}

fn rise(segment: u8, along: f32, chunk_render: bool) -> f32 {
    let bias = if chunk_render { 0.1 } else { 0.0 };
    let mid = 0.3333 + bias;
    let high = 0.6666 + bias;
    match segment {
        0 => lerp(0.01, mid, along),
        1 => lerp(mid, high, along),
        _ => lerp(high, 1.0, along),
    }
}

/// Travel across three consecutive treads from the low end to the upper landing.
pub fn flight_rise(travel: f32, chunk_render: bool) -> f32 {
    let scaled = unit(travel) * 3.0;
    let segment = (scaled as u8).min(2);
    rise(segment, scaled - f32::from(segment), chunk_render)
}

/// Window opacity for one camera, with sight and cutaway inputs supplied by the caller.
pub fn window_target_alpha(
    previous_alpha: f32,
    opposite_seen_darkness: Option<f32>,
    matching_cutaway: bool,
    player_delta: Option<[f32; 2]>,
) -> f32 {
    let mut alpha = 1.0;
    if previous_alpha < 0.0001
        && let Some(darkness) = opposite_seen_darkness
    {
        alpha = 2.0 * darkness;
    }
    if alpha > 0.75 && matching_cutaway {
        let Some([dx, dy]) = player_delta else {
            return 0.1;
        };
        let (x, y) = (f64::from(dx), f64::from(dy));
        let squared = (x * x + y * y) as f32;
        let proximity = 1.0 - squared.min(25.0) / 25.0;
        return (0.1 + (0.75 - 0.1) * proximity).max(0.1);
    }
    alpha
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_distance_matches_reference_cases() {
        let gaps = [Some(0), Some(5), Some(2), Some(1)];
        assert_eq!(wall_distance(gaps, false, false), 4);
        assert_eq!(wall_distance(gaps, false, true), 0);
        assert_eq!(
            wall_distance([Some(3), None, None, None], false, false),
            127
        );
        assert_eq!(wall_distance([Some(3), None, None, None], true, false), 3);
    }

    #[test]
    fn flight_rise_and_window_alpha_bounds() {
        assert!((flight_rise(0.0, false) - 0.01).abs() < 1e-6);
        assert!((flight_rise(1.0, false) - 1.0).abs() < 1e-6);
        assert!((window_target_alpha(1.0, None, false, None) - 1.0).abs() < 1e-6);
        assert!((window_target_alpha(1.0, None, true, None) - 0.1).abs() < 1e-6);
        assert!((window_target_alpha(1.0, None, true, Some([0.0, 0.0])) - 0.75).abs() < 1e-6);
    }
}
