//! Aggregate the civic catalogue by seed and meeting access, without site coordinates.
//! Canonicalize building cells under XY translation, rotation, and reflection.
//! Physical partitions distinguish walls, doors, and walkable room cells.
//! Typed partitions also retain room labels. Both ignore furnishings and grounds.
//! The `all_seeds` scope pools sites from each distinct seed once.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

use worldgen::{CivicSite, CivicTile, Point, PropRole, RoomKind, regional::RegionalWorld};

const WALL: u8 = 0;
const DOOR: u8 = 1;
const ROOM: u8 = 2;

#[derive(Default)]
struct Geometry {
    footprint: Vec<Point>,
    partition: Vec<(Point, u8)>,
    typed_partition: Vec<(Point, u8)>,
}

#[derive(Default)]
struct Areas {
    after_hours: bool,
    footprint: usize,
    indoor: usize,
    reading: usize,
    meeting: usize,
    reading_shelves: usize,
    meeting_chairs: usize,
    lawn: usize,
    planting: usize,
    path: usize,
    geometry: Geometry,
}

fn measure(site: CivicSite) -> Areas {
    let mut areas = Areas {
        after_hours: site.meeting_entrance.is_some(),
        ..Areas::default()
    };
    let mut cells = Vec::new();
    for (point, role) in site.tiles() {
        match role {
            CivicTile::Lawn => areas.lawn += 1,
            CivicTile::Planting => areas.planting += 1,
            CivicTile::Path => areas.path += 1,
            CivicTile::Room(room) => {
                areas.indoor += 1;
                areas.reading += usize::from(room == RoomKind::Reading);
                areas.meeting += usize::from(room == RoomKind::Meeting);
                cells.push((point, ROOM + room as u8));
            }
            CivicTile::Door => cells.push((point, DOOR)),
            CivicTile::Wall => cells.push((point, WALL)),
        }
    }
    areas.footprint = cells.len();
    areas.geometry = canonical_geometry(&cells);
    for prop in site.plan().props {
        match (site.tile(prop.point), prop.role) {
            (Some(CivicTile::Room(RoomKind::Reading)), PropRole::Shelf) => {
                areas.reading_shelves += 1
            }
            (Some(CivicTile::Room(RoomKind::Meeting)), PropRole::Chair) => {
                areas.meeting_chairs += 1
            }
            _ => (),
        }
    }
    areas
}

fn canonical_geometry(cells: &[(Point, u8)]) -> Geometry {
    let mut footprint = None;
    let mut partition = None;
    let mut typed_partition = None;
    for orientation in 0..8 {
        let mut transformed: Vec<_> = cells
            .iter()
            .map(|&(point, role)| {
                let (x, y) = if orientation & 1 == 0 {
                    (point.x, point.y)
                } else {
                    (point.y, point.x)
                };
                let x = if orientation & 2 == 0 { x } else { -x };
                let y = if orientation & 4 == 0 { y } else { -y };
                (Point::new(x, y), role)
            })
            .collect();
        let min_x = transformed
            .iter()
            .map(|(point, _)| point.x)
            .min()
            .unwrap_or_default();
        let min_y = transformed
            .iter()
            .map(|(point, _)| point.y)
            .min()
            .unwrap_or_default();
        for (point, _) in &mut transformed {
            point.x -= min_x;
            point.y -= min_y;
        }
        transformed.sort_unstable();
        keep_least(
            &mut footprint,
            transformed.iter().map(|&(point, _)| point).collect(),
        );
        keep_least(
            &mut partition,
            transformed
                .iter()
                .map(|&(point, role)| (point, role.min(ROOM)))
                .collect(),
        );
        keep_least(&mut typed_partition, transformed);
    }
    Geometry {
        footprint: footprint.unwrap_or_default(),
        partition: partition.unwrap_or_default(),
        typed_partition: typed_partition.unwrap_or_default(),
    }
}

fn keep_least<T: Ord>(best: &mut Option<T>, candidate: T) {
    if best.as_ref().is_none_or(|current| candidate < *current) {
        *best = Some(candidate);
    }
}

fn frequencies<T: Ord>(keys: impl IntoIterator<Item = T>) -> [String; 2] {
    let mut groups = BTreeMap::<_, usize>::new();
    for key in keys {
        *groups.entry(key).or_default() += 1;
    }
    [
        groups.len().to_string(),
        groups
            .values()
            .copied()
            .max()
            .unwrap_or_default()
            .to_string(),
    ]
}

fn quantiles(
    sites: &[&Areas],
    measure: impl Fn(&Areas) -> usize,
    percentiles: &[usize],
) -> Vec<String> {
    let mut sorted: Vec<_> = sites.iter().map(|site| measure(site)).collect();
    sorted.sort_unstable();
    percentiles
        .iter()
        .map(|percentile| {
            if sorted.is_empty() {
                String::new()
            } else {
                sorted[(sorted.len() - 1) * percentile / 100].to_string()
            }
        })
        .collect()
}

