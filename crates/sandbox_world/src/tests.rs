use super::*;
use serde_json::{Value, json};
use std::collections::VecDeque;
use worldgen::Terrain;
use worldgen::storeys::{FloorCellKind, plan_building};

const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[test]
fn shop_restore_reuses_only_matching_scenery() {
    let mut current = Sandbox::new(52);
    let center = current.player.chunk();
    current.update_stream(1);
    assert!(current.has_resident_chunk(center));
    let mut loaded = Sandbox::from_shared_source(current.shared_worldgen());
    let within = current.player;
    let pos = StoreyPosition {
        point: within,
        level: 0,
    };
    let mut unrelated = Sandbox::new(52);
    assert!(!unrelated.adopt_matching_scenery(&mut current));
    loaded.player_level = 1;
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.player_level = 0;
    loaded.player.x += worldgen::CHUNK_SIZE;
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.player = within;
    loaded.opened_doors.insert(within);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.opened_doors.clear();
    loaded.opened_storey_doors.insert(pos);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.opened_storey_doors.clear();
    loaded.changed_door_locks.insert(pos);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.changed_door_locks.clear();
    loaded.closed_curtains.insert(pos);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.closed_curtains.clear();
    loaded.emptied_caches.insert(within);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.emptied_caches.clear();
    loaded.relay_active = !current.relay_active;
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.relay_active = current.relay_active;
    loaded.pinned_legacy_building = Some(within);
    assert!(!loaded.adopt_matching_scenery(&mut current));
    loaded.pinned_legacy_building = current.pinned_legacy_building;
    loaded.clock_start_minute = 123;
    assert!(loaded.adopt_matching_scenery(&mut current));
    assert!(loaded.has_resident_chunk(center));
    assert_eq!(loaded.clock_start_minute, 123);
    assert!(!current.has_resident_chunk(center));
}

