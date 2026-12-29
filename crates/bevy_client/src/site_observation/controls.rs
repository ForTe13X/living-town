//! Observe the propagated GLTF bones, including animation blending and
//! render rebases. Only sample the dwell of a press, outside transitions.
use super::*;
use crate::assembly_view::StationTask;
use crate::character_cast::{Cc0Lod0Rig, LivingResidentActorRoot, LivingResidentCastBridge};
use crate::explorer_figure::{PlayerCc0BoneRest, footing};
use bevy::prelude::{Children, Entity, GlobalTransform, Has, Mesh3d, Name, ViewVisibility, With};

#[derive(SystemParam)]
pub(super) struct Skeletons<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    joints: Query<'w, 's, (&'static Name, &'static GlobalTransform)>,
    player: Query<'w, 's, (&'static PlayerCc0BoneRest, &'static GlobalTransform)>,
    meshes: Query<'w, 's, &'static ViewVisibility, With<Mesh3d>>,
    cameras: Query<
        'w,
        's,
        (&'static bevy::prelude::Camera, &'static GlobalTransform),
        With<bevy::prelude::Camera3d>,
    >,
    avatars: Query<
        'w,
        's,
        &'static bevy::prelude::InheritedVisibility,
        With<crate::explorer_figure::ExplorerCc0Player>,
    >,
    garments: Query<
        'w,
        's,
        (
            &'static Name,
            &'static bevy::mesh::skinning::SkinnedMesh,
            &'static ViewVisibility,
        ),
        With<crate::character_cast::WardrobeAttachedGarment>,
    >,
}

#[derive(Resource, Default)]
pub(super) struct Controls {
    measured: Hands,
    household: BTreeMap<(u64, i8), Housemate>,
    rinse: Samples,
    rest: BedSupport,
    mouth: Samples,
    crossing: [Crossing; 2],
    shelf_frame: FramePoints,
    crown_frame: FramePoints,
    avatar_shown: usize,
    hair_frames: usize,
    hair_visible: usize,
    workers: std::collections::BTreeMap<u64, [Samples; 2]>,
}

/// Camera projection and visibility flags are independent of the rig's
/// contact error. Neither can establish what was occluded in the pixels.
#[derive(Default)]
struct FramePoints {
    expected: usize,
    projected: usize,
    inside: usize,
    extent: Vec2,
    worst_sample: usize,
}

impl FramePoints {
    fn observe(&mut self, parts: &Skeletons, grip: Vec3) {
        self.expected += 1;
        let Some((camera, tf)) = parts.cameras.iter().find(|(cam, _)| cam.is_active) else {
            return;
        };
        let Some(size) = camera.logical_viewport_size() else {
            return;
        };
        let Ok(p) = camera.world_to_viewport(tf, grip) else {
            return;
        };
        let normalized = (p / size * 2. - Vec2::ONE).abs();
        if normalized.is_finite() {
            self.projected += 1;
            if normalized.max_element() > self.extent.max_element() {
                self.worst_sample = self.expected;
            }
            self.extent = self.extent.max(normalized);
            self.inside += usize::from(normalized.max_element() <= 1.);
        }
    }

    fn report(&self) -> Value {
        json!({"expected":self.expected, "projected":self.projected, "inside":self.inside,"peak_abs_ndc":self.extent.to_array(), "worst_sample":self.worst_sample})
    }
}

