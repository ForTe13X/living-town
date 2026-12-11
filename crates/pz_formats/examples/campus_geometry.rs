//! Emit observations for the same synthetic plans consumed by CampusGeometryProbe.
use pz_formats::rooms::{RoomRect, listed_area, overlap_fraction, union_area};
use serde::Deserialize;
use std::io;

#[derive(Deserialize)]
struct Room {
    level: i32,
    outside: bool,
    rectangles: Vec<RoomRect>,
}
#[derive(Deserialize)]
struct Query {
    id: String,
    op: String,
    room: Option<usize>,
    args: Vec<i32>,
}
#[derive(Deserialize)]
struct Fixture {
    rooms: Vec<Room>,
    queries: Vec<Query>,
}

fn observe(q: &Query, rooms: &[Room]) -> Result<String, String> {
    let args = &q.args;
    let selected = match q.room {
        Some(i) => vec![rooms.get(i).ok_or("room index out of bounds")?],
        None => rooms
            .iter()
            .filter(|r| !r.outside || q.op == "bounds")
            .filter(|r| match q.op.as_str() {
                "inside" => Some(&r.level) == args.get(2),
                "intersects" => Some(&r.level) == args.get(4),
                "union" => Some(&r.level) == args.first(),
                _ => true,
            })
            .collect(),
    };
    let rects: Vec<_> = selected
        .iter()
        .flat_map(|r| r.rectangles.iter().copied())
        .collect();
    let value = match q.op.as_str() {
        "bounds" => {
            let b = rects
                .iter()
                .map(|r| r.bounds())
                .reduce(|a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                })
                .ok_or("no bounds")?;
            format!("{},{},{},{}", b[0], b[1], b[2], b[3])
        }
        "listed_area" => listed_area(&rects).to_string(),
        "union" => union_area(&rects).to_string(),
        "contains" | "inside" => {
            let (&x, &y) = (args.first().ok_or("x")?, args.get(1).ok_or("y")?);
            selected
                .iter()
                .any(|r| {
                    (q.op == "contains" || args.get(2) == Some(&r.level))
                        && r.rectangles.iter().any(|b| b.contains(x, y))
                })
                .to_string()
        }
        "rect_index" => {
            // The installed lookup accepts the far edges and returns the first
            // matching record independently of the supplied storey.
            let x = i64::from(*args.first().ok_or("x")?);
            let y = i64::from(*args.get(1).ok_or("y")?);
            rects
                .iter()
                .position(|r| {
                    let [a, b, c, d] = r.bounds();
                    (a..=c).contains(&x) && (b..=d).contains(&y)
                })
                .map_or("-1".to_owned(), |i| i.to_string())
        }
        "intersects" | "adjacent" | "overlap_bits" => {
            let [x, y, w, h, ..] = args[..] else {
                return Err("rectangle requires four coordinates".into());
            };
            let other = RoomRect {
                x,
                y,
                width: u32::try_from(w).map_err(|_| "negative width")?,
                height: u32::try_from(h).map_err(|_| "negative height")?,
            };
            match q.op.as_str() {
                "intersects" => rects
                    .iter()
                    .any(|r| r.intersection_area(other) > 0)
                    .to_string(),
                "adjacent" => rects.iter().any(|r| r.touches(other)).to_string(),
                _ => overlap_fraction(&rects, other).to_bits().to_string(),
            }
        }
        _ => return Err(format!("unknown query {}", q.op)),
    };
    Ok(value)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixture: Fixture = serde_json::from_reader(io::stdin().lock())?;
    for query in &fixture.queries {
        println!("OBS {} {}", query.id, observe(query, &fixture.rooms)?);
    }
    Ok(())
}