fn neighbours(point: Point) -> impl Iterator<Item = Point> {
    DIRECTIONS
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn approach(world: &mut Sandbox, target: Point, stop_adjacent: bool) {
    let start = world.player();
    let mut visited = BTreeMap::from([(start, start)]);
    let mut work = VecDeque::from([start]);
    let finish = loop {
        let point = work.pop_front().expect("a traversable route to the target");
        if (stop_adjacent && neighbours(target).any(|next| next == point))
            || (!stop_adjacent && point == target)
        {
            break point;
        }
        for next in neighbours(point) {
            let in_search_window = next.x >= start.x.min(target.x) - 24
                && next.x <= start.x.max(target.x) + 24
                && next.y >= start.y.min(target.y) - 24
                && next.y <= start.y.max(target.y) + 24;
            if in_search_window
                && world.can_step_between(point, next)
                && !visited.contains_key(&next)
            {
                visited.insert(next, point);
                work.push_back(next);
            }
        }
    };
    let mut cursor = finish;
    let mut path = Vec::new();
    while cursor != start {
        path.push(cursor);
        cursor = visited[&cursor];
    }
    for next in path.into_iter().rev() {
        let here = world.player();
        assert!(world.step(next.x - here.x, next.y - here.y));
    }
    assert_eq!(world.player(), finish);
}

#[test]
fn loading_respects_priority_and_budget_across_negative_chunk_boundary() {
    let mut world = Sandbox::new(42);
    let origin = world.player().chunk();
    assert_eq!(world.update_stream(0), StreamDelta::default());
    let first = world.update_stream(1);
    assert_eq!(first.loaded, [origin]);
    assert!(first.removals.is_empty());

    let next = world.update_stream(2);
    assert_eq!(next.loaded.len(), 2);
    assert!(next.removals.is_empty());
    for coord in next.loaded {
        assert_eq!(coord.x.abs_diff(origin.x) + coord.y.abs_diff(origin.y), 1);
    }
    assert_eq!(
        world.update_stream(usize::MAX).loaded.len(),
        MAX_RESIDENT_CHUNKS - 3
    );
    assert_eq!(world.resident().len(), MAX_RESIDENT_CHUNKS);

    // The initial road junction crosses the x=0 chunk seam.
    let before = world.player();
    let destination = Point::new(-1, before.y);
    approach(&mut world, destination, false);
    let new_center = world.player().chunk();
    assert_eq!(new_center.x, -1);
    // Crossing one chunk retains the trailing edge inside `UNLOAD_RADIUS = STREAM_RADIUS + 1`.
    let keep_hysteresis = world.update_stream(0);
    assert!(keep_hysteresis.removals.is_empty());
    assert!(keep_hysteresis.loaded.is_empty());

    let refill = world.update_stream(1);
    assert_eq!(refill.loaded.len(), 1);
    assert_eq!(
        refill.loaded[0],
        ChunkCoord::new(new_center.x - STREAM_RADIUS, new_center.y)
    );
    assert_eq!(world.update_stream(usize::MAX).loaded.len(), 4);
    assert_eq!(
        world.resident().len(),
        MAX_RESIDENT_CHUNKS + (2 * STREAM_RADIUS as usize + 1)
    );
    assert!(world.resident().len() <= MAX_RETAINED_CHUNKS);
    assert_eq!(world.update_stream(1), StreamDelta::default());

    // Moving another chunk west puts `origin.x + STREAM_RADIUS` beyond `UNLOAD_RADIUS`, evicting it.
    let west_two = (-35..=35)
        .map(|y| Point::new(-CHUNK_SIZE - 1, y))
        .find(|point| world.tile(*point).terrain == Terrain::Road && world.is_walkable(*point))
        .expect("the west road crosses chunk x = -2");
    approach(&mut world, west_two, false);
    assert_eq!(world.player().chunk().x, -2);
    let evict_only = world.update_stream(0);
    assert_eq!(evict_only.removals.len(), 2 * STREAM_RADIUS as usize + 1);
    assert!(evict_only.loaded.is_empty());
    assert!(
        evict_only
            .removals
            .iter()
            .all(|coord| coord.x == origin.x + STREAM_RADIUS)
    );
}

#[test]
fn interaction_edits_survive_chunk_eviction_and_save_reload() {
    let mut world = Sandbox::new(42);
    let door = world.first_outpost();
    let supply = world.supply();
    let relay = world.relay();

    assert_eq!(world.interact(relay), ActionResult::OutOfReach);
    assert_eq!(
        world.interact(Point::new(i32::MIN, i32::MAX)),
        ActionResult::OutOfReach
    );
    assert!(!world.step(i32::MIN, i32::MAX));
    assert!(!world.step(1, 1));
    assert_eq!(world.player(), world.worldgen().spawn());

    approach(&mut world, relay, true);
    assert_eq!(world.interact(relay), ActionResult::NeedsSupply);
    assert!(!world.relay_active());
    approach(&mut world, door, true);
    world.update_stream(usize::MAX);
    let outside = world.player();
    assert_eq!(world.tile(door).feature, Some(Feature::Door));
    assert!(!world.step(door.x - outside.x, door.y - outside.y));
    assert_eq!(world.player(), outside);
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    assert!(world.step(door.x - outside.x, door.y - outside.y));
    assert_eq!(world.interact(door), ActionResult::DoorOccupied);
    assert!(world.step(outside.x - door.x, outside.y - door.y));
    assert_eq!(world.interact(door), ActionResult::DoorClosed);
    assert!(!world.is_walkable(door));
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    approach(&mut world, supply, true);
    assert_eq!(world.interact(supply), ActionResult::SupplyCollected);
    assert_eq!(world.interact(supply), ActionResult::EmptyCache);
    assert_eq!(world.supplies(), 1);
    assert_eq!(world.tile(supply).feature, None);
    assert_eq!(
        world.resident()[&supply.chunk()]
            .tile(supply)
            .unwrap()
            .feature,
        Some(Feature::Supply)
    );

    let far_west = (-35..=35)
        .map(|y| Point::new(-4 * CHUNK_SIZE, y))
        .find(|point| world.tile(*point).terrain == Terrain::Road && world.is_walkable(*point))
        .expect("the west road crosses a distant chunk");
    approach(&mut world, far_west, false);
    let eviction = world.update_stream(1);
    assert!(eviction.removals.contains(&door.chunk()));
    assert!(!world.resident().contains_key(&supply.chunk()));
    assert!(world.door_open(door));
    assert!(world.cache_empty(supply));
    assert!(world.is_walkable(door));
    assert_eq!(world.tile(supply).feature, None);

    let saved = world.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&saved).unwrap();
    assert!(loaded.resident().is_empty());
    assert_eq!(loaded.seed(), world.seed());
    assert_eq!(loaded.player(), far_west);
    assert_eq!(loaded.to_json().unwrap(), saved);
    approach(&mut loaded, door, true);
    let reloaded = loaded.update_stream(usize::MAX);
    assert!(reloaded.loaded.contains(&door.chunk()));
    assert!(loaded.is_walkable(door));
    assert_eq!(loaded.tile(supply).feature, None);

    approach(&mut loaded, relay, true);
    assert_eq!(loaded.interact(relay), ActionResult::RelayActivated);
    assert_eq!(loaded.interact(relay), ActionResult::AlreadyActive);
    assert_eq!(loaded.supplies(), 0);
    let resumed = Sandbox::from_json(&loaded.to_json().unwrap()).unwrap();
    assert!(resumed.relay_active());
    assert_eq!(resumed.supplies(), 0);
    assert!(resumed.cache_empty(supply));
}

#[test]
fn route_prefetch_retains_the_core_and_caps_forward_columns() {
    let mut world = Sandbox::new(731);
    let start = world.player();
    let center = start.chunk();
    let ahead = Point::new(start.x - 48, start.y - 1);
    world.update_stream_ahead(usize::MAX, Some(ahead), None);
    assert_eq!(world.resident().len(), MAX_DRIVE_CHUNKS);
    for dx in -STREAM_RADIUS..=STREAM_RADIUS {
        for dy in -STREAM_RADIUS..=STREAM_RADIUS {
            assert!(
                world
                    .resident()
                    .contains_key(&ChunkCoord::new(center.x + dx, center.y + dy))
            );
        }
    }
    assert!(
        world
            .resident()
            .contains_key(&ChunkCoord::new(center.x - STREAM_RADIUS - 2, center.y))
    );
    // Clearing lookahead evicts the outer prefetch column (`STREAM_RADIUS + 2`) beyond `UNLOAD_RADIUS`
    // while retaining the inner hysteresis column (`UNLOAD_RADIUS = STREAM_RADIUS + 1`).
    let dropped = world.update_stream(0);
    assert_eq!(dropped.removals.len(), 3);
    assert!(
        dropped
            .removals
            .iter()
            .all(|coord| coord.x == center.x - STREAM_RADIUS - 2)
    );
    assert!(
        world
            .resident()
            .contains_key(&ChunkCoord::new(center.x - UNLOAD_RADIUS, center.y))
    );
}

