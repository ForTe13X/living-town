use sandbox_world::Sandbox;
use worldgen::regional::SiteKind;

#[test]
fn colleagues_remember_return_encounters_without_counting_each_frame() {
    let mut world = Sandbox::new_site_visit(97, SiteKind::Grocery).unwrap();
    let mut observations = Vec::new();
    let mut replay = None;
    for _ in 0..360 {
        world.advance_inhabitants();
        if let Some(copy) = replay.as_mut() {
            Sandbox::advance_inhabitants(copy);
            assert_eq!(world.inhabitants(), copy.inhabitants());
        }
        let people = world.inhabitants();
        for p in &people {
            let Some(m) = &p.social else { continue };
            if p.id >= m.person_id || m.last_greeting_tick != world.inhabitant_tick() {
                continue;
            }
            let neighbor = people.iter().find(|q| q.id == m.person_id).unwrap();
            assert_eq!(neighbor.social.as_ref().unwrap().person_id, p.id);
            assert_eq!(p.facing, (neighbor.facing + 2) % 4);
            assert!(p.is_greeting(world.inhabitant_tick()));
            assert_eq!(p.at.level, neighbor.at.level);
            assert_eq!(
                p.at.point.x.abs_diff(neighbor.at.point.x)
                    + p.at.point.y.abs_diff(neighbor.at.point.y),
                1
            );
            assert!((18..=76).contains(&p.age_years));
            observations.push((m.last_greeting_tick, m.greetings));
            if replay.is_none() {
                replay = Some(Sandbox::from_json(&world.to_json().unwrap()).unwrap());
            }
        }
    }
    assert!(observations.len() >= 2, "observed {observations:?}");
    for pair in observations.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= 16);
        assert_eq!(pair[1].1, pair[0].1 + 1);
    }
    assert_eq!(world.to_json().unwrap(), replay.unwrap().to_json().unwrap());
}
