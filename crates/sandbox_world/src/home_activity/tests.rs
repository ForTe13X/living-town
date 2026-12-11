use super::*;
use crate::{WorldSource, stock::StockContainer};
use worldgen::{
    RoomKind,
    furnishing::activity::{ActivityFixture, ActivityGroup},
    regional::HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION as V,
};

fn at(p: Point, z: i8) -> StoreyPosition {
    StoreyPosition { point: p, level: z }
}
fn fixture(g: &ActivityGroup, r: ActivityRole) -> ActivityFixture {
    *g.fixtures.iter().find(|f| f.role == r).unwrap()
}
fn bin(w: &Sandbox, at: StoreyPosition) -> StockContainer {
    w.stock_on_floor(at.level)
        .into_iter()
        .find(|b| b.at == at)
        .unwrap()
}
fn set_up() -> (Sandbox, ActivityGroup, ActivityGroup, ActivityGroup) {
    let world = Sandbox::new_region_version(42, V).unwrap();
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    let id = Point::new(63027, -212303);
    let b = region
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap();
    let find = |z, k| {
        activity_groups(&b, z)
            .find(|g| g.kind == k)
            .unwrap()
            .clone()
    };
    let result = (
        find(1, ActivityKind::Study),
        find(2, ActivityKind::Dining),
        find(2, ActivityKind::Music),
    );
    (world, result.0, result.1, result.2)
}
fn enter(w: &mut Sandbox, p: Point, z: i8) {
    assert!(w.restore_position(at(p, z)));
}
fn food(w: &mut Sandbox, g: &ActivityGroup) -> ItemKind {
    let level = g.entrance.level;
    let bins = w.stock_on_floor(level);
    for b in bins.iter().filter(|b| b.room == RoomKind::Kitchen) {
        let Some(good) = b.stacks.iter().find(|v| v.item.is_food()) else {
            continue;
        };
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let p = Point::new(b.at.point.x + dx, b.at.point.y + dy);
            if w.restore_position(at(p, level)) && w.take_item(b.at, good.item) {
                return good.item;
            }
        }
    }
    panic!("no genuine kitchen provision with reachable approach")
}

