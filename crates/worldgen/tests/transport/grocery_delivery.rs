use std::{collections::BTreeSet, f64::consts::TAU};

use worldgen::{
    Point, Terrain,
    regional::{
        CompoundGrocery, CompoundGroceryDelivery, CompoundGroceryKind,
        GROCERY_DELIVERY_REGION_GENERATOR_VERSION, GROCERY_HANDLING_REGION_GENERATOR_VERSION,
        GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION, GroceryCourtSurface, GroceryDeliveryKind,
        GroceryVanPose, RegionalWorld, TractCompound,
    },
};

#[test]
fn grocery_delivery_fits_a_driven_sweep_and_signed_walk_on_retained_grade() {
    let mut fit_kinds = [0; 2];
    let mut fit_layouts = [0; 2];
    let mut rejected = 0;
    for seed in [42, 731] {
        let world =
            RegionalWorld::with_version(seed, GROCERY_DELIVERY_REGION_GENERATOR_VERSION).unwrap();
        let archived =
            RegionalWorld::with_version(seed, GROCERY_HANDLING_REGION_GENERATOR_VERSION).unwrap();
        let mut found = BTreeSet::new();
        let mut representatives = [[None; 2]; 2];
        for compound in world.tract_compounds().chain(world.highstreet_compounds()) {
            let shop = compound.produce.entrance;
            if !found.insert(shop) {
                continue;
            }
            let plan = world
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|p| p.id == shop)
                .unwrap();
            let grade = plan.resolved_storeys.as_deref().unwrap().floor(0).unwrap();
            let Some(grocery) = world.compound_grocery(&plan, grade) else {
                continue;
            };
            assert!(
                archived
                    .compound_grocery_delivery(&plan, &grocery)
                    .is_none()
            );
            let Some(delivery) = world.compound_grocery_delivery(&plan, &grocery) else {
                rejected += 1;
                continue;
            };
            let layout = usize::from(grocery.kind == CompoundGroceryKind::Extended);
            let access = usize::from(delivery.kind == GroceryDeliveryKind::SideReceiving);
            fit_layouts[layout] += 1;
            fit_kinds[access] += 1;
            let bay = delivery.route[delivery.bay_index];
            representatives[layout][access].get_or_insert((
                shop,
                bay,
                delivery.unload_stand,
                delivery.unload_route.len(),
            ));
            audit(&world, compound, &grocery, &delivery);
        }
        println!(
            "seed {seed} cumulative models {fit_layouts:?}, accesses {fit_kinds:?}, fallback {rejected}; visits {representatives:?}"
        );
    }
    assert!(fit_layouts.iter().all(|&count| count > 0));
    assert!(fit_kinds[0] > 0);
    assert!(rejected > 0);
}

#[test]
fn signed_service_courts_keep_the_sidewalk_and_retained_parcel_geometry() {
    let mut layouts = [0; 2];
    for seed in [42, 731] {
        let current =
            RegionalWorld::with_version(seed, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION)
                .unwrap();
        let archived =
            RegionalWorld::with_version(seed, GROCERY_DELIVERY_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(archived.grocery_service_courts().count(), 0);
        let mut chunks = std::collections::BTreeMap::new();
        let mut courts = 0;
        for compound in current.highstreet_compounds() {
            let shop = compound.produce.entrance;
            let plan = current
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|p| p.id == shop)
                .unwrap();
            let ground = plan.resolved_storeys.as_deref().unwrap().floor(0).unwrap();
            let Some(grocery) = current.compound_grocery(&plan, ground) else {
                continue;
            };
            assert_eq!(
                archived.compound_for_building(shop).unwrap(),
                compound,
                "underlying plan changed at {shop:?}"
            );
            let before = archived.compound_grocery_delivery(&plan, &grocery);
            let fit = current.compound_grocery_delivery(&plan, &grocery);
            let Some(court) = current.grocery_service_court(shop) else {
                assert_eq!(fit, before);
                continue;
            };
            assert!(before.is_none());
            let fit = fit.unwrap();
            assert_eq!(fit, court.delivery);
            assert_eq!(fit.kind, GroceryDeliveryKind::ServiceCourt);
            audit(&current, compound, &grocery, &fit);
            layouts[usize::from(grocery.kind == CompoundGroceryKind::Extended)] += 1;
            courts += 1;

            let signed_crossing: Vec<_> = court
                .surfaces
                .iter()
                .filter(|(_, surface)| *surface == GroceryCourtSurface::Crossing)
                .map(|&(point, _)| point)
                .collect();
            assert_eq!(fit.crossing, signed_crossing);
            let [dx, dy] = court.outward;
            let mut rows = [0; 2];
            for &point in &fit.crossing {
                let depth = (point.x - court.sidewalk.x) * dx + (point.y - court.sidewalk.y) * dy;
                assert!((0..=1).contains(&depth));
                rows[depth as usize] += 1;
                assert!((0..fit.bay_index).any(|edge| fit.vehicle_yield_at(edge, point)));
                assert!(
                    (fit.bay_index..fit.route.len() - 1)
                        .any(|edge| fit.vehicle_yield_at(edge, point))
                );
                assert!(!fit.vehicle_hull_at(fit.bay_index, point));
            }
            assert_eq!(rows[0], 3);
            assert!((3..=4).contains(&rows[1]));
            assert!(fit.vehicle_hull_at(fit.bay_index, fit.route[fit.bay_index].point));
            assert_eq!(
                current.grocery_service_court_at(fit.unload_stand),
                Some((court, GroceryCourtSurface::Apron))
            );
            for &(point, role) in &court.surfaces {
                assert_eq!(current.grocery_service_court_at(point), Some((court, role)));
                assert_eq!(current.tile(point).terrain, Terrain::Pavement);
                assert_eq!(current.tile(point), archived.tile(point));
                assert_eq!(
                    chunks
                        .entry(point.chunk())
                        .or_insert_with(|| current.chunk(point.chunk()))
                        .tile(point),
                    Some(current.tile(point))
                );
            }
        }
        println!("seed {seed}: {courts} new service courts, cumulative layouts {layouts:?}");
        assert!(courts >= 18, "too few side courts on seed {seed}");
    }
    assert!(layouts.into_iter().all(|count| count > 0));
}

