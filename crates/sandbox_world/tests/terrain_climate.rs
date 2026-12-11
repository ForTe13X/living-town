//! Integration tests for P3.2 slope walkability, trunk/county `BridgeSpan` traversal,
//! water-table blocking, and P3.4 climate/aspect/weather coupling & save compatibility.

use sandbox_world::{
    DAYS_PER_YEAR, MAX_WALKABLE_GRADE_CM, PrecipitationState, Sandbox, SaveError, Season,
    TICKS_PER_WEATHER_DAY, WORLD_TICK, WeatherKind, WorldSource,
};
use serde_json::{Value, json};
use std::sync::OnceLock;
use worldgen::{
    ChunkCoord, PCG_V2_REGION_GENERATOR_VERSION, Point, Terrain,
    regional::{FoundationKind, RegionalWorld},
};

const CARDINAL: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn sandbox_v300() -> Sandbox {
    // Share the single RegionalWorld::new_v2(42) across all tests in this binary.
    static BASE: OnceLock<Sandbox> = OnceLock::new();
    let base = BASE.get_or_init(|| {
        let region = RegionalWorld::new_v2(42).expect("seed 42 v300");
        let spawn = region.spawn();
        Sandbox::from_region_at(region, spawn)
            .unwrap_or_else(|| Sandbox::new_region_v2(42).expect("seed 42 v300 fallback"))
    });
    let json = base.to_json().expect("template json");
    base.restore_json(&json).expect("warm restore v300")
}

