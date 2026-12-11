//! Census fixed one-kilometre squares before and after attached housing. All totals
//! belong to the street door. A clipped row can move homes across a survey edge.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    thread,
};
use worldgen::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, Point, Terrain,
    region::SettlementKind,
    regional::{
        ATTACHED_HOMES_REGION_GENERATOR_VERSION, AttachedBay, AttachedHomes,
        HOUSING_MIX_REGION_GENERATOR_VERSION, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorPlan},
};

const SIDE: i32 = 1000;

#[derive(Clone)]
struct Window {
    name: String,
    min: Point,
}
impl Window {
    fn new(name: impl Into<String>, x: i32, y: i32) -> Self {
        Self {
            name: name.into(),
            min: Point::new(x, y),
        }
    }
    fn index(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x - self.min.x, p.y - self.min.y);
        ((0..SIDE).contains(&x) && (0..SIDE).contains(&y)).then_some((y * SIDE + x) as usize)
    }
}

fn windows(world: &RegionalWorld) -> Vec<Window> {
    let mut areas = Vec::new();
    if world.seed() == 42 {
        for y in -1..=1 {
            for x in -1..=1 {
                areas.push(Window::new(
                    format!("metro_{x}_{y}"),
                    51766 + x * SIDE,
                    -213394 + y * SIDE,
                ));
            }
        }
        areas.push(Window::new("western_metro", 50839, -212919));
        // A fixed tier/position rule independent of eligibility or local housing.
        for (name, kind) in [
            ("first_town", SettlementKind::Town),
            ("first_village", SettlementKind::Village),
        ] {
            let site = world
                .atlas()
                .settlements()
                .iter()
                .filter(|site| site.kind == kind)
                .min_by_key(|s| s.id)
                .unwrap();
            areas.push(Window::new(name, site.center.x - 500, site.center.y - 500));
        }
    } else {
        areas.push(Window::new("metro_101", 43159, -205622));
        areas.push(Window::new("regional_101", -118977, 289669));
    }
    areas
}

fn units(plan: &BuildingPlan) -> usize {
    assert!(
        plan.kind != BuildingKind::Apartment || !plan.dwellings.is_empty(),
        "unresolved apartment {:?}",
        plan.door
    );
    plan.dwellings
        .len()
        .max(usize::from(plan.kind == BuildingKind::House))
}
type Stock = BTreeMap<Point, usize>;

struct Measured {
    area: Window,
    old: Stock,
    new: Stock,
    rows: BTreeMap<(u32, Point), AttachedHomes>,
    map: Option<Vec<u8>>,
}

fn measure(old: &RegionalWorld, new: &RegionalWorld, area: &Window) -> Measured {
    let lo = area.min.chunk();
    let hi = Point::new(area.min.x + SIDE - 1, area.min.y + SIDE - 1).chunk();
    let mut map = (area.name == "metro_0_0").then(|| vec![0; (SIDE * SIDE) as usize]);
    let mut counts = [Stock::new(), Stock::new()];
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let chunk = ChunkCoord::new(x, y);
            if let Some(raster) = &mut map {
                let origin = chunk.origin();
                for (i, tile) in new.chunk(chunk).tiles.into_iter().enumerate() {
                    let p = Point::new(
                        origin.x + i as i32 % CHUNK_SIZE,
                        origin.y + i as i32 / CHUNK_SIZE,
                    );
                    if let Some(idx) = area.index(p) {
                        raster[idx] = match tile.terrain {
                            Terrain::Water => 1,
                            Terrain::Road | Terrain::Bridge => 2,
                            Terrain::Pavement => 3,
                            _ => 0,
                        };
                    }
                }
            }
            for (i, world) in [old, new].into_iter().enumerate() {
                for plan in world.buildings_in_chunk(chunk) {
                    if i == 1
                        && let Some(raster) = &mut map
                    {
                        let label = if world.attached_bay_at(plan.door).is_some() {
                            5
                        } else {
                            4
                        };
                        for p in plan.tiles.iter().filter(|p| p.chunk() == chunk) {
                            if let Some(idx) = area.index(*p) {
                                raster[idx] = label;
                            }
                        }
                    }
                    if plan.door.chunk() == chunk && area.index(plan.door).is_some() {
                        assert!(counts[i].insert(plan.door, units(&plan)).is_none());
                    }
                }
            }
        }
    }
    let [old, new_stock] = counts;
    let mut rows = BTreeMap::new();
    let doors: BTreeSet<_> = old.keys().chain(new_stock.keys()).copied().collect();
    for door in doors {
        if let Some(row) = new.attached_homes_at(door)
            && (row.bays.iter().any(|b| b.door == door)
                || row.previous.iter().any(|d| d.door == door))
        {
            rows.entry((row.settlement, row.block)).or_insert(row);
        }
    }
    Measured {
        area: area.clone(),
        old,
        new: new_stock,
        rows,
        map,
    }
}