fn write_group(seed: Option<u64>, name: &str, sites: &[&Areas]) {
    let sum = |measure: fn(&Areas) -> usize| sites.iter().map(|site| measure(site)).sum::<usize>();
    let footprint = sum(|site| site.footprint);
    let lawn = sum(|site| site.lawn);
    let planting = sum(|site| site.planting);
    let path = sum(|site| site.path);
    let mut fields = vec![
        seed.map(|seed| seed.to_string()).unwrap_or_default(),
        name.to_owned(),
        sites.len().to_string(),
        (footprint + lawn + planting + path).to_string(),
        footprint.to_string(),
        lawn.to_string(),
        planting.to_string(),
        path.to_string(),
    ];
    fields.extend(quantiles(sites, |site| site.footprint, &[0, 100]));
    fields.extend(quantiles(sites, |site| site.indoor, &[0, 100]));
    fields.extend(quantiles(sites, |site| site.reading, &[10, 50, 90]));
    fields.extend(quantiles(sites, |site| site.meeting, &[10, 50, 90]));
    fields.extend(frequencies(
        sites.iter().map(|site| &site.geometry.footprint),
    ));
    fields.extend(frequencies(
        sites.iter().map(|site| &site.geometry.partition),
    ));
    fields.extend(frequencies(
        sites.iter().map(|site| &site.geometry.typed_partition),
    ));
    let scope = if seed.is_some() { "seed" } else { "all_seeds" };
    fields.push(scope.to_string());
    fields.extend(quantiles(sites, |site| site.reading_shelves, &[0, 50, 100]));
    fields.extend(quantiles(sites, |site| site.meeting_chairs, &[0, 50, 100]));
    println!("{}", fields.join(","));
}

fn write_groups(seed: Option<u64>, areas: &[Areas]) {
    for (name, access) in [
        ("all", None),
        ("integrated", Some(false)),
        ("after_hours", Some(true)),
    ] {
        let sites: Vec<_> = areas
            .iter()
            .filter(|site| access.is_none_or(|after_hours| after_hours == site.after_hours))
            .collect();
        write_group(seed, name, &sites);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = std::env::args()
        .skip(1)
        .map(|argument| argument.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    if seeds.is_empty() {
        seeds.extend([42, 731, 20261117]);
    }
    let mut seen = BTreeSet::new();
    seeds.retain(|&seed| seen.insert(seed));
    println!(concat!(
        "seed,meeting_access,sites,total_site_m2,total_footprint_m2,lawn_m2,planting_m2,path_m2,",
        "footprint_min_m2,footprint_max_m2,indoor_min_m2,indoor_max_m2,",
        "reading_p10_m2,reading_p50_m2,reading_p90_m2,meeting_p10_m2,meeting_p50_m2,meeting_p90_m2,",
        "distinct_footprints,largest_footprint_group,distinct_physical_partitions,largest_physical_partition_group,",
        "distinct_typed_partitions,largest_typed_partition_group,scope,",
        "reading_shelves_min,reading_shelves_p50,reading_shelves_max,",
        "meeting_chairs_min,meeting_chairs_p50,meeting_chairs_max"
    ));
    let mut pooled = Vec::new();
    for seed in seeds {
        let world =
            RegionalWorld::new(seed).ok_or_else(|| format!("generation failed for seed {seed}"))?;
        let areas: Vec<_> = world.civic_sites().iter().copied().map(measure).collect();
        write_groups(Some(seed), &areas);
        pooled.extend(areas);
    }
    write_groups(None, &pooled);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_keys_remove_orientation_and_keep_different_partition_levels() {
        let mut cells = [
            (Point::new(0, 0), WALL),
            (Point::new(0, 1), DOOR),
            (Point::new(1, 0), ROOM + RoomKind::Reading as u8),
            (Point::new(2, 0), ROOM + RoomKind::Meeting as u8),
        ];
        let original = canonical_geometry(&cells);
        for transform in [
            (|p: Point| Point::new(67 - p.y, -27 + p.x)) as fn(Point) -> Point,
            |p| Point::new(-914 - p.x, 505 + p.y),
        ] {
            let moved = canonical_geometry(&cells.map(|(point, role)| (transform(point), role)));
            assert_eq!(original.footprint, moved.footprint);
            assert_eq!(original.partition, moved.partition);
            assert_eq!(original.typed_partition, moved.typed_partition);
        }

        cells[3].1 = ROOM + RoomKind::Reading as u8;
        let relabeled = canonical_geometry(&cells);
        assert_eq!(original.partition, relabeled.partition);
        assert_ne!(original.typed_partition, relabeled.typed_partition);
        cells[1].1 = WALL;
        let closed_door = canonical_geometry(&cells);
        assert_eq!(original.footprint, closed_door.footprint);
        assert_ne!(original.partition, closed_door.partition);
    }
}