#[test]
fn archived_region_save_keeps_its_layout_and_edits() {
    let saved = json!({
        "schema_version": 1,
        "generator_version": 2,
        "seed": 731,
        "player": Point::new(53980, -206330),
        "opened_doors": [Point::new(53871, -206335)],
        "emptied_caches": [Point::new(53872, -206349)],
        "relay_active": true,
    });
    let restored = Sandbox::from_json(&saved.to_string()).unwrap();
    assert_eq!(restored.generation_version(), 2);
    assert!(restored.relay_active());
    assert!(restored.door_open(restored.first_outpost()));
    assert!(restored.cache_empty(restored.supply()));
    assert_eq!(
        serde_json::from_str::<Value>(&restored.to_json().unwrap()).unwrap(),
        saved
    );

    let stitched_arrival = json!({
        "schema_version": 1,
        "generator_version": 3,
        "seed": 731,
        "player": Point::new(78154, 216023),
        "opened_doors": [],
        "emptied_caches": [],
        "relay_active": false,
    });
    let restored = Sandbox::from_json(&stitched_arrival.to_string()).unwrap();
    assert_eq!(restored.generation_version(), 3);
    assert_eq!(restored.tile(restored.player()).terrain, Terrain::Road);
    assert_eq!(
        serde_json::from_str::<Value>(&restored.to_json().unwrap()).unwrap(),
        stitched_arrival
    );

    let upstairs = json!({
        "schema_version": 1,
        "generator_version": 4,
        "seed": 731,
        "player": Point::new(53839, -206304),
        "player_level": 1,
        "opened_doors": [Point::new(53844, -206322)],
        "emptied_caches": [],
        "relay_active": false,
    });
    let restored = Sandbox::from_json(&upstairs.to_string()).unwrap();
    assert_eq!(restored.player_level(), 1);
    assert_eq!(
        restored.active_storeys().unwrap().id,
        Point::new(53844, -206322)
    );
    assert_eq!(
        serde_json::from_str::<Value>(&restored.to_json().unwrap()).unwrap(),
        upstairs
    );
}

#[test]
fn archived_workshop_roundtrip_keeps_the_same_save_bytes() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 5,
  "seed": 731,
  "player": {
    "x": 53692,
    "y": -206356
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 53688,
      "y": -206341
    },
    {
      "x": 53689,
      "y": -206338
    },
    {
      "x": 53690,
      "y": -206341
    },
    {
      "x": 53692,
      "y": -206355
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let saved = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(
        saved.active_storeys().unwrap().id,
        Point::new(53689, -206338)
    );
    assert_eq!(saved.to_json().unwrap(), snapshot);
}

#[test]
fn archived_urban_save_restores_the_same_private_door() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 6,
  "seed": 731,
  "player": {
    "x": 53844,
    "y": -206312
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 53844,
      "y": -206322
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 53841,
        "y": -206318
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.to_json().unwrap(), snapshot);
    assert!(restored.door_open_at(StoreyPosition {
        point: Point::new(53841, -206318),
        level: 1,
    }));
    assert!(!restored.door_open_at(StoreyPosition {
        point: Point::new(53841, -206309),
        level: 1,
    }));
}

