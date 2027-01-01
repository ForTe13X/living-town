use super::live::Effect;
use super::*;
use crate::assembly_view::non_grid::{ActiveNonGridInterior, sync_active_non_grid_interior};
use bevy::mesh::VertexAttributeValues;
use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};
use sandbox_world::WORLD_TICK;
use sandbox_world::routines::atomic::{ClothingState, ShowerPhase};
use std::time::Duration;
use worldgen::storeys::StoreyPosition;

fn check(app: &mut App, at: StoreyPosition, count: usize, running: bool) -> Entity {
    let world = app.world_mut();
    let mut query = world.query::<(Entity, &Water, Option<&Mesh3d>, &Visibility)>();
    let mut current = None;
    for (id, outlet, mesh, visible) in query.iter(world) {
        let wet = at == outlet.at && running;
        assert_eq!(*visible != Visibility::Hidden, wet);
        assert_eq!(outlet.running(), wet);
        if at == outlet.at {
            assert!(current.replace(id).is_none());
            assert_eq!(outlet.count(), count);
            if wet {
                let assets = world.resource::<Assets<Mesh>>();
                let shape = assets.get(&mesh.expect("water mesh").0).expect("geometry");
                let coords = shape
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .and_then(|data| data.as_float3())
                    .expect("stream positions");
                let head = (outlet.effect.outlet == WashOutlet::Shower).then(|| {
                    let w = &world.resource::<crate::Expedition>().world;
                    outlet
                        .effect
                        .head(w, w.active_protagonist_id())
                        .expect("posed rinse")
                });
                if let Some(cap) = head {
                    assert!(
                        outlet
                            .effect
                            .spans
                            .iter()
                            .any(|&j| cap.contact(j).is_some())
                    );
                    let VertexAttributeValues::Float32x4(colors) =
                        shape.attribute(Mesh::ATTRIBUTE_COLOR).expect("water tint")
                    else {
                        panic!("RGBA stream")
                    };
                    assert_eq!(colors.len(), coords.len());
                    assert!(colors.iter().all(|c| c[3] > 0. && c[3] < 1.));
                    // Each current outlet used to rebuild twelve closed boxes.
                    assert!(coords.len() < count * 12 * 24);
                }
                for jet in &outlet.effect.spans {
                    let near = |p: Vec3| {
                        coords.iter().any(|&x| {
                            let d = Vec3::from(x) - p;
                            d.y.abs() < 1e-4 && d.with_y(0.).length() <= 1.5 * jet.radius
                        })
                    };
                    assert!(near(jet.origin));
                    if head.is_none() {
                        assert!(near(jet.origin - Vec3::Y * jet.drop));
                    } else {
                        let bottom = jet.origin.y - jet.drop;
                        assert!(
                            coords
                                .iter()
                                .all(|p| p[1] >= bottom - 1e-4 && p[1] <= jet.origin.y + 1e-4)
                        );
                    }
                }
            }
        }
    }
    current.expect("faucet or shower")
}

