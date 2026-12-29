use super::*;
use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};
use sandbox_world::WORLD_TICK;
use std::time::Duration;

fn inspect(app: &mut App, work: StoreyPosition, active: bool) -> (Entity, usize) {
    let world = app.world_mut();
    let mut query = world.query::<(Entity, &Drive, &Transform, &Mesh3d)>();
    let mut target = None;
    let mut shared = None;
    let mut count = 0;
    for (id, drive, pose, mesh) in query.iter(world) {
        assert_eq!(*shared.get_or_insert(mesh.0.id()), mesh.0.id());
        if drive.at == work {
            assert!(target.replace(id).is_none());
            assert_eq!(drive.rest.angle_between(pose.rotation).abs() > 0.01, active);
        } else {
            assert_eq!(drive.rest, pose.rotation);
        }
        count += 1;
    }
    (target.expect("the machine in use exists"), count)
}

#[test]
fn only_the_claimed_drive_turns_across_rebases_and_a_power_cut_stops_it() {
    for (seed, slug) in [
        (42, "town-bakery"),
        (573114, "town-machine-1"),
        (99173, "town-textile"),
        (42, "town-soap-1"),
        (573114, "town-mill"),
        (99173, "town-dairy-1"),
    ] {
        let mut world = crate::StartSite::parse(slug)
            .expect("trade")
            .start(seed)
            .expect("shop");
        world.ensure_player_agent();
        world.set_clock_minute_of_day(9 * 60);
        let prompt = world
            .player_usable_fixture_at(world.player())
            .expect("post");
        let mut app = crate::assembly_view::non_grid::tests::interior_app(world);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                33,
            )))
            .add_systems(Update, run.after(sync_active_non_grid_interior));
        app.update();
        let pair = inspect(&mut app, prompt.at, false);
        let root = app.world().resource::<ActiveNonGridInterior>().entity;
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            assert!(
                exp.world.start_player_fixture_action(prompt).accepted,
                "{slug} {prompt:?}"
            );
            exp.world.advance_time(WORLD_TICK * 3 + WORLD_TICK / 3);
            exp.render_origin.x += 128;
            exp.render_origin.y -= 72;
        }
        app.update();
        assert_eq!(pair, inspect(&mut app, prompt.at, true));
        assert_eq!(root, app.world().resource::<ActiveNonGridInterior>().entity);
        let mesh_count = app.world().resource::<Assets<Mesh>>().len();
        let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
        exp.world.set_district_power(None, false);
        exp.world.advance_time(WORLD_TICK);
        app.update();
        assert_eq!(pair, inspect(&mut app, prompt.at, false));
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), mesh_count);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .force_exterior = true;
        for _ in 0..5 {
            app.update();
        }
        assert!(app.world().get_entity(pair.0).is_err());
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0);
        eprintln!(
            "{seed} {slug} {} posts, one drive turns, outage stops the drive, all meshes released",
            pair.1
        );
    }
}
