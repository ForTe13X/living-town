//! Export a streamed motel parcel, occupied cells, physical edges and furniture for plotting.
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
use worldgen::{
    Point, Terrain,
    motel::MotelSpace,
    regional::{MOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::FloorEdgeKind,
};

fn table(dir: &Path, name: &str, header: &str) -> std::io::Result<BufWriter<File>> {
    let mut file = BufWriter::new(File::create(dir.join(name))?);
    writeln!(file, "{header}")?;
    Ok(file)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: motel_floor_plan OUTPUT_DIR SEED ENTRANCE_X ENTRANCE_Y".into());
    }
    let dir = Path::new(&args[0]);
    let seed = args[1].parse()?;
    let entrance = Point::new(args[2].parse()?, args[3].parse()?);
    let region = RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION)
        .ok_or("unsupported world")?;
    let building = region
        .motel_building_at(entrance)
        .filter(|b| b.site.entrance == entrance)
        .ok_or("no motel reception at this address")?;
    let site = building.site;
    let plan = building.plan();
    let floor = plan
        .resolved_storeys
        .as_ref()
        .and_then(|stack| stack.floor(0))
        .ok_or("missing motel ground floor")?;
    fs::create_dir_all(dir)?;
    let mut metadata = table(
        dir,
        "site.csv",
        "seed,entrance_x,entrance_y,inward_x,inward_y,front_bays,rear_bays,road,street_x,street_y",
    )?;
    writeln!(
        metadata,
        "{seed},{},{},{},{},{},{},{:?},{},{}",
        entrance.x,
        entrance.y,
        site.inward.x,
        site.inward.y,
        site.front_bays,
        site.rear_bays,
        building.road_class,
        building.street.x,
        building.street.y
    )?;
    let props: BTreeMap<_, _> = floor.props.iter().map(|p| (p.point, p)).collect();
    let mut cells = table(dir, "cells.csv", "x,y,use,row,bay,fixture,facing")?;
    let (a, b) = building.parcel_bounds();
    for y in a.y.min(building.street.y) - 2..b.y.max(building.street.y + 1) + 2 {
        for x in a.x.min(building.street.x) - 2..b.x.max(building.street.x + 1) + 2 {
            let p = Point::new(x, y);
            let (name, bay) = match site.space_at(seed, p) {
                Some(MotelSpace::Guest { row, index }) => ("Guest".into(), Some((row, index))),
                Some(MotelSpace::Bath { row, index }) => ("Bath".into(), Some((row, index))),
                Some(space) => (format!("{space:?}"), None),
                None => match building.paving_at(p) {
                    Some(paving) => (format!("{paving:?}"), None),
                    None if region.tile(p).terrain == Terrain::Road => ("Road".into(), None),
                    None => continue,
                },
            };
            let (row, index) = bay.map_or_else(
                || (String::new(), String::new()),
                |(r, i)| (r.to_string(), i.to_string()),
            );
            let (role, facing) = props.get(&p).map_or_else(
                || (String::new(), String::new()),
                |s| (format!("{:?}", s.role), s.facing.to_string()),
            );
            writeln!(cells, "{x},{y},{name},{row},{index},{role},{facing}")?;
        }
    }
    let mut edges = table(dir, "edges.csv", "ax,ay,bx,by,kind,anchor_x,anchor_y")?;
    for e in &floor.edges {
        let (kind, anchor) = match e.kind {
            FloorEdgeKind::Door { anchor } => ("Door", format!("{},{}", anchor.x, anchor.y)),
            FloorEdgeKind::Wall => ("Wall", ",".to_owned()),
            FloorEdgeKind::Window => ("Window", ",".to_owned()),
        };
        writeln!(
            edges,
            "{},{},{},{},{kind},{anchor}",
            e.a.x, e.a.y, e.b.x, e.b.y
        )?;
    }
    let mut guests = table(
        dir,
        "guests.csv",
        "row,bay,entrance_x,entrance_y,outside_x,outside_y,bath_x,bath_y,approach_x,approach_y,occupied_dressing,furnishing",
    )?;
    for g in site.guest_rooms(seed) {
        writeln!(
            guests,
            "{},{},{},{},{},{},{},{},{},{},{},{}",
            g.row,
            g.index,
            g.entrance.x,
            g.entrance.y,
            g.outside.x,
            g.outside.y,
            g.bath_door.x,
            g.bath_door.y,
            g.bath_approach.x,
            g.bath_approach.y,
            g.occupied_dressing,
            g.furnishing
        )?;
    }
    let mut parking = table(dir, "parking.csv", "min_x,min_y,max_x,max_y")?;
    for (a, b) in building.parking_bays() {
        writeln!(parking, "{},{},{},{}", a.x, a.y, b.x, b.y)?;
    }
    Ok(())
}