#[test]
fn streams_start_and_end_on_the_signed_fitting_and_stop_when_water_is_lost() {
    for (seed, name, count) in [
        (42, "town-clinic-basin", 1),
        (573114, "town-apartment-shower-1", 9),
        (99173, "town-grocery-basin", 1),
        (42, "town-hotel-shower-1", 9),
    ] {
        let mut w = crate::StartSite::parse(name)
            .expect("visit")
            .start(seed)
            .expect("town");
        w.ensure_player_agent();
        let actor = w.active_protagonist_id();
        w.set_agent_clothing(actor, ClothingState::WorkUniform);
        w.set_district_utilities(true, true);
        let f = w
            .player_usable_fixture_at(w.player())
            .expect("fitted approach");
        assert_eq!(f.at, w.agent_position(w.active_protagonist_id()));
        let mut app = crate::assembly_view::non_grid::tests::interior_app(w);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                33,
            )))
            .add_systems(
                Update,
                live::run::<Outlet>.after(sync_active_non_grid_interior),
            );
        app.update();
        let outlet = check(&mut app, f.at, count, false);
        let root = app.world().resource::<ActiveNonGridInterior>().entity;
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            use crate::footfall_audio::{Cue, Surface, classify_live_venue};
            use sandbox_world::acoustics_3d::VenueAcousticClass;
            let expected = if count == 9 {
                VenueAcousticClass::Domestic
            } else {
                VenueAcousticClass::MarketHall
            };
            assert_eq!(classify_live_venue(&exp), expected, "{name}");
            assert_eq!(
                Cue::explorer_step(&exp.world, false),
                Surface::Ceramic.step(false),
                "{name}"
            );
            crate::sound(&mut exp, Cue::Open);
            assert_eq!(
                exp.sounds.pop().expect("indoor latch").enclosure,
                4,
                "{name}"
            );
            let action = exp.world.start_player_fixture_action(f);
            assert!(action.accepted, "{name} {action:?}");
            if f.kind == sandbox_world::PlayerFixtureActionKind::Shower {
                assert_eq!(
                    exp.world.agent_shower_phase(actor),
                    Some(ShowerPhase::Undressing)
                );
            }
            exp.world.advance_time(WORLD_TICK + WORLD_TICK / 3);
            assert_eq!(exp.world.fixture_users(f.building, f.at).count(), 1);
            assert_eq!(
                exp.world
                    .fixture_users(
                        f.building,
                        StoreyPosition {
                            level: f.at.level + 1,
                            ..f.at
                        }
                    )
                    .count(),
                0
            );
            exp.render_origin.x -= 96;
            exp.render_origin.y += 48;
        }
        app.update();
        if f.kind == sandbox_world::PlayerFixtureActionKind::Shower {
            assert_eq!(outlet, check(&mut app, f.at, count, false));
            {
                let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
                assert_eq!(
                    exp.world.agent_shower_phase(actor),
                    Some(ShowerPhase::Entering)
                );
                exp.world.advance_time(WORLD_TICK * 2);
                assert_eq!(
                    exp.world.agent_shower_phase(actor),
                    Some(ShowerPhase::Rinsing)
                );
            }
            {
                let exp = app.world().resource::<crate::Expedition>();
                let spray = &app.world().get::<Water>(outlet).expect("shower").effect;
                let mut saved = exp
                    .world
                    .restore_matching_binary(&exp.world.to_binary().unwrap())
                    .unwrap();
                assert_eq!(saved.agent_shower_phase(actor), Some(ShowerPhase::Rinsing));
                let before = exp.world.agent_fixture_use(actor).expect("live rinse");
                let after = saved.agent_fixture_use(actor).expect("restored rinse");
                let render = |w: &sandbox_world::Sandbox, user| {
                    let mut b = Batch::default();
                    spray.draw_for(&mut b, user, spray.sample(user), w);
                    (b.positions, b.colors)
                };
                let original = render(&exp.world, before);
                assert!(!original.0.is_empty());
                assert!(original == render(&saved, after), "water jumped on restore");
                // The valve opens after changing and reaching the tray. At the
                // first wet frame the front should still be close to the head.
                let mut opening = before;
                let start =
                    (opening.timing.elapsed + opening.timing.remaining).mul_f32(ShowerPhase::WATER);
                opening.timing.remaining += opening.timing.elapsed - start;
                opening.timing.elapsed = start;
                let high = spray.spans[0].origin.y;
                assert!(spray.sample(opening) < 0.001);
                let first = render(&exp.world, opening);
                assert!(!first.0.is_empty() && first.0.iter().all(|p| p[1] > high - 0.04));
                let left = saved.agent_fixture_use(actor).unwrap().timing.remaining;
                saved.advance_time(left - WORLD_TICK);
                assert_eq!(saved.agent_shower_phase(actor), Some(ShowerPhase::Leaving));
                saved.advance_time(WORLD_TICK / 2);
                assert_eq!(saved.agent_shower_phase(actor), Some(ShowerPhase::Dressing));
                saved.advance_time(WORLD_TICK);
                assert!(saved.agent_shower_phase(actor).is_none());
                assert_eq!(
                    saved.agent_routine(actor).unwrap().clothing,
                    ClothingState::WorkUniform
                );
            }
            app.update();
        } else {
            let w = &app.world().resource::<crate::Expedition>().world;
            assert!(w.agent_shower_phase(actor).is_none());
        }
        assert_eq!(outlet, check(&mut app, f.at, count, true));
        let meshes = app.world().resource::<Assets<Mesh>>().len();
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .advance_time(WORLD_TICK / 3);
        app.update();
        assert_eq!(meshes, app.world().resource::<Assets<Mesh>>().len());
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_water(None, false);
        app.update();
        assert_eq!(outlet, check(&mut app, f.at, count, false));
        assert_eq!(root, app.world().resource::<ActiveNonGridInterior>().entity);
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            assert!(exp.world.agent_shower_phase(actor).is_none());
            assert_eq!(
                exp.world.agent_routine(actor).unwrap().clothing,
                ClothingState::WorkUniform
            );
            exp.world.advance_time(WORLD_TICK);
            assert!(exp.world.player_active_fixture_action().is_none());
            assert!(!exp.world.start_player_fixture_action(f).accepted);
            exp.world.set_district_water(None, true);
            exp.force_exterior = true;
        }
        for _ in 0..5 {
            app.update();
        }
        assert!(app.world().get_entity(outlet).is_err());
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0);
        eprintln!(
            "{seed} {name} {count} jets at {:?}, rebase, shutoff and unload",
            f.at
        );
    }
}

#[test]
fn one_shared_service_wall_has_two_independent_outlets() {
    use crate::assembly_view::fittings::washroom::fitting;
    use worldgen::{Point, furnishing::service::WashFitting as W};
    for base in [W::Combined, W::Basin] {
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let at = Point::new(-241465, 310841);
            let feet = Point::new(at.x + dx, at.y + dy);
            let supply = |form| Outlet::new(&fitting(at, feet, form)).unwrap();
            let tap = supply(base);
            let rose = supply(W::RinseRail);
            assert_eq!((tap.spans.len(), rose.spans.len()), (1, 9));
            for task in [
                AtomicKind::DrinkWater,
                AtomicKind::WashHands,
                AtomicKind::WashGarment,
                AtomicKind::BrushTeeth,
            ] {
                assert!(tap.accepts(task));
                assert!(!rose.accepts(task));
            }
            for task in [AtomicKind::UseToilet, AtomicKind::SitQuietly] {
                assert!(!tap.accepts(task) && !rose.accepts(task));
            }
            assert!(rose.accepts(AtomicKind::TakeShower));
            assert!(!tap.accepts(AtomicKind::TakeShower));
            let ground = Vec3::new(dx as f32, 0., dy as f32);
            for j in &rose.spans {
                let end = j.origin - Vec3::Y * j.drop;
                assert!((end.y - 0.008).abs() < 0.001);
                assert!(end.with_y(0.).distance(ground) < 0.19);
            }
        }
    }
}
