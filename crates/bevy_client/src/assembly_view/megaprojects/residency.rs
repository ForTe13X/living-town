//! One render owner for each multi-chunk engineering structure.
//!
//! An approach can reach the deck when the chunk containing the centre of
//! the span is several rings away. Terrain residency cannot tell us whether
//! to draw that deck. Choose a single representation from distance to the
//! surveyed footprint, and swap it in one ECS command flush.

use super::*;
use crate::assembly_view::{
    Lod, ViewAssets, chunk::attach_lamps, distant_lod::RING4_OUTER_RADIUS_M, ground_rel, subway,
};
use crate::{Expedition, streaming};
use sandbox_world::WorldSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Band {
    Detail,
    Silhouette,
}

const DETAIL_M: f64 = 180.;
const HYSTERESIS_M: f64 = worldgen::CHUNK_SIZE as f64;

fn representation(plan: &MegaStructurePlan, eye: Point, previous: Option<Band>) -> Option<Band> {
    let bounds = plan.bounds;
    let dx = f64::from(eye.x) - bounds.center[0];
    let dz = f64::from(eye.y) - bounds.center[1];
    let (s, c) = bounds.angle_rad.sin_cos();
    let x = ((dx * c + dz * s).abs() - bounds.half_extents[0]).max(0.);
    let z = ((dz * c - dx * s).abs() - bounds.half_extents[1]).max(0.);
    let radius = |r: f64, retained| if retained { r + HYSTERESIS_M } else { r };
    let distance = x * x + z * z;
    if distance <= radius(DETAIL_M, previous == Some(Band::Detail)).powi(2) {
        Some(Band::Detail)
    } else if distance <= radius(f64::from(RING4_OUTER_RADIUS_M), previous.is_some()).powi(2) {
        Some(Band::Silhouette)
    } else {
        None
    }
}

#[derive(Component)]
pub(in crate::assembly_view) struct Landmark {
    id: u64,
    epoch: u64,
    band: Band,
}

