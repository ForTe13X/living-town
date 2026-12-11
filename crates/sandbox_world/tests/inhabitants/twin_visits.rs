#[allow(unused_imports)]
use crate::common::twin_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;

// Move a real item out of the player's pocket in each edit. Total item
// conservation alone would accept these snapshots.
fn projector_inventory_on_reload(world: &sandbox_world::Sandbox) {
    use serde_json::{Value, json};
    let halls = world.cinema_auditoriums().unwrap();
    let first = json!(halls[0].projector);
    let second = json!(halls[1].projector);
    let original: Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    for item in ["admission_ticket", "film_can"] {
        let mut edited = original.clone();
        let stock = &mut edited["stock"];
        let pocket = stock["pocket"].as_array_mut().unwrap();
        let index = pocket
            .iter()
            .position(|s| s["item"] == item && s["quantity"] == 1)
            .unwrap();
        pocket.remove(index);
        let changes = stock["changes"].as_array_mut().unwrap();
        if item == "admission_ticket" {
            let empty = changes.iter_mut().find(|v| v["at"] == first).unwrap();
            empty["quantities"][item] = json!(1);
        } else {
            changes.push(
                json!({"building":world.active_building_plan().unwrap().id,"at":second,
                "quantities":{"film_can":1}}),
            );
        }
        assert!(matches!(
            world.restore_json(&edited.to_string()),
            Err(sandbox_world::SaveError::InvalidStock)
        ));
    }
}

#[test]
fn ordinary_admission_paired_shows_and_a_cold_intermission() {
    for seed in [97, 42] {
        twin_visit::visit(
            worldgen::regional::RegionalWorld::new(seed).unwrap(),
            |name, world| {
                let surface = match name {
                    "screen-a" | "screen-b" | "front-a" | "front-b" => Some("Carpet"),
                    "booth-a" | "booth-b" | "unloaded-booth" => Some("Ceramic"),
                    "entrance" | "street" | "foyer" => None,
                    _ => return,
                };
                assert_eq!(world.cinema_step_surface(), surface, "{name}");
                assert_eq!(
                    world.cinema_inside_fraction(),
                    surface.map(|_| 1.),
                    "{name}"
                );
                if name == "unloaded-booth" {
                    projector_inventory_on_reload(world);
                }
            },
        );
    }
}
