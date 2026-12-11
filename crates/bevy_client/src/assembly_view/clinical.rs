//! Clinical equipment is fitted to room and fixture roles on every storey.
#[path = "clinical/enclosure.rs"]
mod enclosure;
#[path = "clinical/screens.rs"]
mod screens;
#[path = "clinical/ward.rs"]
pub(super) mod ward;
use super::*;
pub(crate) use enclosure::update as show_walls;

pub(super) fn alcoves<'a>(
    world: &'a Sandbox,
    building: &BuildingPlan,
) -> &'a [worldgen::regional::ClinicalAlcove] {
    match world.worldgen() {
        WorldSource::Region(r) if building.kind == BuildingKind::Hospital => {
            r.clinical_alcoves(building.id)
        }
        _ => &[],
    }
}

/// A working bay or its furnished public approach has a stable cutaway while the player
/// moves within it. The closed patient-room mask remains opaque along that sightline.
pub(crate) fn clinical_sightline(
    world: &Sandbox,
    b: &BuildingPlan,
    camera: Vec3,
) -> Option<(Point, Point)> {
    let eye = world.player();
    let direction = Point::new(camera.x.signum() as i32, camera.z.signum() as i32);
    let level = world.player_level();
    for a in alcoves(world, b).iter().filter(|a| a.level == level) {
        if a.work_cells.contains(&eye) || eye == a.public_door {
            return Some((a.public_door, direction));
        }
        if a.store_cells.contains(&eye) || eye == a.store_door {
            return Some((a.store_door, direction));
        }
        if b.resolved_storeys.as_ref()?.floor(level)?.cell(eye)
            != Some(FloorCellKind::Room(RoomKind::Circulation))
        {
            continue;
        }
        let distance = |p: Point| eye.x.abs_diff(p.x) + eye.y.abs_diff(p.y);
        if let Some(s) = a
            .notice_table
            .into_iter()
            .chain(a.desk_computer)
            .chain(a.hall_plant)
            .filter(|s| distance(s.point) <= 2)
            .min_by_key(|s| distance(s.point))
        {
            return Some((s.point, direction));
        }
        if distance(a.public_door) == 1 {
            return Some((a.public_door, direction));
        }
        if let Some(w) = &a.waiting
            && w.sofa
                .into_iter()
                .chain(w.facing_seats.into_iter().flatten())
                .chain(w.bookcase)
                .any(|s| distance(s.point) <= 3)
        {
            return Some((w.sofa[0].point, direction));
        }
    }
    None
}

pub(super) fn entry(batch: &mut Batch, face: &FacadeFace, lod: Lod) {
    let white = color([0.91, 0.93, 0.88], 1.);
    let enamel = color([0.09, 0.29, 0.39], 1.);
    let at = |p| face.base + face.rotation * p;
    if lod == Lod::Far {
        return;
    }
    let marker = Vec3::new(1.38, 2.36, -0.56);
    batch.oriented_box(
        at(marker),
        Vec3::new(0.67, 0.63, 0.1),
        face.rotation,
        enamel,
    );
    for (x, y, w, h) in [
        (-0.14, 0., 0.074, 0.39),
        (0.14, 0., 0.074, 0.39),
        (0., 0., 0.26, 0.068),
    ] {
        batch.oriented_box(
            at(marker + Vec3::new(x, y, -0.058)),
            Vec3::new(w, h, 0.018),
            face.rotation,
            white,
        );
    }
}

/// Continuous resilient flooring with a welded perimeter strip. Each boundary
/// is read from the resolved room so the strip breaks across actual doorways.
pub(super) fn floor(
    batch: &mut Batch,
    plan: &FloorPlan,
    point: Point,
    at: Vec3,
    room: RoomKind,
    style: &Style,
    lod: Lod,
) {
    let (field, border) = match room {
        RoomKind::Ward => ([0.76, 0.78, 0.69], [0.33, 0.53, 0.51]),
        RoomKind::Nursing | RoomKind::Examination | RoomKind::Bath => {
            ([0.70, 0.79, 0.76], [0.35, 0.50, 0.54])
        }
        RoomKind::Reception => ([0.81, 0.76, 0.66], [0.47, 0.58, 0.56]),
        RoomKind::Circulation => ([0.71, 0.75, 0.71], [0.38, 0.53, 0.53]),
        _ => ([0.66, 0.69, 0.66], [0.45, 0.50, 0.48]),
    };
    batch.horizontal(at, Vec2::ONE, mix_color(style.color, field, 0.90));
    if lod == Lod::Far {
        return;
    }
    let trim = mix_color(style.accent, border, 0.89);
    for (dx, dy) in SIDES {
        if plan.cell(Point::new(point.x + dx, point.y + dy)) == Some(FloorCellKind::Wall) {
            let center = at + Vec3::new(dx as f32 * 0.43, 0.003, dy as f32 * 0.43);
            let size = if dx == 0 {
                Vec2::new(1., 0.14)
            } else {
                Vec2::new(0.14, 1.)
            };
            batch.horizontal(center, size, trim);
        }
    }
}

