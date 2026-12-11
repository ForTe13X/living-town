use worldgen::{
    Point, Terrain,
    regional::{AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION, CoachBaySurface, RegionalWorld},
};

#[test]
fn bay_leads_share_an_exact_tangent_and_clear_the_retained_street() {
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        let bay = world.airport_coach_bays().next().unwrap();
        let leads = world.airport_coach_street_leads(bay.bus).unwrap();
        assert!(leads.iter().all(|direction| !direction.is_empty()));
        for (index, direction) in leads.iter().enumerate() {
            for lead in direction {
                let interface = if index == 0 {
                    lead.positions_mm.len() - 1
                } else {
                    0
                };
                assert_eq!(
                    lead.positions_mm[interface],
                    [bay.joins[index].x * 1000, bay.joins[index].y * 1000]
                );
                assert_eq!(
                    lead.headings[interface],
                    bay.forward.map(|axis| axis * 1_000_000)
                );
                let extent = lead.footprint_cells();
                assert!(extent.len() > 20);
                assert!(extent.into_iter().all(|point| {
                    let terrain = world.tile(point).terrain;
                    !world.ground_detail_blocks_at(point)
                        && (terrain == Terrain::Road
                            || (terrain == Terrain::Pavement
                                && world.airport_coach_surface_at(point)
                                    == Some(CoachBaySurface::Crossing)))
                }));
            }
        }
        let [a, b] = bay.joins;
        let count = (a.x.min(b.x) - 14..=a.x.max(b.x) + 14)
            .flat_map(|x| (a.y.min(b.y) - 14..=a.y.max(b.y) + 14).map(move |y| Point::new(x, y)))
            .filter(|&point| {
                let Some(soil) = world.airport_coach_soil_at(point) else {
                    return false;
                };
                assert!(matches!(soil, Terrain::Grass | Terrain::Field));
                assert_eq!(
                    world.airport_coach_surface_at(point),
                    Some(CoachBaySurface::Drive)
                );
                assert_eq!(world.tile(point).terrain, Terrain::Road);
                true
            })
            .count();
        assert!(count >= 70);
    }
}

#[test]
fn archived_bays_keep_their_surface_and_original_survey_entry() {
    let world =
        RegionalWorld::with_version(42, AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION).unwrap();
    let bay = world.airport_coach_bays().next().unwrap();
    assert!(world.airport_coach_street_leads(bay.bus).is_none());
    assert_eq!(
        world.airport_coach_surface_at(bay.boarding),
        Some(CoachBaySurface::Landing)
    );
    assert!(
        bay.surfaces_in_chunk(bay.boarding.chunk())
            .all(|(point, _)| world.airport_coach_soil_at(point).is_none())
    );
}
