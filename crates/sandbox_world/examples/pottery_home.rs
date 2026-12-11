//! Carry a finished mug from a pottery shop to the nearest reachable home.
#[allow(dead_code)]
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "common/pottery_street.rs"]
mod pottery_street;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use pottery_street::{dist, street_path};
use sandbox_world::{Sandbox, stock::ItemKind};
use serde_json::{Value, json};
use std::{collections::BTreeSet, error::Error, fs, path::PathBuf};
use worldgen::{BuildingKind, ChunkCoord, Point, PropRole, RoomKind, storeys::StoreyPosition};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(
        args.next()
            .ok_or("usage: pottery_home CUSTOMER_MUG.json OUT")?,
    );
    let out = PathBuf::from(args.next().ok_or("output directory")?);
    fs::create_dir_all(&out)?;
    let mut w = Sandbox::from_json(&fs::read_to_string(input)?)?;
    let at = |p| StoreyPosition { point: p, level: 0 };
    let mug = ItemKind::StonewareMug;
    let count = |w: &Sandbox| {
        w.inventory()
            .iter()
            .find(|s| s.item == mug)
            .map_or(0, |s| s.quantity)
    };
    if count(&w) != 1 {
        return Err("expected one carried finished mug".into());
    }
    let mut stops = Vec::new();
    let stop = |w: &Sandbox, name: &str, s: &mut Vec<Value>| -> Result<(), Box<dyn Error>> {
        fs::write(out.join(format!("{name}.json")), w.to_json()?)?;
        s.push(json!({"name":name,"at":at(w.player())}));
        Ok(())
    };
    stop(&w, "customer-mug", &mut stops)?;
    let id = w.active_building_plan().ok_or("shop")?.id;
    let s = if let sandbox_world::WorldSource::Region(r) = w.worldgen() {
        r.pottery_shop(id).cloned().ok_or("pottery shop")?
    } else {
        return Err("region".into());
    };
    let f = w.active_interior().unwrap().floor(0).unwrap();
    let path = indoor_walk::paths(&w, f);
    venue_walk::follow(&mut w, &indoor_walk::path_to(&path, id));
    let street: Vec<_> = s.street_to_door[..s.street_to_door.len() - 1]
        .iter()
        .copied()
        .rev()
        .collect();
    venue_walk::follow(&mut w, &street);
    stop(&w, "public-street", &mut stops)?;
    let center = w.player();
    let min = Point::new(center.x - 120, center.y - 120).chunk();
    let max = Point::new(center.x + 120, center.y + 120).chunk();
    let mut homes = BTreeSet::new();
    for x in min.x..=max.x {
        for y in min.y..=max.y {
            for b in w.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if b.kind == BuildingKind::House && dist(center, b.door) <= 120 {
                    homes.insert((dist(center, b.door), b.door));
                }
            }
        }
    }
    for (_, door) in homes {
        let Some(route) = street_path(&w, door) else {
            continue;
        };
        let mut home = w.restore_json(&w.to_json()?)?;
        venue_walk::follow(&mut home, &route);
        let Some(f) = home.active_interior().and_then(|s| s.floor(0)) else {
            continue;
        };
        let paths = indoor_walk::paths(&home, f);
        let mut bins = home.active_stock();
        bins.sort_by_key(|s| {
            (
                s.room != RoomKind::Kitchen,
                s.role != PropRole::Counter,
                s.at,
            )
        });
        let receipt = bins.iter().find_map(|s| {
            if !matches!(s.room, RoomKind::Kitchen | RoomKind::Living)
                || !s.has_space()
                || !matches!(s.role, PropRole::Counter | PropRole::Table)
            {
                return None;
            }
            let stand = venue_walk::adjacent(s.at.point)
                .into_iter()
                .filter(|p| paths.contains_key(p))
                .min_by_key(|p| dist(*p, door))?;
            Some((s, stand))
        });
        let Some((bin, stand)) = receipt else {
            continue;
        };
        stop(&home, "home-door", &mut stops)?;
        venue_walk::follow(&mut home, &indoor_walk::path_to(&paths, stand));
        stop(&home, "home-counter", &mut stops)?;
        let before = bin
            .stacks
            .iter()
            .find(|i| i.item == mug)
            .map_or(0, |i| i.quantity);
        assert!(home.put_item(bin.at, mug));
        assert_eq!(count(&home), 0);
        stop(&home, "home-mug", &mut stops)?;
        let saved = home.to_json()?;
        let mut cold = Sandbox::from_json(&saved)?;
        assert_eq!(cold.to_json()?, saved);
        assert!(cold.take_item(bin.at, mug));
        assert_eq!(count(&cold), 1);
        assert!(cold.put_item(bin.at, mug));
        assert_eq!(cold.to_json()?, saved);
        fs::write(
            out.join("route.json"),
            serde_json::to_string_pretty(
                &json!({"generator":63,"seed":w.seed(),"stops":stops[..stops.len()-1]}),
            )?,
        )?;
        fs::write(
            out.join("report.json"),
            serde_json::to_string_pretty(
                &json!({"seed":w.seed(),"shop":id,"home":door,"counter":bin.at,"room":format!("{:?}",bin.room),"walked_outdoor_steps":route.len(),"before":before,"after":before+1,"carried_after":0,"cold_roundtrip":true}),
            )?,
        )?;
        return Ok(());
    }
    Err("no reachable house with a free counter or table within 120 street tiles".into())
}
