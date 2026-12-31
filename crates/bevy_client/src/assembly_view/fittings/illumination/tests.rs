use super::super::{
    Fitted, Frame,
    models::{Model, library},
    trundle, washroom,
};
use super::*;
use crate::{
    Options,
    assembly_view::non_grid,
    build_ordinary_expedition,
    town_visit::{RestStop, WashVisit, follow_to},
};

#[test]
fn glass_follows_the_fitting_through_turns_rebasing_and_a_reduced_footprint() {
    let mut names = Vec::new();
    for (&name, model) in &library().pieces {
        if !model.lights.is_empty() {
            names.push(name);
        }
        for lamp in &model.lights {
            for angle in [
                0.,
                0.47,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
                -std::f32::consts::FRAC_PI_2,
            ] {
                let rot = Quat::from_rotation_y(angle);
                for scale in [Vec3::ONE, Vec3::new(0.64, 1., 0.81)] {
                    let fit = Fitted {
                        model: model.clone(),
                        scale,
                        frame: Frame {
                            rot,
                            origin: Vec3::new(79., 7.5, -144.),
                        },
                    };
                    let mut ecs = World::new();
                    let parent = ecs.spawn_empty().id();
                    let site = Point::new(4, -8);
                    let at = StoreyPosition {
                        point: site,
                        level: 2,
                    };
                    if let Some(split) = model.wall {
                        let low = fit.with_backing(|| false);
                        low.install_lights(&mut ecs.commands(), parent, site, at);
                        ecs.flush();
                        assert_eq!(ecs.query::<&Lamp>().iter(&ecs).count(), 0);
                        let mut batch = Batch::default();
                        low.emit(
                            &mut batch,
                            &super::super::Finishes {
                                colors: vec![[1.; 4]; library().swatches.len()],
                            },
                        );
                        assert_eq!(batch.positions.len(), split.vertex);
                        assert_eq!(batch.indices.len(), split.triangle * 3);
                        assert!(
                            batch
                                .positions
                                .iter()
                                .all(|p| p[1] <= fit.frame.origin.y + 1.1)
                        );
                        assert_eq!(low.fit.jets().count(), 1);
                    }
                    fit.with_backing(|| true)
                        .install_lights(&mut ecs.commands(), parent, site, at);
                    ecs.flush();
                    let (mounted, pose, light) = ecs
                        .query::<(&Lamp, &Transform, &PointLight)>()
                        .iter(&ecs)
                        .find(|(l, _, _)| std::ptr::eq(l.source(), lamp))
                        .expect("assembled light");
                    assert_eq!(mounted.at, at);
                    assert_eq!(mounted.site, site);
                    assert!(light.range > 0. && light.radius > 0.);
                    for &v in &lamp.triangles {
                        let xyz = model.vertices[usize::from(v)].xyz;
                        let lamp_vertex = pose.transform_point(xyz - lamp.centre);
                        assert!(lamp_vertex.distance(fit.frame.point(scale * xyz)) < 0.00004);
                    }
                }
            }
        }
    }
    for name in [
        Model::Reception,
        Model::Double,
        Model::Single,
        Model::Daybed,
        Model::Basin,
        Model::CompactSuite,
        Model::StairLight,
    ] {
        assert!(names.contains(&name), "{name:?}");
    }
}

fn lamp_state(app: &mut App, at: StoreyPosition) -> (Entity, Visibility) {
    let world = app.world_mut();
    let (entity, _, visible, children) = world
        .query::<(Entity, &Lamp, &Visibility, &Children)>()
        .iter(world)
        .find(|(_, lamp, _, _)| lamp.at == at)
        .expect("lamp with luminous glass");
    assert_eq!(children.len(), 1);
    let glass = world.entity(children[0]);
    assert!(glass.contains::<Mesh3d>() && glass.contains::<MeshMaterial3d<StandardMaterial>>());
    (entity, *visible)
}

