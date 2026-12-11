use worldgen::{
    Point,
    region::{
        CLIMATE_CELL_METRES, MoistureRegime, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y,
        REGION_WIDTH, RegionAtlas,
    },
};

const EAST: i32 = REGION_MIN_X + REGION_WIDTH;
const SOUTH: i32 = REGION_MIN_Y + REGION_HEIGHT;

#[test]
fn climate_initialization_and_query_order_preserve_regional_geography() {
    let cold = RegionAtlas::with_connected_lakes(42);
    let alternate = RegionAtlas::with_connected_lakes(42);
    let probes = [
        Point::new(REGION_MIN_X, REGION_MIN_Y),
        Point::new(EAST - 1, REGION_MIN_Y),
        Point::new(REGION_MIN_X, SOUTH - 1),
        Point::new(EAST - 1, SOUTH - 1),
        Point::new(-32_777, -16_145),
        Point::new(-1, -1),
        Point::new(0, 0),
        Point::new(75_200, 159_400),
        cold.settlements()[0].center,
        cold.rivers()[0].from,
    ];
    let original = probes.map(|p| (cold.sample(p), cold.is_dry_ground(p)));
    let first = probes.map(|p| cold.climate_at(p).unwrap());
    for (index, &probe) in probes.iter().enumerate().rev() {
        assert_eq!(alternate.climate_at(probe), Some(first[index]));
    }
    assert_eq!(
        original,
        probes.map(|p| (cold.sample(p), cold.is_dry_ground(p)))
    );
    assert_eq!(cold.settlements(), alternate.settlements());
    assert_eq!(cold.roads(), alternate.roads());
    assert_eq!(cold.rivers(), alternate.rivers());

    for outside in [
        Point::new(REGION_MIN_X - 1, 0),
        Point::new(EAST, 0),
        Point::new(0, REGION_MIN_Y - 1),
        Point::new(0, SOUTH),
        Point::new(i32::MIN, i32::MAX),
    ] {
        assert!(cold.climate_at(outside).is_none());
    }
}

#[test]
fn signed_cell_centers_and_shared_boundaries_have_the_same_bilinear_field() {
    let atlas = RegionAtlas::new(731);
    let d = CLIMATE_CELL_METRES;
    for (x, y) in [
        (REGION_MIN_X, REGION_MIN_Y),
        (-2 * d, -2 * d),
        (-d, -d),
        (-d, 0),
        (0, -d),
        (d, d),
        (EAST - 2 * d, SOUTH - 2 * d),
    ] {
        let corners = [(x, y), (x + d, y), (x, y + d), (x + d, y + d)]
            .map(|(x, y)| atlas.climate_at(Point::new(x, y)).unwrap());
        let center = atlas.climate_at(Point::new(x + d / 2, y + d / 2)).unwrap();
        assert_eq!(
            center.moisture,
            (corners.iter().map(|p| p.moisture).sum::<u16>() + 2) / 4
        );
        assert_eq!(
            center.temperature,
            (corners.iter().map(|p| p.temperature).sum::<u16>() + 2) / 4
        );
        let near = atlas.climate_at(Point::new(x + d - 1, y + d / 2)).unwrap();
        let edge = atlas.climate_at(Point::new(x + d, y + d / 2)).unwrap();
        let far = atlas.climate_at(Point::new(x + d + 1, y + d / 2)).unwrap();
        assert!(near.moisture.abs_diff(edge.moisture) <= 1);
        assert!(far.moisture.abs_diff(edge.moisture) <= 1);
        assert!(near.temperature.abs_diff(edge.temperature) <= 1);
        assert!(far.temperature.abs_diff(edge.temperature) <= 1);
        let north = atlas.climate_at(Point::new(x + d / 2, y + d - 1)).unwrap();
        let edge = atlas.climate_at(Point::new(x + d / 2, y + d)).unwrap();
        let south = atlas.climate_at(Point::new(x + d / 2, y + d + 1)).unwrap();
        assert!(north.moisture.abs_diff(edge.moisture) <= 1);
        assert!(south.moisture.abs_diff(edge.moisture) <= 1);
        assert!(north.temperature.abs_diff(edge.temperature) <= 1);
        assert!(south.temperature.abs_diff(edge.temperature) <= 1);
    }
}

#[test]
fn ordinary_seed_ranges_include_dry_mesic_damp_and_latitude_contrasts() {
    let mut seed_probe = Vec::new();
    for seed in [42, 731, 20261117, 0] {
        let atlas = RegionAtlas::with_connected_lakes(seed);
        let mut min_moisture = u16::MAX;
        let mut max_moisture = 0;
        let mut counts = [0; 3];
        for y in (REGION_MIN_Y + 3_500..SOUTH).step_by(12_000) {
            for x in (REGION_MIN_X + 5_500..EAST).step_by(12_000) {
                let sample = atlas.climate_at(Point::new(x, y)).unwrap();
                assert!(sample.temperature <= 1_000 && sample.moisture <= 1_000);
                let index = match sample.regime {
                    MoistureRegime::Dry => {
                        assert!(sample.moisture < 400);
                        0
                    }
                    MoistureRegime::Mesic => {
                        assert!((400..600).contains(&sample.moisture));
                        1
                    }
                    MoistureRegime::Damp => {
                        assert!(sample.moisture >= 600);
                        2
                    }
                };
                counts[index] += 1;
                min_moisture = min_moisture.min(sample.moisture);
                max_moisture = max_moisture.max(sample.moisture);
            }
        }
        assert!(
            counts.into_iter().all(|count| count >= 100),
            "seed {seed}: {counts:?}"
        );
        assert!(min_moisture <= 280 && max_moisture >= 700, "seed {seed}");
        for x in [-90_731, -37_150, 12_550, 89_442] {
            let north = atlas
                .climate_at(Point::new(x, REGION_MIN_Y + 13_000))
                .unwrap();
            let south = atlas.climate_at(Point::new(x, SOUTH - 13_000)).unwrap();
            assert!(south.temperature >= north.temperature + 125, "seed {seed}");
        }
        seed_probe.push(atlas.climate_at(Point::new(-28_450, 76_115)).unwrap());
    }
    assert!(seed_probe.windows(2).all(|pair| pair[0] != pair[1]));
}