#[test]
fn archived_infill_save_restores_the_same_apartment_after_houses_are_added() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 7,
  "seed": 731,
  "player": {
    "x": 46722,
    "y": -203367
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 46723,
      "y": -203358
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 46725,
        "y": -203362
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    let upstairs = restored.active_storeys().unwrap();
    assert_eq!(upstairs.id, Point::new(46723, -203358));
    assert_eq!(upstairs.floors.len(), 4);
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_detached_house_save_keeps_its_original_storeys() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 8,
  "seed": 731,
  "player": {
    "x": 46725,
    "y": -203329
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 46723,
      "y": -203340
    },
    {
      "x": 46723,
      "y": -203334
    },
    {
      "x": 46723,
      "y": -203332
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 46723,
        "y": -203328
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert!(restored.active_shop_access().is_none());
    let interior = restored.active_interior().unwrap();
    assert_eq!(interior.id, Point::new(46723, -203340));
    assert_eq!(interior.above_ground_floors(), 2);
    assert!(interior.floor(-1).is_none());
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_cellar_save_retains_the_open_storey_door() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 9,
  "seed": 731,
  "player": {
    "x": 79728,
    "y": -218749
  },
  "player_level": -1,
  "opened_doors": [
    {
      "x": 79731,
      "y": -218745
    },
    {
      "x": 79732,
      "y": -218741
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 79727,
        "y": -218750
      },
      "level": -1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.player_level(), -1);
    assert_eq!(
        restored.active_interior().unwrap().id,
        Point::new(79732, -218741)
    );
    assert!(restored.door_open_at(StoreyPosition {
        point: Point::new(79727, -218750),
        level: -1,
    }));
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_walkup_save_retains_its_vestibule_and_closed_neighbor() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 15,
  "seed": 731,
  "player": {
    "x": 51614,
    "y": -199133
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 51615,
      "y": -199122
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 51615,
        "y": -199126
      },
      "level": 1
    },
    {
      "point": {
        "x": 51617,
        "y": -199126
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.to_json().unwrap(), snapshot);
    assert!(restored.civic_sites().is_empty());
    let storeys = restored.active_storeys().unwrap();
    assert_eq!(storeys.id, Point::new(51615, -199122));
    let at = StoreyPosition {
        point: restored.player(),
        level: restored.player_level(),
    };
    let reachable = storeys.reachable_cells(at, |door| restored.door_open_at(door));
    for point in [Point::new(51615, -199126), Point::new(51617, -199126)] {
        assert!(reachable.contains(&StoreyPosition { point, level: 1 }));
    }
    assert!(!reachable.contains(&StoreyPosition {
        point: Point::new(51611, -199140),
        level: 1
    }));
}

#[test]
fn archived_industrial_save_keeps_its_stockroom_and_open_doors() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 14,
  "seed": 731,
  "player": {
    "x": 58230,
    "y": -185933
  },
  "opened_doors": [
    {
      "x": 58235,
      "y": -185932
    },
    {
      "x": 58248,
      "y": -185931
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(
        restored.active_building_kind(),
        Some(BuildingKind::Workshop)
    );
    assert_eq!(restored.player(), Point::new(58230, -185933));
    assert!(restored.door_open(Point::new(58235, -185932)));
    assert!(restored.door_open(Point::new(58248, -185931)));
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_court_save_keeps_its_pavement_and_fixture_collision() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 13,
  "seed": 731,
  "player": {
    "x": 53900,
    "y": -206370
  },
  "opened_doors": [],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.player(), Point::new(53900, -206370));
    assert!(
        restored
            .courts_in_chunk(restored.player().chunk())
            .iter()
            .any(|court| {
                court.tile(Point::new(53901, -206370)) == Some(worldgen::CourtTile::Planter)
            })
    );
    assert!(!restored.is_walkable(Point::new(53901, -206370)));
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_tower_save_keeps_its_upper_address_and_nested_floor_plates() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 12,
  "seed": 731,
  "player": {
    "x": 53944,
    "y": -206194
  },
  "player_level": 9,
  "opened_doors": [
    {
      "x": 53944,
      "y": -206178
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 53941,
        "y": -206190
      },
      "level": 9
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.player_level(), 9);
    let interior = restored.active_interior().unwrap();
    assert_eq!(interior.id, Point::new(53944, -206178));
    assert_eq!(interior.floor(0).unwrap().cells.len(), 252);
    assert_eq!(interior.floor(9).unwrap().cells.len(), 198);
    assert!(restored.door_open_at(StoreyPosition {
        point: Point::new(53941, -206190),
        level: 9,
    }));
    assert!(
        restored
            .courts_in_chunk(restored.player().chunk())
            .is_empty()
    );
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_setback_save_keeps_the_recessed_floor_and_open_private_door() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 11,
  "seed": 731,
  "player": {
    "x": 54052,
    "y": -206350
  },
  "player_level": 3,
  "opened_doors": [
    {
      "x": 54052,
      "y": -206336
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 54050,
        "y": -206346
      },
      "level": 3
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.player_level(), 3);
    let interior = restored.active_interior().unwrap();
    assert_eq!(interior.id, Point::new(54052, -206336));
    assert_eq!(interior.floor(3).unwrap().cells.len(), 144);
    assert_eq!(interior.floor(2).unwrap().cells.len(), 176);
    assert!(restored.door_open_at(StoreyPosition {
        point: Point::new(54050, -206346),
        level: 3,
    }));
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn archived_storefront_save_retains_commercial_and_residential_openings() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 10,
  "seed": 731,
  "player": {
    "x": 53814,
    "y": -206345
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 53814,
      "y": -206336
    },
    {
      "x": 53816,
      "y": -206342
    },
    {
      "x": 53816,
      "y": -206336
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 53811,
        "y": -206340
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.player_level(), 1);
    let interior = restored.active_interior().unwrap();
    assert_eq!(interior.id, Point::new(53814, -206336));
    assert_eq!(
        interior.floor(4).unwrap().cells.len(),
        interior.floor(0).unwrap().cells.len()
    );
    assert!(restored.door_open(Point::new(53816, -206336)));
    assert!(restored.door_open(Point::new(53816, -206342)));
    assert!(restored.door_open_at(StoreyPosition {
        point: Point::new(53811, -206340),
        level: 1,
    }));
    assert_eq!(restored.to_json().unwrap(), snapshot);
}

#[test]
fn signed_cellar_support_and_door_edits_round_trip_and_reject_invalid_saves() {
    let mut selected = None;
    let mut world = Sandbox::new_region_at(731, |region| {
        let center = region.spawn().chunk();
        let (building, flight) = (-6..=6)
            .flat_map(|dy| (-6..=6).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
            .flat_map(|coord| region.buildings_in_chunk(coord))
            .find_map(|plan| {
                let flight = *plan
                    .resolved_storeys
                    .as_ref()?
                    .stairs
                    .iter()
                    .find(|flight| flight.lower.level == -1 && flight.upper.level == 0)?;
                Some((plan, flight))
            })?;
        selected = Some((building, flight));
        Some(flight.upper.point)
    })
    .expect("a cellar under a fitted municipal building in seed 731");
    let (building, flight) = selected.unwrap();
    let interior = building.resolved_storeys.as_ref().unwrap();
    let cellar = interior.floor(-1).unwrap();

    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    for tread in flight.treads {
        assert!(region.ground_detail_blocks_at(tread));
        assert!(!world.is_walkable(tread));
    }
    assert_eq!(world.stair_destination(false), Some(flight.lower));
    assert!(world.use_stairs(false));
    assert_eq!(world.player_level(), -1);
    assert!(flight.treads.iter().all(|&point| world.is_walkable(point)));
    let wall_outside = building
        .tiles
        .iter()
        .copied()
        .find(|&point| cellar.cell(point).is_none())
        .expect("some foundation lies outside the cellar");
    assert!(!world.is_walkable(wall_outside));
    let door = cellar
        .cells
        .iter()
        .find(|cell| cell.kind == FloorCellKind::Door)
        .unwrap()
        .point;
    let door_at = StoreyPosition {
        point: door,
        level: -1,
    };
    assert!(!world.is_walkable(door));
    approach(&mut world, door, true);
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    assert!(!world.door_open(door));
    approach(&mut world, door, false);

    let snapshot = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&snapshot).unwrap();
    assert_eq!(restored.player(), door);
    assert_eq!(restored.player_level(), -1);
    assert!(restored.door_open_at(door_at));
    assert_eq!(restored.to_json().unwrap(), snapshot);
    approach(&mut restored, flight.lower.point, false);
    assert!(restored.use_stairs(true));
    assert_eq!(
        (restored.player(), restored.player_level()),
        (flight.upper.point, 0)
    );
    assert!(!restored.is_walkable(flight.treads[2]));

    let saved: Value = serde_json::from_str(&snapshot).unwrap();
    let mut invalid = saved.clone();
    invalid["player_level"] = json!(-2);
    assert!(
        matches!(Sandbox::from_json(&invalid.to_string()), Err(SaveError::UnwalkableStorey(at)) if at.level == -2)
    );
    invalid["player_level"] = json!(0);
    invalid["player"] = json!(flight.treads[0]);
    assert!(
        matches!(Sandbox::from_json(&invalid.to_string()), Err(SaveError::UnwalkablePlayer(point)) if point == flight.treads[0])
    );
    let mut invalid = saved;
    invalid["opened_storey_doors"] = json!([door_at, door_at]);
    assert!(
        matches!(Sandbox::from_json(&invalid.to_string()), Err(SaveError::DuplicateStoreyDoor(at)) if at == door_at)
    );
}

#[test]
fn fitted_detached_house_has_furnished_routes_and_a_real_upper_setback() {
    use worldgen::{DetachedHouseFamily, RoomKind, storeys::FloorPlan};

    fn walk_inside(world: &mut Sandbox, floor: &FloorPlan, target: Point) {
        let start = world.player();
        let mut visited = BTreeMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while !visited.contains_key(&target) {
            let from = queue.pop_front().expect("a furnished route to the target");
            for next in neighbours(from) {
                if floor.cell(next).is_some_and(FloorCellKind::walkable)
                    && floor.props.iter().all(|prop| prop.point != next)
                    && !visited.contains_key(&next)
                {
                    visited.insert(next, from);
                    queue.push_back(next);
                }
            }
        }
        let mut route = Vec::new();
        let mut point = target;
        while point != start {
            route.push(point);
            point = visited[&point];
        }
        for point in route.into_iter().rev() {
            if floor.cell(point) == Some(FloorCellKind::Door) && !world.is_walkable(point) {
                assert_eq!(world.interact(point), ActionResult::DoorOpened);
            }
            let here = world.player();
            assert!(world.step(point.x - here.x, point.y - here.y));
        }
        assert_eq!(world.player(), target);
    }

    let seed = 731;
    let mut chosen = None;
    let mut world = Sandbox::new_region_at(seed, |region| {
        let suburb = region.metro_survey_route()?.end.chunk();
        let (building, start) = (0i32..=12)
            .flat_map(|radius| {
                (-radius..=radius).flat_map(move |dy| {
                    (-radius..=radius)
                        .filter(move |dx| dx.abs().max(dy.abs()) == radius)
                        .map(move |dx| ChunkCoord::new(suburb.x + dx, suburb.y + dy))
                })
            })
            .flat_map(|chunk| region.buildings_in_chunk(chunk))
            .filter(|building| building.detached_family == Some(DetachedHouseFamily::RearStair))
            .filter(|building| {
                building
                    .tiles
                    .iter()
                    .any(|point| point.chunk() != building.id.chunk())
            })
            .find_map(|building| {
                let start = neighbours(building.door).find(|&point| {
                    let tile = region.tile(point);
                    tile.terrain != Terrain::Floor && tile.walkable()
                })?;
                Some((building, start))
            })?;
        chosen = Some(building);
        Some(start)
    })
    .expect("a seam-spanning rear-stair house near the suburban arterial");
    let building = chosen.unwrap();
    assert_eq!(building.kind, BuildingKind::House);
    assert_eq!(
        building.detached_family,
        Some(DetachedHouseFamily::RearStair)
    );
    assert!(
        building
            .tiles
            .iter()
            .any(|point| point.chunk() != building.id.chunk())
    );
    assert_eq!(building.dwellings.len(), 1);

    let plan = plan_building(&building);
    let ground = plan.floor(0).unwrap();
    let upper = plan.floor(1).unwrap();
    let flight = plan
        .stairs
        .iter()
        .copied()
        .find(|flight| flight.lower.level == 0 && flight.upper.level == 1)
        .expect("ground-to-upper stair flight");
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    let mut chunks = BTreeMap::new();
    for cell in &ground.cells {
        let point = cell.point;
        let chunk = chunks
            .entry(point.chunk())
            .or_insert_with(|| region.chunk(point.chunk()));
        let tile = region.tile(point);
        assert_eq!(chunk.tile(point), Some(tile));
        assert_eq!(region.building_id_at(point), Some(building.id));
        assert_eq!(tile.terrain, Terrain::Floor);
        assert_eq!(
            tile.feature,
            match cell.kind {
                FloorCellKind::Wall => Some(Feature::Wall),
                FloorCellKind::Door => Some(Feature::Door),
                _ => None,
            }
        );
    }
    for chunk in chunks.keys().copied() {
        assert!(region.buildings_in_chunk(chunk).contains(&building));
    }
    assert!(ground.cells.len() > upper.cells.len());
    let upper_setback = ground
        .cells
        .iter()
        .find(|cell| cell.kind.walkable() && upper.cell(cell.point).is_none())
        .unwrap()
        .point;
    let prop = ground.props[0].point;
    assert!(
        !world.is_walkable(prop),
        "ground fixtures block outside the active plan"
    );
    let start = world.player();
    assert_eq!(world.interact(building.door), ActionResult::DoorOpened);
    approach(&mut world, building.door, false);
    assert!(
        !world.is_walkable(prop),
        "ground fixtures block inside the active plan"
    );
    let choose_room = |floor: &FloorPlan, role| {
        floor
            .cells
            .iter()
            .find(|cell| {
                cell.kind == FloorCellKind::Room(role)
                    && floor.props.iter().all(|prop| prop.point != cell.point)
            })
            .unwrap()
            .point
    };
    walk_inside(&mut world, ground, choose_room(ground, RoomKind::Living));
    walk_inside(&mut world, ground, choose_room(ground, RoomKind::Kitchen));
    walk_inside(&mut world, ground, flight.lower.point);
    assert!(world.use_stairs(true));
    assert!(!world.is_walkable(upper_setback));
    assert!(flight.treads.iter().all(|&point| !world.is_walkable(point)));
    let bedroom = choose_room(upper, RoomKind::Rest);
    walk_inside(&mut world, upper, bedroom);
    let saved = world.to_json().unwrap();
    let mut world = Sandbox::from_json(&saved).unwrap();
    assert_eq!(world.to_json().unwrap(), saved);
    assert_eq!((world.player(), world.player_level()), (bedroom, 1));
    walk_inside(&mut world, upper, flight.upper.point);
    assert!(world.use_stairs(false));
    walk_inside(&mut world, ground, building.door);
    approach(&mut world, start, false);
    assert_eq!(world.player_level(), 0);
}

#[test]
fn suburban_infill_fits_its_archived_lot_and_reaches_the_top_dwelling() {
    use worldgen::region::LandUse;

    let seed = 731;
    let mut chosen = None;
    let mut world = Sandbox::new_region_at(seed, |region| {
        let center = region.metro_survey_route()?.end.chunk();
        let (building, start) = (-5..=5)
            .flat_map(|dy| (-5..=5).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
            .flat_map(|chunk| region.buildings_in_chunk(chunk))
            .filter(|plan| {
                plan.kind == BuildingKind::Apartment
                    && plan.storeys == 5
                    && region
                        .atlas()
                        .sample(plan.door)
                        .is_some_and(|sample| sample.land_use == LandUse::Suburban)
                    && plan
                        .tiles
                        .iter()
                        .any(|point| point.chunk() != plan.door.chunk())
                    && plan
                        .dwellings
                        .iter()
                        .filter(|unit| unit.entrance.level == 4)
                        .count()
                        == 2
            })
            .find_map(|plan| {
                let start = neighbours(plan.door).find(|&point| {
                    let tile = region.tile(point);
                    tile.terrain != Terrain::Floor && tile.walkable()
                })?;
                Some((plan, start))
            })?;
        chosen = Some(building);
        Some(start)
    })
    .expect("a suburban infill building with paired top-floor units");
    let building = chosen.unwrap();
    assert_eq!(building.kind, BuildingKind::Apartment);
    assert_eq!(building.storeys, 5);
    assert!((8..=9).contains(&building.dwellings.len()));
    let structure = plan_building(&building);
    let region = match world.worldgen() {
        WorldSource::Region(region) => region,
        _ => unreachable!(),
    };
    let mut checked = BTreeMap::new();
    for &point in &building.tiles {
        let chunk = checked
            .entry(point.chunk())
            .or_insert_with(|| region.chunk(point.chunk()));
        assert_eq!(chunk.tile(point), Some(region.tile(point)));
        assert_eq!(region.building_id_at(point), Some(building.id));
    }
    for chunk in checked.keys().copied() {
        assert!(region.buildings_in_chunk(chunk).contains(&building));
    }

    assert_eq!(world.interact(building.door), ActionResult::DoorOpened);
    approach(&mut world, building.door, false);
    for flight in &structure.stairs {
        approach(&mut world, flight.lower.point, false);
        assert_eq!(world.stair_destination(true), Some(flight.upper));
        assert!(world.use_stairs(true));
    }
    let top: Vec<_> = building
        .dwellings
        .iter()
        .filter(|unit| unit.entrance.level == 4)
        .collect();
    let [unit, neighbor] = top.as_slice() else {
        unreachable!()
    };
    approach(&mut world, unit.entrance.point, true);
    assert!(!world.is_walkable(unit.entrance.point));
    assert_eq!(
        world.interact(unit.entrance.point),
        ActionResult::DoorOpened
    );
    approach(&mut world, unit.entrance.point, false);
    assert!(!world.is_walkable(neighbor.entrance.point));
    let save = world.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&save).unwrap();
    assert_eq!(loaded.to_json().unwrap(), save);
    assert_eq!(loaded.player_level(), 4);
    assert!(loaded.door_open_at(unit.entrance));
    assert!(!loaded.door_open_at(neighbor.entrance));
    for flight in structure.stairs.iter().rev() {
        approach(&mut loaded, flight.upper.point, false);
        assert!(loaded.use_stairs(false));
    }
    assert_eq!(loaded.player_level(), 0);
}

#[test]
fn doors_at_the_same_address_are_independent_between_storeys() {
    let mut world = Sandbox::new_region(731).unwrap();
    let center = world.player().chunk();
    let (inside, first, other) = (-4..=4)
        .flat_map(|dy| (-4..=4).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|building| building.kind == BuildingKind::Apartment)
        .find_map(|building| {
            let plan = building.resolved_storeys?;
            let upper = plan.floor(1)?;
            let next = plan.floor(2)?;
            let door = upper
                .cells
                .iter()
                .find(|cell| {
                    cell.kind == FloorCellKind::Door
                        && next.cell(cell.point) == Some(FloorCellKind::Door)
                })?
                .point;
            let neighbor = [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .into_iter()
                .map(|(dx, dy)| Point::new(door.x + dx, door.y + dy))
                .find(|&point| {
                    matches!(upper.cell(point), Some(FloorCellKind::Room(_)))
                        && upper.props.iter().all(|prop| prop.point != point)
                })?;
            Some((
                StoreyPosition {
                    point: neighbor,
                    level: 1,
                },
                StoreyPosition {
                    point: door,
                    level: 1,
                },
                StoreyPosition {
                    point: door,
                    level: 2,
                },
            ))
        })
        .expect("the apartment district contains aligned doors on two upper floors");
    assert!(world.restore_position(inside));
    assert!(!world.is_walkable(first.point));
    assert_eq!(world.interact(first.point), ActionResult::DoorOpened);
    assert!(world.is_walkable(first.point));
    assert!(!world.door_open(first.point));
    assert!(!world.door_open_at(other));
    assert!(world.step(
        first.point.x - inside.point.x,
        first.point.y - inside.point.y
    ));
    assert_eq!(world.interact(first.point), ActionResult::DoorOccupied);
    let snapshot = world.to_json().unwrap();
    let restored = Sandbox::from_json(&snapshot).unwrap();
    assert_eq!(restored.player(), first.point);
    assert_eq!(restored.player_level(), first.level);
    assert!(restored.door_open_at(first));
    assert!(!restored.door_open_at(other));
    assert_eq!(restored.to_json().unwrap(), snapshot);

    let mut bad: Value = serde_json::from_str(&snapshot).unwrap();
    bad["opened_storey_doors"] = json!([first, first]);
    assert!(
        matches!(Sandbox::from_json(&bad.to_string()), Err(SaveError::DuplicateStoreyDoor(at)) if at == first)
    );
    let misplaced = StoreyPosition { level: 0, ..first };
    bad["opened_storey_doors"] = json!([misplaced]);
    assert!(
        matches!(Sandbox::from_json(&bad.to_string()), Err(SaveError::InvalidStoreyDoor(at)) if at == misplaced)
    );
}

#[test]
fn snapshots_reject_corrupt_derived_state_and_invalid_coordinates() {
    let world = Sandbox::new(u64::MAX);
    let initial = world.to_json().unwrap();
    let original: Value = serde_json::from_str(&initial).unwrap();
    let door = world.first_outpost();
    assert_eq!(Sandbox::from_json(&initial).unwrap().seed(), u64::MAX);
    assert!(matches!(
        Sandbox::from_json("{not json"),
        Err(SaveError::Json(_))
    ));

    let check = |field: &str, value: Value| {
        let mut invalid = original.clone();
        invalid[field] = value;
        Sandbox::from_json(&invalid.to_string())
    };
    assert!(matches!(
        check("schema_version", json!(9)),
        Err(SaveError::UnsupportedSchema(9))
    ));
    assert!(matches!(
        check("generator_version", json!(u32::MAX)),
        Err(SaveError::UnsupportedGenerator(u32::MAX))
    ));
    assert!(matches!(
        check("player", json!(Point::new(WORLD_LIMIT + 1, 0))),
        Err(SaveError::OutOfBounds(_))
    ));
    assert!(matches!(
        check("player", json!(door)),
        Err(SaveError::UnwalkablePlayer(_))
    ));
    assert!(matches!(
        check("relay_active", json!(true)),
        Err(SaveError::RelayWithoutCollectedSupply)
    ));
    assert!(matches!(
        check("opened_doors", json!([door, door])),
        Err(SaveError::DuplicateEdit(_))
    ));
    assert!(matches!(
        check("emptied_caches", json!([door])),
        Err(SaveError::WrongFeature {
            expected: Feature::Supply,
            ..
        })
    ));
    assert!(matches!(
        check("opened_doors", json!([Point::new(0, -WORLD_LIMIT - 1)])),
        Err(SaveError::OutOfBounds(_))
    ));
    assert!(matches!(
        check("unexpected", json!(true)),
        Err(SaveError::Json(_))
    ));
}
#[test]
fn regional_save_selects_the_same_sparse_generator() {
    let mut world = Sandbox::new_region(731).unwrap();
    world.update_stream(3);
    let saved = world.to_json().unwrap();
    let restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(
        restored.generation_version(),
        worldgen::regional::REGION_GENERATOR_VERSION
    );
    assert_eq!(world.player(), restored.player());
    assert_eq!(world.first_outpost(), restored.first_outpost());
    assert_eq!(restored.resident().len(), 0);
    assert_eq!(restored.to_json().unwrap(), saved);
}

#[test]
fn regional_stairs_connect_levels_and_survive_save_and_reload() {
    let mut world =
        Sandbox::new_region_version(731, worldgen::regional::WORKSHOP_REGION_GENERATOR_VERSION)
            .unwrap();
    let center = world.player().chunk();
    let building = (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|building| building.storeys >= 3)
        .min_by_key(|building| {
            let player = world.player();
            (
                player.x.abs_diff(building.door.x) + player.y.abs_diff(building.door.y),
                building.id,
            )
        })
        .expect("stairs fixture in the metro");
    let plan = plan_building(&building);
    assert!(plan.stairs.len() >= 2);
    let ground = plan.stairs[0];
    let next = plan.stairs[1];

    assert!(!world.use_stairs(true));
    assert!(world.active_storeys().is_none());
    approach(&mut world, building.door, true);
    assert_eq!(world.interact(building.door), ActionResult::DoorOpened);
    approach(&mut world, building.door, false);
    assert_eq!(world.active_storeys(), Some(&plan));
    assert_eq!(world.active_building_kind(), Some(building.kind));
    assert!(!world.use_stairs(true));

    approach(&mut world, ground.lower.point, false);
    assert_eq!(world.stair_destination(true), Some(ground.upper));
    assert!(!world.use_stairs(false));
    assert!(world.use_stairs(true));
    assert_eq!(world.player_level(), 1);
    assert_eq!(world.player(), ground.upper.point);
    assert!(!world.is_walkable(ground.treads[2]));
    assert!(!world.step(
        ground.treads[2].x - ground.upper.point.x,
        ground.treads[2].y - ground.upper.point.y
    ));
    assert_eq!(world.tile(building.door).feature, Some(Feature::Door));
    assert!(world.door_open(building.door));
    assert_eq!(world.interact(world.player()), ActionResult::OutOfReach);

    approach(&mut world, next.lower.point, false);
    assert!(world.use_stairs(true));
    assert_eq!(world.player_level(), 2);
    let floor = plan.floor(2).unwrap();
    let upper_room = floor
        .cells
        .iter()
        .find(|cell| {
            cell.point != world.player()
                && matches!(cell.kind, FloorCellKind::Room(_))
                && world.is_walkable(cell.point)
        })
        .unwrap()
        .point;
    approach(&mut world, upper_room, false);
    world.update_stream(usize::MAX);
    let saved = world.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&saved).unwrap();
    assert_eq!(loaded.player_level(), 2);
    assert_eq!(loaded.player(), upper_room);
    assert_eq!(loaded.active_storeys(), Some(&plan));
    assert!(loaded.door_open(building.door));
    assert!(loaded.resident().is_empty());
    assert_eq!(loaded.to_json().unwrap(), saved);

    let snapshot: Value = serde_json::from_str(&saved).unwrap();
    for invalid in [
        StoreyPosition {
            point: upper_room,
            level: -1,
        },
        StoreyPosition {
            point: upper_room,
            level: building.storeys as i8,
        },
        StoreyPosition {
            point: next.treads[0],
            level: 2,
        },
        StoreyPosition {
            point: building.door,
            level: 2,
        },
        StoreyPosition {
            point: world.worldgen().spawn(),
            level: 2,
        },
    ] {
        let mut invalid_snapshot = snapshot.clone();
        invalid_snapshot["player_level"] = json!(invalid.level);
        invalid_snapshot["player"] = json!(invalid.point);
        assert!(matches!(
            Sandbox::from_json(&invalid_snapshot.to_string()),
            Err(SaveError::UnwalkableStorey(position)) if position == invalid
        ));
    }

    approach(&mut loaded, next.upper.point, false);
    assert!(loaded.use_stairs(false));
    approach(&mut loaded, ground.upper.point, false);
    assert!(loaded.use_stairs(false));
    assert_eq!(loaded.player_level(), 0);
    assert_eq!(loaded.player(), ground.lower.point);
    let downstairs: Value = serde_json::from_str(&loaded.to_json().unwrap()).unwrap();
    assert!(downstairs.get("player_level").is_none());
    let outside = loaded.worldgen().spawn();
    approach(&mut loaded, outside, false);
    assert!(loaded.active_storeys().is_none());
}
#[test]
fn archived_evening_library_restores_the_same_doors_and_washroom() {
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 16,
  "seed": 731,
  "player": {
    "x": 4325,
    "y": -220066
  },
  "opened_doors": [
    {
      "x": 4319,
      "y": -220058
    },
    {
      "x": 4325,
      "y": -220065
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let restored = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(restored.to_json().unwrap(), snapshot);
    assert!(restored.fringe_sites().is_empty());
    let site = restored.civic_site_at(restored.player()).unwrap();
    assert_eq!(
        site.tile(restored.player()),
        Some(worldgen::CivicTile::Room(worldgen::RoomKind::Bath))
    );
    assert!(restored.door_open(site.meeting_entrance.unwrap()));
    assert!(restored.door_open(site.washroom_door));
    for door in [
        site.id,
        site.meeting_door.unwrap(),
        site.staff_entrance,
        site.staff_door,
        site.service_door,
    ] {
        assert!(!restored.door_open(door));
    }
}

#[test]
fn archived_roadside_bedroom_keeps_its_stairs_and_furnishings() {
    // Actual v17 Survey and Coastal kit checkpoint from the seed-731 native walk.
    let snapshot = r#"{
  "schema_version": 1,
  "generator_version": 17,
  "seed": 731,
  "player": {
    "x": 20545,
    "y": -211431
  },
  "player_level": 1,
  "opened_doors": [
    {
      "x": 20550,
      "y": -211433
    },
    {
      "x": 20553,
      "y": -211433
    }
  ],
  "opened_storey_doors": [
    {
      "point": {
        "x": 20544,
        "y": -211427
      },
      "level": 1
    }
  ],
  "emptied_caches": [],
  "relay_active": false
}"#;
    let world = Sandbox::from_json(snapshot).unwrap();
    assert_eq!(world.to_json().unwrap(), snapshot);
    let plan = world.active_interior().unwrap();
    assert_eq!(plan.id, Point::new(20553, -211433));
    assert_eq!(
        plan.floor(1).unwrap().cell(world.player()),
        Some(FloorCellKind::Room(worldgen::RoomKind::Rest))
    );
    assert!(!world.is_walkable(Point::new(20544, -211431)));
    assert!(world.door_open_at(StoreyPosition {
        level: 1,
        point: Point::new(20544, -211427)
    }));
    assert_eq!(plan.stairs.len(), 1);
    assert_eq!(plan.stairs[0].upper.point, Point::new(20544, -211425));
}
