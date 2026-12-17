//! Failure-path coverage for interactive SLSAVE01 saves.
use sandbox_world::{
    Sandbox,
    agents::{AgentKinematic, AgentWarm, FLAG_ALIVE},
};
use worldgen::Point;

fn spawn_at(world: &mut Sandbox, p: Point, stable_id: u64) {
    world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: p.x,
                pos_y: p.y,
                goal_x: p.x,
                goal_y: p.y,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentWarm {
                stable_id,
                ..Default::default()
            },
        )
        .expect("spawn");
}

fn repair_outer_checksum(bytes: &mut [u8]) {
    let (payload, checksum) = bytes.split_at_mut(bytes.len() - 32);
    checksum.copy_from_slice(blake3::hash(payload).as_bytes());
}

#[test]
fn valid_checksum_cannot_hide_wrong_seed_generator_or_clock() {
    let world = Sandbox::new(91);
    for offset in [16, 20, 28] {
        let mut bytes = world.to_binary_serial().expect("save");
        bytes[offset] ^= 1;
        repair_outer_checksum(&mut bytes);
        assert!(Sandbox::from_binary(&bytes).is_err());
        assert!(world.restore_matching_binary(&bytes).is_err());
    }
}

#[test]
fn deferred_residents_survive_a_second_save_and_failed_promotion() {
    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    let point = Point::new(world.player().x + 1400, world.player().y);
    let block = (point.x.div_euclid(16), point.y.div_euclid(16));
    spawn_at(&mut world, point, 7001);
    let saved = world.to_binary_serial().expect("first save");
    let reloaded = world.restore_matching_binary(&saved).expect("load");
    assert_eq!(reloaded.lazy_chunk_count(), 1);
    let second = reloaded.to_binary_serial().expect("second save");
    let mut bad = Sandbox::from_binary(&second).expect("deferred");
    assert!(bad.corrupt_lazy_chunk_for_test(block));
    assert!(bad.promote_lazy_chunk(block).is_err());
    assert_eq!(bad.lazy_chunk_count(), 1);
    assert!(bad.promote_lazy_chunk(block).is_err());
    let mut active = Sandbox::from_binary(&second).expect("load");
    assert_eq!(active.total_saved_agent_count(), 2);
    spawn_at(&mut active, point, 7002);
    assert!(
        active.to_binary_serial().is_err(),
        "overlap must never drop a cold resident"
    );
    assert!(active.promote_lazy_chunk(block).expect("promote"));
    assert_eq!(active.total_saved_agent_count(), 3);
    let merged = active.to_binary_serial().expect("merged block");
    assert_eq!(
        Sandbox::from_binary(&merged)
            .expect("third load")
            .total_saved_agent_count(),
        3
    );
}

#[test]
fn duplicate_or_oversized_chunks_fail_even_when_deferred() {
    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    let p = world.player();
    spawn_at(&mut world, Point::new(p.x + 1400, p.y), 8001);
    let bytes = world.to_binary_serial().expect("save");
    let global_len = u32::from_le_bytes(bytes[40..44].try_into().expect("header")) as usize;
    let first = 80 + global_len;
    let first_len = u32::from_le_bytes(
        bytes[first + 16..first + 20]
            .try_into()
            .expect("first block"),
    ) as usize;
    let second = first + 52 + first_len;
    let mut duplicate = bytes.clone();
    duplicate.copy_within(first..first + 8, second);
    repair_outer_checksum(&mut duplicate);
    assert!(Sandbox::from_binary(&duplicate).is_err());
    let mut oversized = bytes;
    oversized[second + 12..second + 16].copy_from_slice(&u32::MAX.to_le_bytes());
    repair_outer_checksum(&mut oversized);
    assert!(Sandbox::from_binary(&oversized).is_err());
}

#[test]
fn rejected_blocks_are_isolated_without_starving_healthy_neighbors() {
    let mut world = Sandbox::new(711);
    world.ensure_player_agent();
    let p = world.player();
    let far = Point::new(p.x + 1400, p.y);
    let near = Point::new(p.x + 1432, p.y);
    let block = (far.x.div_euclid(16), far.y.div_euclid(16));
    spawn_at(&mut world, far, 7003);
    spawn_at(&mut world, near, 7004);
    let bytes = world.to_binary_serial().expect("good snapshot");
    let mut restored = Sandbox::from_binary(&bytes).expect("load");
    assert_eq!(restored.lazy_chunk_count(), 2);
    assert!(restored.corrupt_lazy_chunk_for_test(block));
    assert!(restored.promote_lazy_chunks_near(far, 64).is_err());
    assert_eq!(restored.lazy_chunk_count(), 1);
    assert_eq!(restored.rejected_lazy_chunk_count(), 1);
    assert!(restored.agents.slot_for_stable_id(7004).is_some());
    assert!(restored.agents.slot_for_stable_id(7003).is_none());
    for _ in 0..32 {
        assert_eq!(
            restored
                .promote_lazy_chunks_near(far, 64)
                .expect("already reported"),
            0
        );
    }
    assert!(restored.to_binary_serial().is_err());
    assert!(restored.materialize_all_lazy_chunks().is_err());
    let mut clean = Sandbox::from_binary(&bytes).expect("original intact");
    assert_eq!(clean.materialize_all_lazy_chunks().expect("both"), 2);
    assert_eq!(clean.rejected_lazy_chunk_count(), 0);
    assert_eq!(clean.total_saved_agent_count(), 3);
}

#[test]
fn duplicate_stable_identity_cannot_silently_change_a_saved_actor() {
    let mut world = Sandbox::new(63);
    world.ensure_player_agent();
    let p = world.player();
    let far = Point::new(p.x + 1400, p.y);
    spawn_at(&mut world, far, 7011);
    let mut loaded = Sandbox::from_binary(&world.to_binary_serial().unwrap()).unwrap();
    spawn_at(&mut loaded, Point::new(p.x + 1, p.y), 7011);
    let active = loaded.agents.slot_for_stable_id(7011);
    assert!(loaded.materialize_all_lazy_chunks().is_err());
    assert_eq!(loaded.agents.slot_for_stable_id(7011), active);
    assert_eq!(loaded.lazy_chunk_count(), 1);
    spawn_at(&mut world, p, 7011);
    assert!(world.to_binary_serial().is_err());
}
