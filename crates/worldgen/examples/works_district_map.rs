//! Export grade geometry from the largest mixed block and deepest fitted estate at one scale.
use std::{collections::BTreeMap, error::Error, fmt::Write, fs};
use worldgen::{
    Point, Terrain,
    regional::{RegionalWorld, WorksDistrict, WorksDistrictKind, WorksSurface, WorksTenantKind},
    storeys::FloorCellKind,
};

type GradeMap = (BTreeMap<Point, &'static str>, Vec<Point>, [i32; 4]);

fn diagram(world: &RegionalWorld, d: &WorksDistrict) -> GradeMap {
    let mill = world.industrial_site_at(d.mill).unwrap();
    let mut cells = BTreeMap::new();
    let mut plan = |b: &worldgen::BuildingPlan, tint: &'static str| {
        for cell in &b.resolved_storeys.as_ref().unwrap().floor(0).unwrap().cells {
            cells.insert(
                cell.point,
                match cell.kind {
                    FloorCellKind::Wall => "#465047",
                    FloorCellKind::Door => "#fff9e6",
                    _ => tint,
                },
            );
        }
    };
    plan(&mill.plan(), "#a97055");
    for a in &d.tenants {
        let color = match a.tenant.kind {
            WorksTenantKind::Office => "#cdb984",
            WorksTenantKind::Retail => "#b18fa4",
            WorksTenantKind::Service => "#83a49b",
            WorksTenantKind::Warehouse => "#9aaac0",
        };
        plan(a.plan(), color);
    }
    let mut bounds = [d.road.x, d.road.y, d.road.x, d.road.y];
    for p in cells
        .keys()
        .chain(d.tenants.iter().flat_map(|a| &a.service_route))
    {
        bounds = [
            bounds[0].min(p.x),
            bounds[1].min(p.y),
            bounds[2].max(p.x),
            bounds[3].max(p.y),
        ];
    }
    let bounds = [bounds[0] - 8, bounds[1] - 8, bounds[2] + 8, bounds[3] + 8];
    for y in bounds[1]..=bounds[3] {
        for x in bounds[0]..=bounds[2] {
            let p = Point::new(x, y);
            if cells.contains_key(&p) {
                continue;
            }
            let color = if world.works_fence_at(p).is_some() {
                Some("#343d38")
            } else if let Some(s) = world.works_surface_at(p) {
                Some(match s {
                    WorksSurface::GravelShoulder => "#c5ba9f",
                    WorksSurface::Footway => "#e2d8bd",
                    WorksSurface::ServiceLane => "#adaaa0",
                    WorksSurface::Hardstand => "#c5c2b8",
                    WorksSurface::PedestrianPassage => "#d9a966",
                })
            } else {
                match world.tile(p).terrain {
                    Terrain::Road => Some("#898e8e"),
                    Terrain::Pavement => Some("#c5c2b8"),
                    _ => None,
                }
            };
            if let Some(c) = color {
                cells.insert(p, c);
            }
        }
    }
    let receiver = d
        .tenants
        .iter()
        .filter(|a| a.tenant.kind == WorksTenantKind::Warehouse)
        .min_by_key(|a| a.mill_delivery_route.len())
        .unwrap_or(&d.tenants[0]);
    (cells, receiver.mill_delivery_route.clone(), bounds)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().ok_or("expected seed")?.parse()?;
    let output = args.next().ok_or("expected SVG output file")?;
    let world = RegionalWorld::with_version(
        seed,
        worldgen::regional::WORKS_DISTRICT_REGION_GENERATOR_VERSION,
    )
    .ok_or("invalid seed")?;
    let mixed = world
        .works_visit(WorksDistrictKind::ArterialBlock)
        .ok_or("no mixed site in seed")?;
    let estate = world
        .works_visit(WorksDistrictKind::DepotEstate)
        .ok_or("no estate in seed")?;
    let panels = [diagram(&world, mixed), diagram(&world, estate)];
    let extent = panels
        .iter()
        .map(|(_, _, b)| (b[2] - b[0] + 1).max(b[3] - b[1] + 1))
        .max()
        .unwrap();
    let scale = 450. / f64::from(extent);
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1040" height="650" viewBox="0 0 1040 650"><title>Industrial districts at grade, seed {seed}</title><rect width="1040" height="650" fill="#f6f4ed"/><g font-family="Segoe UI, sans-serif" fill="#26322d"><text x="32" y="43" font-size="28">Industrial districts at grade</text><text x="1008" y="40" text-anchor="end" font-size="16">Seed {seed} · generator 52</text>"##
    );
    for (i, (cells, route, b)) in panels.iter().enumerate() {
        let left = 32 + 510 * i;
        let title = if i == 0 {
            format!("Mixed block · {} employers", mixed.tenants.len())
        } else {
            "Deep estate · one employer".into()
        };
        write!(
            svg,
            r##"<text x="{left}" y="86" font-size="20">{title}</text><rect x="{left}" y="105" width="465" height="470" fill="#d7ddc6"/>"##
        )?;
        let dx = left as f64 + (465. - f64::from(b[2] - b[0] + 1) * scale) / 2.;
        let dy = 105. + (470. - f64::from(b[3] - b[1] + 1) * scale) / 2.;
        write!(
            svg,
            r#"<g transform="translate({dx} {dy}) scale({scale})"><g shape-rendering="crispEdges">"#
        )?;
        for y in b[1]..=b[3] {
            let mut x = b[0];
            while x <= b[2] {
                let start = x;
                let color = cells.get(&Point::new(x, y));
                x += 1;
                while x <= b[2] && cells.get(&Point::new(x, y)) == color {
                    x += 1;
                }
                if let Some(c) = color {
                    write!(
                        svg,
                        r#"<rect x="{}" y="{}" width="{}" height="1" fill="{c}"/>"#,
                        start - b[0],
                        y - b[1],
                        x - start
                    )?;
                }
            }
        }
        svg.push_str(r##"</g><polyline fill="none" stroke="#af3f32" stroke-width=".78" stroke-linejoin="round" points=""##);
        for p in route {
            write!(
                svg,
                "{},{} ",
                f64::from(p.x - b[0]) + 0.5,
                f64::from(p.y - b[1]) + 0.5
            )?;
        }
        svg.push_str("\"/></g>");
    }
    for (i, (name, color)) in [
        ("Mill", "#a97055"),
        ("Office", "#cdb984"),
        ("Showroom", "#b18fa4"),
        ("Repair", "#83a49b"),
        ("Warehouse", "#9aaac0"),
        ("Delivery route", "#af3f32"),
    ]
    .iter()
    .enumerate()
    {
        let x = 32 + i * 142;
        write!(
            svg,
            r#"<rect x="{x}" y="597" width="15" height="15" fill="{color}"/><text x="{}" y="610" font-size="14">{name}</text>"#,
            x + 22
        )?;
    }
    write!(
        svg,
        r##"<path d="M906 608h{}" stroke="#26322d" stroke-width="3"/><text x="906" y="632" font-size="14">10 tiles</text></g></svg>"##,
        10. * scale
    )?;
    fs::write(output, svg)?;
    Ok(())
}
