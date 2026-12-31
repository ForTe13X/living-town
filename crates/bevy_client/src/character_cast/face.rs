//! One actor's face controls, shared by the body, eyes and hair.
//! The glTF loader places the morph weights on the node and a reference
//! on its mesh. Clothing is spawned separately and owns its own weights.
use super::Cc0Lod0MorphTarget;
use bevy::{mesh::morph::MeshMorphWeights, prelude::*};

#[derive(Component, Clone, Copy)]
pub(super) struct Face([f32; 12]);

impl Face {
    pub fn new(shape: [f32; 12]) -> Self {
        Self(shape.map(|x| (x * 0.85).clamp(-0.85, 0.85)))
    }

    pub(super) fn socket(
        &self,
        body: &crate::character_registry::ManifestBodyEntry,
        name: &str,
    ) -> Vec3 {
        let Some(shifts) = body.eye_socket_deltas_m.get(name) else {
            return Vec3::ZERO;
        };
        shifts
            .iter()
            .zip(self.0)
            .map(|(&v, w)| Vec3::from(v) * w)
            .sum()
    }

    pub fn bind(
        &self,
        commands: &mut Commands,
        nodes: &mut Query<&mut MorphWeights>,
        actor: Entity,
        part: Entity,
        source: Option<&MeshMorphWeights>,
    ) {
        let owner = match source {
            Some(MeshMorphWeights::Reference(node)) => *node,
            _ => part,
        };
        let Ok(mut node) = nodes.get_mut(owner) else {
            return;
        };
        let weights = node.weights_mut();
        // The shared body and garment cut already supplies the physique.
        // Do not let the source size morphs move sockets a second time.
        match weights.len() {
            42 => {
                weights[..12].copy_from_slice(&self.0);
                weights[12..18].fill(0.);
                commands.entity(actor).insert(*self);
                commands.entity(owner).insert(Cc0Lod0MorphTarget(actor));
            }
            6 => weights.fill(0.),
            _ => {}
        }
    }

    pub fn hair(&self, hair: &Mesh) -> Option<MeshMorphWeights> {
        let names = hair.morph_target_names()?;
        let mut weights = Vec::with_capacity(names.len());
        for name in names {
            weights.push(
                self.0[match name.as_str() {
                    "pca_00_jaw_width" => 0,
                    "pca_06_brow_ridge" => 6,
                    "pca_11_face_roundness" => 11,
                    _ => return None,
                }],
            );
        }
        Some(MeshMorphWeights::Value { weights })
    }
}

/// Resolve the simulation's coarse affect into the resting face before
/// applying conversation, food and sleep. A positive mood alone should
/// soften a resting face without holding a greeting for an entire walk.
pub(super) fn resting_face(
    dir: &mut super::MicroActingDirective,
    fatigue: u8,
    clock: f32,
    seed: u64,
) {
    let f = &mut dir.facs_24;
    if dir.gaze_target_id.is_none() && dir.utterance_tag == 0 {
        for channel in [2, 3, 8, 9, 13, 14, 22, 23] {
            f[channel] *= 0.16;
        }
        if f[12] < 0.04 {
            f[12] = 0.;
        }
    }

    // A simulation tick outlasts a complete blink. Replace the tick pulse
    // with a quick close, a brief seal and a slower release on the render clock.
    let period = 3.55 + (seed & 255) as f32 * (0.9 / 255.);
    let t = clock.rem_euclid(period);
    let u = (t / 0.061).min((0.208 - t) / 0.110).clamp(0., 1.);
    let blink = u * u * (3. - 2. * u);
    let droop = f32::from(fatigue.min(100)) * 0.0028;
    f[0] = droop + blink * (1. - droop);
    f[1] = f[0];
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, ecs::system::RunSystemOnce, mesh::PrimitiveTopology};

    #[test]
    fn the_resting_face_blinks_briefly_and_yields_to_social_expression() {
        let happy = super::super::MicroActingDirective {
            facs_24: [0.6; 24],
            ..Default::default()
        };
        for hz in [15, 30, 60, 144, 240] {
            let mut sealed = 0;
            let mut squint = 0;
            for sample in 0..hz {
                let mut dir = happy;
                resting_face(&mut dir, 0, sample as f32 / hz as f32, 13);
                assert_eq!(dir.facs_24[0], dir.facs_24[1]);
                sealed += i32::from(dir.facs_24[0] > 0.98);
                squint += i32::from(dir.facs_24[0] > 0.15);
                assert!(dir.facs_24[8] < 0.1);
                assert_eq!(dir.facs_24[12], happy.facs_24[12]);
            }
            assert!(sealed > 0 && squint as f32 / (hz as f32) < 0.21);
        }
        let mut greeting = super::super::MicroActingDirective {
            gaze_target_id: Some(17),
            ..happy
        };
        resting_face(&mut greeting, 100, 1.0, 13);
        assert_eq!(greeting.facs_24[8], 0.6);
        assert!((greeting.facs_24[0] - 0.28).abs() < 0.0001);
    }

    #[test]
    fn gltf_nodes_drive_expressions_and_the_same_identity_reaches_the_scalp() {
        let mut world = World::new();
        let actor = world.spawn_empty().id();
        let mut shape = [0.; 12];
        shape[0] = 0.8;
        shape[6] = -0.4;
        shape[11] = 0.15;
        let fit = Face::new(shape);
        let mut hair = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        assert!(fit.hair(&hair).is_none());
        hair.set_morph_target_names(vec![
            "pca_11_face_roundness".into(),
            "pca_00_jaw_width".into(),
            "pca_06_brow_ridge".into(),
        ]);
        let Some(MeshMorphWeights::Value { weights: scalp }) = fit.hair(&hair) else {
            panic!("missing head fit");
        };
        let nodes = [42, 42, 6].map(|n| {
            let id = world
                .spawn(MorphWeights::new(vec![0.25; n], None).expect("rig channels"))
                .id();
            world.spawn((ChildOf(id), MeshMorphWeights::Reference(id)));
            id
        });
        world
            .run_system_once(
                move |mut cmd: Commands,
                      mut weights: Query<&mut MorphWeights>,
                      parts: Query<(Entity, &MeshMorphWeights)>| {
                    for (part, source) in &parts {
                        fit.bind(&mut cmd, &mut weights, actor, part, Some(source));
                    }
                },
            )
            .expect("bind appearance");
        assert_eq!(
            world.get::<Face>(actor).expect("socket driver").0,
            shape.map(|v| v * 0.85)
        );
        for node in nodes {
            let values = world
                .get::<MorphWeights>(node)
                .expect("controller")
                .weights();
            let tagged = world.get::<Cc0Lod0MorphTarget>(node);
            if values.len() == 6 {
                assert!(tagged.is_none());
                assert_eq!(values, &[0.; 6]);
                continue;
            }
            assert_eq!(tagged.expect("expression controller").0, actor);
            assert_eq!([values[11], values[0], values[6]].as_slice(), scalp);
            assert!(values[0] > 0. && values[6] < 0.);
            assert_eq!(&values[12..18], &[0.; 6]);
            assert_eq!(values[18], 0.25, "changing clothes must not end a blink");
        }
    }
}
