//! Census of v22 occupied faces bounded by new public street tiles.
//! Run `cargo run --offline --locked --release -p worldgen --example urban_block_statistics`.
//! Append seeds to evaluate specific regions. Use `--version 23` for the dense
//! frontage pilot and the optional coverage-band and per-level rows.
//!
//! Measure bounded components of the complement of each district's new road
//! surface on the one-metre grid. The net face retains sidewalks and excludes
//! street asphalt. The named inside-sidewalk block remains a separate measure.
//! New street length counts unique one-metre centerline cells. Routes in the
//! existing public network can overlap between accesses and between districts.
//! The 23 coverage-band rows put the band in the face column. Their level
//! suffix names the entrance level at the destination. Donors are ground-level
//! homes. Their removed footprint is attributed to the corresponding new unit.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    env,
    error::Error,
    io::{self, Write},
};

use worldgen::{
    Point, Terrain,
    region::SettlementKind,
    regional::{
        RegionalWorld, TRACT_REGION_GENERATOR_VERSION, TractParcelKind, TractTile,
        URBAN_DENSITY_REGION_GENERATOR_VERSION, URBAN_LINK_REGION_GENERATOR_VERSION, UrbanBlock,
        UrbanDistrict, UrbanRejection,
    },
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20_261_117];
const TIERS: [SettlementKind; 4] = [
    SettlementKind::Village,
    SettlementKind::Town,
    SettlementKind::Regional,
    SettlementKind::Metro,
];

fn neighbours(point: Point) -> [Point; 4] {
    [(-1, 0), (0, -1), (1, 0), (0, 1)].map(|(x, y)| Point::new(point.x + x, point.y + y))
}

fn closed_faces(site: &UrbanDistrict, roads: &HashSet<Point>) -> Vec<HashSet<Point>> {
    let min = Point::new(site.min.x - 1, site.min.y - 1);
    let end = Point::new(site.max.x, site.max.y);
    let points = (min.y..=end.y).flat_map(|y| (min.x..=end.x).map(move |x| Point::new(x, y)));
    let mut available: HashSet<_> = points
        .clone()
        .filter(|point| !roads.contains(point))
        .collect();
    let mut faces = Vec::new();
    let mut pending = Vec::new();
    for point in points {
        if !available.remove(&point) {
            continue;
        }
        pending.push(point);
        let mut face = HashSet::new();
        let mut outside = false;
        while let Some(point) = pending.pop() {
            face.insert(point);
            outside |= point.x == min.x || point.x == end.x || point.y == min.y || point.y == end.y;
            pending.extend(
                neighbours(point)
                    .into_iter()
                    .filter(|p| available.remove(p)),
            );
        }
        if !outside {
            faces.push(face);
        }
    }
    faces
}

struct Face {
    area: usize,
    inset: usize,
    perimeter: usize,
    footprint: usize,
    buildings: usize,
    homes: usize,
    services: usize,
    commons: usize,
    units: usize,
    labeled_grade: usize,
    labeled_upper: usize,
    buildings_with_upper: usize,
    sidewalk: usize,
    levels: BTreeMap<i8, HousingLevel>,
}

#[derive(Clone, Copy, Default)]
struct HousingLevel {
    units: usize,
    donors: usize,
    extra_donors: usize,
    donor_footprint: usize,
    extra_donor_footprint: usize,
    private_area: usize,
}

impl HousingLevel {
    fn add(&mut self, other: Self) {
        self.units += other.units;
        self.donors += other.donors;
        self.extra_donors += other.extra_donors;
        self.donor_footprint += other.donor_footprint;
        self.extra_donor_footprint += other.extra_donor_footprint;
        self.private_area += other.private_area;
    }

