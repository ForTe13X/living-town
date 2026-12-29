//! Discover a walkable field overlooking woodland in the ordinary region.
//! Only the visitor moves. The observation does not change the atlas, trees,
//! weather, clock, population or stream radius.
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    CHUNK_SIZE, Point, Terrain,
    region::{LandUse, RegionSample},
    regional::RegionalWorld,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    Meadow,
    Trees,
    Other,
}

fn habitat(sample: Option<RegionSample>) -> Ground {
    if let Some(s) = sample
        && s.settlement.is_none()
        && s.road.is_none()
        && !s.water
    {
        if s.terrain == Terrain::Forest
            || s.land_use == LandUse::Woodland && s.terrain == Terrain::Grass
        {
            return Ground::Trees;
        }
        if s.land_use == LandUse::Pasture && s.terrain == Terrain::Grass {
            return Ground::Meadow;
        }
    }
    Ground::Other
}

#[derive(Clone, Copy)]
struct View {
    score: i32,
    dx: i32,
    dz: i32,
}

fn sightline(r: &RegionalWorld, at: Point) -> Option<View> {
    look(
        at,
        |p| habitat(r.atlas().sample(p)),
        |p| {
            if r.features().pcg_v2 {
                r.height_cm(p)
            } else {
                0
            }
        },
    )
}

fn look(at: Point, ground: impl Fn(Point) -> Ground, h: impl Fn(Point) -> i32) -> Option<View> {
    if ground(at) != Ground::Meadow {
        return None;
    }
    // Directions in sixteenths. Probe an arc through the near mesh, the
    // transition and the terrain proxies. An entirely wooded or empty
    // foreground cannot exercise a field margin.
    let directions = [
        (0, 16),
        (8, 14),
        (14, 8),
        (16, 0),
        (14, -8),
        (8, -14),
        (0, -16),
        (-8, -14),
        (-14, -8),
        (-16, 0),
        (-14, 8),
        (-8, 14),
    ];
    let mut rays = [0; 12];
    for (i, score) in rays.iter_mut().enumerate() {
        let (dx, dz) = directions[i];
        let p = |d| Point::new(at.x + dx * d, at.y + dz * d);
        if ground(p(1)) == Ground::Meadow {
            for (depth, weight) in [(3, 4), (6, 5), (10, 4), (16, 3), (28, 2)] {
                if ground(p(depth)) == Ground::Trees {
                    *score += weight;
                }
            }
        }
    }
    let mut best = None;
    let here = h(at);
    for (i, &centre) in rays.iter().enumerate() {
        let arc = centre * 2 + rays[(i + 11) % 12] + rays[(i + 1) % 12];
        if centre < 4 || arc < 18 {
            continue;
        }
        let (dx, dz) = directions[i];
        let ahead = |d| h(Point::new(at.x + dx * d, at.y + dz * d));
        let drop = here - ahead(2);
        if !(-200..=1100).contains(&drop) || !(-180..=570).contains(&(here - ahead(1))) {
            continue;
        }
        let mid = ahead(6);
        let slope = (drop / 45).clamp(-4, 23);
        let hollow = ((here - mid) / 90).clamp(-18, 36);
        let ridge = ((ahead(16) - mid) / 90).clamp(-8, 40);
        let score = arc + slope + hollow + ridge;
        if best.is_none_or(|v: View| score > v.score) {
            best = Some(View { score, dx, dz });
        }
    }
    best
}

fn on_foot(p: Point, height: impl Fn(Point) -> i32) -> bool {
    // The camera backs up on the same surface the player walks on.
    // Check the whole approach, not just the height at the two ends.
    const RADIUS: i32 = CHUNK_SIZE / 2;
    const WIDTH: usize = (2 * RADIUS + 1) as usize;
    let mut prev = [0; WIDTH];
    for z in -RADIUS..=RADIUS {
        let mut left = 0;
        for (i, above) in prev.iter_mut().enumerate() {
            let h = height(Point::new(p.x + i as i32 - RADIUS, p.y + z));
            if (i > 0 && (h - left).abs() > sandbox_world::MAX_WALKABLE_GRADE_CM)
                || (z > -RADIUS && (h - *above).abs() > sandbox_world::MAX_WALKABLE_GRADE_CM)
            {
                return false;
            }
            left = h;
            *above = h;
        }
    }
    true
}

