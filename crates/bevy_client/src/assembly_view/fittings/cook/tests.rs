use super::*;
use crate::assembly_view::non_grid::{ActiveNonGridInterior, sync_active_non_grid_interior};
use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};
use sandbox_world::Sandbox;
use sandbox_world::WORLD_TICK;
use std::time::Duration;

#[test]
fn both_vessels_fit_the_ring_and_keep_the_blade_inside_the_rim() {
    let mut trials = 0;
    for angle in [0., 0.857, 2.099, -1.74] {
        for stretch in [
            Vec3::ONE,
            Vec3::new(0.67, 1., 0.76),
            Vec3::new(0.97, 1., 0.73),
        ] {
            let surface = Fitted {
                model: library().pieces[&Model::Cooker].clone(),
                frame: Frame {
                    origin: Vec3::new(-115.5, 17.1, 88.45),
                    rot: Quat::from_rotation_y(angle),
                },
                scale: stretch,
            };
            let pad = surface.support(PadKind::Hob).unwrap();
            let top = surface.on_pad(pad);
            for item in [ItemKind::Egg, ItemKind::PastaPack] {
                for phase in 0..48 {
                    let tools = Utensils::at(&surface, item, phase as f32 * PERIOD / 48.).unwrap();
                    let pan = &tools.pan;
                    let size = pan.scale.x;
                    let contacts = tools.grips().unwrap();
                    assert!(contacts[0].distance(contacts[1]) > 0.105);
                    let bottom = pan.model.vertices.iter().filter(|v| v.xyz.y == 0.);
                    let mut points = 0;
                    for corner in bottom {
                        let p = pan.frame.point(corner.xyz * size);
                        assert!((p.y - top.origin.y).abs() < 0.0001);
                        assert!(p.distance(top.origin) <= surface.radius(pad) + 0.0001);
                        points += 1;
                    }
                    assert!(points >= 16);
                    for v in &tools.turner.model.vertices {
                        let p = (tools.turner.frame.point(v.xyz * size) - top.origin) / size;
                        let deep = item == ItemKind::PastaPack;
                        let (lip, radius) = if deep { (0.125, 0.089) } else { (0.053, 0.100) };
                        assert!(p.y > 0.013);
                        assert!(
                            p.y > lip || p.x.hypot(p.z) < radius,
                            "rim collision {item:?} at {phase} {p:?}"
                        );
                    }
                    trials += 1;
                }
            }
        }
    }
    eprintln!("{trials} supported vessel positions and stirring motions");
}

#[test]
fn food_is_inside_the_authored_dish_and_changes_while_cooking() {
    use ItemKind::*;
    let frame = Frame {
        origin: Vec3::ZERO,
        rot: Quat::from_rotation_y(-1.43),
    };
    for item in [
        Egg,
        Meat,
        Bacon,
        Ham,
        FishFillet,
        Bread,
        Beans,
        PastaPack,
        Mushrooms,
        SaladGreens,
        PreparedBreakfast,
        Apple,
        Orange,
        Preserves,
        PastryBox,
        Milk,
        ConvenienceSandwich,
    ] {
        let sample = |heat| {
            let mut batch = Batch::default();
            servings::dish(&mut batch, frame, 0.060, item, heat, 1.);
            assert!(batch.has_geometry());
            for &[x, y, z] in &batch.positions {
                assert!(
                    x.hypot(z) <= 0.0601 && (-0.0001..0.105).contains(&y),
                    "{item:?} {x} {y} {z}"
                );
            }
            batch.colors
        };
        let raw = sample(0.);
        let cooked = sample(1.);
        if matches!(item, Egg | Meat | Ham | FishFillet | Bacon | Bread) {
            assert_ne!(raw, cooked);
        }
    }
}

fn fixture(
    app: &mut App,
    at: worldgen::storeys::StoreyPosition,
    active: bool,
) -> (Entity, Option<Handle<Mesh>>) {
    let scene = app.world_mut();
    let mut query = scene.query::<(Entity, &live::Live<Cooking>, Option<&Mesh3d>, &Visibility)>();
    let (e, live, mesh, visibility) = query.iter(scene).find(|(_, l, _, _)| l.at == at).unwrap();
    assert_eq!(live.running(), active);
    assert_eq!(
        *visibility != Visibility::Hidden,
        active || matches!(live.effect.support, Setting::Cold)
    );
    if active {
        let assets = scene.resource::<Assets<Mesh>>();
        let mesh = assets.get(&mesh.unwrap().0).unwrap();
        assert!(mesh.count_vertices() > 50);
    }
    (e, mesh.map(|m| m.0.clone()))
}

