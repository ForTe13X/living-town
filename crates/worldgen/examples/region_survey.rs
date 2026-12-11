//! Exports a full-region raster survey and vector overlays for the atlas renderer.

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    io::{self, Write},
    time::Instant,
};
use worldgen::{
    Point, Terrain,
    region::{
        LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, RoadClass,
        SettlementKind,
    },
    regional::RegionalWorld,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let usage = "usage: region_survey SEED STEP_METRES [--projected | --climate]";
    let seed = args.next().ok_or(usage)?.parse()?;
    let step: i32 = args.next().ok_or(usage)?.parse()?;
    let flag = args.next();
    let mode = flag.as_deref();
    if !matches!(mode, None | Some("--projected" | "--climate")) || args.next().is_some() {
        return Err(usage.into());
    }
    if !(250..=3000).contains(&step)
        || step % 2 != 0
        || REGION_WIDTH % step != 0
        || REGION_HEIGHT % step != 0
    {
        return Err(
            "STEP_METRES must be an even divisor of both bounds between 250 and 3000".into(),
        );
    }

    let build_start = Instant::now();
    let atlas = RegionAtlas::with_connected_lakes(seed);
    if mode == Some("--climate") {
        return write_climate(&atlas, step);
    }
    let build_micros = build_start.elapsed().as_micros();
    let survey_start = Instant::now();
    let columns = REGION_WIDTH / step;
    let rows = REGION_HEIGHT / step;
    let mut cover = Vec::with_capacity((columns * rows) as usize);
    let mut low = u16::MAX;
    let mut high = 0;
    for row in 0..rows {
        let y = REGION_MIN_Y + row * step + step / 2;
        for column in 0..columns {
            let x = REGION_MIN_X + column * step + step / 2;
            let point = atlas
                .sample(Point::new(x, y))
                .expect("sample cell centers lie inside the surveyed region");
            low = low.min(point.elevation_m);
            high = high.max(point.elevation_m);
            cover.push(cover_digit(point.land_use));
        }
    }
    let survey_micros = survey_start.elapsed().as_micros();
    let county_start = Instant::now();
    let county = atlas.county_road_summary();
    let county_micros = county_start.elapsed().as_micros();

    let mut out = io::BufWriter::new(io::stdout().lock());
    // Tab-delimited records. The cover digits use the same order as the Python legend.
    writeln!(
        out,
        "atlas\t{seed}\t{REGION_MIN_X}\t{REGION_MIN_Y}\t{REGION_WIDTH}\t{REGION_HEIGHT}\t{step}\t{low}\t{high}\t{build_micros}\t{survey_micros}"
    )?;
    for row in cover.chunks_exact(columns as usize) {
        writeln!(out, "cover\t{}", str::from_utf8(row)?)?;
    }
    writeln!(
        out,
        "county\t{}\t{}\t{county_micros}",
        county.segments, county.centerline_metres
    )?;
    for lake in atlas.lakes() {
        writeln!(
            out,
            "lake\t{}\t{}\t{}",
            lake.id,
            lake.area_square_metres(),
            lake.surface_elevation_m
        )?;
    }
    for place in atlas.settlements() {
        let tier = match place.kind {
            SettlementKind::Village => "village",
            SettlementKind::Town => "town",
            SettlementKind::Regional => "regional",
            SettlementKind::Metro => "metro",
        };
        writeln!(
            out,
            "site\t{}\t{tier}\t{}\t{}\t{}",
            place.id, place.center.x, place.center.y, place.radius
        )?;
    }
    for river in atlas.rivers() {
        writeln!(
            out,
            "river\t{}\t{}\t{}\t{}\t{}",
            river.from.x, river.from.y, river.to.x, river.to.y, river.width_m
        )?;
    }
    for road in atlas.roads() {
        let class = match road.class {
            RoadClass::Local => "local",
            RoadClass::Collector => "collector",
            RoadClass::Highway => "highway",
        };
        write!(out, "road\t{class}\t{}\t{}", road.from, road.to)?;
        for point in &road.points {
            write!(out, "\t{},{}", point.x, point.y)?;
        }
        writeln!(out)?;
    }
    if mode == Some("--projected") {
        let world = RegionalWorld::new(seed).ok_or("could not materialize the region")?;
        let start = Instant::now();
        let surfaces = sample_surfaces(&world, step);
        writeln!(
            out,
            "projection\t{}\t{}",
            world.version(),
            start.elapsed().as_micros()
        )?;
        for (surface, count) in surfaces {
            writeln!(out, "surface\t{surface}\t{count}")?;
        }
    }
    out.flush()?;
    Ok(())
}

fn write_climate(atlas: &RegionAtlas, step: i32) -> Result<(), Box<dyn Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "seed\tx_m\ty_m\ttemperature\tmoisture\tregime")?;
    for row in 0..REGION_HEIGHT / step {
        let y = REGION_MIN_Y + row * step + step / 2;
        for column in 0..REGION_WIDTH / step {
            let x = REGION_MIN_X + column * step + step / 2;
            let sample = atlas
                .climate_at(Point::new(x, y))
                .expect("climate cell centers lie inside the surveyed region");
            writeln!(
                out,
                "{}\t{x}\t{y}\t{}\t{}\t{:?}",
                atlas.seed(),
                sample.temperature,
                sample.moisture,
                sample.regime,
            )?;
        }
    }
    out.flush()?;
    Ok(())
}

fn sample_surfaces(world: &RegionalWorld, step: i32) -> BTreeMap<&'static str, u64> {
    let mut counts = BTreeMap::new();
    let columns = REGION_WIDTH / step;
    for row in 0..REGION_HEIGHT / step {
        for column in 0..columns {
            // A seeded offset in each equal-area cell avoids repeatedly hitting
            // the same part of the ordered street and county grids.
            let index = u64::from((row * columns + column) as u32);
            let draw = index
                .wrapping_add(world.seed())
                .wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            let draw = draw ^ (draw >> 31);
            let x = REGION_MIN_X + column * step + ((draw as u32) % step as u32) as i32;
            let y = REGION_MIN_Y + row * step + (((draw >> 32) as u32) % step as u32) as i32;
            let name = match world.tile(Point::new(x, y)).terrain {
                Terrain::Water => "water",
                Terrain::Sand => "sand",
                Terrain::Grass => "grass",
                Terrain::Forest => "forest",
                Terrain::Rock => "rock",
                Terrain::Road => "road",
                Terrain::Floor => "building_footprint",
                Terrain::Pavement => "pavement",
                Terrain::Field => "field",
                Terrain::Bridge => "bridge",
            };
            *counts.entry(name).or_insert(0) += 1;
        }
    }
    counts
}

fn cover_digit(land_use: LandUse) -> u8 {
    b'0' + match land_use {
        LandUse::Cropland => 0,
        LandUse::Pasture => 1,
        LandUse::Woodland => 2,
        LandUse::Wetland => 3,
        LandUse::Water => 4,
        LandUse::Urban => 5,
        LandUse::Suburban => 6,
        LandUse::Town => 7,
        LandUse::Village => 8,
    }
}
