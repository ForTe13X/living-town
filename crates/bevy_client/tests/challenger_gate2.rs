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

#[test]
fn gate2_lisp_film_adversarial_depth_size_16_forbidden_and_fps_drift() {
    use bevy_client::lisp_film::{
        FORBIDDEN, MAX_LISP_DEPTH, MAX_LISP_SPEC_BYTES, audit_lisp_sandbox, eval_shot_camera,
        load_film_spec,
    };

    assert_eq!(FORBIDDEN.len(), 16);
    let (blocked, total) = audit_lisp_sandbox();
    assert_eq!((blocked, total), (8, 8));

    // 1. Exact depth boundary: 24 accepted, 25 rejected
    let valid_shot = r#"(shot 1 "s" 0 24 35 35 0 0 1.6 5 0 1.6 5 0 1.2 0 0 1.2 0 0 0 0.016)"#;
    let d24 = format!(
        "(defrender {}1{} (total-frames 24))\n(defshots {valid_shot})",
        "(".repeat(23),
        ")".repeat(23)
    );
    // Top-level (defrender ...) is depth 0 -> child list depth 1 -> 23 more '(' reaches depth 24.
    assert!(
        load_film_spec(&d24).is_ok(),
        "depth == {MAX_LISP_DEPTH} should be allowed"
    );
    let d25 = format!(
        "{}1{}",
        "(".repeat(MAX_LISP_DEPTH + 1),
        ")".repeat(MAX_LISP_DEPTH + 1)
    );
    assert!(
        load_film_spec(&d25).is_err(),
        "depth > {MAX_LISP_DEPTH} must be rejected"
    );

    // 2. Exact size boundary: 65,536 bytes accepted, 65,537 bytes rejected
    let base_spec = format!("(defrender (fps 24) (total-frames 24))\n(defshots {valid_shot})\n");
    assert!(base_spec.len() < MAX_LISP_SPEC_BYTES);
    let exact_64k = format!(
        "{base_spec}{}",
        " ".repeat(MAX_LISP_SPEC_BYTES - base_spec.len())
    );
    assert_eq!(exact_64k.len(), MAX_LISP_SPEC_BYTES);
    assert!(load_film_spec(&exact_64k).is_ok());
    let over_64k = format!("{exact_64k} ");
    assert_eq!(over_64k.len(), MAX_LISP_SPEC_BYTES + 1);
    assert!(load_film_spec(&over_64k).is_err());

    // 3. All 16 forbidden ops (top-level, nested, colon-prefixed, uppercase)
    for &op in FORBIDDEN {
        for payload in [
            format!("({op} \"arg\")"),
            format!("(defrender ({op} 1))"),
            format!("(defrender ({op}:call 1))"),
            format!("(defrender ({} 1))", op.to_ascii_uppercase()),
        ] {
            assert!(
                load_film_spec(&payload).is_err(),
                "forbidden op '{op}' slipped through payload: {payload}"
            );
        }
    }

    // 4. Non-24fps specs & cut-budget drift checks
    for fps in [12u32, 25, 30, 60] {
        let spec_src = format!(
            "(defrender (fps {fps}) (total-frames 48))\n(defshots (shot 1 \"A\" 0 24 35 50 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02) (shot 2 \"B\" 24 48 50 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02))"
        );
        let spec = load_film_spec(&spec_src).expect("non-24fps valid spec");
        assert_eq!(spec.fps, fps);
        let c = eval_shot_camera(&spec, 24);
        assert_eq!(c.shot_id, 2);
        assert_eq!(c.local_s, 0.0);
        let c_last = eval_shot_camera(&spec, 47);
        assert!((c_last.local_u - 1.0).abs() < 1e-5);
    }
    // Non-integer fps (23.976) must not silently truncate to 23 (causing 1s drift every 24s)
    let frac_fps_spec = load_film_spec(
        "(defrender (fps 23.976) (total-frames 24))\n(defshots (shot 1 \"A\" 0 24 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02))",
    );
    if let Ok(spec) = frac_fps_spec {
        assert_ne!(
            spec.fps, 23,
            "fractional fps 23.976 silently truncated to 23"
        );
    }
    // Total-frames gap/overlap/mismatch must error
    assert!(
        load_film_spec("(defrender (total-frames 48))\n(defshots (shot 1 \"A\" 0 25 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02) (shot 2 \"B\" 24 48 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02))").is_err()
    );
}