    fn write(self, out: &mut impl Write, prefix: &str, level: i8) -> io::Result<()> {
        for (measure, unit, amount) in [
            ("units", "count", self.units),
            ("donors", "count", self.donors),
            ("new_donors", "count", self.extra_donors),
            ("retired_donor_footprint", "m2", self.donor_footprint),
            (
                "newly_retired_donor_footprint",
                "m2",
                self.extra_donor_footprint,
            ),
            ("private_room_area", "m2", self.private_area),
        ] {
            metric(
                out,
                prefix,
                &format!("{measure}_entry_level_{level}"),
                unit,
                amount,
            )?;
        }
        Ok(())
    }
}

type VerifiedDonors = BTreeMap<(Point, StoreyPosition), (usize, bool)>;

impl Face {
    fn compactness(&self) -> f64 {
        4.0 * std::f64::consts::PI * self.area as f64 / (self.perimeter as f64).powi(2)
    }

    fn coverage(&self) -> f64 {
        self.footprint as f64 * 100.0 / self.area as f64
    }
}

fn face_inventory(
    world: &RegionalWorld,
    site: &UrbanDistrict,
    block: UrbanBlock,
    cells: &HashSet<Point>,
    verified_donors: &mut VerifiedDonors,
) -> Face {
    let inset = (block.min.y..block.max.y)
        .flat_map(|y| (block.min.x..block.max.x).map(move |x| Point::new(x, y)))
        .inspect(|point| assert!(cells.contains(point)))
        .count();
    let mut face = Face {
        area: cells.len(),
        inset,
        perimeter: cells
            .iter()
            .map(|&point| {
                neighbours(point)
                    .into_iter()
                    .filter(|p| !cells.contains(p))
                    .count()
            })
            .sum(),
        footprint: 0,
        buildings: 0,
        homes: 0,
        services: 0,
        commons: 0,
        units: 0,
        labeled_grade: 0,
        labeled_upper: 0,
        buildings_with_upper: 0,
        sidewalk: cells
            .iter()
            .filter(|&&p| site.tile(p) == Some(TractTile::Sidewalk))
            .count(),
        levels: BTreeMap::new(),
    };
    let mut footprint = HashSet::new();
    for parcel in site
        .parcels
        .iter()
        .filter(|parcel| cells.contains(&parcel.id))
    {
        match parcel.kind {
            TractParcelKind::Home => face.homes += 1,
            TractParcelKind::Service => face.services += 1,
            TractParcelKind::Commons => face.commons += 1,
        }
        let Some(plan) = parcel.plan() else {
            assert_eq!(parcel.kind, TractParcelKind::Commons);
            continue;
        };
        assert!(plan.tiles.iter().all(|&p| {
            cells.contains(&p)
                && footprint.insert(p)
                && world.tile(p).terrain == Terrain::Floor
                && world.building_id_at(p) == Some(plan.id)
        }));
        face.buildings += 1;
        face.units += plan.dwellings.len();
        let floors = plan_building(&plan);
        for unit in &plan.dwellings {
            let (donor_footprint, newly_retired) = verified_donors
                .remove(&(plan.id, unit.entrance))
                .expect("one verified donor per independent destination entrance");
            let floor = floors
                .floor(unit.entrance.level)
                .expect("private entrance floor");
            assert_eq!(floor.cell(unit.entrance.point), Some(FloorCellKind::Door));
            assert!(!unit.cells.is_empty());
            let level = face.levels.entry(unit.entrance.level).or_default();
            level.add(HousingLevel {
                units: 1,
                donors: 1,
                extra_donors: usize::from(newly_retired),
                donor_footprint,
                extra_donor_footprint: donor_footprint * usize::from(newly_retired),
                private_area: unit.cells.len(),
            });
        }
        let room_cells = |level| {
            floors.floor(level).map_or(0, |floor| {
                floor
                    .cells
                    .iter()
                    .filter(|cell| matches!(cell.kind, FloorCellKind::Room(_)))
                    .count()
            })
        };
        face.labeled_grade += room_cells(0);
        let upper: usize = floors
            .floors
            .iter()
            .filter(|floor| floor.level > 0)
            .map(|floor| room_cells(floor.level))
            .sum();
        face.labeled_upper += upper;
        face.buildings_with_upper += usize::from(upper > 0);
    }
    face.footprint = footprint.len();
    assert!(face.buildings > 0);
    face
}

