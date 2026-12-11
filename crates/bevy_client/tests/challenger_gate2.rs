use bevy::app::ScheduleRunnerPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy_client::{
    DEFAULT_SEED, Expedition, ExplorerView, StartSite,
    assembly_view::crowd::{CrowdClip, VatManifest},
    ensure_headless_primitives, follow_explorer, ground,
};
use sandbox_world::{ActionResult, Sandbox, VehicleCutawayKind};
use std::path::Path;
use worldgen::config::R2VenueKind;
use worldgen::{ChunkCoord, Point, storeys::StoreyPosition};

#[test]
fn gate2_vat_manifest_sample_frame_pair_zero_inter_clip_bleed() {
    let manifest = VatManifest::load_embedded().expect("embedded vat_manifest.json");
    manifest.validate().expect("vat manifest validates");

    for clip in CrowdClip::ALL {
        let meta = manifest.clip_meta(clip);
        let start = meta.start_row as f32;
        let end = (meta.start_row + meta.frame_count - 1) as f32;
        let frame_dur = 1.0 / meta.fps;

        let mut times = vec![-1.0, -0.0001, 0.0];
        for f in 0..meta.frame_count {
            let t = f as f32 * frame_dur;
            times.push(t);
            times.push(t + frame_dur * 0.5);
            times.push(t + frame_dur * 0.999);
        }
        times.push(meta.frame_count as f32 * frame_dur);
        times.push((meta.frame_count as f32 * 3.5) * frame_dur);
        times.push(10_000.0);

        for t in times {
            let (fa, fb, frac) = manifest.sample_frame_pair(clip, t);
            assert!(
                fa.is_finite() && fb.is_finite() && frac.is_finite(),
                "clip {:?} t={t}: non-finite sample ({fa}, {fb}, {frac})",
                clip
            );
            assert!(
                (0.0..=1.0).contains(&frac),
                "clip {:?} t={t}: frac out of [0,1]: {frac}",
                clip
            );
            assert_eq!(
                fa.fract(),
                0.0,
                "clip {:?} frame_a must be integer row",
                clip
            );
            assert_eq!(
                fb.fract(),
                0.0,
                "clip {:?} frame_b must be integer row",
                clip
            );
            assert!(
                fa >= start && fa <= end,
                "clip {:?} t={t}: frame_a={fa} bled outside [{start}, {end}]",
                clip
            );
            assert!(
                fb >= start && fb <= end,
                "clip {:?} t={t}: frame_b={fb} bled outside [{start}, {end}]",
                clip
            );
        }

        // Explicitly check wrap frame (frame == frame_count - 1)
        let wrap_t = (meta.frame_count - 1) as f32 * frame_dur + frame_dur * 0.25;
        let (fa, fb, _) = manifest.sample_frame_pair(clip, wrap_t);
        assert_eq!(fa, end, "clip {:?} wrap frame_a must equal {end}", clip);
        if meta.looping && meta.frame_count > 1 {
            assert_eq!(
                fb, start,
                "looping clip {:?} wrap frame_b must wrap to start_row={start}, never bleed into next clip",
                clip
            );
        } else {
            assert_eq!(
                fb, end,
                "non-looping clip {:?} end frame_b must clamp to {end}",
                clip
            );
        }
    }
}

#[test]
fn gate2_corner_boundaries_l_walls_closed_doors_and_follow_explorer() {
    let mut door_probe = None;
    let mut world = Sandbox::new_region_at(42, |region| {
        let base = region.spawn().chunk();
        for dy in -3..=3 {
            for dx in -3..=3 {
                let c = ChunkCoord::new(base.x + dx, base.y + dy);
                for b in region.buildings_in_chunk(c) {
                    let d = b.door;
                    let outside = [
                        Point::new(d.x + 1, d.y),
                        Point::new(d.x - 1, d.y),
                        Point::new(d.x, d.y + 1),
                        Point::new(d.x, d.y - 1),
                    ]
                    .into_iter()
                    .find(|&p| {
                        region.tile(p).walkable() && b.room_tiles.iter().all(|&(rp, _)| rp != p)
                    });
                    if let Some(out) = outside {
                        door_probe = Some((d, out));
                        return Some(out);
                    }
                }
            }
        }
        None
    })
    .expect("building with door near spawn");
    let (door_pt, outside_pt) = door_probe.unwrap();

    // Closed door blocks traversal; opening it enables traversal.
    if !world.door_open_at(StoreyPosition {
        point: door_pt,
        level: 0,
    }) {
        assert!(!world.can_step_between(outside_pt, door_pt));
        assert_eq!(world.interact(door_pt), ActionResult::DoorOpened);
        assert!(world.can_step_between(outside_pt, door_pt));
        assert_eq!(world.interact(door_pt), ActionResult::DoorClosed);
        assert!(!world.can_step_between(outside_pt, door_pt));
    }

    // Verify follow_explorer snaps cleanly without crossing wall/door on headless MinimalPlugins.
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);
    let mut exp = Expedition::test_instance(world);
    exp.camera_snap = true;
    let origin = exp.render_origin;
    let player_pt = exp.world.player();
    app.insert_resource(exp);

    let explorer_ent = app
        .world_mut()
        .spawn((
            ExplorerView,
            Transform::from_translation(ground(player_pt) - ground(origin)),
            Visibility::Inherited,
        ))
        .id();

    app.world_mut()
        .run_system_once(follow_explorer)
        .expect("run follow_explorer");

    let pos = app
        .world()
        .get::<Transform>(explorer_ent)
        .unwrap()
        .translation;
    let expected = ground(player_pt) - ground(origin);
    assert!((pos.x - expected.x).abs() < 1e-4 && (pos.z - expected.z).abs() < 1e-4);

    assert_eq!(VehicleCutawayKind::ALL.len(), 7);
}

