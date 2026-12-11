//! Replay stable v35 survey addresses in v35/v36 or compare --three-flats (v37/v38) and --living-entries (v38/v39).
//! Input is one district_inventory --transverse-court-pairs CSV per invocation.
#[path = "shop_gallery_pairs/proof.rs"]
mod proof;
use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
};
use worldgen::{
    BuildingKind, Point,
    regional::{
        FRINGE_ENVELOPE_REGION_GENERATOR_VERSION, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION,
        RegionalWorld, SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
        THREE_FLAT_SHOP_REGION_GENERATOR_VERSION, TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
    },
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let first = args.next().ok_or(
        "give [--three-flats | --living-entries] followed by a shop pair CSV from one seed",
    )?;
    let living_entries = first == "--living-entries";
    let triples = living_entries || first == "--three-flats";
    let path = if triples {
        args.next().ok_or("missing input CSV")?
    } else {
        first
    };
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let input = fs::read_to_string(path)?;
    let mut lines = input.lines();
    let fields: Vec<_> = lines.next().ok_or("missing header")?.split(',').collect();
    let column = |key| {
        fields
            .iter()
            .position(|&k| k == key)
            .ok_or("missing column")
    };
    let kind = column("row")?;
    let version = column("version")?;
    let seed_col = column("seed")?;
    let door_x = column("door_x")?;
    let door_y = column("door_y")?;
    let supply_x = column("supply_x")?;
    let supply_y = column("supply_y")?;
    let units = column("units")?;
    let mut rows = Vec::new();
    for line in lines {
        let f: Vec<_> = line.split(',').collect();
        if f.len() != fields.len() {
            return Err("inventory row length differs from header".into());
        }
        if f[kind] != "shop" || f[version] != "35" {
            continue;
        }
        rows.push((
            f[seed_col].parse::<u64>()?,
            Point::new(f[door_x].parse()?, f[door_y].parse()?),
            Point::new(f[supply_x].parse()?, f[supply_y].parse()?),
            f[units].parse::<usize>()?,
        ));
    }
    let seed = rows.first().ok_or("no v35 shops")?.0;
    let (before, after) = if living_entries {
        (
            THREE_FLAT_SHOP_REGION_GENERATOR_VERSION,
            GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION,
        )
    } else if triples {
        (
            FRINGE_ENVELOPE_REGION_GENERATOR_VERSION,
            THREE_FLAT_SHOP_REGION_GENERATOR_VERSION,
        )
    } else {
        (
            TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
            SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
        )
    };
    let old = RegionalWorld::with_version(seed, before).unwrap();
    let new = RegionalWorld::with_version(seed, after).unwrap();
    let mut output = io::BufWriter::new(io::stdout().lock());
    write!(
        output,
        "seed,door_x,door_y,supply_x,supply_y,v{before}_units,v{after}_units,bedrooms_a,bedrooms_b,private_a,private_b,bedroom_cells_a,bedroom_cells_b,gallery_cells,working_sides,walk_a,walk_b,upper_signature,grade_mask"
    )?;
    if triples {
        write!(
            output,
            ",bedrooms_c,private_c,bedroom_cells_c,walk_c,hall_cells,entries_into_living,width,depth,hall_windows"
        )?;
    }
    if living_entries {
        write!(
            output,
            ",plan_changed,new_wall_cells,v38_clear_counter_sides,v39_clear_counter_sides,v38_working_sides,seated_living_entries"
        )?;
    }
    writeln!(output)?;
    for (row_seed, door, supply, surveyed_units) in rows {
        assert_eq!(row_seed, seed);
        let shop = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|b| b.kind == BuildingKind::Shop && b.door == door && b.supply == supply)
                .expect("v35 supply-paired shop missing")
        };
        let previous = shop(&old);
        let current = shop(&new);
        let units = previous.dwellings.len();
        if !triples {
            assert_eq!(units, surveyed_units);
        }
        let n = current.dwellings.len();
        let triple_comparison = living_entries && n == 3;
        let audited = n != units || triple_comparison;
        let mut new_wall_cells = 0;
        let mut prior_counter_sides = 0;
        let mut prior_working_sides = 0;
        let e = if !audited {
            assert_eq!(previous, current);
            proof::Evidence::default()
        } else {
            let expected_counts = if living_entries {
                (3, 3)
            } else if triples {
                (2, 3)
            } else {
                (1, 2)
            };
            assert_eq!((units, n), expected_counts);
            assert_eq!(previous.tiles, current.tiles);
            assert_eq!(previous.props, current.props);
            assert_eq!(previous.room_tiles, current.room_tiles);
            let archived = previous.resolved_storeys.as_ref().unwrap();
            let fitted = current.resolved_storeys.as_ref().unwrap();
            assert_eq!(archived.floor(0), fitted.floor(0));
            assert_eq!(archived.stairs, fitted.stairs);
            let original = old.shop_access_at(door).unwrap();
            let access = new.shop_access_at(door).unwrap();
            if living_entries {
                assert_eq!(original, access);
            } else {
                assert_eq!(
                    original.dwelling_door,
                    access.gallery_hall_door.unwrap_or(access.dwelling_door)
                );
            }
            if triples {
                assert_eq!(original.second_dwelling_door, access.second_dwelling_door);
            }
            assert_eq!(original.resident_approach, access.resident_approach);
            assert_eq!(original.stockroom_door, access.stockroom_door);
            for p in access
                .resident_approach
                .iter()
                .chain([&access.resident_entrance])
            {
                assert!(new.tile(*p).walkable() && !new.ground_detail_blocks_at(*p));
            }
            let outcome = proof::verify(&current, &access);
            if living_entries {
                let prior = proof::verify(&previous, &original);
                prior_counter_sides = prior.clear_counter_sides;
                assert_eq!(prior.bedrooms, outcome.bedrooms);
                assert_eq!(prior.bedroom_cells, outcome.bedroom_cells);
                prior_working_sides = prior.working_sides;
                let old_upper = archived.floor(1).unwrap();
                let new_upper = fitted.floor(1).unwrap();
                for p in &old_upper.props {
                    assert!(new_upper.props.iter().any(|s| s.point == p.point));
                }
                for seat in new_upper
                    .props
                    .iter()
                    .filter(|s| !old_upper.props.iter().any(|p| p.point == s.point))
                {
                    assert_eq!(seat.role, worldgen::PropRole::Chair);
                    assert_eq!(
                        new_upper.cell(seat.point),
                        Some(worldgen::storeys::FloorCellKind::Room(
                            worldgen::RoomKind::Living
                        ))
                    );
                    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(seat.facing)];
                    assert_eq!(
                        new_upper.cell(Point::new(seat.point.x - dx, seat.point.y - dy)),
                        Some(worldgen::storeys::FloorCellKind::Wall)
                    );
                }
                if access.gallery_hall_door.is_some() || outcome.enters_living == 0 {
                    assert_eq!(previous, current);
                }
                let count_walls = |floor: &worldgen::storeys::FloorPlan| {
                    floor
                        .cells
                        .iter()
                        .filter(|c| c.kind == worldgen::storeys::FloorCellKind::Wall)
                        .count()
                };
                new_wall_cells =
                    count_walls(fitted.floor(1).unwrap()) - count_walls(archived.floor(1).unwrap());
            }
            outcome
        };
        let (grade_mask, upper_signature) = if audited {
            let floors = current.resolved_storeys.as_deref().unwrap();
            (
                digest(floors.floor(0).unwrap().canonical_cells(false)),
                digest(floors.floor(1).unwrap().canonical_cells(true)),
            )
        } else {
            (0, 0)
        };
        write!(
            output,
            "{seed},{},{},{},{},{units},{n},{},{},{},{},{},{},{},{},{},{},{upper_signature:016x},{grade_mask:016x}",
            door.x,
            door.y,
            supply.x,
            supply.y,
            e.bedrooms[0],
            e.bedrooms[1],
            e.private_cells[0],
            e.private_cells[1],
            e.bedroom_cells[0],
            e.bedroom_cells[1],
            e.gallery,
            e.working_sides,
            e.door_walks[0],
            e.door_walks[1]
        )?;
        if triples {
            let (xmin, xmax, ymin, ymax) = current.tiles.iter().fold(
                (door.x, door.x, door.y, door.y),
                |(xmin, xmax, ymin, ymax), p| {
                    (xmin.min(p.x), xmax.max(p.x), ymin.min(p.y), ymax.max(p.y))
                },
            );
            write!(
                output,
                ",{},{},{},{},{},{},{},{},{}",
                e.bedrooms[2],
                e.private_cells[2],
                e.bedroom_cells[2],
                e.door_walks[2],
                e.hall,
                e.enters_living,
                xmax - xmin + 1,
                ymax - ymin + 1,
                e.windows
            )?;
        }
        if living_entries {
            write!(
                output,
                ",{},{},{},{},{},{}",
                u8::from(previous != current),
                new_wall_cells,
                prior_counter_sides,
                e.clear_counter_sides,
                prior_working_sides,
                e.seated_living_entries
            )?;
        }
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}

// FNV-1a of the canonical (x, y, role) stream in little-endian order.
// The grade mask ignores room, wall and door types; the upper signature retains
// physical partitions and stair openings. Both ignore labels and furnishings.
fn digest(cells: Vec<(u32, u32, u8)>) -> u64 {
    cells
        .into_iter()
        .fold(0xcbf29ce484222325u64, |mut hash, (x, y, k)| {
            for byte in x
                .to_le_bytes()
                .into_iter()
                .chain(y.to_le_bytes())
                .chain([k])
            {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
            hash
        })
}