/// Full-length clinical beds use the same two occupied cells as navigation.
pub(super) fn equipment(
    models: &mut Vec<ModelPlacement>,
    kit: &Kit,
    floor: &FloorPlan,
    slot: &worldgen::PropSlot,
    origin: Vec3,
) -> bool {
    let Some(FloorCellKind::Room(room)) = floor.cell(slot.point) else {
        return false;
    };
    let beds = if room == RoomKind::Ward && slot.role == PropRole::Cot {
        floor.ward_beds(slot.point)
    } else {
        Vec::new()
    };
    let role = match (room, slot.role) {
        (RoomKind::Ward, PropRole::Cot) if beds.len() >= 3 => Role::OpenWardBed,
        (RoomKind::Ward, PropRole::Cot) => Role::WardBed,
        (RoomKind::Ward, PropRole::Table) => Role::BedsideTable,
        (RoomKind::Examination, PropRole::Cot) => Role::ExamTable,
        (RoomKind::Ward | RoomKind::Examination, PropRole::Chair) => Role::MedicalStool,
        _ => return false,
    };
    let toward_aisle = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    let mut placement = ModelPlacement {
        role,
        origin,
        rotation: toward_aisle,
        scale: 1.,
    };
    if matches!(role, Role::WardBed | Role::OpenWardBed | Role::ExamTable) {
        let Some(foot) = floor.clinical_bed_foot(slot.point) else {
            return false;
        };
        let axis = ground(foot) - ground(slot.point);
        placement.origin += axis * 0.5;
        placement.rotation = Quat::from_rotation_y(-axis.z.atan2(axis.x));
        if kit.style(role).model.is_none() && kit.style(Role::Cot).model.is_some() {
            placement.role = Role::Cot;
        }
    } else if kit.style(role).model.is_none() {
        return false;
    }
    models.push(placement);
    if !beds.is_empty() {
        fit_screen(models, floor, &beds, slot, placement, toward_aisle);
    }
    true
}

fn fit_screen(
    models: &mut Vec<ModelPlacement>,
    floor: &FloorPlan,
    beds: &[worldgen::PropSlot],
    cot: &worldgen::PropSlot,
    bed: ModelPlacement,
    toward_aisle: Quat,
) {
    let sample = visual_sample(0x194a_5b21 ^ floor.level as u64, cot.point);
    let screen = match beds {
        [_] if sample % 29 < 4 => {
            let front = toward_aisle * Vec3::NEG_Z;
            let reverse = (bed.rotation * Vec3::Z).dot(front) > 0.;
            ModelPlacement {
                role: Role::PrivacyTrack,
                rotation: if reverse {
                    bed.rotation * Quat::from_rotation_y(std::f32::consts::PI)
                } else {
                    bed.rotation
                },
                ..bed
            }
        }
        [a, b] if a.point == cot.point && sample % 20 < 19 => {
            // Follow a tile edge between the beds so the track leaves the walkable tile centres free.
            let separation = ground(b.point) - ground(a.point);
            let offset = (separation.length() * 0.5).ceil() - 0.5;
            ModelPlacement {
                role: Role::WardDivider,
                origin: bed.origin + separation.normalize() * offset,
                ..bed
            }
        }
        [_, _, _, ..] => {
            let Some(screen) = screens::open_ward(floor, beds, cot, bed) else {
                return;
            };
            screen
        }
        _ => return,
    };
    models.push(screen);
}