#[test]
fn a_real_control_operates_its_own_glass_and_district_supply() {
    for (visit, seed) in [
        ("grid-bed-0", 42),
        ("grid-bed-6", 42),
        ("town-bed", 573114),
        ("grid-basin", 42),
    ] {
        let args = format!("--region --visit {visit} --seed {seed} --hour 19 --weather clear");
        let options =
            Options::parse_args(args.split_whitespace().map(str::to_owned)).expect("launch");
        let mut exp = build_ordinary_expedition(&options).expect("occupied home");
        let w = &mut exp.world;
        let actor = w.active_protagonist_id();
        let site = w.household_of(actor).expect("tenant").building;
        let town = w.active_non_grid_building().is_some();
        let (at, fit) = if visit.contains("basin") {
            let s = WashVisit::Basin.stops(w, actor).expect("basin")[0];
            follow_to(w, s.standing);
            assert!(s.select(w));
            let fit = washroom::fitting(s.at.point, s.standing.point, s.fitting);
            let mounted = fit.with_backing(|| {
                let wall = (
                    s.at.point.x - s.standing.point.x,
                    s.at.point.y - s.standing.point.y,
                );
                crate::assembly_view::interior_light::solid_backing(
                    w,
                    w.active_building_plan().unwrap(),
                    w.active_interior().unwrap().floor(s.at.level).unwrap(),
                    s.at.point,
                    wall,
                )
            });
            (s.at, Some(mounted))
        } else {
            let s = RestStop::find(w, actor).expect("bed");
            follow_to(w, s.standing);
            assert!(s.select(w));
            (
                s.at,
                (!town).then(|| Mounted::from(trundle::head(s.at.point, s.standing.point))),
            )
        };
        let Some(crate::Interaction::Fixture(action)) =
            crate::try_world_interact(&mut exp, None, None)
        else {
            panic!("no control")
        };
        assert!(action.accepted && action.at == at);
        if !visit.contains("basin") {
            crate::assembly_view::interior_light::check_sleeping_room(&exp.world, at);
        }
        let mut app = if let Some(fit) = &fit {
            let mut app = App::new();
            app.init_resource::<Assets<Mesh>>()
                .init_resource::<Assets<StandardMaterial>>()
                .insert_resource(exp);
            let parent = app.world_mut().spawn_empty().id();
            fit.install_lights(&mut app.world_mut().commands(), parent, site, at);
            app.world_mut().flush();
            app
        } else {
            non_grid::tests::interior_app(exp.world)
        };
        if town {
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .camera_mode = crate::CameraMode::ArchVizPerspective;
        }
        install(&mut app);
        app.update();
        let (light, on) = lamp_state(&mut app, at);
        assert_eq!(on, Visibility::Inherited, "{visit}");
        for power in [false, true] {
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .set_district_power(Some(site), power);
            app.update();
            let v = if power {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            assert_eq!(lamp_state(&mut app, at), (light, v), "{visit}");
            if town {
                let world = app.world_mut();
                let mut bulbs = 0;
                for (lamp, visibility) in world.query::<(&Lamp, &Visibility)>().iter(world) {
                    if lamp.source().mode == Mode::Landing {
                        assert_eq!(lamp.site, site);
                        assert_eq!(*visibility, v);
                        bulbs += 1;
                    }
                }
                assert!(bulbs > 0, "stair landing has no power circuit");
            }
        }
        let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
        assert!(exp.world.abort_agent_atomic(actor, true));
        app.update();
        assert_eq!(lamp_state(&mut app, at), (light, Visibility::Hidden));
        // A newly streamed copy of the same fitting reuses the local glass
        // and diffuser but keeps its own light and power state.
        if let Some(fit) = fit {
            let counts = |app: &App| {
                (
                    app.world().resource::<Assets<Mesh>>().len(),
                    app.world().resource::<Assets<StandardMaterial>>().len(),
                    app.world().resource::<Assets<Image>>().len(),
                )
            };
            let before = counts(&app);
            assert_eq!(before.2, 1);
            let parent = app.world_mut().spawn_empty().id();
            fit.install_lights(&mut app.world_mut().commands(), parent, site, at);
            app.world_mut().flush();
            app.update();
            assert_eq!(counts(&app), before);
            let world = app.world_mut();
            let mut panes = 0;
            for (mesh, material) in world
                .query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
                .iter(world)
            {
                let skin = world
                    .resource::<Assets<Mesh>>()
                    .get(&mesh.0)
                    .expect("pane mesh");
                assert!(skin.contains_attribute(Mesh::ATTRIBUTE_UV_0));
                let lamp = world
                    .resource::<Assets<StandardMaterial>>()
                    .get(&material.0)
                    .expect("diffuser");
                assert!(lamp.emissive_texture.is_some());
                panes += 1;
            }
            assert_eq!(panes, fit.lights().len() * 2);
        }
    }
}