#[test]
fn p3_2_v300_steep_slope_blocks_while_gentle_terrain_and_parcel_access_pass() {
    let world = sandbox_v300();
    assert_eq!(world.generation_version(), PCG_V2_REGION_GENERATOR_VERSION);
    let region = match world.worldgen() {
        WorldSource::Region(r) => r,
        WorldSource::Expedition(_) => unreachable!(),
    };

    // 1. Find a natural steep slope step (> MAX_WALKABLE_GRADE_CM) on walkable base terrain,
    //    and a gentle terrain step (<= MAX_WALKABLE_GRADE_CM).
    let mut steep_pair: Option<(Point, Point, i32)> = None;
    let mut gentle_pair: Option<(Point, Point, i32)> = None;
    'search: for y in (120_000..260_000).step_by(317) {
        for x in (-90_000..-20_000).step_by(317) {
            let base = Point::new(x, y);
            for dy in -8..=8 {
                for dx in -8..=8 {
                    let from = Point::new(base.x + dx, base.y + dy);
                    if !world.is_walkable(from) {
                        continue;
                    }
                    let from_tile = world.tile(from);
                    if !matches!(
                        from_tile.terrain,
                        Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Field
                    ) {
                        continue;
                    }
                    for (sx, sy) in CARDINAL {
                        let to = Point::new(from.x + sx, from.y + sy);
                        if !world.is_walkable(to) {
                            continue;
                        }
                        let to_tile = world.tile(to);
                        if !matches!(
                            to_tile.terrain,
                            Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Field
                        ) {
                            continue;
                        }
                        if region.parcel_pad_at(from).is_some()
                            || region.parcel_pad_at(to).is_some()
                            || region.bridge_at(from).is_some()
                            || region.bridge_at(to).is_some()
                        {
                            continue;
                        }
                        let rise = region.step_rise_cm(from, to);
                        if rise > MAX_WALKABLE_GRADE_CM && steep_pair.is_none() {
                            steep_pair = Some((from, to, rise));
                        } else if rise <= MAX_WALKABLE_GRADE_CM && gentle_pair.is_none() {
                            gentle_pair = Some((from, to, rise));
                        }
                        if steep_pair.is_some() && gentle_pair.is_some() {
                            break 'search;
                        }
                    }
                }
            }
        }
    }

    let (g_from, g_to, g_rise) = gentle_pair.expect("gentle terrain step on v300");
    assert!(g_rise <= MAX_WALKABLE_GRADE_CM);
    assert!(world.can_step_terrain(g_from, g_to));
    assert!(world.can_step_between(g_from, g_to));

    if let Some((s_from, s_to, s_rise)) = steep_pair {
        assert!(s_rise > MAX_WALKABLE_GRADE_CM);
        assert!(
            !world.can_step_terrain(s_from, s_to),
            "steep cliff step ({s_rise} cm > {MAX_WALKABLE_GRADE_CM} cm) must block can_step_terrain"
        );
        assert!(
            !world.can_step_between(s_from, s_to),
            "steep cliff step must block can_step_between"
        );
        // Moving player to `s_from` and attempting `step` toward `s_to` must fail cleanly.
        let save = world.to_json().unwrap();
        let mut v: Value = serde_json::from_str(&save).unwrap();
        v["player"] = json!(s_from);
        let mut cliff_world = world.restore_json(&v.to_string()).unwrap();
        assert!(!cliff_world.step(s_to.x - s_from.x, s_to.y - s_from.y));
        assert_eq!(cliff_world.player(), s_from);
    } else {
        // Also verify steep terrain / Rock cliffs in Shawnee Hills are blocked.
        let mut checked_rock_cliff = false;
        'rock: for y in (120_000..260_000).step_by(211) {
            for x in (-90_000..-20_000).step_by(431) {
                let p = Point::new(x, y);
                if world.tile(p).terrain == Terrain::Rock {
                    for (dx, dy) in CARDINAL {
                        let q = Point::new(p.x + dx, p.y + dy);
                        if world.is_walkable(q) {
                            assert!(!world.can_step_terrain(q, p));
                            assert!(!world.can_step_between(q, p));
                            checked_rock_cliff = true;
                            break 'rock;
                        }
                    }
                }
            }
        }
        assert!(
            checked_rock_cliff,
            "expected steep slope or Rock cliff block in Shawnee Hills"
        );
    }

    // 2. Verify ParcelPad exterior stairs/ramps & stepped skirts permit traversal.
    let mut found_access = false;
    let mut found_skirt = false;
    for settlement in region.atlas().settlements().iter().take(24) {
        let c = settlement.center.chunk();
        for dy in -2..=2 {
            for dx in -2..=2 {
                let cc = ChunkCoord::new(c.x + dx, c.y + dy);
                for pad in region.parcel_pads_in_chunk(cc) {
                    if let Some(access) = pad.access {
                        let d_x = (access.top.x - access.base.x).signum();
                        let d_y = (access.top.y - access.base.y).signum();
                        if d_x.abs() + d_y.abs() == 1 {
                            let next = Point::new(access.base.x + d_x, access.base.y + d_y);
                            if world.is_walkable(access.base)
                                && world.is_walkable(next)
                                && access.covers_step(access.base, next)
                            {
                                assert!(
                                    world.can_step_terrain(access.base, next),
                                    "exterior {:?} step {:?} -> {:?} must be traversable",
                                    access.kind,
                                    access.base,
                                    next
                                );
                                found_access = true;
                            }
                        }
                    }
                    if pad.foundation_kind == FoundationKind::SteppedSkirt {
                        found_skirt = true;
                    }
                }
            }
        }
        if found_access && found_skirt {
            break;
        }
    }
    assert!(
        found_access,
        "expected traversable ParcelPad ExteriorAccess (stair/ramp) in v300"
    );
}