pub(super) fn fixture(
    mesh: &mut Batch,
    kit: &Kit,
    room: RoomKind,
    slot: &worldgen::PropSlot,
    origin: Vec3,
) -> bool {
    use RoomKind::{Examination, Nursing, Reception, Ward};
    if !matches!(room, Examination | Nursing | Ward | Reception) {
        return false;
    }
    let role = fixture_role(slot.role);
    let style = kit.style(role);
    if style.model.is_some() {
        return false;
    }
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    let steel = mix_color(style.accent, [0.49, 0.60, 0.60], 0.80);
    let linen = color([0.87, 0.89, 0.81], 1.);
    let teal = mix_color(style.color, [0.22, 0.46, 0.46], 0.80);
    let rubber = color([0.19, 0.25, 0.24], 0.84);
    let mut block = |pos: [f32; 3], size: [f32; 3], tint: Tint| {
        mesh.oriented_box(
            origin + rotation * Vec3::from_array(pos),
            Vec3::from_array(size),
            rotation,
            tint,
        )
    };
    match (room, slot.role) {
        (Ward | Examination, PropRole::Cot) => {
            // The long axis runs along the wall, leaving the generated working side free.
            for x in [-0.59, 0.59] {
                for z in [-0.29, 0.29] {
                    block([x, 0.10, z], [0.11, 0.12, 0.085], rubber);
                    block([x, 0.30, z], [0.047, 0.35, 0.047], steel);
                }
            }
            block([0., 0.46, 0.], [1.46, 0.09, 0.71], steel);
            block(
                [0., 0.55, 0.],
                [1.42, 0.12, 0.69],
                if room == Ward { linen } else { teal },
            );
            block([-0.48, 0.65, 0.], [0.32, 0.09, 0.55], linen);
            block(
                [0.27, 0.623, 0.],
                [0.71, 0.035, 0.70],
                if room == Ward { teal } else { linen },
            );
            for x in [-0.72, 0.72] {
                for z in [-0.29, 0.29] {
                    block([x, 0.61, z], [0.035, 0.32, 0.035], steel);
                }
                block([x, 0.75, 0.], [0.044, 0.052, 0.61], steel);
            }
        }
        (Reception | Nursing | Examination, PropRole::Counter) => {
            let [w, h, d] = style.size;
            let top = if room == Reception {
                mix_color(style.color, [0.71, 0.58, 0.43], 0.74)
            } else {
                linen
            };
            block([0., h * 0.08, 0.], [w * 0.85, h * 0.16, d * 0.78], rubber);
            block([0., h * 0.52, 0.], [w * 0.94, h * 0.79, d * 0.88], teal);
            for bay in [-0.24, 0.24] {
                for drawer in [0.36, 0.66] {
                    block(
                        [w * bay, h * drawer, -d * 0.45],
                        [w * 0.445, h * 0.26, 0.023],
                        top,
                    );
                    block(
                        [w * bay, h * (drawer + 0.07), -d * 0.475],
                        [w * 0.11, 0.025, 0.025],
                        steel,
                    );
                }
            }
            block([0., h * 0.965, 0.], [w, h * 0.07, d], top);
        }
        (Examination, PropRole::Lamp) => {
            block([0., 0.06, 0.], [0.42, 0.085, 0.37], steel);
            block([0.10, 0.71, 0.10], [0.048, 1.27, 0.048], steel);
            block([-0.04, 1.32, 0.10], [0.31, 0.048, 0.054], steel);
            block([-0.18, 1.29, 0.], [0.055, 0.06, 0.25], steel);
            block([-0.18, 1.23, -0.11], [0.23, 0.082, 0.18], teal);
            block([-0.18, 1.18, -0.11], [0.18, 0.02, 0.13], linen);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{PropSlot, storeys::FloorCell};

    #[test]
    fn clinical_model_covers_the_two_solid_cells_in_all_four_directions() {
        let kit = Kit::builtin("survey").unwrap();
        for (facing, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
            let head = Point::new(-32, 48);
            let foot = Point::new(head.x + dx, head.y + dy);
            let cot = PropSlot {
                point: head,
                role: PropRole::Cot,
                facing: (facing as u8 + 1) % 4,
            };
            let mut floor = FloorPlan {
                level: 1,
                edges: vec![],
                cells: [head, foot]
                    .map(|point| FloorCell {
                        point,
                        kind: FloorCellKind::Room(RoomKind::Ward),
                    })
                    .to_vec(),
                props: vec![cot],
            };
            floor.cells.sort_by_key(|c| c.point);
            assert!(!equipment(&mut vec![], &kit, &floor, &cot, Vec3::ZERO));
            floor.props.push(PropSlot {
                point: foot,
                role: PropRole::BedFoot,
                facing: (facing as u8 + 2) % 4,
            });
            floor.props.sort_by_key(|s| s.point);
            let mut models = vec![];
            assert!(equipment(&mut models, &kit, &floor, &cot, Vec3::ZERO));
            assert_eq!(models[0].role, Role::WardBed);
            let axis = Vec3::new(dx as f32, 0., dy as f32);
            assert!((models[0].origin - axis * 0.5).length() < 1e-5);
            assert!((models[0].rotation * Vec3::X - axis).length() < 1e-5);
        }
    }
}
