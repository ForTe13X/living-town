#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn one_smile_can_finish_before_the_next_answer_begins() {
    use sandbox_world::inhabitants::MealReply::*;
    for visitor in [true, false] {
        for r in [Accepted, Full, AlreadyServed] {
            let (smile, brow, speech) = response(r, crate::shop_encounter::DURATION, visitor);
            assert_eq!((smile, brow, speech), (0., 0., [0.; 2]));
            let start = crate::shop_encounter::CAN_REPEAT;
            let left = crate::shop_encounter::DURATION - start;
            for i in 0..=40 {
                let t = left * i as f32 / 40.;
                let (last_smile, last_brow, end) = response(r, start + t, visitor);
                for next in [Accepted, Full, AlreadyServed] {
                    let (s, b, words) = response(next, t, visitor);
                    // The next brow cue overlaps the end of a smile.
                    // The two lines must never fight for the same lips.
                    assert_eq!((s, words), (0., [0.; 2]));
                    let pose = offer_expression(next, t, visitor, Some((r, start + t)));
                    assert_eq!(pose, (last_smile, last_brow.max(b), end));
                }
            }
        }
    }
    let (s, _, words) = response(Accepted, 2.83, false);
    assert!(s > 0.98 && words == [0.; 2]);
    assert!(response(Accepted, 2.83, true).0 > 0.56);
}

#[test]
fn resting_fingers_leave_the_bag_shelf_and_handoff_unmodified() {
    for id in [0, u64::MAX, 573114] {
        for v in empty_fingers(id, false, false, None, None) {
            assert!((0.62..0.88).contains(&v));
        }
        for t in [0.33, 0.7, 1.4, 2.1, 2.65] {
            assert_eq!(empty_fingers(id, true, true, None, Some(t)), [0.; 2]);
            let free = empty_fingers(id, false, false, None, Some(t));
            assert_eq!(free[0], 0.);
            assert!(free[1] > 0.62);
            assert_eq!(empty_fingers(id, true, true, Some(t), None), [0.; 2]);
        }
    }
}

#[test]
fn face_proportions_persist_through_expression_and_do_not_move_eye_contacts() {
    let mut dna = sandbox_world::resident_dna::ResidentDNA {
        face_pca: [-127; 12],
        ..default()
    };
    let a = Face::new(Entity::PLACEHOLDER, dna);
    dna.face_pca = [127; 12];
    let b = Face::new(Entity::PLACEHOLDER, dna);
    assert_ne!(a.neutral, b.neutral);
    assert_eq!(&a.weights([1.; 5])[5..], &a.weights([0.; 5])[5..]);
    assert!(a.neutral.iter().all(|x| x.abs() <= 1.));
    for name in [
        "claire_parisian",
        "julien_parisian",
        "elena_alpine",
        "marcus_engineer",
    ] {
        let body = fit(&format!("char_{name}_Body")).expect("a supported portrait has a fit");
        for side in [1., -1.] {
            for height in [-5., 0., 4.] {
                let eye = Vec3::new(body.eye.x * side, body.eye.y + height, body.eye.z + 6.);
                assert_eq!(body.shape(eye * 0.001).neutral, [Vec3::ZERO; 3]);
            }
        }
        let chin = Vec3::new(32., body.eye.y - body.mouth_down - 13., body.eye.z + 10.);
        let jaw = body.shape(chin * 0.001).neutral[0];
        assert!(jaw.x > 0.003 && jaw.length() < 0.010);
        assert_eq!(body.shape(Vec3::Y).neutral, [Vec3::ZERO; 3]);
    }
}

#[test]
fn temple_and_throat_hold_soft_occlusion_without_tinting_the_mouth_or_palm() {
    for n in [
        "claire_parisian",
        "julien_parisian",
        "elena_alpine",
        "marcus_engineer",
    ] {
        let body = fit(&format!("char_{n}_Body")).expect("a supported portrait has a fit");
        let at = |p: Vec3| body.shelter((p + body.eye.with_x(0.)) * 0.001);
        for point in [
            Vec3::new(75., -4., -36.),
            Vec3::new(7., -118., -59.),
            Vec3::new(41., 49., 2.),
        ] {
            let shade = at(point);
            assert!(shade.min_element() >= 0.44 && shade.max_element() < 0.86);
        }
        for point in [
            Vec3::new(0., -68., 15.),
            Vec3::new(467., -745., 17.),
            Vec3::new(31., 1., 6.),
        ] {
            assert_eq!(at(point), Vec3::ONE);
        }
    }
}