fn open_field(r: &RegionalWorld, p: Point) -> bool {
    if r.features().pcg_v2 && !on_foot(p, |at| r.height_cm(at)) {
        return false;
    }

    // A road verge, farm or building may have displaced the coarse habitat.
    r.building_id_at(p).is_none()
        && r.non_grid_building_at_door_or_interior(p).is_none()
        && [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .all(|(dx, dz)| {
                let ground = r.tile(Point::new(p.x + dx, p.y + dz));
                ground.terrain == Terrain::Grass && ground.feature.is_none()
            })
}

fn margin(r: &RegionalWorld, mut field: Point, mut wood: Point) -> Option<(Point, View)> {
    let ground = |p| habitat(r.atlas().sample(p));
    if ground(wood) != Ground::Trees {
        return None;
    }
    // The ends may straddle a third habitat. Narrow the interval on
    // the meadow side, then check the actual arc in front of the visitor.
    while field.x.abs_diff(wood.x) + field.y.abs_diff(wood.y) > 2 * CHUNK_SIZE as u32 {
        let mid = Point::new(field.x.midpoint(wood.x), field.y.midpoint(wood.y));
        if ground(mid) == Ground::Meadow {
            field = mid;
        } else {
            wood = mid;
        }
    }
    let behind = Point::new(field.x * 2 - wood.x, field.y * 2 - wood.y);
    [behind, field]
        .into_iter()
        .find_map(|p| sightline(r, p).map(|view| (p, view)))
}

fn discover(r: &RegionalWorld) -> Option<Point> {
    let spawn = r.spawn();
    let mut sites = Vec::new();
    for step in [32, 128, 256].map(|n| n * CHUNK_SIZE) {
        for z in -32..=32 {
            for x in -32..=32 {
                let p = Point::new(spawn.x + x * step, spawn.y + z * step);
                if habitat(r.atlas().sample(p)) != Ground::Meadow {
                    continue;
                }
                for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let end = Point::new(p.x + dx * step, p.y + dz * step);
                    if let Some((at, view)) = margin(r, p, end) {
                        let distance = spawn.x.abs_diff(at.x) + spawn.y.abs_diff(at.y);
                        sites.push((std::cmp::Reverse(view.score), distance, at));
                    }
                }
            }
        }
        sites.sort_unstable();
        if let Some(p) = sites
            .drain(..)
            .map(|(_, _, p)| p)
            .find(|&p| open_field(r, p))
        {
            return Some(p);
        }
    }
    None
}

pub(crate) fn enter(region: RegionalWorld) -> Option<Sandbox> {
    let p = discover(&region)?;
    Sandbox::from_region_at(region, p)
}

pub(crate) fn yaw(world: &Sandbox) -> Option<f32> {
    let WorldSource::Region(r) = world.worldgen() else {
        return None;
    };
    let v = sightline(r, world.player())?;
    Some((-(v.dx as f32)).atan2(-(v.dz as f32)).to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interior_cliffs_disqualify_otherwise_level_approaches() {
        let p = Point::new(-30, -40);
        assert!(on_foot(p, |at| at.x * 25 - at.y * 14));
        for axis in [0, 1] {
            assert!(!on_foot(p, |at| if [at.x - p.x, at.y - p.y][axis] == -3 {
                1000
            } else {
                0
            }));
        }
    }

    #[test]
    fn a_margin_faces_woodland_across_grass_and_avoids_steep_drops() {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let toward = |p: Point| p.x * dx + p.y * dz;
            let field = |p| {
                if toward(p) >= 48 {
                    Ground::Trees
                } else {
                    Ground::Meadow
                }
            };
            let p = Point::new(0, 0);
            let v = look(p, field, |_| 0).expect("a meadow facing a whole stand");
            assert_eq!((v.dx, v.dz), (dx * 16, dz * 16));
            assert!(look(p, field, |q| if toward(q) > 0 { -3000 } else { 0 }).is_none());
            assert!(look(p, |_| Ground::Trees, |_| 0).is_none());
            assert!(look(p, |_| Ground::Meadow, |_| 0).is_none());
        }
    }
}