type Shape = Vec<(i32, i32, u8)>;
fn typed(f: &FloorPlan) -> Shape {
    f.cells
        .iter()
        .map(|c| {
            (
                c.point.x,
                c.point.y,
                match c.kind {
                    FloorCellKind::Room(r) => 4 + r as u8,
                    FloorCellKind::Wall => 1,
                    FloorCellKind::Door => 2,
                    FloorCellKind::Opening => 3,
                },
            )
        })
        .collect()
}
fn canonical(points: &Shape) -> Shape {
    let mut best = None;
    for transpose in [false, true] {
        for sx in [-1, 1] {
            for sy in [-1, 1] {
                let mut shape: Shape = points
                    .iter()
                    .map(|&(x, y, k)| {
                        if transpose {
                            (y * sx, x * sy, k)
                        } else {
                            (x * sx, y * sy, k)
                        }
                    })
                    .collect();
                let x = shape.iter().map(|c| c.0).min().unwrap();
                let y = shape.iter().map(|c| c.1).min().unwrap();
                for p in &mut shape {
                    p.0 -= x;
                    p.1 -= y;
                }
                shape.sort_unstable();
                if best.as_ref().is_none_or(|previous| &shape < previous) {
                    best = Some(shape);
                }
            }
        }
    }
    best.unwrap()
}
fn id(registry: &mut BTreeMap<Shape, usize>, s: Shape) -> usize {
    let next = registry.len() + 1;
    *registry.entry(canonical(&s)).or_insert(next)
}
fn reflects(left: &Shape, right: &Shape, seam: i32) -> bool {
    let mut mirrored: Shape = left
        .iter()
        .map(|&(x, y, k)| (2 * seam - 1 - x, y, k))
        .collect();
    mirrored.sort_unstable();
    let mut actual = right.clone();
    actual.sort_unstable();
    mirrored == actual
}
fn check_approach(world: &RegionalWorld, bay: &AttachedBay) {
    assert_eq!(world.tile(bay.door).feature, Some(Feature::Door));
    assert_eq!(bay.door.x, bay.sidewalk.x);
    assert_eq!(world.tile(bay.sidewalk).terrain, Terrain::Pavement);
    let dy = (bay.sidewalk.y - bay.door.y).signum();
    for step in 1..=bay.door.y.abs_diff(bay.sidewalk.y) as i32 {
        assert!(
            world
                .tile(Point::new(bay.door.x, bay.door.y + step * dy))
                .walkable()
        );
    }
}

