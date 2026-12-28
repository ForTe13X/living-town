use super::*;

#[test]
fn the_film_loops_on_the_capture_clock_and_goes_dark_when_unpowered() {
    let film = reel::Film::new();
    let mut image = picture();
    let data = image.data.as_mut().expect("CPU copy of projection");
    film.draw(data, Some(0));
    let first = data.clone();
    assert!(first.chunks_exact(4).all(|p| p[3] == 255));
    film.draw(data, Some(reel::FRAMES / 2));
    assert!(
        first
            .chunks_exact(4)
            .zip(data.chunks_exact(4))
            .filter(|(x, y)| x != y)
            .count()
            > 8000
    );
    film.draw(data, Some(reel::FRAMES));
    assert_eq!(first, *data);
    film.draw(data, None);
    assert!(
        data.chunks_exact(4)
            .all(|p| p[..3].iter().all(|&c| c < 30) && p[3] == 255)
    );
}

fn inspect(app: &mut App) -> (Entity, usize, bool, u32, u64) {
    let world = app.world_mut();
    let mut query = world.query::<(
        Entity,
        &Projection,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
    )>();
    let (entity, show, mesh, material) = query
        .single(world)
        .expect("one projection on the active floor");
    let surface = world
        .resource::<Assets<Mesh>>()
        .get(&mesh.0)
        .expect("screen mesh");
    assert_eq!(surface.count_vertices(), 4 * show.panels);
    let material = world
        .resource::<Assets<StandardMaterial>>()
        .get(&material.0)
        .expect("unlit material");
    assert!(material.unlit);
    let texture = material.base_color_texture.as_ref().expect("single film");
    let photo = world
        .resource::<Assets<Image>>()
        .get(texture)
        .expect("image data");
    let total = photo
        .data
        .as_ref()
        .expect("retained CPU pixels")
        .iter()
        .map(|&v| u64::from(v))
        .sum();
    (entity, show.panels, show.running, show.frame, total)
}

#[test]
fn sync_active_non_grid_interior_projects_from_the_claimed_chair_and_releases_every_asset() {
    use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};
    use std::time::Duration;
    for (seed, site) in [
        (42, "town-cinema"),
        (573114, "town-cinema"),
        (99173, "town-cinema-1"),
    ] {
        let mut w = crate::StartSite::parse(site)
            .expect("supported site")
            .start(seed)
            .expect("a reachable cinema");
        w.ensure_player_agent();
        w.economy_mut().ensure_player_account(50_000);
        let offer = w.player_usable_fixture_at(w.player()).expect("seat");
        assert!(offer.cost_cents > 0);
        assert!(w.start_player_fixture_action(offer).accepted);
        let place = town_contact(&w).expect("seated");
        let (seat, aim) = place.picture.expect("assigned screen");
        assert_eq!(seat, offer.at.point);
        assert!(place.watching().is_some());
        assert!(
            crate::explorer_figure::active_routine_props(&w)
                .iter()
                .all(Option::is_none)
        );
        let count = w
            .active_non_grid_fixtures()
            .and_then(|fx| fx.floor(w.player_level()))
            .and_then(|f| f.auditorium.as_ref())
            .expect("screen plan")
            .screens
            .len();
        let mut app = crate::assembly_view::non_grid::tests::interior_app(w);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Mesh>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .add_systems(Update, play.after(sync_active_non_grid_interior));
        app.update();
        let (id, panels, playing, frame, light) = inspect(&mut app);
        assert!(playing);
        assert_eq!(panels, count);
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            exp.archviz_yaw_deg = None;
            exp.archviz_pitch_deg = 0.;
            for _ in 0..2 {
                let w = &exp.world;
                let b = w.active_non_grid_building().expect("building");
                let pose = super::super::super::camera::pose(&exp, &b, 1.68, 0.);
                let picture = ground_rel(w.player(), exp.render_origin).with_y(non_grid_floor_y(
                    w,
                    &b,
                    w.player_level(),
                )) + aim;
                let dot = pose.forward().dot((picture - pose.translation).normalize());
                assert!(
                    dot > 0.999,
                    "seed {seed}: camera not on requested screen {dot}"
                );
                exp.render_origin.x += 128;
                exp.render_origin.y -= 64;
            }
        }
        app.update();
        let (same, _, _, next, changed) = inspect(&mut app);
        assert_eq!(id, same);
        assert_ne!(frame, next);
        assert_ne!(light, changed);
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
        assert_eq!(app.world().resource::<Assets<StandardMaterial>>().len(), 1);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_power(None, false);
        app.update();
        let (same, _, running, _, dark) = inspect(&mut app);
        assert_eq!(id, same);
        assert!(!running && dark < light);
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_power(None, true);
        app.update();
        assert!(inspect(&mut app).2);
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            let world = &mut exp.world;
            let actor = world.active_protagonist_id();
            let walk = |world: &mut Sandbox, goal| {
                for to in world.local_actor_path(actor, goal).expect("public aisle") {
                    let p = world.player();
                    assert!(world.step(to.x - p.x, to.y - p.y));
                }
            };
            let fx = world.active_non_grid_fixtures().expect("building");
            let (stairs, door, approach) = (fx.stair_tile, fx.door, fx.approach);
            if world.player_level() > 0 {
                walk(world, stairs);
                assert!(world.use_stairs(false));
            }
            walk(world, door);
            assert!(world.step(approach.x - door.x, approach.y - door.y));
            assert!(world.active_non_grid_fixtures().is_none());
        }
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 0);
        assert_eq!(app.world().resource::<Assets<StandardMaterial>>().len(), 0);
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0);
        eprintln!(
            "seed {seed}, {count} screens, frames {frame} and {next}, {light} to {dark} on outage, floor assets released"
        );
    }
}