fn metric(
    out: &mut impl Write,
    prefix: &str,
    name: &str,
    unit: &str,
    value: impl std::fmt::Display,
) -> io::Result<()> {
    writeln!(out, "{prefix},{name},{unit},{value}")
}

fn site_inventory(
    out: &mut impl Write,
    baseline: &RegionalWorld,
    previous: Option<&RegionalWorld>,
    world: &RegionalWorld,
    site: &UrbanDistrict,
    receiver: &mut HashSet<Point>,
    donors: &mut HashSet<Point>,
) -> io::Result<Vec<Face>> {
    let prefix = format!(
        "{},{},site,{:?},{},{},{},",
        world.seed(),
        world.version(),
        site.tier,
        site.settlement,
        site.id.x,
        site.id.y
    );
    let tiles: Vec<_> = site.tiles().collect();
    assert!(tiles.iter().all(|&(point, _)| receiver.insert(point)));
    let roads: HashSet<_> = tiles
        .iter()
        .filter_map(|&(p, tile)| (tile == TractTile::Street).then_some(p))
        .collect();
    assert!(roads.iter().all(|&point| {
        world.tile(point).terrain == Terrain::Road
            && !matches!(
                baseline.tile(point).terrain,
                Terrain::Road | Terrain::Bridge
            )
    }));
    let loop_path = site.street_loop();
    assert_eq!(loop_path.first(), loop_path.last());
    assert_eq!(
        loop_path.iter().collect::<HashSet<_>>().len(),
        loop_path.len() - 1
    );
    assert!(
        loop_path
            .windows(2)
            .all(|p| neighbours(p[0]).contains(&p[1]))
    );
    let centerline = site.street_centerline();
    assert_eq!(
        centerline.iter().collect::<HashSet<_>>().len(),
        centerline.len()
    );
    assert!(centerline.iter().all(|point| roads.contains(point)));
    let prior_site = previous.map(|old| {
        let prior_site = old.urban_district_at(site.id).expect("same v22 site");
        assert_eq!(prior_site.street_centerline(), centerline);
        assert_eq!(prior_site.blocks, site.blocks);
        prior_site
    });
    let closed = closed_faces(site, &roads);
    assert_eq!(closed.len(), site.blocks.len());
    assert!(
        site.parcels
            .iter()
            .all(|parcel| closed.iter().any(|face| face.contains(&parcel.id)))
    );
    for (name, unit, amount) in [
        ("recipient_tile_area", "m2", tiles.len()),
        ("street_surface", "m2", roads.len()),
        ("new_public_centerline", "m", centerline.len()),
        ("new_private_road_centerline", "m", 0),
        ("closed_loop_edge_length", "m", loop_path.len() - 1),
        ("converted_cropland", "m2", site.converted_crop_m2),
    ] {
        metric(out, &prefix, name, unit, amount)?;
    }
    assert_ne!(site.accesses[0], site.accesses[1]);
    for index in 0..2 {
        let approach = site.road_approach(index).unwrap();
        let connector = site.road_connection(index).unwrap();
        let end = site.accesses[index];
        assert_eq!(approach.last(), Some(&end));
        assert!(
            approach
                .windows(2)
                .all(|p| neighbours(p[0]).contains(&p[1]))
        );
        assert!(approach.iter().all(|&p| {
            let old = baseline.tile(p).terrain;
            matches!(old, Terrain::Road | Terrain::Bridge) && world.tile(p).terrain == old
        }));
        assert!(neighbours(end).contains(&connector[0]));
        assert!(
            connector
                .windows(2)
                .all(|p| neighbours(p[0]).contains(&p[1]))
        );
        assert!(loop_path.contains(connector.last().unwrap()));
        assert!(connector.iter().all(|p| roads.contains(p)));
        metric(
            out,
            &prefix,
            &format!("old_approach_{}", index + 1),
            "m",
            approach.len() - 1,
        )?;
        metric(
            out,
            &prefix,
            &format!("new_connection_{}", index + 1),
            "m",
            connector.len(),
        )?;
    }

    let mut donor_units = 0;
    let mut donor_area = 0;
    let mut extra_donors = 0;
    let mut ledger = VerifiedDonors::new();
    for entry in site.dwelling_relocations() {
        let id = entry.donor;
        let plan = baseline
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|plan| plan.id == id)
            .expect("v21 donor plan");
        assert_eq!(plan.dwellings.len(), 1);
        let footprint: HashSet<_> = entry.donor_tiles().collect();
        assert_eq!(footprint, plan.tiles.into_iter().collect());
        let newly_retired = previous.is_some_and(|old| old.urban_donor_at(id).is_none());
        assert!(footprint.iter().all(|&p| {
            donors.insert(p)
                && world.urban_donor_at(p) == Some(id)
                && baseline.tile(p).terrain == Terrain::Floor
                && world.tile(p).terrain == Terrain::Grass
                && world.building_id_at(p).is_none()
                && previous.is_none_or(|old| {
                    if newly_retired {
                        old.building_id_at(p) == Some(id) && old.tile(p).terrain == Terrain::Floor
                    } else {
                        old.urban_donor_at(p) == Some(id)
                    }
                })
        }));
        assert!(
            ledger
                .insert(
                    (entry.building, entry.entrance),
                    (footprint.len(), newly_retired)
                )
                .is_none()
        );
        donor_area += footprint.len();
        donor_units += 1;
        extra_donors += usize::from(newly_retired);
    }
    if let Some(prior) = prior_site {
        assert_eq!(
            donor_units - extra_donors,
            prior.dwelling_relocations().count()
        );
        assert_eq!(extra_donors > 0, site.dense_block().is_some());
    }
    let mut receiver_units = 0;
    let mut which = BTreeSet::new();
    let mut faces = Vec::with_capacity(site.blocks.len());
    for block in site.blocks {
        let index = closed
            .iter()
            .position(|cells| cells.contains(&block.min))
            .expect("enclosed block");
        assert!(which.insert(index));
        let face = face_inventory(world, site, block, &closed[index], &mut ledger);
        let prefix = format!(
            "{},{},face,{:?},{},{},{},{}",
            world.seed(),
            world.version(),
            site.tier,
            site.settlement,
            site.id.x,
            site.id.y,
            block.index
        );
        for (name, unit, amount) in [
            ("area_excluding_street", "m2", face.area),
            ("area_inside_sidewalk", "m2", face.inset),
            ("perimeter", "m", face.perimeter),
            ("sidewalk_area", "m2", face.sidewalk),
            ("building_footprint", "m2", face.footprint),
            ("residential_buildings", "count", face.homes),
            ("service_buildings", "count", face.services),
            ("commons_plots", "count", face.commons),
            ("all_buildings", "count", face.buildings),
            ("dwelling_units", "count", face.units),
            ("grade_room_area", "m2", face.labeled_grade),
            ("positive_level_room_area", "m2", face.labeled_upper),
            (
                "buildings_with_positive_level_rooms",
                "count",
                face.buildings_with_upper,
            ),
        ] {
            metric(out, &prefix, name, unit, amount)?;
        }
        metric(
            out,
            &prefix,
            "footprint_coverage",
            "percent",
            format_args!("{:.6}", face.coverage()),
        )?;
        metric(
            out,
            &prefix,
            "polsby_popper",
            "share",
            format_args!("{:.6}", face.compactness()),
        )?;
        if let Some(prior) = prior_site {
            let before = prior
                .block_coverage(block.index)
                .expect("v22 face projection");
            let after = site
                .block_coverage(block.index)
                .expect("v23 face projection");
            assert_eq!(after.face_m2, before.face_m2);
            assert_eq!(after.face_m2, face.area);
            assert_eq!(after.footprint_m2, face.footprint);
            let dense = site.dense_block() == Some(block.index);
            assert_eq!(dense, after.footprint_m2 > before.footprint_m2);
            metric(
                out,
                &prefix,
                "v22_building_footprint",
                "m2",
                before.footprint_m2,
            )?;
            metric(
                out,
                &prefix,
                "footprint_addition",
                "m2",
                after.footprint_m2 - before.footprint_m2,
            )?;
            metric(
                out,
                &prefix,
                "dense_frontage_added",
                "count",
                usize::from(dense),
            )?;
            for (&level, count) in &face.levels {
                count.write(out, &prefix, level)?;
            }
        }
        receiver_units += face.units;
        faces.push(face);
    }
    assert_eq!(receiver_units, donor_units);
    assert!(ledger.is_empty());
    metric(out, &prefix, "donor_dwelling_units", "count", donor_units)?;
    metric(out, &prefix, "donor_footprint", "m2", donor_area)?;
    if previous.is_some() {
        metric(
            out,
            &prefix,
            "new_donor_dwelling_units",
            "count",
            extra_donors,
        )?;
    }
    Ok(faces)
}

