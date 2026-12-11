//! Measure actual building cells along the residential sides of v21 settlement tracts.
use std::collections::BTreeSet;

use worldgen::{
    Point,
    regional::{RegionalWorld, TRACT_REGION_GENERATOR_VERSION, TractParcelKind},
    storeys::FloorCellKind,
};

type Signature = Vec<(u32, u32, u8)>;

fn quantiles(mut sample: Vec<f64>) -> String {
    if sample.is_empty() {
        return "empty".to_string();
    }
    sample.sort_by(f64::total_cmp);
    [0.1, 0.5, 0.9]
        .map(|p| {
            let slot = p * (sample.len() - 1) as f64;
            let a = sample[slot.floor() as usize];
            let b = sample[slot.ceil() as usize];
            format!("{:.1}", a + slot.fract() * (b - a))
        })
        .join("/")
}

struct Face {
    first: i32,
    last: i32,
    shell: Signature,
    partitions: Signature,
    upper: Option<Signature>,
    levels: usize,
}

fn survey(seed: u64) {
    let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION).unwrap();
    let mut shells = BTreeSet::new();
    let mut partitions = BTreeSet::new();
    let (mut widths, mut setbacks, mut pitches, mut gaps) = (vec![], vec![], vec![], vec![]);
    let (mut same_shell, mut same_partition, mut same_height, mut upper) = (0, 0, 0, 0);
    let (mut both_upper, mut repeated_ground_with_upper, mut changed_upper) = (0, 0, 0);
    for tract in world.settlement_tracts() {
        let [dx, dy] = tract.forward;
        let along = |p: Point| (p.x - tract.access.x) * dx + (p.y - tract.access.y) * dy;
        let across = |p: Point| ((p.x - tract.access.x) * dy - (p.y - tract.access.y) * dx).abs();
        for block in &tract.blocks {
            let mut faces = vec![];
            for parcel in tract.parcels.iter().filter(|p| {
                p.kind == TractParcelKind::Home
                    && (block.min.x..block.max.x).contains(&p.id.x)
                    && (block.min.y..block.max.y).contains(&p.id.y)
            }) {
                let plan = parcel.plan().unwrap();
                let storeys = plan.resolved_storeys.unwrap();
                let floor = storeys.floor(0).unwrap();
                let first = floor
                    .cells
                    .iter()
                    .map(|cell| along(cell.point))
                    .min()
                    .unwrap();
                let last = floor
                    .cells
                    .iter()
                    .map(|cell| along(cell.point))
                    .max()
                    .unwrap();
                let mid = (first + last).div_euclid(2);
                // The street occupies seven tile columns. Measure empty tile widths
                // between its outer edge and the first building edge at the midpoint.
                let setback = floor
                    .cells
                    .iter()
                    .filter(|c| along(c.point) == mid)
                    .map(|c| across(c.point) - 4)
                    .min()
                    .unwrap();
                let shell = floor.canonical_cells(false);
                let partition = floor.canonical_cells(true);
                let levels = storeys.above_ground_floors();
                upper += usize::from(levels > 1);
                shells.insert(shell.clone());
                partitions.insert(partition.clone());
                widths.push(f64::from(last - first + 1));
                setbacks.push(f64::from(setback));
                faces.push(Face {
                    first,
                    last,
                    shell,
                    partitions: partition,
                    upper: storeys.floor(1).map(|floor| floor.canonical_cells(true)),
                    levels,
                });
            }
            faces.sort_by_key(|f| f.first + f.last);
            for pair in faces.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                assert!(b.first > a.last, "overlapping projected frontages");
                gaps.push(f64::from(b.first - a.last - 1));
                pitches.push(f64::from(b.first + b.last - a.first - a.last) / 2.);
                same_shell += usize::from(a.shell == b.shell);
                same_partition += usize::from(a.partitions == b.partitions);
                same_height += usize::from(a.levels == b.levels);
                if let (Some(first), Some(second)) = (&a.upper, &b.upper) {
                    both_upper += 1;
                    if a.partitions == b.partitions {
                        repeated_ground_with_upper += 1;
                        changed_upper += usize::from(first != second);
                    }
                }
            }
        }
    }
    assert_eq!(
        widths.len(),
        world
            .settlement_tracts()
            .iter()
            .flat_map(|t| &t.parcels)
            .filter(|p| p.kind == TractParcelKind::Home)
            .count()
    );
    println!(
        "{seed},{},{upper},{},{},{},{same_shell},{same_partition},{same_height},{both_upper},{repeated_ground_with_upper},{changed_upper},{},{},{},{}",
        widths.len(),
        shells.len(),
        partitions.len(),
        gaps.len(),
        quantiles(widths),
        quantiles(setbacks),
        quantiles(pitches),
        quantiles(gaps)
    );
}

fn floor_cells(seed: u64) {
    let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION).unwrap();
    println!("seed,settlement,block,entry_x,entry_y,level,across,depth,role,stair");
    for tract in world.settlement_tracts() {
        for parcel in tract
            .parcels
            .iter()
            .filter(|p| p.kind == TractParcelKind::Home)
        {
            let block = tract
                .blocks
                .iter()
                .find(|b| {
                    (b.min.x..b.max.x).contains(&parcel.id.x)
                        && (b.min.y..b.max.y).contains(&parcel.id.y)
                })
                .unwrap();
            let storeys = parcel.plan().unwrap().resolved_storeys.unwrap();
            let [dx, dy] = parcel.forward;
            for floor in &storeys.floors {
                for cell in &floor.cells {
                    let x = cell.point.x - parcel.id.x;
                    let y = cell.point.y - parcel.id.y;
                    let role = match cell.kind {
                        FloorCellKind::Room(room) => format!("{room:?}"),
                        other => format!("{other:?}"),
                    };
                    let stair = storeys.stairs.iter().any(|flight| {
                        (flight.lower.level == floor.level
                            && (flight.treads.contains(&cell.point)
                                || flight.lower.point == cell.point))
                            || (flight.upper.level == floor.level
                                && flight.upper.point == cell.point)
                    });
                    println!(
                        "{seed},{},{},{},{},{},{},{},{role},{stair}",
                        tract.settlement,
                        block.index,
                        parcel.id.x,
                        parcel.id.y,
                        floor.level,
                        x * dy - y * dx,
                        x * dx + y * dy
                    );
                }
            }
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--floor-cells") {
        let [_, seed] = args.as_slice() else {
            panic!("expected --floor-cells <seed>")
        };
        floor_cells(seed.parse().expect("expected a numeric seed"));
        return;
    }
    println!(
        "seed,homes,homes_with_upper,distinct_shells,distinct_structural_plans,within_block_pairs,same_shell,same_structural_plan,same_height,both_have_upper,same_grade_with_upper,same_grade_different_upper,width_p10_50_90,setback_p10_50_90,pitch_p10_50_90,gap_p10_50_90"
    );
    let seeds = if args.is_empty() {
        vec![42, 731, 20_261_117]
    } else {
        args.iter()
            .map(|seed| seed.parse().expect("expected a numeric seed"))
            .collect()
    };
    for seed in seeds {
        survey(seed);
    }
}
