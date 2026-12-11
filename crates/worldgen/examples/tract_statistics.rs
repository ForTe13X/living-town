//! Exact census of v21 settlement tracts, with verification against v20.
//! Run `cargo run --offline --locked --release -p worldgen --example tract_statistics`.
//! Append seeds to select regions. Source inventories and admitted geometry are
//! reported per settlement tier. Candidate denominators are from the generator's
//! recorded search, which can stop before every nominated candidate is evaluated.
//!
//! Public street length counts distinct new one-metre centerline cells. Existing
//! approach steps are reported per site because routes can overlap. Private
//! foot paths are measured as area and there are no private road centerlines.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
};

use worldgen::{
    BuildingKind, Point, Terrain,
    region::SettlementKind,
    regional::{
        ESTATE_REGION_GENERATOR_VERSION, RegionalWorld, SettlementTract,
        TRACT_REGION_GENERATOR_VERSION, TractParcelKind, TractRejection, TractTile,
    },
};

const SEEDS: [u64; 3] = [42, 731, 20_261_117];
const TIERS: [SettlementKind; 4] = [
    SettlementKind::Village,
    SettlementKind::Town,
    SettlementKind::Regional,
    SettlementKind::Metro,
];

const METRICS: [(&str, &str); 28] = [
    ("tracts", "count"),
    ("blocks", "count"),
    ("parcels", "count"),
    ("home_parcels", "count"),
    ("service_parcels", "count"),
    ("commons_parcels", "count"),
    ("receiver_buildings", "count"),
    ("receiver_dwelling_units", "count"),
    ("receiver_floor", "m2"),
    ("receiver_mask", "m2"),
    ("donor_buildings", "count"),
    ("donor_dwelling_units", "count"),
    ("donor_floor", "m2"),
    ("new_public_centerline", "m"),
    ("new_private_road_centerline", "m"),
    ("existing_approach_site_steps", "m"),
    ("public_street_area", "m2"),
    ("new_public_street_area", "m2"),
    ("sidewalk_area", "m2"),
    ("path_area", "m2"),
    ("lawn_area", "m2"),
    ("meadow_area", "m2"),
    ("planting_area", "m2"),
    ("block_area", "m2"),
    ("minimum_public_street_length", "m"),
    ("maximum_public_street_length", "m"),
    ("maximum_envelope_east_west", "m"),
    ("maximum_envelope_north_south", "m"),
];

#[derive(Default)]
struct Counts {
    tracts: usize,
    blocks: usize,
    parcels: [usize; 3],
    receiver_buildings: usize,
    receiver_units: usize,
    receiver_floor: usize,
    receiver_mask: usize,
    donors: usize,
    donor_units: usize,
    donor_floor: usize,
    public_m: usize,
    approach_m: usize,
    street_area: usize,
    new_street_area: usize,
    sidewalk_area: usize,
    path_area: usize,
    lawn_area: usize,
    meadow_area: usize,
    planting_area: usize,
    block_area: usize,
    street_min_m: Option<usize>,
    street_max_m: usize,
    envelope_max: [usize; 2],
}

impl Counts {
    fn add(&mut self, site: &Self) {
        self.tracts += site.tracts;
        self.blocks += site.blocks;
        for (count, site_count) in self.parcels.iter_mut().zip(site.parcels) {
            *count += site_count;
        }
        self.receiver_buildings += site.receiver_buildings;
        self.receiver_units += site.receiver_units;
        self.receiver_floor += site.receiver_floor;
        self.receiver_mask += site.receiver_mask;
        self.donors += site.donors;
        self.donor_units += site.donor_units;
        self.donor_floor += site.donor_floor;
        self.public_m += site.public_m;
        self.approach_m += site.approach_m;
        self.street_area += site.street_area;
        self.new_street_area += site.new_street_area;
        self.sidewalk_area += site.sidewalk_area;
        self.path_area += site.path_area;
        self.lawn_area += site.lawn_area;
        self.meadow_area += site.meadow_area;
        self.planting_area += site.planting_area;
        self.block_area += site.block_area;
        if let Some(length) = site.street_min_m {
            self.street_min_m = Some(self.street_min_m.map_or(length, |prior| prior.min(length)));
        }
        self.street_max_m = self.street_max_m.max(site.street_max_m);
        for (largest, site_size) in self.envelope_max.iter_mut().zip(site.envelope_max) {
            *largest = (*largest).max(site_size);
        }
    }

