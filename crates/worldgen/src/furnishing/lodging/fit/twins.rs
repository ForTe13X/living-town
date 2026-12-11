//! Parallel single beds installed with their shared light and physical support.
use super::*;
use std::collections::BTreeMap;

pub(super) fn allocate(
    version: u32,
    property: Property,
    profile: u64,
    units: &[(HotelGuest, BTreeSet<Point>)],
) -> BTreeMap<Point, GuestTwinFit> {
    use Property::{GalleryLampCourt, GalleryPrintCourt, GalleryWritingCourt};
    let mut selected = BTreeMap::new();
    if version < crate::regional::TWIN_GUEST_REGION_GENERATOR_VERSION
        || !matches!(
            property,
            GalleryLampCourt | GalleryPrintCourt | GalleryWritingCourt
        )
    {
        return selected;
    }
    let mut sizes = BTreeMap::<usize, Vec<Point>>::new();
    for (guest, cells) in units {
        let span = |coord: fn(&Point) -> i32| {
            cells.iter().map(coord).max().unwrap_or(0) - cells.iter().map(coord).min().unwrap_or(0)
                + 1
        };
        let (w, h) = (span(|p| p.x), span(|p| p.y));
        let shape = (w.min(h), w.max(h), cells.len());
        let writing_bay = property == GalleryWritingCourt
            && (shape == (5, 7, 35)
                || version >= crate::regional::COURT_DISTRICT_REGION_GENERATOR_VERSION
                    && shape == (5, 8, 34));
        if shape == (4, 5, 20) || writing_bay {
            sizes.entry(cells.len()).or_default().push(guest.entrance);
        }
    }
    for (area, mut entries) in sizes {
        // The compact lamp properties had 2/8 and 2/4 twin rooms; the two
        // compact painted properties had 2/6 and 0/5 respectively. The
        // writing-table property had four twin rooms among eight larger bays.
        let (numerator, denominator, kind) = match (property, area) {
            (GalleryWritingCourt, 34 | 35) => (4, 8, GuestTwinFit::SharedWritingTable),
            (GalleryPrintCourt, _) if (profile >> 32).is_multiple_of(2) => {
                (0, 5, GuestTwinFit::SharedDrawers)
            }
            (GalleryPrintCourt, _) => (2, 6, GuestTwinFit::SharedDrawers),
            (GalleryLampCourt, _) if units.len() <= 4 => (2, 4, GuestTwinFit::SharedDrawers),
            _ => (2, 8, GuestTwinFit::SharedDrawers),
        };
        entries.sort_unstable_by_key(|&p| (sample(profile, 0x59ad_0472, p.x, p.y), p));
        // Unbiased deterministic rounding also admits an all-double small property.
        let rounding = (sample(profile, 0x59ad_5510, area as i32, entries.len() as i32)
            % denominator as u64) as usize;
        let quota = (entries.len() * numerator + rounding) / denominator;
        for (i, p) in entries.into_iter().enumerate() {
            selected.insert(
                p,
                if i < quota {
                    kind
                } else {
                    GuestTwinFit::NotRequested
                },
            );
        }
    }
    selected
}

pub(super) struct Installed {
    pub beds: [GuestBed; 2],
    pub drawers: PropSlot,
    pub writing_table: Option<PropSlot>,
}

pub(super) fn install(r: &mut Room<'_>, kind: GuestTwinFit) -> Option<Installed> {
    let mut candidates = Vec::new();
    for &first in &r.free {
        for facing in 0..4 {
            let side = facing + 1;
            let middle = step(first, side);
            let second = step(middle, side);
            let beds = [(first, facing + 3), (second, side)].map(|(head, outward)| GuestBed {
                head,
                foot: step(head, facing),
                companion: None,
                facing,
                approach: step(head, outward),
            });
            let surface = slot(middle, facing, PropRole::Table);
            let front = step(middle, facing);
            let blocked = [first, beds[0].foot, middle, second, beds[1].foot];
            if blocked.iter().any(|&p| !r.clear(p))
                || !r.free.contains(&front)
                || r.f.edge_between(middle, front).is_some()
                || beds.iter().any(|b| {
                    !r.free.contains(&b.approach)
                        || r.f.edge_between(b.head, b.approach).is_some()
                        || r.f.edge_between(b.head, b.foot).is_some()
                        || r.f.edge_between(b.head, middle).is_some()
                })
            {
                continue;
            }
            let rank = (
                beds.iter()
                    .filter(|b| !inward_wall(r.f, b.head, facing))
                    .count(),
                beds.iter().filter(|b| r.keep.contains(&b.approach)).count(),
                sample(r.seed, 0x59ad_8ce2 + u64::from(facing), first.x, first.y),
            );
            candidates.push((rank, beds, surface, blocked));
        }
    }
    candidates.sort_unstable_by_key(|c| c.0);
    for (_, beds, surface, blocked) in candidates {
        if !r.can_block(&blocked) {
            continue;
        }
        // A writing-table suite must keep real, separate drawers. The case
        // cannot occupy either bedside or the writing table's working square.
        let separate = if kind == GuestTwinFit::SharedWritingTable {
            let working = [
                beds[0].approach,
                beds[1].approach,
                step(surface.point, surface.facing),
            ];
            let Some(case) = writing_suite_drawers(r, &blocked, &working) else {
                continue;
            };
            Some(case)
        } else {
            None
        };
        for bed in beds {
            r.add_bed(bed);
        }
        for s in std::iter::once(surface).chain(separate) {
            r.add(s);
            r.keep.insert(step(s.point, s.facing));
        }
        return Some(Installed {
            beds,
            drawers: separate.unwrap_or(surface),
            writing_table: separate.map(|_| surface),
        });
    }
    None
}