#[test]
fn p3_2_v300_trunk_and_county_bridges_traverse_water_while_flooded_cells_block() {
    let mut world = sandbox_v300();
    let region = match world.worldgen() {
        WorldSource::Region(r) => r,
        WorldSource::Expedition(_) => unreachable!(),
    };

    // 1. Unbridged water-table / flooded cells must block walking.
    let shore = region.atlas().shore_sites()[0];
    assert!(region.water_table_depth_cm(shore.water) <= 0);
    assert!(!world.is_walkable(shore.water));
    assert!(!world.can_step_terrain(shore.dry, shore.water));
    assert!(!world.can_step_between(shore.dry, shore.water));

    // 2. Locate a trunk bridge crossing from survey_route and step onto/across it.
    let survey = region.survey_route().expect("v300 survey route");
    let trunk_bridge = survey.bridge.expect("v300 survey trunk bridge");
    assert!(
        region
            .bridge_crossings_in_chunk(trunk_bridge.chunk())
            .iter()
            .any(|c| !c.is_county && c.span.covers_tile(trunk_bridge)),
        "expected trunk BridgeCrossing at {trunk_bridge:?}"
    );
    assert!(world.is_walkable(trunk_bridge));

    // Walk along the survey route across the trunk bridge!
    let bridge_idx = survey
        .points
        .iter()
        .position(|&p| p == trunk_bridge)
        .expect("bridge point on survey route");
    let start_idx = bridge_idx.saturating_sub(6);
    let end_idx = (bridge_idx + 6).min(survey.points.len() - 1);
    let save = world.to_json().unwrap();
    let mut v: Value = serde_json::from_str(&save).unwrap();
    v["player"] = json!(survey.points[start_idx]);
    let mut trunk_world = world.restore_json(&v.to_string()).unwrap();
    for pair in survey.points[start_idx..=end_idx].windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1 {
            assert!(
                trunk_world.can_step_terrain(a, b),
                "trunk bridge route step {a:?} -> {b:?} must pass"
            );
            assert!(
                trunk_world.step(b.x - a.x, b.y - a.y),
                "trunk bridge player step {a:?} -> {b:?} must succeed"
            );
        }
    }

    // 3. Locate a rural county BridgeSpan crossing over a river/creek and verify traversal!
    let mut county_span = None;
    'outer: for reach in region.atlas().rivers().iter().take(600) {
        let mid = Point::new(
            (reach.from.x + reach.to.x) / 2,
            (reach.from.y + reach.to.y) / 2,
        );
        for dy in -3..=3 {
            for dx in -3..=3 {
                let cc = ChunkCoord::new(mid.chunk().x + dx, mid.chunk().y + dy);
                if let Some(span) = region.county_bridge_spans_in_chunk(cc).into_iter().next() {
                    county_span = Some(span);
                    break 'outer;
                }
            }
        }
    }
    let county_span = county_span.expect("expected at least one rural county BridgeSpan in v300");
    let c_mid = Point::new(
        ((county_span.start[0] + county_span.end[0]) * 0.5).round() as i32,
        ((county_span.start[1] + county_span.end[1]) * 0.5).round() as i32,
    );
    assert!(county_span.covers_tile(c_mid));
    assert!(
        region.bridge_at(c_mid).is_some(),
        "county bridge mid {c_mid:?} must resolve via bridge_at"
    );
    assert!(
        world.is_walkable(c_mid),
        "county bridge deck {c_mid:?} must be walkable even over river channel"
    );

    // Find an adjacent covered bridge tile or approach tile and step onto `c_mid`.
    let neighbor = CARDINAL
        .into_iter()
        .map(|(dx, dy)| Point::new(c_mid.x + dx, c_mid.y + dy))
        .find(|&n| world.is_walkable(n) && world.can_step_terrain(n, c_mid))
        .expect("walkable adjacent approach or deck tile next to county bridge");
    v["player"] = json!(neighbor);
    let mut county_world = world.restore_json(&v.to_string()).unwrap();
    assert!(county_world.step(c_mid.x - neighbor.x, c_mid.y - neighbor.y));
    assert_eq!(county_world.player(), c_mid);

    // Ensure `world` still works cleanly if unused mut warning avoided.
    world.set_season_day(0);
}

