//! Opt-in, windowless checks of the live vegetation and rock shaders on one adapter.
use super::{frame, sample};
use std::fmt::Write;
use worldgen::Point;

use bevy::render::{render_resource::*, renderer::initialize_renderer, settings::WgpuSettings};
use bevy::tasks::block_on;
use std::sync::mpsc;
use std::time::Duration;

#[test]
#[ignore = "requires a local compute adapter"]
fn meadow_gpu_tracks_habitat_and_rebasing() {
    const SITES: [(u64, Point); 3] = [
        (42, Point::new(-97_152, 294_048)),
        (99_173, Point::new(5_420, -5_321)),
        (573_114, Point::new(81_756, 115_609)),
    ];
    let shaders = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/shaders");
    let read = |file| std::fs::read_to_string(shaders.join(file)).unwrap();
    let mut src = read("sward.wesl");
    src.push('\n');
    src.push_str(&read("crown_mask.wesl"));
    // The test feeds WGSL directly to the compute pipeline. Sward above
    // already defines the value_noise function imported by bedrock.
    let stone = read("bedrock.wesl");
    src.push_str(
        stone
            .trim_start()
            .strip_prefix("import package::shaders::sward::value_noise;")
            .unwrap(),
    );
    // Send the actual floating-origin uniforms, including one wind period.
    src.push_str("\nconst frames = array<vec4<f32>, 6>(\n");
    for (seed, origin) in SITES {
        for (p, t) in [
            (origin, 12.5),
            (Point::new(origin.x - 32, origin.y + 64), 3612.5),
        ] {
            let [x, y, a, b] = frame(seed, p, t).to_array();
            writeln!(&mut src, "vec4<f32>({x:?},{y:?},{a:?},{b:?}),").unwrap();
        }
    }
    src.push_str(");\n");
    src.push_str(CASES);
    const CASES_PER_ROW: usize = 16;
    const GROUND: usize = 6 * 4;
    const ROW: usize = CASES_PER_ROW * GROUND;
    let samples = run(&src, 6 * CASES_PER_ROW * (GROUND + 4 * 4));
    let (data, rest) = samples.split_at(6 * ROW);
    let (profiles, rest) = rest.split_at(6 * CASES_PER_ROW * 4);
    let (widths, rest) = rest.split_at(6 * CASES_PER_ROW * 4);
    let (motion, prints) = rest.split_at(6 * CASES_PER_ROW * 4);
    // Same rolling shoe in two render origins per slope. Check pressure
    // on both sides of the sole, no response to an airborne boot, no
    // doubled compression where a shoe overlaps its previous impression.
    for (row, line) in prints.chunks_exact(CASES_PER_ROW * 4).enumerate() {
        for (i, values) in line.chunks_exact(4).enumerate() {
            let [lean, dy, air, toe]: [f32; 4] = values.try_into().unwrap();
            assert_eq!(air, 0.);
            assert_eq!(toe, 1.);
            if !(2..=12).contains(&i) || i == 7 || row >= 4 {
                assert!(
                    lean.abs() < 1e-5 && dy.abs() < 1e-5,
                    "{row} {i}: {values:?}"
                );
            } else {
                assert!(lean * (i as f32 - 7.) > 0.);
                assert!((-0.365..0.).contains(&dy));
            }
            if i == 8 && row < 2 {
                assert!(dy < -0.35 && lean > 0.07, "{values:?}");
            }
            let at = i * 4;
            if row % 2 == 1 {
                let prev = (row - 1) * CASES_PER_ROW * 4 + at;
                for (a, b) in values.iter().zip(&prints[prev..prev + 4]) {
                    assert!((a - b).abs() < 1e-5);
                }
            }
        }
    }

    // Alternating coarse and fine tips under six snow depths. A buried
    // blade moves below the surface as a whole, including its root.
    for (row, line) in motion.chunks_exact(CASES_PER_ROW * 4).enumerate() {
        let snow = row as f32 * 0.1;
        for (i, values) in line.chunks_exact(4).enumerate() {
            let height = (i / 2) as f32 * 0.05;
            let [drop, sway, far_drop, middle_fade]: [f32; 4] = values.try_into().unwrap();
            assert!((drop + snow).abs() < 1e-5, "{height} m under {snow} m");
            assert!(far_drop + height <= 1e-5 && far_drop + snow <= 1e-5);
            if height <= snow {
                assert!(sway.abs() < 1e-5);
            } else {
                assert!(sway > 0.0);
                assert_eq!(middle_fade >= 0.9999, i % 2 == 1);
            }
        }
    }

    // The pixel grows along a slope at grazing angles, but its narrow axis
    // should remain stable under camera roll, even at 31:1 anisotropy.
    for (row, line) in widths.chunks_exact(CASES_PER_ROW * 4).enumerate() {
        let expected = 0.005 * 4f32.powi(row as i32);
        for values in line.chunks_exact(4) {
            let [width, rolled, collapsed, doubled]: [f32; 4] = values.try_into().unwrap();
            assert_eq!(collapsed, 0.);
            for w in [width, rolled, doubled * 0.5] {
                assert!(
                    (w / expected - 1.).abs() < 0.001,
                    "{values:?} at {expected}"
                );
            }
        }
    }

    // Each row changes the size of the pixel, from a close view to a
    // distant ridge. Only the angle should affect a crossed profile.
    for row in profiles.chunks_exact(CASES_PER_ROW * 4) {
        let mut prior = [0., 0.];
        for (i, weights) in row.chunks_exact(4).enumerate() {
            let [side, cap, relief, turned]: [f32; 4] = weights.try_into().unwrap();
            assert_eq!(relief, 1.);
            assert!((side - turned).abs() < 0.0001);
            assert!(side >= cap && side >= prior[0] && cap >= prior[1]);
            if i <= 2 {
                assert_eq!([side, cap], [0.; 2]);
            } else if i >= 10 {
                assert_eq!([side, cap], [1.; 2]);
            }
            prior = [side, cap];
        }
    }
    for ((seed, origin), pair) in SITES.into_iter().zip(data.chunks_exact(2 * ROW)) {
        let (first, shifted) = pair.split_at(ROW);
        assert!(pair.iter().all(|v| v.is_finite()));
        for (a, b) in first.iter().zip(shifted) {
            assert!((a - b).abs() < 0.003, "origin seam at {seed}: {a} vs {b}");
        }
        for (i, row) in first.chunks_exact(GROUND).enumerate() {
            assert!(row[8..11].iter().all(|&c| c > 0. && c < 1.));
            // A layer only settles on upward surfaces and follows the
            // same irregular boundary even when the floating origin moves.
            assert_eq!(&row[16..18], &[0.; 2]);
            assert!((0.417..=0.72).contains(&row[18]));
            assert!((row[18] * 0.5 - row[19]).abs() < 1e-6);
            let [wave, dip, tilt, span]: [f32; 4] = row[12..16].try_into().unwrap();
            assert!(wave.abs() <= 1. && dip.abs() <= 1.);
            assert!((0.94..=1.0001).contains(&tilt));
            assert!((span - 1.).abs() < 0.0001);
            // Gentle ground, a steep face, solid geology and partial outcrops.
            match i {
                0 => assert_eq!(row[11], 0.),
                1 | 2 => assert_eq!(row[11], 1.),
                _ => assert!((0.0..=1.0).contains(&row[11])),
            }
            let p = Point::new(origin.x + i as i32 - 7, origin.y + 4 - 2 * i as i32);
            let f = sample(seed, p);
            for (cpu, gpu) in [f.stand, f.warmth, f.bloom].into_iter().zip(row) {
                assert!(
                    (cpu - gpu).abs() < 0.0001,
                    "field at {seed} {p:?}: {cpu} vs {gpu}"
                );
            }
            let coverage = row[3];
            match i {
                0..=6 => assert_eq!(coverage, 0., "mask {i}"),
                7 | 8 => assert!((0.1..0.5).contains(&coverage)),
                _ => assert_eq!(coverage, 1.),
            }
            // Reuse the same slope and weather, changing only the site.
            let fern = row[23];
            assert!((0.0..=1.0).contains(&fern));
            match i {
                0..=6 | 9 | 13 | 14 => assert_eq!(fern, 0., "woodland mask {i}"),
                15 => {
                    // A wide pixel integrates the stand even at a grazing angle.
                    assert!(fern > 0.);
                    assert!(row[20..23].iter().all(|&c| (0.0..0.2).contains(&c)));
                }
                _ => {}
            }
        }
        let weight = |i: usize| first[i * GROUND + 4];
        assert!(0. < weight(9) && weight(9) < weight(10) && weight(10) < weight(11));
        assert_eq!(weight(11), 1.);
        assert!(weight(13) > 0.5 && weight(14) == 0.);
        // Subpixel grass keeps its ground colour while detail vanishes.
        assert_eq!(first[15 * GROUND + 5], 0.5);
    }
}