fn quantile(values: &[f64], p: u8) -> f64 {
    let rank = (values.len() - 1) as f64 * f64::from(p) / 100.0;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    values[lower] + (values[upper] - values[lower]) * rank.fract()
}

fn coverage_bands(out: &mut impl Write, seed: u64, version: u32, faces: &[Face]) -> io::Result<()> {
    let mut bands: [Vec<&Face>; 3] = std::array::from_fn(|_| Vec::new());
    for face in faces {
        let index = if 100 * face.footprint < 10 * face.area {
            0
        } else if 100 * face.footprint < 25 * face.area {
            1
        } else {
            2
        };
        bands[index].push(face);
    }
    for (label, group) in ["below_10", "10_to_under_25", "at_least_25"]
        .into_iter()
        .zip(bands)
        .chain([("all_faces", faces.iter().collect())])
    {
        let prefix = format!("{seed},{version},coverage_band,all,,,,{label}");
        let mut levels = BTreeMap::<i8, HousingLevel>::new();
        let mut totals = HousingLevel::default();
        for face in &group {
            for (&level, &counts) in &face.levels {
                totals.add(counts);
                levels.entry(level).or_default().add(counts);
            }
        }
        for (name, unit, value) in [
            ("faces", "count", group.len()),
            ("dwelling_units", "count", totals.units),
            ("donor_dwelling_units", "count", totals.donors),
            ("new_donor_dwelling_units", "count", totals.extra_donors),
            ("retired_donor_footprint", "m2", totals.donor_footprint),
            (
                "newly_retired_donor_footprint",
                "m2",
                totals.extra_donor_footprint,
            ),
            ("face_area", "m2", group.iter().map(|face| face.area).sum()),
            (
                "building_footprint",
                "m2",
                group.iter().map(|face| face.footprint).sum(),
            ),
            (
                "residential_buildings",
                "count",
                group.iter().map(|face| face.homes).sum(),
            ),
            (
                "service_buildings",
                "count",
                group.iter().map(|face| face.services).sum(),
            ),
            (
                "grade_room_area",
                "m2",
                group.iter().map(|face| face.labeled_grade).sum(),
            ),
            (
                "positive_level_room_area",
                "m2",
                group.iter().map(|face| face.labeled_upper).sum(),
            ),
        ] {
            metric(out, &prefix, name, unit, value)?;
        }
        for (level, counts) in levels {
            counts.write(out, &prefix, level)?;
        }
        if group.is_empty() {
            continue;
        }
        for (name, unit, mut values) in [
            (
                "face_area",
                "m2",
                group
                    .iter()
                    .map(|face| face.area as f64)
                    .collect::<Vec<_>>(),
            ),
            (
                "footprint_coverage",
                "percent",
                group.iter().map(|face| face.coverage()).collect(),
            ),
            (
                "buildings_per_face",
                "count",
                group.iter().map(|face| face.buildings as f64).collect(),
            ),
            (
                "dwelling_units_per_face",
                "count",
                group.iter().map(|face| face.units as f64).collect(),
            ),
        ] {
            values.sort_by(f64::total_cmp);
            for p in [10, 50, 90] {
                metric(
                    out,
                    &prefix,
                    &format!("{name}_p{p}"),
                    unit,
                    format_args!("{:.6}", quantile(&values, p)),
                )?;
            }
        }
    }
    Ok(())
}