#[test]
fn both_eyes_have_a_convex_highlight_and_an_unchanged_back() {
    for name in [
        "claire_parisian",
        "elena_alpine",
        "julien_parisian",
        "marcus_engineer",
    ] {
        let fit = fit(&format!("char_{name}_Eyes")).expect("a supported portrait has a fit");
        for sign in [-1., 1.] {
            let mut center = fit.eye;
            center.x *= sign;
            let (apex, normal, _) = fit.corneal_surface(center + Vec3::Z * 5.1, Vec3::Z);
            let (rim, n, pigment) = fit.corneal_surface(center + Vec3::new(6., 0., 6.4), Vec3::Z);
            assert!(apex.z > rim.z + 1. && apex.z < center.z + 8.);
            assert!((normal - Vec3::Z).length() < 0.001 && n.x > 0.3 && n.is_normalized());
            assert!(pigment.min_element() > 0.6 && pigment.max_element() < 0.9);
            let back = center - Vec3::Z * 10.;
            let (still, rear, _) = fit.corneal_surface(back, -Vec3::Z);
            assert_eq!((still, rear), (back, -Vec3::Z));
        }
    }
}

#[test]
fn hair_cards_taper_without_moving_roots_or_mutating_other_topologies() {
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD,
    );
    let root = [[-0.01, 0., 0.], [0., 0., 0.], [0.01, 0., 0.]];
    let points: Vec<[f32; 3]> = root
        .into_iter()
        .chain(root.map(|[x, _, z]| [x, -0.08, z]))
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 6]);
    let body = fit("char_elena_alpine_").expect("a supported portrait has a fit");
    assert!(!hair::dress(body, &mut mesh, 0));
    let uv: Vec<[f32; 2]> = [0., 1.]
        .into_iter()
        .flat_map(|v| [0., 0.5, 1.].map(|u| [u, v]))
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    assert!(hair::dress(body, &mut mesh, 0));
    assert!(!hair::dress(body, &mut mesh, 0));
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!()
    };
    assert_eq!(p[..3], root);
    assert!((0.001..0.009).contains(&(p[5][0] - p[3][0])));
    assert!(p[4][1] < -0.07);
}

#[test]
fn collar_keeps_source_joint_indices_and_normalized_skin_weights() {
    let mesh = knit(1.388, -0.100, 10, 17, 0.60, Cut::Wrap);
    let Some(VertexAttributeValues::Uint16x4(ids)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        panic!()
    };
    let Some(VertexAttributeValues::Float32x4(w)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        panic!()
    };
    let Some(VertexAttributeValues::Float32x3(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
        panic!()
    };
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!()
    };
    // The jacket placket starts 12 mm forward in this binding.
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        panic!()
    };
    assert_eq!(uv.len(), 65 * 25);
    assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
    for j in 0..25 {
        let edge = j * 65;
        assert_eq!(pos[edge], pos[edge + 64]);
        assert_eq!(n[edge], n[edge + 64]);
        assert_eq!(uv[edge + 64][0] - uv[edge][0], 20.);
    }
    let near = pos[65][2];
    assert!((0.014..=0.029).contains(&near));
    assert!(pos[0][2] < near - 0.007);
    let shoulder = Vec3::from_array(pos[16 * 65 + 16]);
    assert!(shoulder.x > 0.102 && shoulder.y > 1.438);
    assert_eq!(ids.len(), w.len());
    assert!(ids.iter().all(|b| *b == [10, 17, 0, 0]));
    assert!(
        w.iter()
            .all(|a| (a.iter().sum::<f32>() - 1.).abs() < 0.0001 && a[1] <= 0.60)
    );
    assert!(n.iter().all(|x| Vec3::from_array(*x).is_normalized()));
}