/// Dispatch a single workgroup and read back its f32 observations.
fn run(shader: &str, count: usize) -> Vec<f32> {
    let options = WgpuSettings::default();
    let resources = block_on(initialize_renderer(
        options.backends.unwrap(),
        None,
        &options,
    ));
    let device = resources.0.wgpu_device();
    let queue = resources.1;
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(shader.into()),
    });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("measure"),
        compilation_options: Default::default(),
        cache: None,
    });
    let size = (count * size_of::<f32>()) as u64;
    let buffer = |usage| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let storage = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let result = buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let group = device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: 0,
            resource: storage.as_entire_binding(),
        }],
    });
    let mut commands = device.create_command_encoder(&Default::default());
    {
        let mut pass = commands.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    commands.copy_buffer_to_buffer(&storage, 0, &result, 0, size);
    queue.submit([commands.finish()]);
    let (send, recv) = mpsc::channel();
    result.slice(..).map_async(MapMode::Read, move |status| {
        let _ = send.send(status);
    });
    device
        .poll(PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(15)),
        })
        .unwrap();
    recv.recv_timeout(Duration::from_secs(1)).unwrap().unwrap();
    let floats = result
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect();
    result.unmap();
    floats
}

const CASES: &str = r#"
// One workgroup samples the same three slopes from two floating origins.
// Host uploads the frames through a constant array. Every pair represents
// the same physical sites, on either side of the 3600 second wind wrap.
struct Observations {
    ground: array<vec4<f32>, 576>,
    profiles: array<vec4<f32>, 96>,
    widths: array<vec4<f32>, 96>,
    motion: array<vec4<f32>, 96>,
    prints: array<vec4<f32>, 96>,
};
@group(0) @binding(0) var<storage, read_write> observations: Observations;

