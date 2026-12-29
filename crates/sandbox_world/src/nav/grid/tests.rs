use super::*;

#[test]
fn street_legs_can_backtrack_around_a_block_facing_any_direction() {
    // Start against the rear wall. Every route first moves away from
    // the entrance. The ordinary frontier alone can only report a stall.
    for (dx, dy, _) in DIRS {
        let start = Point::new(-101, 307);
        let goal = Point::new(start.x + dx * 2, start.y + dy * 2);
        let wall = |p: Point| {
            let x = p.x - start.x;
            let y = p.y - start.y;
            dx * x + dy * y == 1 && (dy * x - dx * y).abs() < 2 * CHUNK_SIZE
        };
        for (ordinary, cost) in [(512, 2), (1536, 4)] {
            let legal = |_: Point, b| (!wall(b)).then_some(cost);
            assert!(
                local_astar_toward_weighted(start, goal, false, None, ordinary, cost, None, legal)
                    .is_none()
            );
            let route = street_leg(start, goal, ordinary, cost, legal).expect("go around the wall");
            assert_eq!(route.last(), Some(&goal));
            let mut prev = start;
            for &next in &route {
                assert!(crate::cardinal_neighbors(prev, next) && !wall(next));
                prev = next;
            }
            assert_eq!(route.len(), (4 * CHUNK_SIZE + 2) as usize);
        }
    }
}

#[test]
fn the_extra_search_is_reserved_for_stalls_and_still_has_a_ceiling() {
    let start = Point::new(4, -2);
    let goal = Point::new(101, -2);
    let mut observed = Vec::new();
    let route = street_leg(start, goal, 32, 2, |a, b| {
        observed.push((a, b));
        Some(2)
    });
    let mut control = Vec::new();
    let ordinary = local_astar_toward_weighted(start, goal, false, None, 32, 2, None, |a, b| {
        control.push((a, b));
        Some(2)
    });
    assert!(
        route
            .as_ref()
            .is_some_and(|p| !p.is_empty() && p.last() != Some(&goal))
    );
    assert_eq!(route, ordinary);
    assert_eq!(observed, control);

    // An impassable door one step away must not permit a loop or an
    // unbounded exploration of the open field. Edges may be directional.
    let locked = Point::new(start.x + 1, start.y);
    let mut attempts = 0usize;
    assert!(
        street_leg(start, locked, 32, 2, |_, to| {
            attempts += 1;
            (to != locked).then_some(2)
        })
        .is_none()
    );
    assert!(attempts <= 4 * 9 * CHUNK_TILES);
}

#[test]
fn a_nested_path_query_cannot_replace_the_active_frontier() {
    let near = Point::new(3, 4);
    let far = Point::new(13, 4);
    let route = street_leg(near, far, 16, 1, |a, b| {
        let edge = local_astar(a, b, 4, None, |_, _| true)?;
        (edge.as_slice() == [b]).then_some(1)
    })
    .expect("nested walk");
    assert_eq!(route.len(), 10);
    assert_eq!(route.last(), Some(&far));
}
