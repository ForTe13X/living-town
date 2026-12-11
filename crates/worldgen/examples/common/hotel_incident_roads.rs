use super::building_context::Box2;
use worldgen::{Point, region::RoadClass, regional::RegionalWorld};

/// Distance to the centers of actual road tiles in incident inter-settlement
/// links. A town street and a stitched arterial can have very different frontages.
pub(crate) fn host_arterial_axes(
    w: &RegionalWorld,
    owner: u32,
    center: Point,
    plate: &[Box2],
) -> [String; 2] {
    let mut nearest = [None::<i64>; 2];
    for link in w
        .atlas()
        .roads()
        .iter()
        .filter(|r| r.from == owner || r.to == owner)
    {
        let index = match link.class {
            RoadClass::Collector => 0,
            RoadClass::Highway => 1,
            _ => continue,
        };
        let Some(route) = w.road_link_route(link.from, link.to) else {
            continue;
        };
        let distance = route
            .iter()
            .filter(|p| p.x.abs_diff(center.x) <= 6000 && p.y.abs_diff(center.y) <= 6000)
            .flat_map(|p| {
                plate.iter().map(move |r| {
                    let x = i64::from(p.x) * 2 + 1;
                    let y = i64::from(p.y) * 2 + 1;
                    let dx = (i64::from(r.lo.x) * 2 - x)
                        .max(x - i64::from(r.hi.x) * 2)
                        .max(0);
                    let dy = (i64::from(r.lo.y) * 2 - y)
                        .max(y - i64::from(r.hi.y) * 2)
                        .max(0);
                    dx * dx + dy * dy
                })
            })
            .min();
        if let Some(d) = distance {
            nearest[index] = Some(nearest[index].map_or(d, |n| n.min(d)));
        }
    }
    nearest.map(|d| d.map_or(String::new(), |n| format!("{:.3}", (n as f64).sqrt() / 2.0)))
}