#[test]
fn speaking_opens_the_real_lip_seam_and_rests_nearly_closed() {
    for (name, a, b) in [
        ("elena_alpine", [1.22, 22.07], [-0.03, 22.45]),
        ("claire_parisian", [0.89, 20.87], [-0.39, 21.13]),
        ("julien_parisian", [0.91, 18.34], [-0.30, 18.69]),
        ("marcus_engineer", [0.90, 19.85], [-0.30, 20.95]),
    ] {
        let fit = fit(&format!("char_{name}_Body")).expect("a supported portrait has a fit");
        let edge = |p: [f32; 2], u, weight| {
            let point = Vec3::new(0., fit.eye.y - fit.mouth_down + p[0], fit.eye.z + p[1]) * 0.001;
            let shape = fit.fitted_shape(point, Vec2::new(u, 529.2) / 1024.);
            p[0] + (shape.rest.y + shape.open.y * weight) * 1000.
        };
        let gap = |w| edge(a, 924.7, w) - edge(b, 936.9, w);
        assert!((0.0..0.55).contains(&gap(0.)));
        assert!((4.5..6.9).contains(&gap(0.74)));
    }
}

#[test]
fn speaking_smile_keeps_a_broad_lower_curve_and_raised_corners() {
    // Contact, outer edge and commissures on the two real lip loops.
    let f = fit("char_elena_alpine_Body").expect("a supported portrait has a fit");
    for sign in [-1., 1.] {
        let sample = |x: f32, y: f32, z: f32, u: f32, open: f32| {
            let at = Vec3::new(x * sign, f.eye.y - f.mouth_down + y, f.eye.z + z) * 0.001;
            let shape = f.fitted_shape(at, Vec2::new(u, 529.2 - x * sign * 0.75) / 1024.);
            y + (shape.rest.y + shape.smile.y + open * shape.open.y) * 1000.
        };
        for open in [0., 0.32, 0.74] {
            let a = sample(0., -0.03, 22.45, 936.9, open);
            let b = sample(5.79, 0.46, 21.66, 936.8, open);
            let c = sample(22.31, -0.20, 11.34, 929.73, open);
            let upper = sample(0., 1.22, 22.07, 924.74, open);
            let crest = sample(8.41, 2.42, 21.63, 924.81, open);
            assert!(
                (a - b).abs() < 1.1 && (crest - upper).abs() < 1.7,
                "{a} {b} {upper} {crest}"
            );
            assert!(upper > a && c > b + 1.35, "{a} {b} {c}");
        }
    }
}

#[test]
fn voiced_vowels_keep_the_lip_corners_together() {
    let f = fit("char_elena_alpine_Body").expect("a supported portrait has a fit");
    for side in [-1., 1.] {
        let lip = |x: f32, y: f32, z, u| {
            let p = Vec3::new(side * x, f.eye.y - f.mouth_down + y, f.eye.z + z);
            let s = f.fitted_shape(p * 0.001, Vec2::new(u, 529.2 - side * 16.) / 1024.);
            let rest = y + 1000. * s.rest.y;
            (rest, rest + 700. * s.open.y, s.pigment)
        };
        let a = lip(19.4, 0.60, 13.4, 928.2);
        let b = lip(20.4, -1.50, 12.2, 935.3);
        assert!((0.25..1.0).contains(&(a.0 - b.0)));
        assert!(a.1 - b.1 < 1.5 && b.2.y < 0.25);
    }
}

#[test]
fn smiling_does_not_drive_the_lids_through_each_other() {
    for body in [
        "claire_parisian",
        "elena_alpine",
        "julien_parisian",
        "marcus_engineer",
    ] {
        let fit = fit(&format!("char_{body}_Body")).expect("a supported portrait has a fit");
        for x in [-7., -1., 6.] {
            for smile in [0., 0.25, 0.65, 1.] {
                let close = |y| {
                    let p = fit.eye + Vec3::new(x, y, 8.);
                    let shape = fit.shape(p * 0.001);
                    y + 1000. * (shape.blink.y * (1. - smile * SQUINT) + shape.smile.y * smile)
                };
                assert!((close(4.) - close(-5.)).abs() < 0.02);
            }
        }
    }
}

