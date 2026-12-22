//! Fit both sides of a residential property line in the street's metre frame.

use crate::{Point, region::SettlementKind, sample, storeys::StoreyPosition};

use super::{CompactHouse, Frame, ResidentialDrive, TractParcel, orient_fittings, within};

const PARCEL: u64 = 0x05ac_0822_ab73_270b;
const GARDEN: u64 = 0xf07c_9f67_ac3d_b989;
const FRONT: i32 = 6;
const REAR_LIMIT: i32 = 45;
const SIDE_CLEAR: i32 = 2;
const DRIVE: u64 = 0x4452_4956;
const DRIVE_CENTER: i32 = FRONT + 3;

pub(super) struct HomeRow {
    pub frame: Frame,
    pub tier: SettlementKind,
    pub sign: i32,
    pub front: i32,
}

struct Envelope {
    left: i32,
    right: i32,
    rear: i32,
    door: i32,
    setback: i32,
    shallow_walls: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Plot {
    low: i32,
    high: i32,
    door: i32,
    lane: Option<i32>,
}

pub(super) fn fit_pair(
    seed: u64,
    fit_drives: bool,
    HomeRow {
        frame,
        tier,
        sign,
        front,
    }: HomeRow,
    forms: [CompactHouse; 2],
    pair: &mut [TractParcel],
) -> [Option<ResidentialDrive>; 2] {
    if pair.len() < 2 {
        return [None; 2];
    }
    let row_address = frame.world(sign * FRONT, front + 5);
    let key = sample(seed, PARCEL, row_address.x, row_address.y);
    let bounds = |parcel: &TractParcel| -> Option<Envelope> {
        let (setback, door) = frame.local(parcel.id);
        let building = parcel.plan_ref()?;
        let storeys = building.resolved_storeys.as_ref()?;
        let mut envelope = Envelope {
            left: door - front - 1,
            right: door - front + 1,
            rear: sign * setback,
            door: door - front,
            setback: sign * setback,
            shallow_walls: None,
        };
        for cell in storeys.floors.iter().flat_map(|floor| &floor.cells) {
            let (across, along) = frame.local(cell.point);
            envelope.left = envelope.left.min(along - front);
            envelope.right = envelope.right.max(along - front);
            envelope.rear = envelope.rear.max(sign * across);
        }
        for cell in &storeys.floor(0)?.cells {
            let (across, along) = frame.local(cell.point);
            if sign * across <= DRIVE_CENTER + 2 {
                let along = along - front;
                let (first, last) = envelope.shallow_walls.unwrap_or((along, along));
                envelope.shallow_walls = Some((first.min(along), last.max(along)));
            }
        }
        Some(envelope)
    };
    let (Some(a_env), Some(b_env)) = (bounds(&pair[0]), bounds(&pair[1])) else {
        return [None; 2];
    };
    let envelopes = [a_env, b_env];
    let stable_addresses = [pair[0].id, pair[1].id];
    let requests = stable_addresses.map(|p| {
        let roll = sample(seed, DRIVE, p.x, p.y);
        (fit_drives && roll % 100 < 18).then_some(roll)
    });
    let [a, b] = &envelopes;
    let target = 28 + ((a.right - a.left) - (b.right - b.left)) / 2 + (key % 7) as i32 - 3;
    let Some(plots) = placements(&envelopes, requests, target, key, 22..=34) else {
        return [None; 2];
    };

    // Prepare both dwellings and their reserved approaches before publishing
    // either half of the block. A failed fit leaves the two established plans.
    let mut fitted = [pair[0].clone(), pair[1].clone()];
    let mut drives = [None; 2];
    for (index, candidate) in fitted.iter_mut().enumerate() {
        let Plot {
            low,
            high,
            door,
            lane,
        } = plots[index];
        let shape = &envelopes[index];
        let garden = if tier == SettlementKind::Village {
            8
        } else {
            5
        };
        let garden_draw = sample(key, GARDEN, index as i32, shape.setback) % 5;
        let rear = (shape.rear + garden + garden_draw as i32).min(REAR_LIMIT);
        let (min, max) = frame.rect(sign * FRONT, front + low, sign * rear, front + high);
        let walk = frame.rect(
            sign * FRONT,
            front + door - 1,
            sign * (shape.setback - 1),
            front + door + 1,
        );
        let approach = frame.world(sign * (shape.setback - 1), front + door);
        let sidewalk = frame.world(sign * (FRONT - 1), front + door);
        if !frame.owns(sidewalk)
            || !within(walk.0, min, max)
            || !within(Point::new(walk.1.x - 1, walk.1.y - 1), min, max)
        {
            return [None; 2];
        }
        let id = frame.world(sign * shape.setback, front + door);
        let mut plan = forms[index].plan(id, candidate.forward);
        orient_fittings(seed, &mut plan);
        let Some(storeys) = plan.resolved_storeys.as_ref() else {
            return [None; 2];
        };
        let reachable = storeys.reachable_cells(
            StoreyPosition {
                point: id,
                level: 0,
            },
            |_| true,
        );
        if storeys.floors.iter().any(|floor| {
            floor.cells.iter().any(|cell| {
                !within(cell.point, min, max)
                    || (floor.level == 0 && within(cell.point, walk.0, walk.1))
                    || (cell.kind.walkable()
                        && !floor.props.iter().any(|p| p.point == cell.point)
                        && !reachable.contains(&StoreyPosition {
                            point: cell.point,
                            level: floor.level,
                        }))
            })
        }) {
            return [None; 2];
        }
        if let Some(lane) = lane {
            if !(lane - 1..=lane + 1).all(|along| {
                frame.street(sign * 3, front + along)
                    && [4, 5]
                        .into_iter()
                        .all(|depth| frame.owns(frame.world(sign * depth, front + along)))
            }) {
                return [None; 2];
            }
            let Some(request) = requests[index] else {
                return [None; 2];
            };
            let drive = ResidentialDrive::new(
                seed,
                id,
                frame.world(sign * DRIVE_CENTER, front + lane),
                candidate.forward,
                stable_addresses[index],
                request,
            );
            if drive.cells().filter(|&p| drive.on_pad(p)).any(|p| {
                !within(p, min, max)
                    || within(p, walk.0, walk.1)
                    || storeys.floor(0).and_then(|f| f.cell(p)).is_some()
            }) {
                return [None; 2];
            }
            drives[index] = Some(drive);
        }
        candidate.id = id;
        candidate.min = min;
        candidate.max = max;
        candidate.path = walk;
        candidate.approach = approach;
        candidate.plan = Some(plan);
    }
    pair.clone_from_slice(&fitted);
    drives
}

fn placements(
    [a, b]: &[Envelope; 2],
    requests: [Option<u64>; 2],
    target: i32,
    key: u64,
    seams: impl Iterator<Item = i32>,
) -> Option<[Plot; 2]> {
    seams
        .filter_map(|seam| {
            let plot = |shape: &Envelope, low: i32, high: i32, request: Option<u64>| {
                let least = (low + SIDE_CLEAR - shape.left).max(-3);
                let most = (high - SIDE_CLEAR - shape.right).min(3);
                (least..=most)
                    .map(|shift| {
                        let door = shape.door + shift;
                        let lane =
                            request.and_then(|roll| drive_lane(shape, low, high, shift, roll));
                        let missing = request.is_some() && lane.is_none();
                        (
                            (missing, shift.abs(), sample(key, PARCEL, shift, door), door),
                            Plot {
                                low,
                                high,
                                door,
                                lane,
                            },
                        )
                    })
                    .min_by_key(|(score, _)| *score)
                    .map(|(_, plot)| plot)
            };
            let plots = [
                plot(a, 5, seam - 1, requests[0])?,
                plot(b, seam + 1, 51, requests[1])?,
            ];
            let moved = a.door.abs_diff(plots[0].door) + b.door.abs_diff(plots[1].door);
            let cost = 2 * target.abs_diff(seam) + moved;
            let missing = requests
                .into_iter()
                .zip(plots)
                .filter(|(want, p)| want.is_some() && p.lane.is_none())
                .count();
            Some(((missing, cost, sample(key, PARCEL, seam, 0), seam), plots))
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, plots)| plots)
}

fn drive_lane(shape: &Envelope, low: i32, high: i32, shift: i32, roll: u64) -> Option<i32> {
    let door = shape.door + shift;
    let preferred = if roll & (1 << 12) == 0 { -1 } else { 1 };
    (low + 2..=high - 2)
        .filter(|&lane| {
            lane.abs_diff(door) >= 4
                && shape
                    .shallow_walls
                    .is_none_or(|(first, last)| lane + 1 < first + shift || lane - 1 > last + shift)
        })
        .min_by_key(|&lane| {
            (
                (lane - door).signum() != preferred,
                door.abs_diff(lane),
                lane,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_the_same_feasible_seam_in_reverse_order() {
        let envelopes = [
            Envelope {
                left: 9,
                right: 26,
                rear: 37,
                door: 17,
                setback: 12,
                shallow_walls: None,
            },
            Envelope {
                left: 33,
                right: 43,
                rear: 28,
                door: 38,
                setback: 11,
                shallow_walls: None,
            },
        ];
        let chosen = placements(&envelopes, [None; 2], 25, 61, 22..=34).unwrap();
        assert_eq!(
            Some(chosen),
            placements(&envelopes, [None; 2], 25, 61, (22..=34).rev())
        );
        assert!(chosen[0].door < 17);
        assert_eq!(chosen[1].low - chosen[0].high, 2);
        assert!(placements(&envelopes, [None; 2], 22, 61, 22..=23).is_none());
    }
}