@compute @workgroup_size(16, 6)
fn measure(@builtin(local_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let frame = frames[id.y];
    let shift = select(vec2(0., 0.), vec2(-32., 64.), id.y % 2u == 1u);
    let p = vec2(f32(i) - 7., 4. - 2. * f32(i)) - shift;
    let field = meadow(frame.xy, p);
    var range = 60.;
    var px = 0.016;
    var normal = vec3(0., 1., 0.);
    var grass = 1.;
    var rock = 0.;
    var sand = 0.;
    var bank = 4.;
    var snow = 0.;
    var rut = 0.;
    var puddle = 0.;
    var roadside = 0.;
    switch i {
        case 0u: { grass = 0.; }
        case 1u: { normal = vec3(0.8, 0.6, 0.); }
        case 2u: { rock = 1.; }
        case 3u: { sand = 1.; }
        case 4u: { bank = -1.; }
        case 5u: { snow = 1.; }
        case 6u: { puddle = 1.; }
        case 7u: { rut = 1.; }
        case 8u: { roadside = 1.; }
        case 9u: { range = 2.; }
        case 10u: { range = 12.; }
        case 11u: { range = 45.; }
        case 12u: { range = 130.; }
        case 13u: { range = 170.; }
        case 14u: { range = 380.; }
        default: { px = 0.76; }
    }
    let eye = normalize(vec3(0.6, 0.035 + 0.080 * f32(i % 5u), -0.8));
    let cover = ground_cover(frame, vec4(1., 1., 1., 0.), p + vec2(0.125, 0.375),
        normal, eye, range, px, vec2(grass, 0.), rock, sand, bank, snow, rut, puddle, roadside);
    let forest = ground_cover(frame, vec4(1., 1., 1., 0.), p + vec2(0.125, 0.375),
        normal, eye, range, px, vec2(0., grass), rock, sand, bank, snow, rut, puddle, roadside);
    let index = 16u * id.y + i;
    let offset = 6u * index;
    observations.ground[offset + 5u] = vec4(forest.canopy, forest.strength);
    observations.ground[offset] = vec4(field.stand, field.warmth, field.bloom, cover.strength);
    observations.ground[offset + 1u] = vec4(cover.sss_weight, cover.tip_factor, cover.normal_tilt_xz);
    let height = 43.75 * f32(i);
    let cut = outcrop(frame.xy, vec3(p.x + 0.125, height, p.y + 0.375), px);
    let mineral = select(rock, f32(i) / 16., i >= 3u);
    let cover_rock = rock_cover(select(1., 0.4, i == 1u), height, mineral);
    observations.ground[offset + 2u] = vec4(cut.color, broken_edge(cover_rock, cut.exposure));

    let scale = 0.005 * exp2(2. * f32(id.y));
    let dx = vec3(scale, 0., 0.);
    let dy = vec3(0., scale * f32(i) / 15., 0.);
    observations.profiles[index] = vec4(
        profile_weight(dx, dy, false, 0.22),
        profile_weight(dx, dy, true, 0.22),
        profile_weight(dx, dy, true, 0.),
        profile_weight((dx + dy) * 0.7071, (dy - dx) * 0.7071, false, 0.22));

    let along = vec3(0., 0.6, 0.8) * scale * (1. + 2. * f32(i));
    let theta = vec2(0.4140625, 0.18359375);
    let axes = vec2(0.01171875, -0.00390625);
    let slope = normalize(vec3(-0.73, 0.14, 0.6));
    let tilt = stone_normal(slope, 4. * cut.tilt);
    let span = stone_span((dx + along) * 0.70710678, (dx - along) * 0.70710678);
    observations.ground[offset + 3u] = vec4(
        sin(6.2831853 * cycles(frame.xy, p, theta)),
        sin(6.2831853 * cycles(frame.xy, p, axes)), dot(slope, tilt), span / stone_span(dx, along));
    observations.ground[offset + 4u] = vec4(
        frost_layer(frame.xy, p, 0., 1.).a, frost_layer(frame.xy, p, 0.72, 0.4).a,
        frost_layer(frame.xy, p, 0.72, 1.).a, frost_layer(frame.xy, p, 0.36, 1.).a);
    observations.widths[index] = vec4(
        grass_footprint(dx, along),
        grass_footprint((dx + along) * 0.70710678, (dx - along) * 0.70710678),
        grass_footprint(dx, dx),
        grass_footprint(dx * 2., along * 2.));
    let blade_height = f32(i / 2u) * 0.05;
    let rise = select(blade_height, -blade_height, i % 2u == 1u);
    let bend = min(1., blade_height * 4.);
    let pack = f32(id.y) * 0.1;
    let close_blade = blade_motion(1., bend, rise, 1., pack);
    let distant = blade_motion(60., bend, rise, 1., pack);
    let middle = blade_motion(16., bend, rise, 1., pack);
    observations.motion[index] = vec4(close_blade.y, close_blade.x, distant.y, middle.w);
    let axis = vec3<f32>(-shift.x, 0., -shift.y);
    let heel = vec4<f32>(axis + vec3(0.,0.,-0.1),1.);
    let ball = vec4<f32>(axis + vec3(0.,0.,0.1),1.);
    let lifted = heel + vec4(0.,0.22,0.,0.);
    let soil = axis + vec3<f32>(0.05 * (f32(i)-7.),0.,0.);
    let contact = shoe_load(soil, heel, ball);
    let air = shoe_load(heel.xyz, lifted, ball);
    let toe = shoe_load(ball.xyz, lifted, ball);
    let stem = select(0.40,-0.40,i%2u==0u) * select(1.,0.,i==7u);
    let bent = flatten_blade(vec4(0.,-min(abs(stem),0.2*f32(id.y/2u)),0.,0.),stem,contact,contact,air,air);
    observations.prints[index]=vec4(bent.x, bent.y + min(abs(stem),0.2*f32(id.y/2u)),air.z,toe.z);
}
"#;