#[test]
fn signed_furniture_sessions_and_finite_storage_survive_save() {
    let (mut w, study, dining, music) = set_up();
    let chair = fixture(&study, ActivityRole::DeskChair);
    let desk = at(study.anchor, 1);
    enter(&mut w, chair.approach, 1);
    assert_eq!(w.home_document(desk), Some(DeskDocument::default()));
    assert!(w.edit_home_document("before sitting").is_none());
    assert_eq!(
        w.use_home_activity(at(dining.anchor, 2), None),
        HomeActivityResult::OutOfReach
    );
    let HomeActivityResult::Started(s) = w.use_home_activity(at(chair.point, 1), None) else {
        panic!("desk chair")
    };
    assert_eq!(
        (w.player(), s.fixture, s.facing),
        (chair.point, desk, chair.facing)
    );
    assert_eq!(
        w.use_home_activity(desk, None),
        HomeActivityResult::AlreadyUsing
    );
    let doc = w
        .edit_home_document("Ordered ceramics\n3 boxes — verify on Monday.")
        .unwrap();
    assert_eq!(doc.revision, 1);
    assert_eq!(w.edit_home_document(&doc.text), Some(doc.clone()));
    assert!(w.edit_home_document(&"x".repeat(513)).is_none());
    let saved = w.to_json().unwrap();
    w = w.restore_json(&saved).unwrap();
    assert_eq!(w.player_home_activity(), Some(s));
    assert_eq!(w.home_document(desk), Some(doc));
    assert!(w.leave_home_activity());
    assert_eq!(w.player(), chair.approach);
    let mut bogus: serde_json::Value = serde_json::from_str(&saved).unwrap();
    bogus["home_activity"]["fixture"]["level"] = 2.into();
    assert!(w.restore_json(&bogus.to_string()).is_err());

    let drawer = fixture(&study, ActivityRole::LampDesk);
    let files = fixture(&study, ActivityRole::FileCabinet);
    let lamp = at(drawer.point, 1);
    let cabinet = at(files.point, 1);
    assert_eq!(bin(&w, lamp).weight_capacity(), Some(20));
    assert_eq!(bin(&w, cabinet).weight_capacity(), Some(15));
    assert_eq!(
        bin(&w, lamp).stacks.iter().map(|s| s.quantity).sum::<u16>(),
        5
    );
    assert!(bin(&w, cabinet).stacks.is_empty());
    enter(&mut w, drawer.approach, 1);
    assert!(w.take_item(lamp, ItemKind::Notebook));
    enter(&mut w, files.approach, 1);
    assert!(w.put_item(cabinet, ItemKind::Notebook));
    let stored = w.to_json().unwrap();
    w = w.restore_json(&stored).unwrap();
    assert_eq!(bin(&w, cabinet).stacks[0].quantity, 1);
    let bookcases: Vec<_> = music
        .fixtures
        .iter()
        .filter(|f| f.role == ActivityRole::Bookcase)
        .collect();
    enter(&mut w, bookcases[0].approach, 2);
    let from = at(bookcases[0].point, 2);
    let to = at(bookcases[1].point, 2);
    assert_eq!(bin(&w, from).weight_capacity(), Some(30));
    assert_eq!(
        w.fixture_item_copies(from, ItemKind::Paperback).len()
            + w.fixture_item_copies(to, ItemKind::Paperback).len(),
        3
    );
    assert!(w.take_item(from, ItemKind::Paperback));
    let copy = w.carried_item_copies(ItemKind::Paperback)[0];
    enter(&mut w, bookcases[1].approach, 2);
    assert!(w.put_item(to, ItemKind::Paperback));
    let saved = w.to_json().unwrap();
    w = w.restore_json(&saved).unwrap();
    assert!(
        w.fixture_item_copies(to, ItemKind::Paperback)
            .contains(&copy)
    );

    let seat = fixture(&dining, ActivityRole::DiningChair);
    enter(&mut w, seat.approach, 2);
    let unchanged = w.to_json().unwrap();
    assert_eq!(
        w.use_home_activity(at(seat.point, 2), None),
        HomeActivityResult::NeedsFood
    );
    assert_eq!(w.to_json().unwrap(), unchanged);
    let meal = food(&mut w, &dining);
    enter(&mut w, seat.approach, 2);
    assert!(
        matches!(w.use_home_activity(at(seat.point,2),Some(meal)),HomeActivityResult::Ate(a,m) if a.position.point==seat.point && m==meal)
    );
    w = w.restore_json(&w.to_json().unwrap()).unwrap();
    assert_eq!(w.meals_eaten(), 1);
    assert!(!w.inventory().iter().any(|s| s.item == meal));
    assert!(w.leave_home_activity());
    let piano = fixture(&music, ActivityRole::PianoRight);
    enter(&mut w, piano.approach, 2);
    assert!(
        matches!(w.use_home_activity(at(piano.point,2),None),HomeActivityResult::Started(a) if a.position.point==piano.approach && a.fixture.point==music.anchor)
    );
    let first = w.audible_home_piano().unwrap();
    assert_eq!((first.0, first.2), (at(music.anchor, 2), 10));
    w.advance_inhabitants();
    let mut cold = w.restore_json(&w.to_json().unwrap()).unwrap();
    assert_eq!(cold.audible_home_piano(), w.audible_home_piano());
    let mut notes = BTreeSet::new();
    for _ in 0..14 {
        w.advance_inhabitants();
        cold.advance_inhabitants();
        let (_, n, g) = w.audible_home_piano().unwrap();
        assert!(n < 8 && g == 10);
        notes.insert(n);
        assert_eq!(w.audible_home_piano(), cold.audible_home_piano());
    }
    assert!(notes.len() >= 6);
    assert!(w.leave_home_activity());
    assert!(w.audible_home_piano().is_none());
}
#[test]
fn household_routes_to_work_and_keeps_its_meal_custody_across_reload() {
    let (mut w, study, dining, music) = set_up();
    let verify = |w: &Sandbox| {
        let blob = w.to_json().unwrap();
        let restored = w.restore_json(&blob).unwrap();
        assert_eq!(restored.inhabitants(), w.inhabitants());
        assert_eq!(restored.to_json().unwrap(), blob);
    };
    fn spectator(w: &mut Sandbox, g: &ActivityGroup) -> Point {
        let z = g.entrance.level;
        let seat = g
            .fixtures
            .iter()
            .find(|f| matches!(f.role, ActivityRole::DeskChair | ActivityRole::DiningChair))
            .unwrap();
        enter(w, seat.approach, z);
        let b = w.active_building_plan().unwrap();
        let unit = b
            .dwellings
            .iter()
            .find(|u| u.entrance == g.entrance)
            .unwrap();
        let points = unit.cells.clone();
        let blocked: Vec<_> = super::stands(b, z)
            .flat_map(|s| [s.session.position.point, s.session.approach])
            .collect();
        for p in points
            .into_iter()
            .filter(|p| !blocked.contains(p) && *p != g.entrance.point)
        {
            if w.restore_position(at(p, z))
                && w.occupied_dwelling()
                    .is_some_and(|d| d.entrance == g.entrance)
            {
                return p;
            }
        }
        panic!("no bystander position")
    }
    spectator(&mut w, &study);
    for _ in 0..220 {
        w.advance_inhabitants();
        if w.inhabitants()
            .iter()
            .any(|p| p.home_activity == Some(ActivityKind::Study))
        {
            break;
        }
    }
    assert!(
        w.inhabitants()
            .iter()
            .any(|p| p.home_activity_fixture == Some(at(study.anchor, 1))
                && p.seated_at == Some(p.at))
    );
    verify(&w);
    let observer = spectator(&mut w, &dining);
    let mut observed = BTreeSet::new();
    let mut carrying = false;
    for _ in 0..480 {
        w.advance_inhabitants();
        let residents = w.inhabitants();
        for p in residents {
            if !carrying && p.carrying.is_some_and(ItemKind::is_food) {
                carrying = true;
                verify(&w)
            }
            if let Some(kind) = p.home_activity
                && observed.insert(kind)
            {
                verify(&w);
                if kind == ActivityKind::Dining {
                    assert!(p.meals > 0 && p.seated_at == Some(p.at) && p.carrying.is_none());
                }
                if kind == ActivityKind::Music {
                    assert_eq!(p.home_activity_fixture, Some(at(music.anchor, 2)));
                    assert!(p.seated_at.is_none());
                    let other = music
                        .fixtures
                        .iter()
                        .find(|f| {
                            matches!(f.role, ActivityRole::PianoLeft | ActivityRole::PianoRight)
                                && f.approach != p.at.point
                        })
                        .unwrap();
                    enter(&mut w, other.approach, 2);
                    assert_eq!(
                        w.use_home_activity(at(other.point, 2), None),
                        HomeActivityResult::Occupied
                    );
                    let (instrument, note, gain) = w.audible_home_piano().unwrap();
                    assert_eq!(instrument, at(music.anchor, 2));
                    assert!(note < 8 && gain > 0);
                    enter(&mut w, observer, 2);
                }
            }
        }
        if carrying
            && observed.contains(&ActivityKind::Music)
            && observed.contains(&ActivityKind::Dining)
        {
            break;
        }
    }
    assert!(
        carrying
            && observed.contains(&ActivityKind::Music)
            && observed.contains(&ActivityKind::Dining),
        "carrying={carrying}, activities={observed:?}"
    );
}