#[test]
fn gate2_repair_round1_r2_venues_on_seed_573114_and_ferry_glb_symmetry() {
    assert_eq!(DEFAULT_SEED, 573_114);

    // 1. StartSite::R2Venue for all 4 venue kinds on seed 573114 with --venues-v2 (both v215+override and v300).
    for (pcg_v2, label) in [(false, "v215+venues_v2"), (true, "v300+venues_v2")] {
        for kind in [
            R2VenueKind::Restaurant,
            R2VenueKind::Gym,
            R2VenueKind::KaraokeLounge,
            R2VenueKind::PartyHall,
        ] {
            let world = StartSite::R2Venue(kind)
                .start_with_options(573_114, pcg_v2, true, false)
                .unwrap_or_else(|| panic!("{label}: StartSite::R2Venue({kind:?}) returned None"));
            assert!(
                world.is_walkable(world.player()),
                "{label}: {kind:?} player {:?} must be walkable",
                world.player()
            );
        }
    }

    // 2. Verify vehicle-ferry.glb bounding box symmetry & no stray detached starboard bar.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ferry_path = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("kits")
        .join("models")
        .join("vehicle-ferry.glb");
    let data = std::fs::read(&ferry_path).expect("read vehicle-ferry.glb");
    assert!(data.len() >= 12 && data.len() < 10 * 1024 * 1024);
    let magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let total_len = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    assert_eq!(magic, 0x4654_6C67);
    assert_eq!(version, 2);
    assert_eq!(total_len, data.len());

    let mut off = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: Option<&[u8]> = None;
    while off + 8 <= data.len() {
        let clen = u32::from_le_bytes(data[off..off + 4].try_into().unwrap()) as usize;
        let ctype = u32::from_le_bytes(data[off + 4..off + 8].try_into().unwrap());
        off += 8;
        let body = &data[off..off + clen];
        off += clen;
        if ctype == 0x4E4F_534A {
            json_bytes = Some(body);
        } else if ctype == 0x004E_4942 {
            bin_bytes = Some(body);
        }
    }
    let gltf: serde_json::Value =
        serde_json::from_slice(json_bytes.expect("JSON chunk")).expect("valid glTF JSON");
    let bin = bin_bytes.expect("BIN chunk");
    let accessors = gltf["accessors"].as_array().expect("accessors");
    let buffer_views = gltf["bufferViews"].as_array().expect("bufferViews");
    let meshes = gltf["meshes"].as_array().expect("meshes");
    assert!(!meshes.is_empty());

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for mesh in meshes {
        for prim in mesh["primitives"].as_array().expect("primitives") {
            let pos_idx = prim["attributes"]["POSITION"].as_u64().expect("POSITION") as usize;
            let acc = &accessors[pos_idx];
            let bv_idx = acc["bufferView"].as_u64().expect("bufferView") as usize;
            let bv = &buffer_views[bv_idx];
            let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let stride = bv["byteStride"].as_u64().unwrap_or(12) as usize;
            let count = acc["count"].as_u64().expect("count") as usize;
            let mut p_min = [f32::INFINITY; 3];
            let mut p_max = [f32::NEG_INFINITY; 3];
            for i in 0..count {
                let p_off = base + i * stride;
                for a in 0..3 {
                    let v = f32::from_le_bytes(
                        bin[p_off + a * 4..p_off + a * 4 + 4].try_into().unwrap(),
                    );
                    assert!(v.is_finite());
                    p_min[a] = p_min[a].min(v);
                    p_max[a] = p_max[a].max(v);
                    min[a] = min[a].min(v);
                    max[a] = max[a].max(v);
                }
            }
            assert!(
                p_min[0] >= -4.05 && p_max[0] <= 4.05,
                "primitive X extent out of 7.90 m catamaran hull bounds: [{}, {}]",
                p_min[0],
                p_max[0]
            );
        }
    }
    assert!(
        (min[0] + max[0]).abs() < 1e-4,
        "ferry X bounds must be symmetric (no stray starboard bar): min_x={}, max_x={}",
        min[0],
        max[0]
    );
    assert!(
        min[1] < 0.0 && max[1] > 2.5,
        "expected Y-up hull+cabin bounds"
    );
}