#[test]
fn only_an_occupied_powered_hob_produces_a_pan_and_only_during_its_lease() {
    for (seed, visit) in [
        (42, "town-breakfast"),
        (573114, "town-breakfast-1"),
        (99173, "town-breakfast-0"),
    ] {
        let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
        let opts = crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
        let mut w = crate::build_ordinary_expedition(&opts).unwrap().world;
        let id = w.active_protagonist_id();
        let [_, stove, table] = crate::town_visit::breakfast_stations(&w, id).unwrap();
        let pickup = w.usable_fixture_for(id).unwrap();
        assert!(w.start_player_fixture_action(pickup).accepted);
        w.advance_time(3 * WORLD_TICK);
        for p in w.local_actor_path(id, stove.point).unwrap() {
            let at = w.player();
            assert!(w.step(p.x - at.x, p.y - at.y));
            w.advance_time(WORLD_TICK);
        }
        let cook = w.usable_fixture_for(id).unwrap();
        assert_eq!(cook.at, stove);
        let item = w.player_meal_task(cook).unwrap().ingredient();
        let carried = w.agent_bag_item_count(id, item);
        let mut app = collection_app(w);
        let root = app.world().resource::<ActiveNonGridInterior>().entity;
        let (e, empty) = fixture(&mut app, stove, false);
        assert!(empty.is_none());
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            assert!(exp.world.start_player_fixture_action(cook).accepted);
            exp.world.advance_time(WORLD_TICK);
            exp.render_origin.x += 48;
            exp.render_origin.y -= 96;
        }
        app.update();
        let moving = fixture(&mut app, stove, true);
        assert_eq!(moving.0, e);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .advance_time(WORLD_TICK / 2);
        app.update();
        assert_eq!(fixture(&mut app, stove, true), moving);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_power(Some(cook.building), false);
        app.update();
        assert_eq!(fixture(&mut app, stove, false), moving);
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            let w = &mut exp.world;
            w.advance_time(WORLD_TICK);
            assert_eq!(w.agent_bag_item_count(id, item), carried);
            w.set_district_power(Some(cook.building), true);
            assert!(w.start_player_fixture_action(cook).accepted);
            w.advance_time(8 * WORLD_TICK);
            for p in w.local_actor_path(id, table.point).unwrap() {
                let at = w.player();
                assert!(w.step(p.x - at.x, p.y - at.y));
                w.advance_time(WORLD_TICK);
            }
            let eat = w.usable_fixture_for(id).unwrap();
            assert_eq!(eat.at, table);
            assert!(w.start_player_fixture_action(eat).accepted);
        }
        app.update();
        fixture(&mut app, stove, false);
        fixture(&mut app, table, true);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .advance_time(8 * WORLD_TICK);
        app.update();
        fixture(&mut app, table, false);
        assert_eq!(root, app.world().resource::<ActiveNonGridInterior>().entity);
    }
}

#[test]
fn an_occupied_sofa_receives_one_tray_and_clears_on_interrupt_or_completion() {
    use crate::town_visit::breakfast::{follow, meal_stations, select_meal};
    let args = "--region --visit grid-tray --seed 42 --hour 7 --weather clear";
    let opts = crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
    let mut w = crate::build_ordinary_expedition(&opts).unwrap().world;
    let id = w.active_protagonist_id();
    let route = meal_stations(&w, id, true).unwrap();
    for (course, stop) in route.into_iter().enumerate() {
        for next in w.local_actor_path(id, stop.point).unwrap() {
            assert!(follow(&mut w, next));
            w.advance_time(WORLD_TICK);
        }
        select_meal(&mut w, course, true).unwrap();
        if course != 2 {
            let control = w.usable_fixture_for(id).unwrap();
            assert!(w.start_player_fixture_action(control).accepted);
            let ticks = w.agent_fixture_use(id).unwrap().total_ticks;
            w.advance_time(WORLD_TICK * u32::from(ticks));
        }
    }
    let control = w.usable_fixture_for(id).unwrap();
    let at = control.at;
    let tray = dining::Lounge::at(at.point, route[2].point).tray();
    let mut app = collection_app(w);
    let scene = app.world_mut();
    let parent = scene.spawn_empty().id();
    let run = run::Run::new(control.building, worldgen::design::DesignSchool::ArtDeco);
    run.install_lap_tray(&mut scene.commands(), parent, at, tray);
    scene.flush();
    app.update();
    let empty = fixture(&mut app, at, false);
    assert!(empty.1.is_none());
    for abort in [true, false] {
        let (item, before, ticks) = {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            let w = &mut exp.world;
            let Some(MealTask::Eat(item)) = select_meal(w, 2, true) else {
                panic!("missing meal")
            };
            let before = w.agent_bag_item_count(id, item);
            assert!(
                w.start_player_fixture_action(w.usable_fixture_for(id).unwrap())
                    .accepted
            );
            let (user, ad) = w.agent_fixture_binding(id).unwrap();
            assert!(ad.uses_lap_tray());
            let ticks = u32::from(user.total_ticks);
            w.advance_time(WORLD_TICK * (ticks / 2));
            let meal = eating::eating_for(w, id).expect("one live fitted meal");
            assert!(meal.settled());
            assert!(
                crate::explorer_figure::active_routine_props_with_variant(w, None)
                    .iter()
                    .all(Option::is_none),
                "a second plate would cover the spoon"
            );
            (item, before, ticks)
        };
        app.update();
        let (entity, mesh) = fixture(&mut app, at, true);
        assert_eq!(entity, empty.0);
        let points = vertices(&app, mesh.as_ref().unwrap());
        assert!(points.iter().any(|p| p.y > 0.704), "missing plate and food");
        assert!(points.iter().any(|p| p.y < 0.631), "missing bolsters");
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            let w = &mut exp.world;
            if abort {
                assert!(w.abort_agent_atomic(id, true));
            } else {
                w.advance_time(WORLD_TICK * (ticks - ticks / 2));
            }
            assert_eq!(
                w.agent_bag_item_count(id, item),
                if abort { before } else { before - 1 }
            );
            assert!(w.agent_fixture_use(id).is_none());
        }
        app.update();
        assert_eq!(fixture(&mut app, at, false).0, empty.0);
    }
}