fn audit(
    world: &RegionalWorld,
    compound: &TractCompound,
    grocery: &CompoundGrocery,
    delivery: &CompoundGroceryDelivery,
) {
    let bay_index = delivery.bay_index;
    let route = &delivery.route;
    assert!(bay_index > 2 && route.len() == 2 * bay_index + 1);
    assert!(route.iter().eq(route.iter().rev()));
    let bay = route[bay_index];
    assert_eq!(bay.heading % 16_384, 0);
    let [x, y, theta] = decode(bay);
    let [sx, sy] = [-theta.sin(), theta.cos()];
    assert!((x + sx * 2.82 - f64::from(delivery.unload_stand.x)).abs() < 0.001);
    assert!((y + sy * 2.82 - f64::from(delivery.unload_stand.y)).abs() < 0.001);
    assert_eq!(world.tile(route[0].point).terrain, Terrain::Road);
    assert_eq!(
        world.compound_at(delivery.unload_stand).unwrap().id,
        compound.id
    );
    for &p in &delivery.bay_cells {
        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
        assert!(compound.service_lane.binary_search(&p).is_err());
        match delivery.kind {
            GroceryDeliveryKind::ServiceLane => assert!(world.parking_pavement_at(p)),
            GroceryDeliveryKind::SideReceiving | GroceryDeliveryKind::ServiceCourt => {
                assert!(compound.receiving_apron.binary_search(&p).is_ok())
            }
        }
    }

    let mut saw_turn = false;
    let mut audited = BTreeSet::new();
    for pair in route[bay_index..].windows(2) {
        let [x0, y0, h0] = decode(pair[0]);
        let [x1, y1, h1] = decode(pair[1]);
        let turn = (h1 - h0 + TAU * 1.5).rem_euclid(TAU) - TAU / 2.;
        assert!(turn.abs() < TAU / 24.);
        saw_turn |= turn.abs() > 0.01;
        let [dx, dy] = [x1 - x0, y1 - y0];
        assert!(dx.hypot(dy) < 1.01);
        let midpoint = h0 + turn / 2.;
        assert!(dx * midpoint.sin() - dy * midpoint.cos() > 0.);
        // The independent audit samples four times as densely as the fitter.
        for n in 0..=32 {
            let t = f64::from(n) / 32.;
            let [cx, cy] = [x0 + dx * t, y0 + dy * t];
            let (hx, hy) = (h0 + turn * t).sin_cos();
            for x in cx.round() as i32 - 3..=cx.round() as i32 + 3 {
                for y in cy.round() as i32 - 3..=cy.round() as i32 + 3 {
                    let [px, py] = [f64::from(x) - cx, f64::from(y) - cy];
                    let (length, width) = (2.45, 1.15);
                    let projected_half = (hx.abs() + hy.abs()) * 0.5;
                    if px.abs() >= 0.5 + length * hx.abs() + width * hy.abs()
                        || py.abs() >= 0.5 + length * hy.abs() + width * hx.abs()
                        || (px * hx - py * hy).abs() >= length + projected_half
                        || (px * hy + py * hx).abs() >= width + projected_half
                    {
                        continue;
                    }
                    let p = Point::new(x, y);
                    if !audited.insert(p) {
                        continue;
                    }
                    assert!(matches!(
                        world.tile(p).terrain,
                        Terrain::Pavement | Terrain::Road
                    ));
                    assert!(world.tile(p).feature.is_none());
                    assert!(world.building_id_at(p).is_none());
                    assert!(!world.ground_detail_blocks_at(p));
                    assert!(compound.public_approach.binary_search(&p).is_err());
                    let [fx, fy] = compound.forward;
                    for park in compound.parking_bays {
                        let [qx, qy] = [p.x - park.x, p.y - park.y];
                        assert!((qx * fx + qy * fy).abs() > 2 || (qx * fy - qy * fx).abs() > 1);
                    }
                }
            }
        }
    }
    assert!(saw_turn);

    let walk = &delivery.unload_route;
    assert_eq!(walk[0], delivery.unload_stand);
    assert!(walk.ends_with(&grocery.receiving_route));
    assert_eq!(walk.last(), Some(&grocery.receiving.stand));
    assert!(
        walk.windows(2)
            .all(|p| p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y) == 1)
    );
    for &p in walk.iter().take_while(|&&p| p != grocery.rear_door) {
        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
        assert!(world.tile(p).feature.is_none());
        assert!(!world.ground_detail_blocks_at(p));
        let [dx, dy] = [f64::from(p.x) - x, f64::from(p.y) - y];
        assert!((dx * sx + dy * sy).abs() >= 2.59 || (dx * sy - dy * sx).abs() >= 1.29);
    }
}

fn decode(pose: GroceryVanPose) -> [f64; 3] {
    [
        f64::from(pose.point.x) + f64::from(pose.offset_mm[0]) / 1000.,
        f64::from(pose.point.y) + f64::from(pose.offset_mm[1]) / 1000.,
        f64::from(pose.heading) * TAU / 65_536.,
    ]
}