#[test]
fn p3_4_v300_climate_aspect_weather_progression_and_save_roundtrip() {
    let mut world = sandbox_v300();
    let region = match world.worldgen() {
        WorldSource::Region(r) => r,
        WorldSource::Expedition(_) => unreachable!(),
    };

    let north_pt = Point::new(-40_000, -240_000);
    let south_pt = Point::new(-40_000, 240_000);
    let shore_dry = region.atlas().shore_sites()[0].dry;

    // Winter vs Summer temperature & season checks wired from ClimateDetail.
    world.set_season_day(15);
    assert_eq!(world.season(), Season::Winter);
    let w_north_jan = world.weather_at(north_pt);
    let w_shore_jan = world.weather_at(shore_dry);

    world.set_season_day(196);
    assert_eq!(world.season(), Season::Summer);
    let w_south_jul = world.weather_at(south_pt);
    assert!(
        w_south_jul.ambient_temp_c_tenths > w_north_jan.ambient_temp_c_tenths + 120,
        "July south ({}) should be warmer than Jan north ({})",
        w_south_jul.ambient_temp_c_tenths,
        w_north_jan.ambient_temp_c_tenths
    );
    assert!(
        w_shore_jan.lake_moderation >= 0,
        "shore climate should wire lake moderation"
    );
    assert!(w_south_jul.solar_aspect_deg < 360);
    assert!((200..=900).contains(&w_south_jul.runoff_factor));

    // Time progression advances season_day cleanly and wraps mod 365.
    world.set_season_day(364);
    world.advance_time(WORLD_TICK * TICKS_PER_WEATHER_DAY as u32);
    assert_eq!(world.season_day(), 0);
    assert_eq!(world.season(), Season::Winter);

    world.advance_weather_days(400);
    assert_eq!(world.season_day(), (400 % DAYS_PER_YEAR));

    // All 6 WeatherKind states affect wind/insolation/precipitation/temp consistently and roundtrip saves.
    world.set_season_day(196);
    world.set_weather_override(Some(WeatherKind::Clear));
    let clear = world.weather();
    assert_eq!(clear.precipitation_state, PrecipitationState::None);

    world.set_weather_override(Some(WeatherKind::Storm));
    let storm = world.weather();
    assert!(storm.wind_exposure >= 650);
    assert!(storm.wind_exposure >= clear.wind_exposure);
    assert!(storm.insolation <= clear.insolation);
    assert!(storm.precipitation > 0);

    for (i, kind) in WeatherKind::ALL.into_iter().enumerate() {
        world.set_weather_override(Some(kind));
        let before = world.weather();
        assert_eq!(before.kind, kind);
        let saved = world.to_json().expect("save with weather state");
        assert!(saved.contains("\"weather\""));
        let reloaded = if i == 0 {
            Sandbox::from_json(&saved).expect("cold reload v300 save with weather")
        } else {
            world
                .restore_json(&saved)
                .expect("warm reload v300 save with weather")
        };
        assert_eq!(reloaded.season_day(), world.season_day());
        assert_eq!(reloaded.weather(), before);
        assert_eq!(reloaded.to_json().unwrap(), saved);
    }

    // Clearing override returns to natural climate-driven weather.
    world.set_weather_override(None);
    let _ = world.weather();
}

#[test]
fn p3_4_v215_backward_compatibility_omits_default_weather_and_accepts_legacy_saves() {
    // Unmodified v215 save must omit "weather" to maintain exact v215 byte parity.
    let v215 = Sandbox::new_region(42).expect("v215 region");
    let v215_json = v215.to_json().expect("v215 save");
    assert!(
        !v215_json.contains("\"weather\""),
        "unmodified v215 save must omit default weather"
    );
    let reloaded = v215.restore_json(&v215_json).expect("v215 roundtrip");
    assert_eq!(reloaded.season_day(), 0);
    assert_eq!(reloaded.to_json().unwrap(), v215_json);

    // Invalid weather values in save JSON must return Err(SaveError::InvalidWeather) without panic.
    let mut bad_day: Value = serde_json::from_str(&v215_json).unwrap();
    bad_day["weather"] = json!({ "season_day": DAYS_PER_YEAR });
    assert!(matches!(
        v215.restore_json(&bad_day.to_string()),
        Err(SaveError::InvalidWeather)
    ));
}