pub(in crate::assembly_view) fn sync_landmarks(
    mut commands: Commands,
    expedition: Res<Expedition>,
    roots: Query<(Entity, &Landmark, &Transform, &Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
) {
    let exp = &*expedition;
    let plans = match exp.world.worldgen() {
        WorldSource::Region(region) if region.features().megaprojects => region.megaprojects(),
        _ => &[],
    };
    let epoch = exp.view_restore_epoch;
    for (entity, root, ..) in &roots {
        if root.epoch != epoch || !plans.iter().any(|p| p.id == root.id) {
            commands.entity(entity).try_despawn();
        }
    }
    if plans.is_empty() {
        return;
    }
    let eye = streaming::live_stream_point(&exp.world, exp.render_origin);
    let hidden = subway::below_street(&exp.world);
    // At most two high crossings and the two major civic works per region.
    for plan in plans {
        let current = roots
            .iter()
            .find(|(_, l, ..)| l.epoch == epoch && l.id == plan.id);
        let previous = current.map(|(_, l, ..)| l.band);
        let desired = representation(plan, eye, previous);
        if desired != previous
            && let Some((entity, ..)) = current
        {
            commands.entity(entity).try_despawn();
        }
        let Some(band) = desired else { continue };
        let at = Transform::from_translation(ground_rel(plan.anchor, exp.render_origin));
        let visibility = if hidden || (exp.world.player_level() < 0 && band == Band::Silhouette) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if let Some((entity, l, position, shown)) = current
            && l.band == band
        {
            if *position != at || *shown != visibility {
                commands.entity(entity).insert((at, visibility));
            }
            continue;
        }
        let root = commands
            .spawn((
                Landmark {
                    id: plan.id,
                    epoch,
                    band,
                },
                at,
                visibility,
            ))
            .id();
        let live = assets.live.is_some();
        if band == Band::Silhouette {
            let mut batch = Batch::default();
            emit_silhouette(&mut batch, plan);
            batch.prebuild(false, plan.anchor);
            batch.spawn(&mut commands, &mut meshes, &assets, root);
            continue;
        }
        let mut building = match plan.kind {
            MegaKind::GrandCentralStation => build_grand_central_station(plan, Vec3::ZERO),
            MegaKind::CathedralCistern => build_cathedral_cistern(plan, Vec3::ZERO),
            MegaKind::CableStayedCrossing => {
                let mut geom = ChunkGeometry::default();
                emit_cable_crossing_detail(&mut geom, plan, Vec3::ZERO);
                geom.foundation.prebuild(live, plan.anchor);
                geom.foundation
                    .spawn(&mut commands, &mut meshes, &assets, root);
                attach_lamps(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    root,
                    geom.lamp_bulbs,
                    geom.lamp_anchors,
                    plan.anchor,
                );
                continue;
            }
        };
        building.prebuild(live, plan.anchor);
        building.attach(
            &mut commands,
            &mut meshes,
            &assets,
            (root, plan.anchor),
            (plan.anchor, streaming::active_building(&exp.world)),
            Lod::Near,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{PCG_V3_REGION_GENERATOR_VERSION as VERSION, WorldFeatures};

    #[test]
    fn independent_landmarks_keep_the_whole_span_live_and_hysteresis_at_both_boundaries() {
        let mut remote = 0;
        for seed in [42, 573114, 99173] {
            let mut features = WorldFeatures::for_version(VERSION);
            features.megaprojects = true;
            let region =
                RegionalWorld::load_or_build_cached_features(seed, VERSION, features).unwrap();
            assert!(
                region
                    .megaprojects()
                    .iter()
                    .any(|p| p.cable_deck().is_some())
            );
            for plan in region.megaprojects() {
                if let Some(span) = plan.deck_bridge_span() {
                    // A traversal remains detailed for the full length, even
                    // when its owner changes from near to distant and back.
                    let mut last = Some(Band::Silhouette);
                    for i in 0..=128 {
                        let t = f64::from(i) / 128.;
                        let pos = |k: usize| {
                            (span.start[k] + (span.end[k] - span.start[k]) * t).round() as i32
                        };
                        let p = Point::new(pos(0), pos(1));
                        last = representation(plan, p, last);
                        assert_eq!(last, Some(Band::Detail));
                    }
                }
                let mut preview = Batch::default();
                emit_silhouette(&mut preview, plan);
                assert!(preview.has_geometry());
                for p in plan.portals.iter().map(|v| v.point).chain([plan.anchor]) {
                    assert_eq!(representation(plan, p, None), Some(Band::Detail));
                    let a = p.chunk();
                    let b = plan.owner_chunk;
                    if (a.x - b.x).abs().max((a.y - b.y).abs()) > sandbox_world::STREAM_RADIUS {
                        remote += 1;
                    }
                }
                let bounds = plan.bounds;
                let (s, c) = bounds.angle_rad.sin_cos();
                let eye = |delta: f64| {
                    Point::new(
                        (bounds.center[0] + c * (bounds.half_extents[0] + delta)).round() as i32,
                        (bounds.center[1] + s * (bounds.half_extents[0] + delta)).round() as i32,
                    )
                };
                let seam = eye(DETAIL_M + 8.);
                assert_eq!(representation(plan, seam, None), Some(Band::Silhouette));
                assert_eq!(
                    representation(plan, seam, Some(Band::Detail)),
                    Some(Band::Detail)
                );
                let far = eye(f64::from(RING4_OUTER_RADIUS_M) + 8.);
                assert_eq!(
                    representation(plan, far, Some(Band::Silhouette)),
                    Some(Band::Silhouette)
                );
                assert_eq!(representation(plan, far, None), None);
            }
        }
        assert!(
            remote > 0,
            "the sample must exercise at least one bank beyond the 5x5 window"
        );
    }
}
