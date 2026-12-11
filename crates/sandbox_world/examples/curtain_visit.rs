//! Cold-load a fitted domestic window and try the same action from its room side.
use sandbox_world::Sandbox;
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    fs,
    path::PathBuf,
};
use worldgen::{
    Point,
    regional::{RegionalWorld, SiteKind},
    storeys::{FloorCellKind, plan_building},
};

fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let out = PathBuf::from(args.first().ok_or("supply an output directory")?);
    let seed = args.get(1).ok_or("supply a seed")?.parse()?;
    let region = RegionalWorld::new(seed).ok_or("region")?;
    let approach = region
        .find_site(region.spawn(), SiteKind::Home, 512, |house| {
            let storeys = plan_building(house);
            let floor = storeys.floor(0)?;
            floor
                .cells
                .iter()
                .filter_map(|c| house.curtain_bay(seed, floor, c.point))
                .filter(|b| b.outward.0 + b.outward.1 < 0)
                .find_map(|b| {
                    let p = b.inside;
                    [(0, -1), (1, 0), (0, 1), (-1, 0)]
                        .into_iter()
                        .map(|(dx, dy)| Point::new(p.x + dx, p.y + dy))
                        .find(|&q| {
                            floor.cell(q) == floor.cell(p)
                                && floor.edge_between(p, q).is_none()
                                && !floor.props.iter().any(|s| s.point == q)
                                && region.building_id_at(q) == Some(house.id)
                        })
                })
        })
        .ok_or("curtained home with a clear approach")?;
    let mut w = Sandbox::from_region_at(region, approach).ok_or("approach")?;
    let house = w.active_building_plan().ok_or("house")?;
    let f = w
        .active_interior()
        .and_then(|s| s.floor(0))
        .ok_or("floor")?;
    let start = w.player();
    let mut queue = VecDeque::from([start]);
    let mut route = BTreeMap::from([(start, start)]);
    let bays = f
        .cells
        .iter()
        .filter_map(|c| house.curtain_bay(seed, f, c.point))
        .collect::<Vec<_>>();
    let bay = loop {
        let at = queue.pop_front().ok_or("no reachable fitted window")?;
        if let Some(&b) = bays
            .iter()
            .find(|b| b.inside == at && b.outward.0 + b.outward.1 < 0)
        {
            break b;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let q = Point::new(at.x + dx, at.y + dy);
            if !route.contains_key(&q)
                && matches!(f.cell(q), Some(FloorCellKind::Room(_)))
                && w.can_step_between(at, q)
            {
                route.insert(q, at);
                queue.push_back(q);
            }
        }
    };
    let mut path = vec![bay.inside];
    while *path.last().unwrap() != start {
        path.push(route[path.last().unwrap()]);
    }
    for to in path.into_iter().rev().skip(1) {
        let from = w.player();
        assert!(w.step(to.x - from.x, to.y - from.y));
    }
    let bay = w.curtain_in_reach().ok_or("curtain")?;
    assert!(!w.is_walkable(bay.wall.point));
    fs::create_dir_all(&out)?;
    let initial = w.to_json()?;
    fs::write(out.join("open.json"), &initial)?;
    assert_eq!(w.toggle_nearby_curtain(), Some(true));
    let closed = w.to_json()?;
    fs::write(out.join("closed.json"), &closed)?;
    let mut cold = Sandbox::from_json(&closed)?;
    assert!(cold.curtain_closed(bay.wall));
    assert_eq!(cold.curtain_in_reach(), Some(bay));
    assert!(!cold.is_walkable(bay.wall.point));
    assert_eq!(cold.toggle_nearby_curtain(), Some(false));
    assert_eq!(cold.to_json()?, initial);
    fs::write(out.join("reopened.json"), cold.to_json()?)?;
    println!("Seed {seed}, house {bay:?}, {} fitted windows", bays.len());
    Ok(())
}