fn writing_suite_drawers(
    r: &Room<'_>,
    group: &[Point; 5],
    working: &[Point; 3],
) -> Option<PropSlot> {
    let mut choices = Vec::new();
    for &p in &r.free {
        if !r.clear(p) || group.contains(&p) || working.contains(&p) {
            continue;
        }
        for facing in 0..4 {
            let front = step(p, facing);
            if r.free.contains(&front)
                && !group.contains(&front)
                && r.f.edge_between(p, front).is_none()
            {
                choices.push((
                    !inward_wall(r.f, p, facing),
                    sample(r.seed, 0x59ad_abe4 + u64::from(facing), p.x, p.y),
                    p,
                    facing,
                ));
            }
        }
    }
    choices.sort_unstable();
    choices.into_iter().find_map(|(_, _, p, facing)| {
        let [a, b, c, d, e] = *group;
        r.can_block(&[a, b, c, d, e, p])
            .then_some(slot(p, facing, PropRole::Table))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storeys::FloorCell;

    fn bay(offset: i32, width: i32, depth: i32) -> (HotelGuest, BTreeSet<Point>) {
        let at = |x, y| Point::new(offset + x, y);
        let cells = (0..width)
            .flat_map(|x| (0..depth).map(move |y| at(x, y)))
            .collect();
        (
            HotelGuest {
                level: 1,
                index: 0,
                entrance: at(1, 0),
                outside: at(1, -1),
                bath_door: at(2, depth),
                bath_approach: at(2, depth - 1),
                furnishing: 0,
                terrace_door: None,
            },
            cells,
        )
    }

    #[test]
    fn property_ratios_allocate_independently_of_entrance_order() {
        use Property::{GalleryLampCourt, GalleryPrintCourt, GalleryWritingCourt};
        for (property, width, depth, n, profile, pairs) in [
            (GalleryLampCourt, 4, 5, 8, 18, 2),
            (GalleryLampCourt, 4, 5, 4, 18, 2),
            (GalleryPrintCourt, 4, 5, 6, 1_u64 << 32, 2),
            (GalleryPrintCourt, 4, 5, 5, 0, 0),
            (GalleryWritingCourt, 5, 7, 8, 2, 4),
        ] {
            let mut rooms: Vec<_> = (0..n).map(|i| bay(i * 12, width, depth)).collect();
            let actual = allocate(59, property, profile, &rooms);
            assert_eq!(actual.len(), n as usize);
            assert_eq!(
                actual
                    .values()
                    .filter(|&&fit| fit != GuestTwinFit::NotRequested)
                    .count(),
                pairs
            );
            rooms.reverse();
            assert_eq!(actual, allocate(59, property, profile, &rooms));
            assert!(allocate(58, property, profile, &rooms).is_empty());
        }
    }

    #[test]
    fn obstructed_shared_strip_retains_the_single_double_and_reports_the_fallback() {
        let (guest, cells) = bay(3, 4, 5);
        let mut floor = FloorPlan {
            level: 1,
            edges: Vec::new(),
            props: Vec::new(),
            cells: cells
                .iter()
                .map(|&point| FloorCell {
                    point,
                    kind: FloorCellKind::Room(RoomKind::Rest),
                })
                .collect(),
        };
        // The protected cross aisle rules out a shared central cabinet, but
        // either half of the bedroom is broad enough for one double.
        let mut aisle: BTreeSet<_> = cells.iter().copied().filter(|p| p.y == 2).collect();
        aisle.extend([guest.entrance, guest.bath_approach]);
        let r = Room::new(&mut floor, &cells, &aisle, 14);
        let result = bedroom_fittings(
            r,
            guest,
            Property::GalleryLampCourt,
            5,
            Some(GuestTwinFit::SharedDrawers),
            None,
            None,
        );
        assert_eq!(result.twin_fit, GuestTwinFit::Unavailable);
        assert_eq!(result.shared_twin_surface(), None);
        assert_eq!(result.beds.len(), 1);
        assert_eq!(result.beds[0].occupied().count(), 4);
        assert_eq!(
            floor
                .props
                .iter()
                .filter(|s| s.role == PropRole::Cot)
                .count(),
            1
        );
        assert!(floor.props.iter().all(|s| !aisle.contains(&s.point)));
    }
}