#[test]
fn lip_cues_are_local_finite_and_end_before_release() {
    use sandbox_world::inhabitants::MealReply::*;
    for r in [Accepted, Full, AlreadyServed] {
        for tick in 0..=360 {
            let weights = articulation(r, tick as f32 * 0.01);
            assert!(weights.iter().all(|x| (0.0..=1.).contains(x)));
            if !(152..=274).contains(&tick) {
                assert_eq!(weights, [0.; 2]);
            }
        }
    }
    let elena = fit("char_elena_alpine_Body").expect("a supported portrait has a fit");
    let upper = elena.shape(Vec3::new(0., 1.532, 0.052));
    let lower = elena.shape(Vec3::new(0., 1.525, 0.048));
    assert!(lower.open.y < -0.004 && upper.open.y > 0.);
    assert!(articulation(Full, 1.97)[1] > 0.8);
    assert_eq!(articulation(Accepted, 1.97)[1], 0.);
}

#[test]
fn a_downward_glance_does_not_pierce_the_lower_lid_during_a_blink() {
    // Millimetres in the right half of the Julien skin. Sample the actual
    // triangle at the outer rim, including a point below the lash. Testing
    // the two edges alone misses the speck that appeared in the reverse.
    let fit = fit("char_julien_parisian_Body").expect("a supported portrait has a fit");
    let moved = |p: Vec3| {
        let shape = fit.shape((fit.eye + p) * 0.001);
        p + shape.blink * 1000.
    };
    let corner = moved(Vec3::new(14.14, -1.98, -0.02));
    let lower = moved(Vec3::new(14.14, -2.23, -1.10));
    assert!((corner.y - lower.y).abs() < 0.02);
    let [a, b, c] = [
        Vec3::new(5.501, -13.195, 2.032),
        Vec3::new(10.141, -10.870, 0.163),
        Vec3::new(5.377, -11.794, 2.976),
    ]
    .map(moved);
    let center = Vec3::new(-1.167, 1.071, -9.130);
    let iris = fit
        .corneal_surface(fit.eye + Vec3::new(6.442, -2.414, 5.129), Vec3::Z)
        .0
        - fit.eye;
    let gaze = Quat::from_rotation_y(0.20) * Quat::from_rotation_x(0.31);
    let spot = center + gaze * (iris - center);
    let ray = Mat3::from_cols(b - a, c - a, -Vec3::Z).inverse() * (spot - a);
    assert!(ray.x >= 0. && ray.y >= 0. && ray.x + ray.y < 1.);
    assert!((0.16..0.55).contains(&ray.z), "cover = {} mm", ray.z);
}

#[test]
fn eyelid_edges_close_together_without_moving_the_jaw_or_shirt() {
    for name in [
        "claire_parisian",
        "elena_alpine",
        "julien_parisian",
        "marcus_engineer",
    ] {
        let fit = fit(&format!("char_{name}_Body")).expect("a supported portrait has a fit");
        let high = fit.eye + Vec3::new(0., 4., 8.);
        let low = fit.eye + Vec3::new(0., -5., 7.);
        let close = |v: Vec3| v.y + fit.shape(v * 0.001).blink.y * 1000.;
        assert!((close(high) - close(low)).abs() < 0.02);
        let lip = fit.shape(Vec3::new(
            0.024,
            (fit.eye.y - fit.mouth_down) * 0.001,
            0.045,
        ));
        assert!(lip.smile.y > 0.003 && lip.blink == Vec3::ZERO);
        let body = fit.shape(Vec3::Y);
        assert_eq!(
            (body.blink, body.smile, body.demur),
            (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO)
        );
    }
    assert!(fit("unknown_Body").is_none());
}

#[test]
fn saved_dyes_and_groom_have_independent_bounded_variants() {
    let mut dna = sandbox_world::resident_dna::ResidentDNA::default();
    let player = Look::new(&dna, false);
    let first = Look::new(&dna, true);
    dna.fabric_palettes[2] ^= 32;
    let jacket = Look::new(&dna, true);
    assert_ne!(jacket.outfit.coat, first.outfit.coat);
    assert_eq!(jacket.outfit.scarf, first.outfit.scarf);
    dna.fabric_palettes[5] ^= 8;
    let edge = Look::new(&dna, true);
    assert_eq!(jacket.outfit.coat, edge.outfit.coat);
    assert_ne!(jacket.outfit.scarf, edge.outfit.scarf);
    let mut styles = [false; 4];
    for i in 0..48 {
        dna.hair_style_id = i;
        dna.wardrobe_slots[5] = i % 8;
        let current = Look::new(&dna, true);
        assert_eq!(current.iris, first.iris);
        assert_eq!(current.outfit.coat, edge.outfit.coat);
        assert_eq!(Look::new(&dna, false).outfit, player.outfit);
        styles[current.hair as usize] = true;
    }
    assert!(styles.into_iter().all(|seen| seen));
}

