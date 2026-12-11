//! Census of occupied v17 roadside homes and their v18 replacements at the same addresses.
//! Run `cargo run --release --locked -p worldgen --example compact_inventory`.
//! A room is an edge-connected same-function component on one level. Every count
//! includes the entire supplied seed. The ground area excludes walls, thresholds
//! and floor openings, and includes typed cells under fixtures. Shape and typed
//! partition fingerprints normalize translation, rotation and reflection. Portal
//! graphs preserve room function, signed level, street entrance, door and stair
//! links while ignoring metres, orientation, props and visual kits.

#[path = "house_diversity/geometry.rs"]
mod geometry;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    Feature, Point, RoomKind, Terrain,
    regional::{
        COMPACT_REGION_GENERATOR_VERSION, FRINGE_REGION_GENERATOR_VERSION, FringeSite,
        RegionalWorld,
    },
    storeys::{FloorCellKind, RoomNodeKind, StoreyPosition, plan_building},
};

struct Record {
    family: String,
    storeys: usize,
    ground_area: usize,
    grade_rooms: usize,
    rooms: usize,
    room_sizes: Vec<(RoomKind, usize)>,
    fixtures: usize,
    kitchen_yard_door: usize,
    footprint: usize,
    upper_area: usize,
    setback_tiles: usize,
    signatures: geometry::Signatures,
}

fn inspect(site: FringeSite, world: &RegionalWorld) -> Result<Record, String> {
    let building = site.plan();
    let floors = plan_building(&building);
    let entry = StoreyPosition {
        point: site.id,
        level: 0,
    };
    let bad = |why: &str| format!("seed {} house {:?}: {why}", world.seed(), site.id);
    let ground = floors.floor(0).ok_or_else(|| bad("missing grade level"))?;
    if building.dwellings.len() != 1
        || building.dwellings[0].entrance != entry
        || ground.cell(entry.point) != Some(FloorCellKind::Door)
    {
        return Err(bad("invalid home entrance or dwelling count"));
    }
    let reachable = floors.reachable_cells(entry, |_| true);
    let mut domestic_roles = [false; 3];
    let mut fixtures = 0;
    for floor in &floors.floors {
        let occupied: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
        fixtures += floor.props.len();
        if occupied.len() != floor.props.len() {
            return Err(bad("overlapping furnishings"));
        }
        for cell in &floor.cells {
            let pos = StoreyPosition {
                point: cell.point,
                level: floor.level,
            };
            if let FloorCellKind::Room(role) = cell.kind {
                for (seen, required) in domestic_roles.iter_mut().zip([
                    RoomKind::Rest,
                    RoomKind::Bath,
                    RoomKind::Kitchen,
                ]) {
                    *seen |= role == required;
                }
            }
            if occupied.contains(&cell.point) {
                let approach_ok = [(0, 1), (1, 0), (0, -1), (-1, 0)]
                    .into_iter()
                    .any(|(x, y)| {
                        reachable.contains(&StoreyPosition {
                            point: Point::new(cell.point.x + x, cell.point.y + y),
                            ..pos
                        })
                    });
                if !matches!(cell.kind, FloorCellKind::Room(_)) || !approach_ok {
                    return Err(bad("fixture missing typed room or cardinal approach"));
                }
                if floor.level == 0 && !world.ground_detail_blocks_at(cell.point) {
                    return Err(bad("ground furnishing lost collision"));
                }
            } else if cell.kind.walkable() && !reachable.contains(&pos) {
                return Err(bad("unreachable furnished floor cell"));
            }
            if floor.level == 0 {
                let tile = world.tile(cell.point);
                let expected = match cell.kind {
                    FloorCellKind::Wall => Some(Feature::Wall),
                    FloorCellKind::Door => Some(Feature::Door),
                    _ => None,
                };
                if tile.terrain != Terrain::Floor
                    || tile.feature != expected
                    || world.building_id_at(cell.point) != Some(site.id)
                {
                    return Err(bad("grade projection disagrees with compiled floor"));
                }
            }
        }
    }
    if domestic_roles.contains(&false) && site.compact_family().is_some() {
        return Err(bad("occupied compact home missing a domestic program"));
    }
    let graph = floors.room_topology();
    let room_nodes: Vec<_> = graph
        .nodes()
        .iter()
        .filter(|node| matches!(node.kind, RoomNodeKind::Room(_)))
        .collect();
    let signatures = geometry::signatures(&floors, &[site.id], false);
    let mut upper_area = 0;
    let mut setback_tiles = 0;
    if let Some(coverage) = geometry::UpperCoverage::of(&floors) {
        if coverage.upper_only_tiles > 0 || coverage.ground_tiles != building.tiles.len() {
            return Err(bad("upper overhang or inconsistent grade footprint"));
        }
        upper_area = coverage.upper_tiles;
        setback_tiles = coverage.omitted_beyond_stair_treads;
    }
    Ok(Record {
        family: site.compact_family().map_or_else(
            || {
                format!(
                    "{:?}",
                    building.detached_family.expect("legacy detached family")
                )
            },
            |family| format!("{family:?}"),
        ),
        storeys: floors.above_ground_floors(),
        ground_area: ground
            .cells
            .iter()
            .filter(|cell| matches!(cell.kind, FloorCellKind::Room(_)))
            .count(),
        grade_rooms: room_nodes
            .iter()
            .filter(|node| node.anchor.level == 0)
            .count(),
        rooms: room_nodes.len(),
        room_sizes: room_nodes
            .iter()
            .filter_map(|node| match node.kind {
                RoomNodeKind::Room(role) => Some((role, node.cells.len())),
                RoomNodeKind::Door => None,
            })
            .collect(),
        fixtures,
        kitchen_yard_door: usize::from(site.kitchen_yard_door().is_some()),
        footprint: building.tiles.len(),
        upper_area,
        setback_tiles,
        signatures,
    })
}