fn collection_app(w: Sandbox) -> App {
    let mut app = crate::assembly_view::non_grid::tests::interior_app(w);
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            33,
        )))
        .add_systems(
            Update,
            live::run::<Cooking>.after(sync_active_non_grid_interior),
        );
    app.update();
    app
}

fn vertices(app: &App, handle: &Handle<Mesh>) -> Vec<Vec3> {
    app.world()
        .resource::<Assets<Mesh>>()
        .get(handle)
        .unwrap()
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|d| d.as_float3())
        .unwrap()
        .iter()
        .copied()
        .map(Vec3::from)
        .collect()
}

#[test]
fn the_panel_stays_on_its_guides_and_closes_on_interruption() {
    for (seed, visit) in [
        (42, "town-breakfast"),
        (573114, "town-breakfast-1"),
        (99173, "town-breakfast-0"),
    ] {
        let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
        let opts = crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
        let w = crate::build_ordinary_expedition(&opts).unwrap().world;
        let id = w.active_protagonist_id();
        let use_at = w.usable_fixture_for(id).unwrap();
        let item = w.player_meal_task(use_at).unwrap().ingredient();
        let before = w.agent_bag_item_count(id, item);
        let mut app = collection_app(w);
        let shut = fixture(&mut app, use_at.at, false);
        let handle = shut.1.as_ref().expect("closed panel");
        let closed = vertices(&app, handle);
        let model = &library().pieces[&Model::Icebox];
        let shutter = model.slide.unwrap();
        assert_eq!(closed.len(), model.vertices.len() - shutter.split.vertex);
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            assert!(exp.world.start_player_fixture_action(use_at).accepted);
            exp.world.advance_time(WORLD_TICK + WORLD_TICK / 2);
            exp.render_origin.x += 48;
            exp.render_origin.y -= 96;
        }
        app.update();
        assert_eq!(shut, fixture(&mut app, use_at.at, true));
        let open = vertices(&app, handle);
        assert!(open.len() > closed.len(), "ingredient visible on the shelf");
        for (a, b) in closed.iter().zip(open.iter()) {
            assert!((*b - *a - Vec3::Y * f32::from(shutter.rise) * MM).length() < 0.0001);
        }
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_power(None, false);
        app.update();
        assert_eq!(shut, fixture(&mut app, use_at.at, false));
        assert_eq!(vertices(&app, handle), closed);
        let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
        exp.world.advance_time(WORLD_TICK * 2);
        assert_eq!(exp.world.agent_bag_item_count(id, item), before);
        exp.world.set_district_power(None, true);
        assert!(exp.world.start_player_fixture_action(use_at).accepted);
        exp.world.advance_time(3 * WORLD_TICK);
        assert_eq!(exp.world.agent_bag_item_count(id, item), before + 1);
        app.update();
        assert_eq!(shut, fixture(&mut app, use_at.at, false));
        assert_eq!(vertices(&app, handle), closed);
    }
}