#[test]
fn four_grooms_keep_shipping_hair_vertices_clear_of_the_eyes() {
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
    use std::{fs, path::Path};

    // Read only the packed float attributes of the shipped cards.
    fn floats<const N: usize>(g: &serde_json::Value, bin: &[u8], id: usize) -> Vec<[f32; N]> {
        let a = &g["accessors"][id];
        let b = &g["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        assert_eq!(a["componentType"], 5126);
        assert_eq!(b["buffer"], 0);
        let stride = 4 * N;
        assert_eq!(
            b["byteStride"].as_u64().unwrap_or(stride as u64),
            stride as u64
        );
        let start = b["byteOffset"].as_u64().unwrap_or(0) as usize
            + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let n = a["count"].as_u64().unwrap() as usize;
        assert!(n <= 32_000 && stride * n <= b["byteLength"].as_u64().unwrap() as usize);
        bin[start..start + stride * n]
            .chunks_exact(stride)
            .map(|v| {
                std::array::from_fn(|i| f32::from_le_bytes(v[i * 4..][..4].try_into().unwrap()))
            })
            .collect()
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/kits/models");
    for actor in [
        "claire_parisian",
        "elena_alpine",
        "julien_parisian",
        "marcus_engineer",
    ] {
        let file = fs::read(root.join(format!("char_{actor}.glb"))).unwrap();
        let n = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&file[20..20 + n]).unwrap();
        let bin = &file[28 + n..];
        let name = format!("char_{actor}_HairCardsMesh");
        let fit = fit(&name).unwrap();
        let hair = json["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == name)
            .unwrap();
        let index = |key: &str| hair["primitives"][0]["attributes"][key].as_u64().unwrap() as usize;
        let positions = floats::<3>(&json, bin, index("POSITION"));
        let uv = floats::<2>(&json, bin, index("TEXCOORD_0"));
        let mut source = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        source.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone());
        source.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            floats::<3>(&json, bin, index("NORMAL")),
        );
        source.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.clone());
        let mut samples: Vec<Vec<Vec3>> = Vec::new();
        for style in 0..4 {
            let mut mesh = source.clone();
            assert!(hair::dress(fit, &mut mesh, style), "{name}");
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            let Some(VertexAttributeValues::Float32x3(normals)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!()
            };
            let Some(VertexAttributeValues::Float32x4(tints)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!()
            };
            assert_eq!(points.len(), positions.len());
            assert_eq!(tints.len(), points.len());
            assert!(tints.iter().all(|rgba| rgba[3] == 1.));
            let mut gap = f32::INFINITY;
            let mut fringe = vec![];
            for (i, &p) in points.iter().enumerate() {
                let q = Vec3::from_array(p) * 1000.;
                let eye = fit.eye.with_x(fit.eye.x.copysign(q.x));
                assert!(
                    q.is_finite() && Vec3::from_array(normals[i]).is_normalized(),
                    "{name} {style} {i}"
                );
                gap = gap.min(q.distance(eye));
                if uv[i][1] == 0. && positions[i][1] * 1000. > fit.eye.y + 40. {
                    assert!(
                        q.distance(Vec3::from_array(positions[i]) * 1000.) < 0.01,
                        "root {name} {style} {i}"
                    );
                }
                if uv[i][0] == 0.5 && uv[i][1] == 1. && positions[i][2] * 1000. > eye.z - 31. {
                    fringe.push(q);
                }
            }
            assert!(gap > 12., "{name} {style} nearest point {gap} mm");
            for other in &samples {
                let changed = other
                    .iter()
                    .zip(&fringe)
                    .filter(|(a, b)| a.distance(**b) > 6.)
                    .count();
                assert!(changed > 16, "{name} {style} only {changed} changed tips");
            }
            samples.push(fringe);
        }
    }
}