    fn write(&self, out: &mut impl Write, prefix: &str) -> io::Result<()> {
        let [homes, services, commons] = self.parcels;
        let values = [
            self.tracts,
            self.blocks,
            homes + services + commons,
            homes,
            services,
            commons,
            self.receiver_buildings,
            self.receiver_units,
            self.receiver_floor,
            self.receiver_mask,
            self.donors,
            self.donor_units,
            self.donor_floor,
            self.public_m,
            0,
            self.approach_m,
            self.street_area,
            self.new_street_area,
            self.sidewalk_area,
            self.path_area,
            self.lawn_area,
            self.meadow_area,
            self.planting_area,
            self.block_area,
            self.street_min_m.unwrap_or_default(),
            self.street_max_m,
            self.envelope_max[0],
            self.envelope_max[1],
        ];
        for ((metric, unit), value) in METRICS.into_iter().zip(values) {
            writeln!(out, "{prefix},{metric},{unit},{value}")?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Ids {
    donor: BTreeSet<Point>,
    recipient: BTreeSet<Point>,
    receiver_cells: BTreeSet<Point>,
    donor_cells: BTreeSet<Point>,
}

fn inspect(
    baseline: &RegionalWorld,
    current: &RegionalWorld,
    site: &SettlementTract,
    ids: &mut Ids,
) -> Result<Counts, Box<dyn Error>> {
    let mut stats = Counts {
        tracts: 1,
        blocks: site.blocks.len(),
        block_area: site
            .blocks
            .iter()
            .map(|block| ((block.max.x - block.min.x) * (block.max.y - block.min.y)) as usize)
            .sum(),
        envelope_max: [
            (site.max.x - site.min.x) as usize,
            (site.max.y - site.min.y) as usize,
        ],
        ..Counts::default()
    };
    for (point, tile) in site.tiles() {
        assert!(ids.receiver_cells.insert(point) && !ids.donor_cells.contains(&point));
        stats.receiver_mask += 1;
        match tile {
            TractTile::Street => {
                assert_eq!(current.tile(point).terrain, Terrain::Road);
                stats.street_area += 1;
                stats.new_street_area += usize::from(!matches!(
                    baseline.tile(point).terrain,
                    Terrain::Road | Terrain::Bridge
                ));
            }
            TractTile::Sidewalk => stats.sidewalk_area += 1,
            TractTile::Path => stats.path_area += 1,
            TractTile::Lawn => stats.lawn_area += 1,
            TractTile::Meadow => stats.meadow_area += 1,
            TractTile::Planting => stats.planting_area += 1,
            TractTile::Wall
            | TractTile::Door
            | TractTile::Room(_)
            | TractTile::ParkBench { .. }
            | TractTile::PavilionPost => {}
        }
    }

    let approach = site.road_approach();
    assert_eq!(approach.last(), Some(&site.access));
    assert!(
        approach
            .windows(2)
            .all(|pair| { pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1 })
    );
    for &point in approach {
        let existing = baseline.tile(point).terrain;
        assert!(matches!(existing, Terrain::Road | Terrain::Bridge));
        assert_eq!(current.tile(point).terrain, existing);
    }
    stats.approach_m = approach.len() - 1;
    let centerline = site.street_centerline();
    let public: BTreeSet<_> = centerline.iter().copied().collect();
    assert_eq!(public.len(), centerline.len());
    assert!(public.iter().all(|&point| {
        site.tile(point) == Some(TractTile::Street)
            && !matches!(
                baseline.tile(point).terrain,
                Terrain::Road | Terrain::Bridge
            )
    }));
    stats.public_m = public.len();
    stats.street_min_m = Some(stats.public_m);
    stats.street_max_m = stats.public_m;

    for parcel in &site.parcels {
        let kind_index = match parcel.kind {
            TractParcelKind::Home => 0,
            TractParcelKind::Service => 1,
            TractParcelKind::Commons => 2,
        };
        stats.parcels[kind_index] += 1;
        let receiver = parcel.plan();
        if let Some(plan) = &receiver {
            assert!(ids.recipient.insert(plan.id));
            assert_eq!(current.building_id_at(plan.id), Some(plan.id));
            let projected = current
                .buildings_in_chunk(plan.id.chunk())
                .into_iter()
                .find(|candidate| candidate.id == plan.id);
            assert_eq!(projected.as_ref(), Some(plan));
            assert!(plan.tiles.iter().all(|&point| {
                current.building_id_at(point) == Some(plan.id)
                    && current.tile(point).terrain == Terrain::Floor
            }));
            assert_eq!(
                plan.dwellings.len(),
                usize::from(parcel.kind == TractParcelKind::Home)
            );
            if let Some(unit) = plan.dwellings.first() {
                assert_eq!(unit.entrance.point, plan.door);
                assert!(!unit.cells.is_empty());
            }
            stats.receiver_buildings += 1;
            stats.receiver_units += plan.dwellings.len();
            stats.receiver_floor += plan.tiles.len();
        }
        assert_eq!(parcel.donor.is_some(), parcel.kind == TractParcelKind::Home);
        if let Some(donor) = parcel.donor {
            assert!(ids.donor.insert(donor));
            let plan = baseline
                .buildings_in_chunk(donor.chunk())
                .into_iter()
                .find(|plan| plan.id == donor)
                .ok_or_else(|| format!("Missing v20 donor {donor:?}"))?;
            assert_eq!(plan.kind, BuildingKind::House);
            assert_eq!(plan.dwellings.len(), 1);
            assert!(!plan.dwellings[0].cells.is_empty());
            let mask: BTreeSet<_> = parcel.donor_tiles().collect();
            assert_eq!(mask, plan.tiles.into_iter().collect());
            for &point in &mask {
                assert!(ids.donor_cells.insert(point) && !ids.receiver_cells.contains(&point));
                assert_eq!(current.tract_donor_at(point), Some(donor));
                assert_eq!(baseline.tile(point).terrain, Terrain::Floor);
                assert_eq!(current.building_id_at(point), None);
                assert_eq!(current.tile(point).terrain, Terrain::Grass);
            }
            stats.donors += 1;
            stats.donor_units += plan.dwellings.len();
            stats.donor_floor += mask.len();
        }
    }
    assert_eq!(stats.receiver_units, stats.donor_units);
    assert_eq!(
        stats.receiver_mask,
        stats.receiver_floor
            + stats.street_area
            + stats.sidewalk_area
            + stats.path_area
            + stats.lawn_area
            + stats.meadow_area
            + stats.planting_area,
    );
    Ok(stats)
}

fn survey(out: &mut impl Write, seed: u64) -> Result<(), Box<dyn Error>> {
    let baseline = RegionalWorld::with_version(seed, ESTATE_REGION_GENERATOR_VERSION)
        .ok_or("Missing pre-tract region")?;
    let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION)
        .ok_or("Missing tract region")?;
    let mut tiers = BTreeMap::<SettlementKind, Counts>::new();
    let mut all = Counts::default();
    let mut ids = Ids::default();
    for site in world.settlement_tracts() {
        let stats = inspect(&baseline, &world, site, &mut ids)?;
        let prefix = format!(
            "{seed},{},site,{:?},{},{},{}",
            world.version(),
            site.tier,
            site.settlement,
            site.id.x,
            site.id.y
        );
        stats.write(out, &prefix)?;
        tiers.entry(site.tier).or_default().add(&stats);
        all.add(&stats);
    }
    for tier in TIERS {
        tiers
            .entry(tier)
            .or_default()
            .write(out, &format!("{seed},{},tier,{tier:?},,,", world.version()))?;
    }
    all.write(out, &format!("{seed},{},region,all,,,", world.version()))?;
    for fit in world.tract_fit_statistics() {
        let prefix = format!("{seed},{},admission,{:?},,,", world.version(), fit.tier);
        for (metric, value) in [
            ("candidates", fit.candidates),
            ("evaluated", fit.evaluated),
            ("ground_fitted", fit.ground_fitted),
            ("fitted", fit.fitted),
            ("activated", fit.activated),
        ] {
            writeln!(out, "{prefix},{metric},count,{value}")?;
        }
        for rejection in TractRejection::ALL {
            writeln!(
                out,
                "{prefix},rejected_{rejection:?},count,{}",
                fit.rejected(rejection)
            )?;
        }
        let rejected = TractRejection::ALL
            .into_iter()
            .map(|reason| fit.rejected(reason))
            .sum::<usize>();
        assert_eq!(fit.evaluated, fit.fitted + rejected);
        assert!(fit.candidates >= fit.evaluated && fit.evaluated >= fit.ground_fitted);
        assert!(fit.ground_fitted >= fit.fitted && fit.fitted >= fit.activated);
        assert_eq!(tiers[&fit.tier].tracts, fit.activated);
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let seeds: Vec<u64> = env::args()
        .skip(1)
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    let seeds = if seeds.is_empty() {
        &SEEDS
    } else {
        seeds.as_slice()
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    writeln!(
        output,
        "seed,version,scope,tier,settlement,tract_x,tract_y,metric,unit,value"
    )?;
    for &seed in seeds {
        survey(&mut output, seed)?;
        output.flush()?;
    }
    Ok(())
}