struct Files {
    windows: BufWriter<File>,
    rows: BufWriter<File>,
    bays: BufWriter<File>,
    doors: BufWriter<File>,
    shapes: BTreeMap<Shape, usize>,
    known: BTreeSet<(u64, u32, Point)>,
}
fn file(folder: &Path, name: &str, head: &str) -> std::io::Result<BufWriter<File>> {
    let mut out = BufWriter::new(File::create(folder.join(name))?);
    writeln!(out, "{head}")?;
    Ok(out)
}
impl Files {
    fn new(folder: &Path) -> std::io::Result<Self> {
        Ok(Self {
            windows: file(
                folder,
                "windows.csv",
                "seed,window,min_x,min_y,old_addresses,new_addresses,old_units,new_units,old_5_9,new_5_9,old_attached,new_attached,rows,complete_rows,old_donor_addresses,old_donor_units,boundary_delta",
            )?,
            rows: file(
                folder,
                "rows.csv",
                "seed,settlement,block_x,block_y,bays,bay_width,depth,donor_addresses,donor_units,donor_5_9_units,sidewalk_m",
            )?,
            bays: file(
                folder,
                "bays.csv",
                "seed,settlement,block_x,block_y,index,door_x,door_y,min_x,min_y,max_x,max_y,grade_tiles,upper_tiles,shell_id,grade_layout,upper_layout,grade_jog,upper_jog,grade_mirrors_previous,upper_mirrors_previous,grade_room_tiles,upper_room_tiles",
            )?,
            doors: file(
                folder,
                "doors.csv",
                "seed,window,x,y,old_units,new_units,old_donor,new_bay",
            )?,
            shapes: BTreeMap::new(),
            known: BTreeSet::new(),
        })
    }
    fn row(
        &mut self,
        old: &RegionalWorld,
        new: &RegionalWorld,
        row: &AttachedHomes,
    ) -> std::io::Result<()> {
        let seed = new.seed();
        if !self.known.insert((seed, row.settlement, row.block)) {
            return Ok(());
        }
        let key = format!("{seed},{},{},{}", row.settlement, row.block.x, row.block.y);
        let mut before = 0;
        let mut five = 0;
        for d in &row.previous {
            let plan = old
                .buildings_in_chunk(d.door.chunk())
                .into_iter()
                .find(|p| p.door == d.door)
                .unwrap();
            assert_eq!(units(&plan), usize::from(d.units));
            before += units(&plan);
            if (5..=9).contains(&d.units) {
                five += units(&plan);
            }
        }
        assert_eq!(before, row.bays.len());
        let first = row.bays.first().unwrap().sidewalk;
        let last = row.bays.last().unwrap().sidewalk;
        assert_eq!(first.y, last.y);
        for x in first.x..=last.x {
            let t = new.tile(Point::new(x, first.y));
            assert!(t.walkable() && t.terrain == Terrain::Pavement);
        }
        writeln!(
            self.rows,
            "{key},{},{},{},{},{},{},{}",
            row.bays.len(),
            row.bay_width,
            row.depth,
            row.previous.len(),
            before,
            five,
            last.x - first.x
        )?;
        let mut previous: Option<[Shape; 2]> = None;
        for (i, bay) in row.bays.iter().enumerate() {
            check_approach(new, bay);
            let plan = new
                .buildings_in_chunk(bay.door.chunk())
                .into_iter()
                .find(|p| p.door == bay.door)
                .unwrap();
            assert_eq!(plan.dwellings.len(), 1);
            let floors = &plan.resolved_storeys.unwrap().floors;
            assert_eq!(floors.len(), 2);
            let grade = typed(&floors[0]);
            let upper = typed(&floors[1]);
            let shell = grade.iter().map(|&(x, y, _)| (x, y, 0)).collect();
            let shell_id = id(&mut self.shapes, shell);
            let grade_id = id(&mut self.shapes, grade.clone());
            let upper_id = id(&mut self.shapes, upper.clone());
            let is_jogged = |shape: &Shape| {
                let nominal = (bay.max.x - bay.min.x) * (bay.max.y - bay.min.y);
                shape.len() != nominal as usize
                    || shape.iter().any(|(x, y, _)| {
                        *x < bay.min.x || *x >= bay.max.x || *y < bay.min.y || *y >= bay.max.y
                    })
            };
            let mirror = |level: usize, shape: &Shape| {
                previous
                    .as_ref()
                    .map(|p| reflects(&p[level], shape, bay.min.x).to_string())
                    .unwrap_or_default()
            };
            writeln!(
                self.bays,
                "{key},{i},{},{},{},{},{},{},{},{},{shell_id},{grade_id},{upper_id},{},{},{},{},{},{}",
                bay.door.x,
                bay.door.y,
                bay.min.x,
                bay.min.y,
                bay.max.x,
                bay.max.y,
                grade.len(),
                upper.len(),
                is_jogged(&grade),
                is_jogged(&upper),
                mirror(0, &grade),
                mirror(1, &upper),
                floors[0]
                    .cells
                    .iter()
                    .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                    .count(),
                floors[1]
                    .cells
                    .iter()
                    .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                    .count()
            )?;
            previous = Some([grade, upper]);
        }
        Ok(())
    }
    fn window(
        &mut self,
        old: &RegionalWorld,
        new: &RegionalWorld,
        measured: Measured,
        folder: &Path,
    ) -> std::io::Result<()> {
        let Measured {
            area,
            old: a,
            new: b,
            rows,
            map,
        } = measured;
        let mut donors = Stock::new();
        let mut bays = BTreeSet::new();
        let mut complete = 0;
        let seed = new.seed();
        for row in rows.values() {
            self.row(old, new, row)?;
            let mut full = true;
            for d in &row.previous {
                if area.index(d.door).is_some() {
                    assert!(donors.insert(d.door, usize::from(d.units)).is_none());
                    assert_eq!(a.get(&d.door), Some(&usize::from(d.units)));
                } else {
                    full = false;
                }
            }
            for d in &row.bays {
                if area.index(d.door).is_some() {
                    assert!(bays.insert(d.door));
                    assert_eq!(b.get(&d.door), Some(&1));
                } else {
                    full = false;
                }
            }
            complete += usize::from(full);
        }
        let addresses: BTreeSet<_> = a.keys().chain(b.keys()).copied().collect();
        for p in addresses {
            if !donors.contains_key(&p) && !bays.contains(&p) {
                assert_eq!(a.get(&p), b.get(&p));
            }
            writeln!(
                self.doors,
                "{seed},{},{},{},{},{},{},{}",
                area.name,
                p.x,
                p.y,
                a.get(&p).map(usize::to_string).unwrap_or_default(),
                b.get(&p).map(usize::to_string).unwrap_or_default(),
                donors.contains_key(&p),
                bays.contains(&p)
            )?;
        }
        let total = |s: &Stock| s.values().sum::<usize>();
        let fives = |s: &Stock| {
            s.values()
                .copied()
                .filter(|v| (5..=9).contains(v))
                .sum::<usize>()
        };
        let delta = bays.len() as isize - total(&donors) as isize;
        assert_eq!(total(&b) as isize - total(&a) as isize, delta);
        assert_eq!(
            b.len() as isize - a.len() as isize,
            bays.len() as isize - donors.len() as isize
        );
        assert_eq!(fives(&a) - fives(&b), fives(&donors));
        writeln!(
            self.windows,
            "{seed},{},{},{},{},{},{},{},{},{},0,{},{},{},{},{},{delta}",
            area.name,
            area.min.x,
            area.min.y,
            a.len(),
            b.len(),
            total(&a),
            total(&b),
            fives(&a),
            fives(&b),
            bays.len(),
            rows.len(),
            complete,
            donors.len(),
            total(&donors)
        )?;
        if let Some(raster) = map {
            let mut image = BufWriter::new(File::create(folder.join("metro_0_0.pgm"))?);
            write!(image, "P5\n{SIDE} {SIDE}\n255\n")?;
            image.write_all(&raster)?;
            image.flush()?;
        }
        eprintln!(
            "{}: {} homes, {} attached, {} touched rows",
            area.name,
            total(&b),
            bays.len(),
            rows.len()
        );
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: attached_district OUTPUT_DIRECTORY")?,
    );
    fs::create_dir_all(&folder)?;
    let mut output = Files::new(&folder)?;
    for seed in [42, 101] {
        let old = RegionalWorld::with_version(seed, HOUSING_MIX_REGION_GENERATOR_VERSION).unwrap();
        let new =
            RegionalWorld::with_version(seed, ATTACHED_HOMES_REGION_GENERATOR_VERSION).unwrap();
        let areas = windows(&new);
        for batch in areas.chunks(4) {
            let reports = thread::scope(|scope| {
                let workers = batch
                    .iter()
                    .map(|a| scope.spawn(|| measure(&old, &new, a)))
                    .collect::<Vec<_>>();
                workers
                    .into_iter()
                    .map(|w| w.join().unwrap())
                    .collect::<Vec<_>>()
            });
            for report in reports {
                output.window(&old, &new, report, &folder)?;
            }
        }
    }
    for file in [
        &mut output.windows,
        &mut output.rows,
        &mut output.bays,
        &mut output.doors,
    ] {
        file.flush()?;
    }
    Ok(())
}