#[test]
fn dining_household_and_guest_draw_from_one_finite_cupboard() {
    use worldgen::furnishing::activity::kitchen_cupboards;
    let (mut w, _, dining, _) = set_up();
    let z = dining.entrance.level;
    let seat = fixture(&dining, ActivityRole::DiningChair);
    enter(&mut w, seat.approach, z);
    let pantry = *kitchen_cupboards(w.active_building_plan().unwrap(), z)
        .find(|p| p.entrance == dining.entrance)
        .unwrap();
    let shelf = at(pantry.point, z);
    let dishes = at(Point::new(63022, -212306), z);
    let count = |w: &Sandbox, item: ItemKind| {
        bin(w, shelf)
            .stacks
            .into_iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    assert_eq!(bin(&w, shelf).weight_capacity(), Some(50));
    assert_eq!(
        (count(&w, ItemKind::Beans), count(&w, ItemKind::Tea)),
        (2, 1)
    );
    assert_eq!(
        bin(&w, dishes).stacks,
        vec![crate::stock::ItemStack {
            item: ItemKind::StonewareMug,
            quantity: 3
        }]
    );
    let observer = Point::new(63025, -212308);
    enter(&mut w, observer, z);
    assert!(!w.take_item(shelf, ItemKind::Beans));
    enter(&mut w, pantry.approach, z);
    assert!(w.take_item(shelf, ItemKind::Beans));
    enter(&mut w, seat.approach, z);
    assert!(matches!(
        w.use_home_activity(at(seat.point, z), Some(ItemKind::Beans)),
        HomeActivityResult::Ate(_, ItemKind::Beans)
    ));
    assert!(w.leave_home_activity());
    enter(&mut w, observer, z);
    let mut carrier = None;
    let mut ate = false;
    for _ in 0..70 {
        w.advance_inhabitants();
        for p in w.inhabitants() {
            if carrier.is_none() && p.carrying == Some(ItemKind::Beans) {
                assert_eq!(p.at, at(pantry.approach, z));
                assert_eq!(count(&w, ItemKind::Beans), 0);
                carrier = Some(p.id);
                w = w.restore_json(&w.to_json().unwrap()).unwrap();
                break;
            }
            if carrier == Some(p.id) && p.home_activity == Some(ActivityKind::Dining) {
                assert_eq!(
                    (p.home_activity_fixture, p.carrying, p.meals),
                    (Some(at(dining.anchor, z)), None, 1)
                );
                ate = true;
                break;
            }
        }
        if ate {
            break;
        }
    }
    assert!(carrier.is_some() && ate);
    assert_eq!((w.meals_eaten(), count(&w, ItemKind::Tea)), (1, 1));
    enter(&mut w, pantry.approach, z);
    assert!(w.take_item(shelf, ItemKind::Tea));
    assert!(!w.take_item(shelf, ItemKind::Tea));
    enter(&mut w, observer, z);
    w = w.restore_json(&w.to_json().unwrap()).unwrap();
    for _ in 0..90 {
        w.advance_inhabitants();
    }
    assert!(bin(&w, shelf).stacks.is_empty());
    enter(&mut w, pantry.approach, z);
    assert!(w.put_item(shelf, ItemKind::Tea));
    assert_eq!(count(&w, ItemKind::Tea), 1);
    assert_eq!(w.inventory().iter().find(|s| s.item == ItemKind::Tea), None);

    let mut old = Sandbox::new_region_version(42, V - 1).unwrap();
    enter(&mut old, Point::new(63022, -212307), z);
    assert!(
        kitchen_cupboards(old.active_building_plan().unwrap(), z)
            .next()
            .is_none()
    );
    assert!(
        bin(&old, dishes)
            .stacks
            .iter()
            .any(|s| s.item == ItemKind::Apple && s.quantity == 1)
    );
}

#[test]
fn held_out_single_bookcase_and_unfitted_prior_version() {
    let mut w = Sandbox::new_region_version(99173, V).unwrap();
    let id = Point::new(63473, -209052);
    let details = |w: &Sandbox| {
        let WorldSource::Region(r) = w.worldgen() else {
            unreachable!()
        };
        r.buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
            .unwrap()
    };
    let b = details(&w);
    assert!(activity_groups(&b, 1).next().is_none());
    let music = activity_groups(&b, 2)
        .find(|g| g.kind == ActivityKind::Music)
        .unwrap();
    assert_eq!(music.entrance, at(Point::new(63475, -209048), 2));
    let shelves: Vec<_> = music
        .fixtures
        .iter()
        .filter(|s| s.role == ActivityRole::Bookcase)
        .collect();
    assert_eq!(shelves.len(), 1);
    let book = shelves[0];
    enter(&mut w, book.approach, 2);
    let orig = w.fixture_item_copies(at(book.point, 2), ItemKind::Paperback);
    assert!(!orig.is_empty());
    assert!(w.take_item(at(book.point, 2), ItemKind::Paperback));
    w = w.restore_json(&w.to_json().unwrap()).unwrap();
    assert_eq!(w.carried_item_copies(ItemKind::Paperback), vec![orig[0]]);
    let half = fixture(music, ActivityRole::PianoRight);
    enter(&mut w, half.approach, 2);
    assert!(matches!(
        w.use_home_activity(at(half.point, 2), None),
        HomeActivityResult::Started(_)
    ));
    let saved = w.to_json().unwrap();
    let old = Sandbox::new_region_version(99173, V - 1).unwrap();
    let old_b = details(&old);
    assert!(activity_groups(&old_b, 2).next().is_none());
    assert!(!old.to_json().unwrap().contains("home_activity"));
    let mut forged: serde_json::Value = serde_json::from_str(&saved).unwrap();
    forged["generator_version"] = (V - 1).into();
    assert!(old.restore_json(&forged.to_string()).is_err());
}
