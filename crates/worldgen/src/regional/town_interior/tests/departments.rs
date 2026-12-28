use super::*;
use NonGridFixtureKind as F;
use TownDepartment as D;

#[derive(Default)]
struct Census {
    templates: usize,
    shops_above: usize,
    banks: usize,
    aligned: usize,
    shelves: usize,
    machines: usize,
    seats: usize,
    wards: usize,
    guest_rooms: usize,
    small: (usize, usize),
    large: (usize, usize),
}

impl Census {
    fn audit(&mut self, b: &NonGridBuilding, fx: &NonGridInteriorFixtures, f: &TownFloor) {
        self.templates += 1;
        assert!(f.department(b.role(), f.rooms.len()).is_none());
        let apartment = fx.role != fx.role.use_on_floor(f.start_level as i8);
        self.shops_above += usize::from(apartment);
        if apartment {
            assert!(
                f.fixtures.iter().all(|item| !matches!(
                    item.kind,
                    F::RetailShelf | F::Workstation | F::StageSeat
                ))
            );
        }
        for (i, r) in f.rooms.iter().enumerate() {
            let purpose = f.department(fx.role, i).unwrap();
            let count = |kind| {
                f.fixtures
                    .iter()
                    .filter(|f| f.room == i && f.kind == kind)
                    .count()
            };
            if apartment {
                assert!(matches!(purpose, D::LivingRoom | D::Bedroom | D::Washroom));
            }
            let kind = match purpose {
                D::Market | D::Stores => F::RetailShelf,
                D::Workshop => F::Workstation,
                D::Auditorium => F::StageSeat,
                D::GuestRoom => {
                    if count(F::Bed) > 0
                        && count(F::EntertainmentSeat) + count(F::BookshopShelf) > 0
                    {
                        self.guest_rooms += 1;
                    }
                    continue;
                }
                D::Ward => {
                    if count(F::Bed) > 0 && count(F::StageSeat) + count(F::Workstation) > 0 {
                        self.wards += 1;
                    }
                    continue;
                }
                _ => continue,
            };
            let uses = f
                .fixtures
                .iter()
                .filter(|q| q.room == i && q.kind == kind)
                .collect::<Vec<_>>();
            let area = r.area_mm2()
                - if i == 0 {
                    f.core.map_or(0, |s| s.bounds.area_mm2())
                } else {
                    0
                };
            if matches!(purpose, D::Stores | D::Market) {
                self.shelves += uses.len();
                if area > 90_000_000 {
                    self.large.0 += uses.len();
                    self.large.1 += 1;
                } else if area < 50_000_000 {
                    self.small.0 += uses.len();
                    self.small.1 += 1;
                }
            }
            if purpose == D::Workshop {
                self.machines += uses.len();
            }
            if purpose == D::Auditorium {
                self.seats += uses.len();
                assert!(
                    uses.windows(2)
                        .all(|w| w[0].quarter_turns == w[1].quarter_turns),
                    "mixed audience direction at {} on {}",
                    b.id,
                    f.start_level
                );
            }
            if uses.len() >= 3 {
                self.banks += 1;
                let aligned = uses.iter().any(|a| {
                    let n = 1 - (a.quarter_turns & 1) as usize;
                    uses.iter().any(|b| {
                        a.point != b.point
                            && a.quarter_turns == b.quarter_turns
                            && a.bounds.center()[n] == b.bounds.center()[n]
                    })
                });
                self.aligned += usize::from(aligned);
            }
        }
    }
}

#[test]
fn capacity_follows_the_room_without_claiming_the_storey_above() {
    let mut c = Census::default();
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut by_role = BTreeMap::<_, Vec<_>>::new();
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            by_role.entry(b.role()).or_default().push(b);
        }
        for mut buildings in by_role.into_values() {
            buildings.sort_unstable_by_key(|b| {
                (b.obb.half_extents[0] * b.obb.half_extents[1]).to_bits()
            });
            let step = (buildings.len() / 16).max(1);
            for b in buildings.into_iter().step_by(step) {
                let fx = r.shared_town_interior(b.id).unwrap();
                for floor in &fx.floors {
                    audit_floor(b, &fx, floor.start_level as i8);
                    c.audit(b, &fx, floor);
                }
            }
        }
    }
    eprintln!(
        "{} templates including {} apartments over shops, {} aligned out of {} equipment groups, {} display or storage shelves, {} industrial benches, {} cinema seats, {} wards and {} guest rooms with supporting furniture",
        c.templates,
        c.shops_above,
        c.aligned,
        c.banks,
        c.shelves,
        c.machines,
        c.seats,
        c.wards,
        c.guest_rooms
    );
    assert!(c.wards > 0 && c.guest_rooms > 0 && c.shops_above > 0 && c.seats > 0 && c.machines > 0);
    assert!(c.banks > 0 && c.aligned * 5 > c.banks * 4);
    assert!(c.small.1 > 0 && c.large.1 > 0);
    assert!(
        c.large.0 * c.small.1 > c.small.0 * c.large.1 * 2,
        "large rooms {:?}, small rooms {:?}",
        c.large,
        c.small
    );
}