#[test]
fn gate2_rgba_pack_avx2_lengths_0_to_67_misaligned_and_odd_tails() {
    #[cfg(all(target_arch = "x86_64", has_avx2_asm))]
    {
        unsafe extern "C" {
            fn whiteout_avx2_rgba_to_rgb24(src: *const u8, dst: *mut u8, num_pixels: u64);
            fn whiteout_avx2_version() -> i32;
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            assert_eq!(unsafe { whiteout_avx2_version() }, 20261214);
            for num_pixels in 0..=67usize {
                for src_off in 0..4usize {
                    for dst_off in 0..4usize {
                        let mut src_buf = vec![0x77u8; src_off + num_pixels * 4 + 32];
                        let mut expected = vec![0u8; num_pixels * 3];
                        for p in 0..num_pixels {
                            let r = ((p * 37 + num_pixels * 3 + 11) & 0xff) as u8;
                            let g = ((p * 59 + src_off * 17 + 23) & 0xff) as u8;
                            let b = ((p * 83 + dst_off * 29 + 41) & 0xff) as u8;
                            let a = ((p * 13) & 0xff) as u8;
                            let sb = src_off + p * 4;
                            src_buf[sb] = r;
                            src_buf[sb + 1] = g;
                            src_buf[sb + 2] = b;
                            src_buf[sb + 3] = a;
                            let db = p * 3;
                            expected[db] = r;
                            expected[db + 1] = g;
                            expected[db + 2] = b;
                        }
                        let guard_pre = 16usize;
                        let guard_post = 16usize;
                        let mut dst_buf =
                            vec![0x5Au8; dst_off + guard_pre + num_pixels * 3 + guard_post];
                        dst_buf[..dst_off + guard_pre].fill(0xA5);

                        unsafe {
                            whiteout_avx2_rgba_to_rgb24(
                                src_buf.as_ptr().add(src_off),
                                dst_buf.as_mut_ptr().add(dst_off + guard_pre),
                                num_pixels as u64,
                            );
                        }
                        assert!(
                            dst_buf[..dst_off + guard_pre].iter().all(|&b| b == 0xA5),
                            "AVX2 underflow write at n={num_pixels}, src_off={src_off}, dst_off={dst_off}"
                        );
                        assert!(
                            dst_buf[dst_off + guard_pre + num_pixels * 3..]
                                .iter()
                                .all(|&b| b == 0x5A),
                            "AVX2 overflow write at n={num_pixels}, src_off={src_off}, dst_off={dst_off}"
                        );
                        let actual =
                            &dst_buf[dst_off + guard_pre..dst_off + guard_pre + num_pixels * 3];
                        assert_eq!(
                            actual,
                            expected.as_slice(),
                            "AVX2 mismatch at n={num_pixels}, src_off={src_off}, dst_off={dst_off}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn gate2_v16_audit_json_and_mp4_48khz_stereo_96_frames_integrity() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let v16_dir = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("local")
        .join("research")
        .join("sota_cinematic_zeroclip_v15");
    let audit_path = v16_dir.join("v16_cinematic_zeroclip_audit.json");
    let mp4_path = v16_dir.join("v16_rohmer_cinematic_chair_pullback_zeroclip_4s_1080p24.mp4");

    if audit_path.is_file() {
        let audit_raw =
            std::fs::read_to_string(&audit_path).expect("read v16_cinematic_zeroclip_audit.json");
        let audit: serde_json::Value =
            serde_json::from_str(&audit_raw).expect("parse v16 audit JSON");
        let rohmer = &audit["rohmer_v16"];
        assert_eq!(rohmer["n_frames"].as_u64(), Some(96));
        assert_eq!(rohmer["trousers_vs_tablecloth_sum_tris"].as_u64(), Some(0));
        assert_eq!(rohmer["shoes_vs_chair_sum_tris"].as_u64(), Some(0));
        assert_eq!(rohmer["trousers_vs_chair_sum_tris"].as_u64(), Some(0));
        for f_key in ["frame190_audit", "frame228_audit", "frame366_audit"] {
            assert_eq!(rohmer[f_key]["ov_trousers_table"].as_u64(), Some(0));
            assert_eq!(rohmer[f_key]["ov_shoes_chair"].as_u64(), Some(0));
            assert_eq!(rohmer[f_key]["ov_trousers_chair"].as_u64(), Some(0));
        }
        let ccd = &rohmer["whole_scene_ccd"];
        assert_eq!(ccd["frames_checked"].as_u64(), Some(95));
        assert_eq!(ccd["substeps"].as_u64(), Some(4));
        assert_eq!(ccd["table_ccd_tunnels"].as_u64(), Some(0));
        assert_eq!(ccd["chair_legs_stretcher_ccd_tunnels"].as_u64(), Some(0));
        assert_eq!(ccd["passed_whole_scene_ccd"].as_bool(), Some(true));

        assert!(
            mp4_path.is_file(),
            "missing v16 MP4 at {}",
            mp4_path.display()
        );
        if let Ok(out) = std::process::Command::new("ffprobe")
            .args(["-v", "quiet", "-print_format", "json", "-show_streams"])
            .arg(&mp4_path)
            .output()
            && out.status.success()
        {
            let probe: serde_json::Value =
                serde_json::from_slice(&out.stdout).expect("parse ffprobe JSON");
            let streams = probe["streams"].as_array().expect("streams array");
            let v = streams
                .iter()
                .find(|s| s["codec_type"] == "video")
                .expect("video stream");
            assert_eq!(v["nb_frames"].as_str(), Some("96"));
            assert_eq!(v["r_frame_rate"].as_str(), Some("24/1"));
            assert_eq!(v["width"].as_u64(), Some(1920));
            assert_eq!(v["height"].as_u64(), Some(1080));

            let a = streams
                .iter()
                .find(|s| s["codec_type"] == "audio")
                .expect("audio stream");
            assert_eq!(a["sample_rate"].as_str(), Some("48000"));
            assert_eq!(a["channels"].as_u64(), Some(2));
            assert_eq!(a["channel_layout"].as_str(), Some("stereo"));
        }
        return;
    }

    // Standalone checkout without external research archive: run live in-repo 96-frame
    // (95-interval) `zeroclip_v14` whole-scene 4x swept-capsule CCD audit + negative tunnel
    // detector probe, and verify live 48 kHz stereo PCM audio synthesis + `native_movie` muxing.
    use sandbox_world::zeroclip_v14::{
        CapsuleSdf, LegPoseSample, Vec3 as ZcVec3, WholeSceneChairTableSDF,
        audit_whole_scene_leg_foot_ccd, evaluate_ergonomic_chair_pullback,
        project_foot_clear_of_chair_and_table, swept_capsule_ccd,
    };

    let mut poses = Vec::with_capacity(96);
    let mut scenes = Vec::with_capacity(96);
    for fi in 0..96 {
        let t_s = 8.35 + (fi as f32 / 95.0) * 3.0;
        let pulled = evaluate_ergonomic_chair_pullback(t_s, [0.64, 0.0], [1.0, 0.0], 0.18, 0.08);
        let scene = WholeSceneChairTableSDF::bistro_thonet_and_table(
            pulled.chair_xy,
            -std::f32::consts::FRAC_PI_2,
            0.455,
            [0.0, 0.0],
            0.745,
            0.448,
        );
        let (ank_l, _) = project_foot_clear_of_chair_and_table(
            ZcVec3::new(pulled.chair_xy[0] - 0.25, 0.15, 0.08),
            ZcVec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            12,
        );
        let (ank_r, _) = project_foot_clear_of_chair_and_table(
            ZcVec3::new(pulled.chair_xy[0] - 0.25, -0.15, 0.08),
            ZcVec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            12,
        );
        poses.push(LegPoseSample {
            hip_l: ZcVec3::new(pulled.chair_xy[0] - 0.02, 0.09, 0.56),
            knee_l: ZcVec3::new(pulled.chair_xy[0] - 0.24, 0.15, 0.49),
            ankle_l: ank_l,
            toe_l: ZcVec3::new(ank_l.x - 0.12, ank_l.y, 0.06),
            hip_r: ZcVec3::new(pulled.chair_xy[0] - 0.02, -0.09, 0.56),
            knee_r: ZcVec3::new(pulled.chair_xy[0] - 0.24, -0.15, 0.49),
            ankle_r: ank_r,
            toe_r: ZcVec3::new(ank_r.x - 0.12, ank_r.y, 0.06),
        });
        scenes.push(scene);
    }
    let ccd_rep = audit_whole_scene_leg_foot_ccd(&poses, &scenes, 4);
    assert_eq!(ccd_rep.frames_checked, 95);
    assert!(ccd_rep.substeps >= 4);
    assert_eq!(ccd_rep.table_ccd_tunnels, 0);
    assert_eq!(ccd_rep.chair_legs_stretcher_ccd_tunnels, 0);
    assert!(ccd_rep.passed_whole_scene_ccd);

    let probe_bar = [CapsuleSdf {
        a: ZcVec3::new(0.0, -0.30, 0.20),
        b: ZcVec3::new(0.0, 0.30, 0.20),
        radius: 0.025,
    }];
    let (tunnel_detector_live, _) = swept_capsule_ccd(
        ZcVec3::new(-0.20, 0.0, 0.05),
        ZcVec3::new(-0.20, 0.0, 0.35),
        ZcVec3::new(0.20, 0.0, 0.05),
        ZcVec3::new(0.20, 0.0, 0.35),
        0.03,
        &probe_bar,
        4,
    );
    assert!(
        tunnel_detector_live,
        "negative CCD probe must detect deliberate bar tunneling"
    );

    // Live 48 kHz stereo PCM audio synthesis & RIFF WAV encoding integrity.
    let bed = bevy_client::footfall_audio::synthesize_adaptive_music_bed(0, 1);
    assert_eq!(
        bed.len(),
        67_200,
        "1.40 s bed at 48 kHz must be 67,200 samples"
    );
    let peak = bed.iter().map(|&s| s.unsigned_abs()).max().unwrap_or(0);
    assert!(
        (1..=1_550).contains(&peak),
        "music bed must be audible and unclipped (peak={peak})"
    );
    let n_stereo = 4_800usize;
    let left: Vec<f32> = bed[..n_stereo]
        .iter()
        .map(|&s| f32::from(s) / 32_767.0)
        .collect();
    let right: Vec<f32> = bed[n_stereo..n_stereo * 2]
        .iter()
        .map(|&s| f32::from(s) / 32_767.0)
        .collect();
    let wav = bevy_client::footfall_audio::wave_stereo_lr(&left, &right);
    let bytes = wav.bytes.as_ref();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2);
    assert_eq!(
        u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
        48_000
    );
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    assert_eq!(bytes.len(), 44 + n_stereo * 4);

    // Verify in-repo `native_movie.rs` muxes 48 kHz 2-channel stereo ALAC audio.
    let native_movie_src = std::fs::read_to_string(manifest_dir.join("src/native_movie.rs"))
        .expect("read src/native_movie.rs")
        .replace("\r\n", "\n");
    assert!(native_movie_src.contains("\"-f\", \"s16le\", \"-ar\""));
    assert!(native_movie_src.contains("\"-ac\",\n                \"2\""));
    assert!(native_movie_src.contains("\"-c:a\",\n                \"alac\""));
}