fn emit(
    out: &mut impl Write,
    seed: u64,
    version: u32,
    group: &str,
    name: &str,
    mut values: Vec<usize>,
) -> io::Result<()> {
    values.sort_unstable();
    let percentile = |percent: usize| {
        let rank = percent * (values.len() - 1);
        let lo = rank / 100;
        let hi = (lo + 1).min(values.len() - 1);
        values[lo] as f64 + (values[hi] - values[lo]) as f64 * (rank % 100) as f64 / 100.0
    };
    writeln!(
        out,
        "{seed},{version},{group},{name},{},{},{:.2},{:.2},{:.2},{}",
        values.len(),
        values.iter().sum::<usize>(),
        percentile(10),
        percentile(50),
        percentile(90),
        values.last().unwrap()
    )
}

fn report(out: &mut impl Write, seed: u64, version: u32, records: &[Record]) -> io::Result<()> {
    let mut groups = BTreeMap::<String, Vec<&Record>>::new();
    for rec in records {
        for key in [
            "all".to_string(),
            format!("{}_storey", rec.storeys),
            rec.family.clone(),
        ] {
            groups.entry(key).or_default().push(rec);
        }
    }
    type Metric = (&'static str, fn(&Record) -> usize);
    let metrics: &[Metric] = &[
        ("ground_indoor_m2", |r| r.ground_area),
        ("ground_rooms", |r| r.grade_rooms),
        ("all_rooms", |r| r.rooms),
        ("fixtures", |r| r.fixtures),
        ("exterior_kitchen_doors", |r| r.kitchen_yard_door),
        ("ground_footprint_m2", |r| r.footprint),
        ("upper_solid_tiles", |r| r.upper_area),
        ("ground_tiles_exposed_beyond_stairs", |r| r.setback_tiles),
    ];
    for (group, records) in groups {
        for &(label, measure) in metrics {
            emit(
                out,
                seed,
                version,
                &group,
                label,
                records.iter().map(|r| measure(r)).collect(),
            )?;
        }
        for (role, label) in [
            (RoomKind::Rest, "sleeping_room_m2"),
            (RoomKind::Bath, "bathroom_m2"),
            (RoomKind::Kitchen, "kitchen_m2"),
            (RoomKind::Living, "living_room_m2"),
            (RoomKind::Circulation, "circulation_component_m2"),
        ] {
            let sizes: Vec<_> = records
                .iter()
                .flat_map(|r| &r.room_sizes)
                .filter_map(|&(kind, area)| (kind == role).then_some(area))
                .collect();
            if !sizes.is_empty() {
                emit(out, seed, version, &group, label, sizes)?;
            }
        }
        let mut counts: [BTreeMap<u128, usize>; 3] = Default::default();
        for record in &records {
            let sig = &record.signatures;
            for (set, key) in counts
                .iter_mut()
                .zip([sig.occupied, sig.partition, sig.portal_graph])
            {
                *set.entry(key).or_default() += 1;
            }
        }
        for (label, frequencies) in [
            "homes_per_shell",
            "homes_per_partition",
            "homes_per_portal_graph",
        ]
        .into_iter()
        .zip(counts)
        {
            emit(
                out,
                seed,
                version,
                &group,
                label,
                frequencies.into_values().collect(),
            )?;
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = env::args()
        .skip(1)
        .map(|s| s.parse())
        .collect::<Result<BTreeSet<u64>, _>>()?;
    if seeds.is_empty() {
        seeds.extend([42, 731, 20261117]);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "seed,version,scope,metric,n,total,p10,p50,p90,max")?;
    for seed in seeds {
        let old = RegionalWorld::with_version(seed, FRINGE_REGION_GENERATOR_VERSION)
            .ok_or("missing v17")?;
        let new = RegionalWorld::with_version(seed, COMPACT_REGION_GENERATOR_VERSION)
            .ok_or("missing v18")?;
        let old_sites: BTreeMap<_, _> = old.fringe_sites().iter().map(|s| (s.id, *s)).collect();
        let new_ids: BTreeSet<_> = new.fringe_sites().iter().map(|s| s.id).collect();
        if old_sites.keys().copied().ne(new_ids.iter().copied())
            || new_ids.len() != new.fringe_sites().len()
            || old_sites.len() != old.fringe_sites().len()
        {
            return Err("fringe address sets differ or contain duplicates".into());
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        for &site in new.fringe_sites() {
            let archived = old_sites[&site.id];
            if (
                site.donor,
                site.cluster,
                site.access,
                site.min,
                site.max,
                site.forward,
                site.road,
            ) != (
                archived.donor,
                archived.cluster,
                archived.access,
                archived.min,
                archived.max,
                archived.forward,
                archived.road,
            ) || new.tile(site.access) != old.tile(site.access)
                || new.tile(site.donor) != old.tile(site.donor)
                || new.building_id_at(site.donor).is_some()
                || site.compact_family().is_none()
            {
                return Err(format!(
                    "seed {seed} site {:?} changed parcel, donor, road or program",
                    site.id
                )
                .into());
            }
            before.push(inspect(archived, &old)?);
            after.push(inspect(site, &new)?);
        }
        report(&mut out, seed, FRINGE_REGION_GENERATOR_VERSION, &before)?;
        report(&mut out, seed, COMPACT_REGION_GENERATOR_VERSION, &after)?;
        out.flush()?;
    }
    Ok(())
}