type Residents<'w, 's> = Query<'w, 's, (Entity, &'static LivingResidentActorRoot, Has<Cc0Lod0Rig>)>;

const DINING: usize = 6;
const SHELF: usize = DINING + 1;
const HANDS: [&str; SHELF + 1] = [
    "operator_contacts",
    "tap_contacts",
    "shower_gestures",
    "cookware_contacts",
    "fridge_contacts",
    "garment_contacts",
    "dining_contacts",
    "shelf_contacts",
];

type Hands = [[Samples; 2]; HANDS.len()];

fn sampling_group(job: crate::assembly_view::StationPose) -> Option<usize> {
    let (group, dwell) = match job.task {
        StationTask::Machine => (0, 1.),
        StationTask::Basin => (1, 0.46),
        StationTask::Shower => (2, 1.1),
        StationTask::Cook => (3, 0.66),
        StationTask::Collect => (4, 0.32),
        StationTask::Laundry => (5, 0.47),
    };
    (job.settled() && job.elapsed.min(job.remaining) >= dwell).then_some(group)
}

fn report_hands(groups: &Hands, out: &mut Value) {
    for (samples, key) in groups.iter().zip(HANDS) {
        if samples.iter().any(|e| e.expected > 0) {
            out[key] = contact_report(samples);
        }
    }
}

#[derive(Default)]
struct Housemate {
    present: usize,
    projected: usize,
    rig: usize,
    mesh_in_view: usize,
    using: usize,
    posed: usize,
    measured: Hands,
}

impl Housemate {
    fn report(&self, id: u64, floor: i8) -> Value {
        let mut row = json!({"resident":id.to_string(),"floor":floor, "present_frames":self.present,
            "projected_frames":self.projected, "detailed_rig_frames":self.rig,
            "mesh_in_view_frames":self.mesh_in_view, "using_frames":self.using,
            "contact_pose_frames":self.posed});
        report_hands(&self.measured, &mut row);
        row
    }
}

#[derive(Default)]
struct Samples {
    expected: usize,
    count: usize,
    sum: Vec3,
    error: f32,
    maximum: f32,
    peak_seconds: f32,
    peak_offset: Vec3,
}

impl Samples {
    fn record(&mut self, diff: Vec3, seconds: f32) {
        self.count += 1;
        self.sum += diff;
        let distance = diff.length();
        self.error += distance;
        if self.count == 1 || distance > self.maximum {
            self.maximum = distance;
            self.peak_seconds = seconds;
            self.peak_offset = diff;
        }
    }

    fn report(&self, frames: &str) -> Value {
        let mut row = json!({"tracked":self.count});
        row[frames] = json!(self.expected);
        if self.count > 0 {
            let denom = self.count as f32;
            row["mean_error_mm"] = json!(self.error / denom);
            row["maximum_error_mm"] = json!(self.maximum);
            row["peak_at_seconds"] = json!(self.peak_seconds);
            row["peak_offset_mm"] = json!(self.peak_offset.to_array());
            row["mean_offset_mm"] = json!((self.sum / denom).to_array());
        }
        row
    }
}

fn presses(
    samples: &mut [Samples; 2],
    parts: &Skeletons,
    roots: [Option<Entity>; 2],
    cell: Vec3,
    job: crate::assembly_view::StationPose,
) {
    grips(
        samples,
        parts,
        roots,
        cell,
        std::array::from_fn(|arm| job.pressing(arm).then_some(job.hands[arm])),
        job.elapsed,
    );
}

fn grips(
    samples: &mut [Samples; 2],
    parts: &Skeletons,
    roots: [Option<Entity>; 2],
    cell: Vec3,
    hands: [Option<Vec3>; 2],
    elapsed: f32,
) {
    for (arm, name) in ["L_Index3", "R_Index3"].into_iter().enumerate() {
        let Some(target) = hands[arm] else {
            continue;
        };
        let entry = &mut samples[arm];
        entry.expected += 1;
        let Some(root) = roots[arm] else {
            continue;
        };
        let Some((_, joint)) = parts
            .children
            .iter_descendants(root)
            .filter_map(|e| parts.joints.get(e).ok())
            .find(|(n, _)| n.as_str() == name)
        else {
            continue;
        };
        let pad = joint.transform_point(Vec3::Y * 0.018);
        entry.record((pad - cell - target) * 1000., elapsed);
    }
}

fn contact_report(samples: &[Samples; 2]) -> Value {
    json!({"left":samples[0].report("press_frames"),"right":samples[1].report("press_frames")})
}

// The simulation advances in Update. Read joints only after the corresponding
// frame's local transforms and the new render origin have both propagated.
pub(super) fn measure(
    mut contacts: ResMut<Controls>,
    exp: Res<Expedition>,
    observation: Res<Observation>,
    view: ObservationView,
    parts: Skeletons,
    residents: Residents,
    cast: Option<Res<LivingResidentCastBridge>>,
) {
    if observation.render_ready() && !observation.finished() {
        contacts.sample(&exp, &view, &parts, &residents);
        contacts.sample_housemates(&exp, &parts, &residents, cast.as_deref());
    }
}

impl Controls {
    fn sample(
        &mut self,
        exp: &Expedition,
        view: &ObservationView,
        parts: &Skeletons,
        residents: &Residents,
    ) {
        self.sample_workers(exp, parts, residents);
        let cell = crate::explorer_position(&exp.world) - crate::ground(exp.render_origin);
        let rig = view.players.single().ok();
        if exp.is_archviz()
            && (exp.world.active_interior().is_some()
                || exp.world.active_non_grid_fixtures().is_some())
            && let Some(head) = rig.and_then(|r| r.head_ent)
            && let Ok((bone, joint)) = parts.player.get(head)
        {
            let axes = joint.rotation() * bone.rest_world_rot.inverse();
            if parts.avatars.single().is_ok_and(|v| v.get()) {
                self.avatar_shown += 1;
            }
            self.crown_frame.observe(
                parts,
                joint.translation() + axes * crate::explorer_figure::CROWN * joint.scale().y,
            );
        }
        if let Some(bed) =
            crate::assembly_view::bed_motion(&exp.world, exp.world.active_protagonist_id())
        {
            self.rest
                .observe(parts, cell, rig.and_then(|r| r.head_ent), bed);
            if bed.phase >= 0.9999 {
                self.hair_frames += 1;
                if let Some(head) = rig.and_then(|r| r.head_ent)
                    && parts.garments.iter().any(|(name, skin, visible)| {
                        name.as_str() == "WardrobeHair"
                            && skin.joints.contains(&head)
                            && visible.get()
                    })
                {
                    self.hair_visible += 1;
                }
            }
            return;
        }
        let roots = rig.map_or([None; 2], |r| [r.l_hand_ent, r.r_hand_ent]);
        if let Some(meal) =
            crate::assembly_view::eating_for(&exp.world, exp.world.active_protagonist_id())
            && meal.settled()
        {
            grips(
                &mut self.measured[DINING],
                parts,
                roots,
                cell,
                meal.hands.map(Some),
                meal.elapsed,
            );
            if meal.lift >= 0.999 {
                self.mouth.expected += 1;
                if let Some(head) = rig.and_then(|r| r.head_ent)
                    && let Ok((_, joint)) = parts.joints.get(head)
                {
                    // A head-local face reference. This rig has no lip joint.
                    let face = joint.transform_point(Vec3::new(0., -0.036, 0.09));
                    self.mouth
                        .record((face - cell - meal.bowl) * 1000., meal.elapsed);
                }
            }
            return;
        }
        let Some(job) = crate::assembly_view::station_pose(&exp.world) else {
            if let Some(hand) = exp.shelf_reach.as_ref().and_then(|r| r.contact(&exp.world))
                && hand.pressing()
            {
                let mut targets = [None; 2];
                targets[hand.arm] = Some(hand.grip);
                self.shelf_frame.observe(parts, cell + hand.grip);
                grips(
                    &mut self.measured[SHELF],
                    parts,
                    roots,
                    cell,
                    targets,
                    hand.phase * crate::explorer_figure::ShelfReach::DURATION,
                );
            }
            return;
        };
        if let Some(sill) = job.sill {
            let exit = usize::from(job.elapsed > job.remaining);
            if (job.approach_time()..=job.entry_time()).contains(&job.elapsed.min(job.remaining)) {
                self.crossing[exit].observe(parts, cell, job, sill);
            }
        }
        let Some(group) = sampling_group(job) else {
            return;
        };
        if let Some(center) = job.spray_center {
            self.rinse.expected += 1;
            if let Some(rig) = rig
                && let Some(head) = rig.head_ent
                && let Ok((_, joint)) = parts.joints.get(head)
            {
                let crown = joint.transform_point(Vec3::Y * 0.101);
                self.rinse
                    .record((crown - cell - center).with_y(0.) * 1000., job.elapsed);
            }
        }
        presses(&mut self.measured[group], parts, roots, cell, job);
    }

    fn sample_housemates(
        &mut self,
        exp: &Expedition,
        parts: &Skeletons,
        residents: &Residents,
        cast: Option<&LivingResidentCastBridge>,
    ) {
        let w = &exp.world;
        for (actor, sid) in housemates(w) {
            let stats = self.household.entry((sid, w.player_level())).or_default();
            stats.present += 1;
            if let Some(bridge) = cast.filter(|b| b.active) {
                stats.projected += usize::from(
                    bridge
                        .residents
                        .iter()
                        .any(|r| r.resident_id == sid && r.visible),
                );
                stats.posed += usize::from(bridge.contacts.contains_key(&sid));
            }
            let root = residents
                .iter()
                .find_map(|(e, r, detailed)| (r.0 == sid).then_some((e, detailed)));
            if let Some((e, detailed)) = root {
                stats.rig += usize::from(detailed);
                // This is the renderer's visibility test, not pixel coverage.
                stats.mesh_in_view += usize::from(
                    parts
                        .children
                        .iter_descendants(e)
                        .any(|child| parts.meshes.get(child).is_ok_and(|v| v.get())),
                );
            }
            if w.agent_fixture_use(actor).is_none() {
                continue;
            }
            stats.using += 1;
            let base = crate::ground_rel(w.agent_position(actor).point, exp.render_origin)
                .with_y(crate::explorer_position(w).y);
            if let Some(meal) = crate::assembly_view::eating_for(w, actor)
                && meal.settled()
            {
                grips(
                    &mut stats.measured[DINING],
                    parts,
                    [root.map(|(e, _)| e); 2],
                    base,
                    meal.hands.map(Some),
                    meal.elapsed,
                );
                continue;
            }
            let Some(job) = crate::assembly_view::station_pose_for(w, actor) else {
                continue;
            };
            let Some(group) = sampling_group(job) else {
                continue;
            };
            presses(
                &mut stats.measured[group],
                parts,
                [root.map(|(e, _)| e); 2],
                base,
                job,
            );
        }
    }

    fn sample_workers(&mut self, exp: &Expedition, parts: &Skeletons, residents: &Residents) {
        use crate::assembly_view::{non_grid::non_grid_floor_y, station_pose_for};
        let w = &exp.world;
        if w.households().is_empty() {
            return;
        }
        let Some(b) = w.active_non_grid_building() else {
            return;
        };
        let level = w.player_level();
        let Some(fx) = w.active_non_grid_fixtures() else {
            return;
        };
        let Some(floor) = fx.floor(level) else {
            return;
        };
        for f in &floor.fixtures {
            if f.kind != worldgen::NonGridFixtureKind::Workstation {
                continue;
            }
            let at = worldgen::storeys::StoreyPosition {
                point: f.point,
                level,
            };
            let Some(session) = w.work_session_at(fx.door, at) else {
                continue;
            };
            let actor = session.worker;
            if actor == w.active_protagonist_id() {
                continue;
            }
            let Some(job) = station_pose_for(w, actor) else {
                continue;
            };
            if job.elapsed.min(job.remaining) < 1. {
                continue;
            }
            let Some(warm) = w.agent_store().warm().get(actor.0 as usize) else {
                continue;
            };
            let id = warm.stable_id;
            let root = residents
                .iter()
                .find_map(|(e, r, _)| (r.0 == id).then_some(e));
            let base = crate::ground_rel(w.agent_position(actor).point, exp.render_origin)
                .with_y(non_grid_floor_y(w, &b, level));
            presses(
                self.workers.entry(id).or_default(),
                parts,
                [root; 2],
                base,
                job,
            );
        }
    }

    pub(super) fn report(&self, out: &mut Value) {
        if !self.household.is_empty() {
            out["household_contacts"] = json!(
                self.household
                    .iter()
                    .map(|(&(id, floor), s)| s.report(id, floor))
                    .collect::<Vec<_>>()
            );
        }
        if !self.workers.is_empty() {
            out["resident_contacts"]=json!(self.workers.iter()
                .map(|(id,samples)|json!({"resident":id.to_string(),"hands":contact_report(samples)}))
                .collect::<Vec<_>>());
        }
        if self.crossing.iter().any(|c| c.expected != 0) {
            out["rim_crossing"] =
                json!({"entry":self.crossing[0].report(),"exit":self.crossing[1].report()});
        }
        if self.rinse.expected > 0 {
            out["spray_axis_to_crown"] = self.rinse.report("expected");
        }
        if self.crown_frame.expected != 0 {
            out["crown_frame"] = self.crown_frame.report();
            out["crown_frame"]["avatar_shown"] = json!(self.avatar_shown);
        }
        if self.shelf_frame.expected != 0 {
            out["shelf_frame"] = self.shelf_frame.report();
        }
        if self.hair_frames > 0 {
            out["rest_hair"] =
                json!({"settled_frames":self.hair_frames, "view_visible":self.hair_visible});
        }
        if self.rest.expected > 0 {
            out["bed_support"] = self.rest.report();
        }
        if self.mouth.expected > 0 {
            out["spoon_to_face"] = self.mouth.report("expected");
        }
        report_hands(&self.measured, out);
    }
}

struct LowerBody {
    joints: [[Vec3; 3]; 2],
    soles: [[Vec3; 5]; 2],
}

impl LowerBody {
    fn measure(parts: &Skeletons, cell: Vec3) -> Option<Self> {
        use crate::character_cast::Cc0BoneRole::*;
        let mut legs = [[None; 3]; 2];
        let mut soles = [None; 2];
        for (bone, pose) in &parts.player {
            let (leg, joint) = match bone.role {
                LThigh => (0, 0),
                RThigh => (1, 0),
                LShin => (0, 1),
                RShin => (1, 1),
                LFoot => (0, 2),
                RFoot => (1, 2),
                _ => continue,
            };
            legs[leg][joint] = Some(pose.translation() - cell);
            if joint == 2 {
                let delta = pose.rotation() * bone.rest_world_rot.inverse();
                soles[leg] = Some(footing::sole(
                    pose.translation() - cell,
                    delta,
                    leg == 1,
                    pose.scale().y,
                ));
            }
        }
        if legs.iter().flatten().any(Option::is_none) {
            return None;
        }

        Some(Self {
            joints: legs.map(|l| l.map(|v| v.expect("complete joints"))),
            soles: soles.map(|s| s.expect("complete foot")),
        })
    }
}

/// Measure rigid skull vertices and boot outlines against the actual
/// triangles in the current frame, independently of the pose solver.
#[derive(Default)]
struct BedSupport {
    expected: usize,
    tracked: usize,
    settled: usize,
    head_samples: usize,
    boot_samples: usize,
    lowest: Option<f32>,
    largest_gap: Option<f32>,
    head_height: Option<(f32, f32)>,
    skull_gap: Option<(f32, f32)>,
}

impl BedSupport {
    fn observe(
        &mut self,
        parts: &Skeletons,
        cell: Vec3,
        head: Option<Entity>,
        bed: crate::assembly_view::BedMotion,
    ) {
        self.expected += 1;
        let settled = bed.phase >= 0.9999;
        if settled {
            self.settled += 1;
            if let Some((bone, joint)) = head.and_then(|id| parts.player.get(id).ok()) {
                let p = joint.translation() - cell;
                if let Some(y) = bed.mesh_top(p) {
                    let above = (p.y - y) * 1000.;
                    let (lo, hi) = self.head_height.unwrap_or((above, above));
                    self.head_height = Some((lo.min(above), hi.max(above)));
                }
                let axes = joint.rotation() * bone.rest_world_rot.inverse();
                let mut gap = f32::INFINITY;
                for v in crate::explorer_figure::OCCIPUT {
                    let q = p + axes * v * joint.scale().y;
                    let Some(y) = bed.mesh_top(q) else {
                        gap = f32::NAN;
                        break;
                    };
                    gap = gap.min((q.y - y) * 1000.);
                }
                if gap.is_finite() {
                    let (lo, hi) = self.skull_gap.unwrap_or((gap, gap));
                    self.skull_gap = Some((lo.min(gap), hi.max(gap)));
                    self.head_samples += 1;
                }
            }
        }
        let Some(body) = LowerBody::measure(parts, cell) else {
            return;
        };
        self.tracked += 1;
        for boot in body.soles {
            let closest = boot
                .into_iter()
                .filter_map(|p| bed.mesh_top(p).map(|y| (p.y - y) * 1000.))
                .reduce(f32::min);
            if let Some(gap) = closest {
                self.lowest = Some(self.lowest.map_or(gap, |v| v.min(gap)));
                if settled {
                    self.boot_samples += 1;
                    self.largest_gap = Some(self.largest_gap.map_or(gap, |v| v.max(gap)));
                }
            }
        }
    }

    fn report(&self) -> Value {
        json!({"expected":self.expected,"tracked":self.tracked,
            "settled_frames":self.settled,"head_samples":self.head_samples,
            "settled_boot_samples":self.boot_samples,
            "lowest_sole_over_bed_mm":self.lowest,"largest_settled_heel_gap_mm":self.largest_gap,
            "skull_clearance_mm":self.skull_gap,"head_joint_above_pillow_mm":self.head_height})
    }
}

/// Measure both directions, including the frames before the hands
/// settle. These are skeletal clearances with a shoe envelope.
/// Keep absent joints and absent crossing samples visible in the report.
#[derive(Default)]
struct Crossing {
    expected: usize,
    tracked: usize,
    overlaps: usize,
    min_sole: Option<f32>,
    min_limb: Option<f32>,
    max_support_error: f32,
}

impl Crossing {
    fn observe(
        &mut self,
        parts: &Skeletons,
        cell: Vec3,
        job: crate::assembly_view::StationPose,
        sill: Vec3,
    ) {
        self.expected += 1;
        let Some(body) = LowerBody::measure(parts, cell) else {
            return;
        };
        self.tracked += 1;
        let out = bevy::prelude::Quat::from_rotation_y(job.yaw) * Vec3::Z;
        let depth = |pt: Vec3| (pt - job.feet).dot(out);
        let mut support = f32::INFINITY;
        for ([hip, knee, ankle], sole) in body.joints.into_iter().zip(body.soles) {
            for (a, b) in [(hip, knee), (knee, ankle)] {
                for i in 0..=24 {
                    let p = a.lerp(b, i as f32 / 24.);
                    let d = depth(p);
                    let gap = (sill.x - d)
                        .max(d - sill.y)
                        .max(0.)
                        .hypot((p.y - sill.z).max(0.));
                    self.min_limb = Some(self.min_limb.map_or(gap, |old| old.min(gap)));
                }
            }
            if let Some(clearance) = footing::clearance(&sole, depth, sill) {
                self.overlaps += 1;
                self.min_sole = Some(self.min_sole.map_or(clearance, |old| old.min(clearance)));
            }
            let floor = if depth(ankle) < sill.x {
                job.feet.y
            } else {
                0.
            };
            let base = sole.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            support = support.min((base - floor).abs());
        }
        self.max_support_error = self.max_support_error.max(support);
    }

    fn report(&self) -> Value {
        json!({"expected":self.expected, "tracked":self.tracked, "boot_over_rim_samples":self.overlaps,
            "min_sole_clearance_mm":self.min_sole.map(|x|x*1000.),
            "min_limb_axis_clearance_mm":self.min_limb.map(|x|x*1000.),
            "max_support_offset_mm":(self.tracked>0).then_some(self.max_support_error*1000.)})
    }
}