fn survey(out: &mut impl Write, seed: u64, version: u32) -> Result<(), Box<dyn Error>> {
    let baseline = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION)
        .ok_or("Missing v21 region")?;
    let previous = if version == URBAN_DENSITY_REGION_GENERATOR_VERSION {
        Some(
            RegionalWorld::with_version(seed, URBAN_LINK_REGION_GENERATOR_VERSION)
                .ok_or("Missing v22 region")?,
        )
    } else {
        None
    };
    let world = RegionalWorld::with_version(seed, version).ok_or("Missing selected region")?;
    let mut sites_per_tier = [0; TIERS.len()];
    let mut receiver = HashSet::new();
    let mut donors = HashSet::new();
    let mut faces = Vec::new();
    for site in world.urban_districts() {
        sites_per_tier[site.tier as usize] += 1;
        faces.extend(site_inventory(
            out,
            &baseline,
            previous.as_ref(),
            &world,
            site,
            &mut receiver,
            &mut donors,
        )?);
    }
    assert!(receiver.is_disjoint(&donors));
    for stats in world.urban_fit_statistics() {
        let prefix = format!("{seed},{},admission,{:?},,,,", world.version(), stats.tier);
        assert_eq!(sites_per_tier[stats.tier as usize], stats.activated);
        for (name, amount) in [
            ("eligible_settlements", stats.eligible_settlements),
            ("examined_settlements", stats.examined_settlements),
            ("candidates", stats.candidates),
            ("evaluated", stats.evaluated),
            ("ground_fitted", stats.ground_fitted),
            ("fitted", stats.fitted),
            ("activated", stats.activated),
        ] {
            metric(out, &prefix, name, "count", amount)?;
        }
        for reason in UrbanRejection::ALL {
            metric(
                out,
                &prefix,
                &format!("rejected_{reason:?}"),
                "count",
                stats.rejected(reason),
            )?;
        }
        if previous.is_some() {
            let prefix = format!("{seed},{version},density_admission,{:?},,,,", stats.tier);
            let density = stats.density;
            assert_eq!(
                density.selected,
                density.activated + density.rejected_geometry + density.rejected_donors
            );
            for (name, value) in [
                ("medium_districts", density.medium_districts),
                ("selected", density.selected),
                ("rejected_geometry", density.rejected_geometry),
                ("rejected_donors", density.rejected_donors),
                ("activated", density.activated),
            ] {
                metric(out, &prefix, name, "count", value)?;
            }
        }
    }
    if previous.is_some() {
        coverage_bands(out, seed, version, &faces)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = Vec::new();
    let mut version = URBAN_LINK_REGION_GENERATOR_VERSION;
    let mut args = env::args().skip(1);
    while let Some(value) = args.next() {
        if value == "--version" {
            version = args.next().ok_or("--version requires 22 or 23")?.parse()?;
            if ![
                URBAN_LINK_REGION_GENERATOR_VERSION,
                URBAN_DENSITY_REGION_GENERATOR_VERSION,
            ]
            .contains(&version)
            {
                return Err("--version requires 22 or 23".into());
            }
        } else {
            seeds.push(value.parse()?);
        }
    }
    let seeds = if seeds.is_empty() {
        &DEFAULT_SEEDS
    } else {
        seeds.as_slice()
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    writeln!(
        output,
        "seed,version,scope,tier,settlement,site_x,site_y,face,metric,unit,value"
    )?;
    for &seed in seeds {
        survey(&mut output, seed, version)?;
        output.flush()?;
    }
    Ok(())
}
