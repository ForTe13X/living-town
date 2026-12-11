use super::*;
use worldgen::PropSlot;

fn delta(from: Point, to: Point) -> IVec2 {
    IVec2::new(to.x - from.x, to.y - from.y)
}

fn step(p: Point, by: IVec2) -> Point {
    Point::new(p.x + by.x, p.y + by.y)
}

fn horizontal(by: IVec2) -> Vec3 {
    Vec3::new(by.x as f32, 0., by.y as f32)
}

/// An even bed pitch puts the midpoint on a walkable tile centre. Both
/// opposing rows use the same edge of that tile, relative to the room door.
fn doorway_tangent(floor: &FloorPlan, head: Point) -> Option<IVec2> {
    for point in floor.room_region(head, |_| true) {
        for (x, y) in SIDES {
            if floor.cell(step(point, IVec2::new(x, y))) == Some(FloorCellKind::Door) {
                return Some(IVec2::new(y, -x));
            }
        }
    }
    None
}

pub(super) fn open_ward(
    floor: &FloorPlan,
    beds: &[PropSlot],
    cot: &PropSlot,
    bed: ModelPlacement,
) -> Option<ModelPlacement> {
    let foot = floor.clinical_bed_foot(cot.point)?;
    let axis = delta(cot.point, foot);
    let side = IVec2::new(-axis.y, axis.x);
    let mut shares_row = false;
    let mut next_pitch = None;
    for other in beds {
        let span = delta(cot.point, other.point);
        if span == IVec2::ZERO || span.dot(axis) != 0 {
            continue;
        }
        if floor
            .clinical_bed_foot(other.point)
            .is_none_or(|end| delta(other.point, end) != axis)
        {
            continue;
        }
        shares_row = true;
        let pitch = span.dot(side);
        if pitch > 0 {
            next_pitch = Some(next_pitch.map_or(pitch, |old: i32| old.min(pitch)));
        }
    }

    // The compact source triples have curtains alongside individual head
    // bays. Keep the full fabric behind a paired bed's working side; leave
    // the isolated bed's fabric gathered at its head.
    let (role, offset) = if beds.len() == 3 || !shares_row {
        let (dx, dy) = *SIDES.get(usize::from(cot.facing))?;
        let back = IVec2::new(-dx, -dy);
        if back.dot(axis) != 0 {
            return None;
        }
        let role = if shares_row {
            Role::WardDivider
        } else {
            Role::PrivacyTrack
        };
        (role, 0.5 * back.dot(side) as f32)
    } else {
        // Only the first of two neighboring heads emits the divider. Its
        // length runs from head to foot, stopping before the central aisle.
        let pitch = next_pitch?;
        if pitch < 2 {
            return None;
        }
        let mut offset = pitch as f32 * 0.5;
        if pitch % 2 == 0 {
            let sign = doorway_tangent(floor, cot.point).map_or(0, |forward| forward.dot(side));
            let sign = if sign == 0 { side.x + side.y } else { sign };
            offset += 0.5 * sign as f32;
        }
        (Role::WardDivider, offset)
    };

    // Place both posts inside the bed's two-tile depth. The fabric follows
    // a shared edge of ward cells, clear of wall ends and doorway openings.
    let lower = offset.floor() as i32;
    for end in [cot.point, foot] {
        for lane in [lower, lower + 1] {
            if floor.cell(step(end, side * lane)) != Some(FloorCellKind::Room(RoomKind::Ward)) {
                return None;
            }
        }
    }
    // The gathered model carries its rail off-centre. Translating it keeps
    // the cloth gathered at the head on either side of a rotated bed.
    let rail_z = if role == Role::PrivacyTrack {
        0.422
    } else {
        0.
    };
    Some(ModelPlacement {
        role,
        origin: bed.origin + horizontal(side) * (offset - rail_z),
        ..bed
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    fn rotate(mut offset: IVec2, turns: u8) -> IVec2 {
        for _ in 0..turns {
            offset = IVec2::new(-offset.y, offset.x);
        }
        offset
    }

    fn ward(count: usize, turns: u8, origin: Point) -> FloorPlan {
        let p = |x, y| step(origin, rotate(IVec2::new(x, y), turns));
        let mut cells = vec![FloorCell {
            point: p(-1, 0),
            kind: FloorCellKind::Door,
        }];
        for x in 0..7 {
            for y in -5..=5 {
                cells.push(FloorCell {
                    point: p(x, y),
                    kind: FloorCellKind::Room(RoomKind::Ward),
                });
            }
        }
        let high = if count == 3 { 1 } else { 2 };
        let mut props = vec![];
        for (number, (x, y, axis, work)) in [
            (0, -2, 1, 0),
            (0, high, 1, 2),
            (6, high, -1, 2),
            (6, -2, -1, 0),
        ]
        .into_iter()
        .take(count)
        .enumerate()
        {
            let foot_facing = if axis == 1 { 3 } else { 1 };
            props.push(PropSlot {
                point: p(x, y),
                role: PropRole::Cot,
                facing: (work + turns) % 4,
            });
            props.push(PropSlot {
                point: p(x + axis, y),
                role: PropRole::BedFoot,
                facing: (foot_facing + turns) % 4,
            });
            if count >= 3 {
                let behind = if number == 0 || number == 3 { 1 } else { -1 };
                props.push(PropSlot {
                    point: p(x + axis, y + behind),
                    role: PropRole::Table,
                    facing: (foot_facing + 2 + turns) % 4,
                });
            }
        }
        cells.sort_by_key(|c| c.point);
        props.sort_by_key(|p| p.point);
        FloorPlan {
            level: 2,
            cells,
            props,
            edges: vec![],
        }
    }

    fn place(floor: &FloorPlan) -> Vec<ModelPlacement> {
        let kit = Kit::builtin("survey").unwrap();
        let mut models = vec![];
        for cot in floor.props.iter().filter(|p| p.role == PropRole::Cot) {
            assert!(equipment(&mut models, &kit, floor, cot, ground(cot.point)));
        }
        models
    }

    #[test]
    fn opposing_wards_keep_each_rotated_screen_out_of_the_aisle() {
        let origin = Point::new(-28, 41);
        for count in [3, 4] {
            for turns in 0..4 {
                let floor = ward(count, turns, origin);
                let models = place(&floor);
                assert_eq!(
                    models
                        .iter()
                        .filter(|m| m.role == Role::OpenWardBed)
                        .count(),
                    count
                );
                let screens: Vec<_> = models
                    .iter()
                    .filter(|m| matches!(m.role, Role::PrivacyTrack | Role::WardDivider))
                    .collect();
                let expected: &[(f32, f32, Role)] = if count == 3 {
                    &[
                        (0.5, -1.5, Role::WardDivider),
                        (0.5, 0.5, Role::WardDivider),
                        (5.5, 0.5, Role::PrivacyTrack),
                    ]
                } else {
                    &[(0.5, 0.5, Role::WardDivider), (5.5, 0.5, Role::WardDivider)]
                };
                assert_eq!(screens.len(), expected.len());
                let along = horizontal(rotate(IVec2::X, turns));
                let across = horizontal(rotate(IVec2::Y, turns));
                for &(x, y, role) in expected {
                    let centre = ground(origin) + along * x + across * y;
                    let screen = screens
                        .iter()
                        .find(|m| {
                            let rail_z = if m.role == Role::PrivacyTrack {
                                0.422
                            } else {
                                0.
                            };
                            let rail = m.origin + m.rotation * Vec3::Z * rail_z;
                            m.role == role && rail.distance(centre) < 1e-4
                        })
                        .unwrap();
                    let head_to_foot = if x < 3. { along } else { -along };
                    assert!((screen.rotation * Vec3::X).distance(head_to_foot) < 1e-5);
                    // Both track ends remain over the two bed-depth tiles,
                    // including on the side facing the central path.
                    for end in [-0.835, 0.835] {
                        let depth = (centre + head_to_foot * end - ground(origin)).dot(along);
                        assert!(!((1.5..4.5).contains(&depth)));
                    }
                }
            }
        }
    }

    #[test]
    fn existing_single_and_twin_wards_keep_their_screen_frequency_and_fit() {
        for count in [1, 2] {
            let mut outcomes = [false; 2];
            for x in 0..128 {
                let floor = ward(count, 0, Point::new(x, 0));
                let anchor = Point::new(x, -2);
                let sample = visual_sample(0x194a_5b21 ^ floor.level as u64, anchor);
                let screened = if count == 1 {
                    sample % 29 < 4
                } else {
                    sample % 20 < 19
                };
                let models = place(&floor);
                assert_eq!(models.len(), count + usize::from(screened));
                outcomes[usize::from(screened)] = true;
                if screened {
                    let screen = models.iter().find(|m| m.role != Role::WardBed).unwrap();
                    let (role, lateral) = if count == 1 {
                        (Role::PrivacyTrack, 0.)
                    } else {
                        (Role::WardDivider, 1.5)
                    };
                    assert_eq!(screen.role, role);
                    assert_eq!(screen.origin, ground(anchor) + Vec3::new(0.5, 0., lateral));
                    assert!((screen.rotation * Vec3::X).distance(Vec3::X) < 1e-5);
                }
                if outcomes == [true, true] {
                    break;
                }
            }
            assert_eq!(outcomes, [true, true]);
        }
    }
}
