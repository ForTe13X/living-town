//! Portable bedding has no permanent room entity. The same two cells
//! select its centre for rendering and the frame for the sleeper's pose.
//! Share one mesh across an occupied floor, including controller changes.
use super::{contact::Site, *};
use crate::{
    Expedition,
    assembly_view::{ViewAssets, design, ground_rel},
    character_cast::LivingResidentCastBridge,
};
use sandbox_world::{Sandbox, agents::AgentId, routines::FloorSpan};
use worldgen::Point;

pub(super) const CENTRE: Vec3 = Vec3::new(0., 0., -0.5);

pub(super) fn fitted(head: Point, feet: Point) -> Fitted {
    let dir = run::delta(head, feet);
    let rot = Quat::from_rotation_y(dir.x.atan2(dir.z));
    Fitted {
        frame: Frame {
            origin: rot * CENTRE,
            rot,
        },
        scale: Vec3::ONE,
        model: library().pieces[&Model::Bedroll].clone(),
    }
}

pub(super) fn site(w: &Sandbox, id: AgentId) -> Option<Site> {
    let lot = w.household_of(id)?.building;
    if let Some(b) = w.active_non_grid_building() {
        return (b.door_world == lot).then_some(Site::Town(b.id));
    }
    (w.active_building_plan()?.id == lot).then_some(Site::Grid(lot))
}

#[derive(Clone, Copy, Component, PartialEq, Eq)]
pub(in crate::assembly_view) struct Spread {
    revision: u64,
    span: FloorSpan,
    site: Site,
    seed: u64,
    version: u32,
}

impl Spread {
    pub(super) fn for_actor(w: &Sandbox, id: AgentId) -> Option<Self> {
        Some(Self {
            revision: models::revision(),
            span: w.agent_bedroll(id)?,
            site: site(w, id)?,
            seed: w.seed(),
            version: w.generation_version(),
        })
    }

    fn transform(self, origin: Point, y: f32) -> Transform {
        let feet = self.span.anchor.point;
        let Frame {
            origin: offset,
            rot,
        } = fitted(self.span.end, feet).frame;
        Transform::from_translation(ground_rel(feet, origin).with_y(y) + offset).with_rotation(rot)
    }

    fn mesh(self, w: &Sandbox) -> Mesh {
        let finishes = match self.site {
            Site::Town(_) => Finishes::new(&w.active_non_grid_building().expect("visible town")),
            Site::Grid(lot) => run::home_finishes(design::school(w, lot)),
        };
        let mut batch = Batch::default();
        Fitted {
            frame: Frame {
                origin: Vec3::ZERO,
                rot: Quat::IDENTITY,
            },
            scale: Vec3::ONE,
            model: library().pieces[&Model::Bedroll].clone(),
        }
        .emit(&mut batch, &finishes);
        batch.into_mesh()
    }
}

fn visible(exp: &Expedition, cast: Option<&LivingResidentCastBridge>) -> Vec<(Spread, Transform)> {
    let mut items = Vec::new();
    if exp.force_exterior {
        return items;
    }
    let w = &exp.world;
    if let Some(roll) = Spread::for_actor(w, w.active_protagonist_id())
        .or_else(|| super::bedding::GettingUp::current(exp)?.roll)
    {
        items.push((
            roll,
            roll.transform(exp.render_origin, crate::explorer_position(w).y),
        ));
    }
    if let Some(cast) = cast.filter(|c| c.active) {
        for r in &cast.residents {
            if r.visible
                && r.sleeping
                && let Some(contact) = cast.contacts.get(&r.resident_id)
                && let Some(id) = w.agent_store().slot_for_stable_id(r.resident_id)
                && let Some(roll) = Spread::for_actor(w, id)
            {
                // The cast has already selected the observed floor and
                // applied the room's finished elevation.
                let y = r.world_pos.y - contact.root_offset.y;
                items.push((roll, roll.transform(exp.render_origin, y)));
            }
        }
    }
    items
}

pub(in crate::assembly_view) fn sync(
    mut commands: Commands,
    exp: Res<Expedition>,
    bridge: Option<Res<LivingResidentCastBridge>>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(Entity, &Spread, &Mesh3d, &mut Transform)>,
) {
    let mut desired = visible(&exp, bridge.as_deref());
    let mut shared = None;
    for (entity, roll, mesh, mut transform) in &mut query {
        if let Some(i) = desired.iter().position(|(s, _)| s == roll) {
            let (_, local) = desired.swap_remove(i);
            transform.set_if_neq(local);
            shared = Some(mesh.clone());
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (roll, local) in desired {
        let mesh = shared.get_or_insert_with(|| Mesh3d(meshes.add(roll.mesh(&exp.world))));
        commands.spawn((
            Name::new("Folded cotton bedding"),
            roll,
            mesh.clone(),
            MeshMaterial3d(assets.material.clone()),
            local,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Options,
        assembly_view::{bed_motion, body_contact},
        build_ordinary_expedition, town_visit,
    };
    use sandbox_world::WORLD_TICK;

    #[test]
    fn a_household_can_unroll_bedding_walk_away_and_resume_across_a_rebase() {
        let mut steps = 0;
        let mut floors = std::collections::BTreeSet::new();
        let mut families = std::collections::BTreeSet::new();
        for (seed, name, requested) in [
            (42, "grid-bedroll-0", Some(0)),
            (573114, "grid-bedroll", None),
            (99173, "grid-bedroll --classic-atlas", None),
            (99173, "town-bedroll", None),
            (42, "town-bedroll", None),
        ] {
            let args = format!(
                "--region --visit {name} --residents 240 --seed {seed} --hour 18 --weather clear --camera-mode archviz"
            );
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = build_ordinary_expedition(&options)
                .unwrap_or_else(|e| panic!("{name} {seed} {e:?}"));
            let w = &mut exp.world;
            let id = w.active_protagonist_id();
            let mut span =
                town_visit::bedroll::find(w, id, requested).expect("a place in the lease");
            let start = w.agent_position(id);
            let mut out = (0, 0);
            let mut alternatives = town_visit::bedroll::Alternatives::new(requested);
            loop {
                let (walk, climb) = town_visit::follow_to(w, span.anchor);
                out.0 += walk;
                out.1 += climb;
                if w.player_bedroll_offer() == Some(span) {
                    break;
                }
                assert!(!w.rest_on_bedroll(span));
                assert!(w.agent_bedroll(id).is_none());
                let other = alternatives.next(w, id, span).unwrap_or_else(|| {
                    panic!("no other space after {span:?} in {name} on seed {seed}")
                });
                assert!(requested.is_none_or(|l| other.anchor.level == l as i8));
                eprintln!("busy {span:?}, walking to {other:?}");
                span = other;
            }
            let site = site(w, id).expect("occupied floor");
            let town = matches!(site, Site::Town(_));
            assert_eq!(name.starts_with("town-"), town);
            floors.insert(span.anchor.level);
            if let Some(b) = w.active_non_grid_building() {
                families.insert(format!("{:?}", b.role()));
            } else {
                families.insert(format!("{:?}", w.active_building_plan().unwrap().kind));
            }
            assert_eq!(w.player_bedroll_offer(), Some(span));
            assert!(visible(&exp, None).is_empty());
            assert!(crate::toggle_rest(&mut exp));
            assert!(exp.world.agent_fixture_use(id).is_none());
            assert_eq!(exp.world.agent_bedroll(id), Some(span));
            let total = exp
                .world
                .agent_routine(id)
                .unwrap()
                .active_atomic
                .as_ref()
                .unwrap()
                .total_ticks;
            exp.world.advance_time(WORLD_TICK * u32::from(total / 2));
            let bed = bed_motion(&exp.world, id).expect("same live reservation");
            let body = body_contact(&exp.world).expect("hips");
            assert!(body.sleep && body.current_floor(&exp.world));
            assert_eq!(bed.phase, 1.);
            let saved = exp.world.to_binary().expect("occupied support");
            exp.world = exp.world.restore_matching_binary(&saved).expect("restored");
            assert_eq!(exp.world.agent_bedroll(id), Some(span));
            let origin = exp.render_origin;
            let feet = span.anchor.point;
            for reference in [origin, feet, Point::new(feet.x - 31, feet.y + 27)] {
                exp.render_origin = reference;
                let items = visible(&exp, None);
                assert_eq!(items.len(), 1);
                let (s, frame) = items[0];
                assert_eq!(s.span, span);
                let centre = ground_rel(feet, reference).lerp(ground_rel(span.end, reference), 0.5);
                assert!(frame.translation.xz().distance(centre.xz()) < 0.0001);
                let models::Contact(_, x, y, z, _) =
                    library().pieces[&Model::Bedroll].contact.unwrap();
                let hit = frame.transform_point(Vec3::new(x.into(), y.into(), z.into()) * MM);
                let floor =
                    ground_rel(feet, reference).with_y(crate::explorer_position(&exp.world).y);
                assert!(hit.distance(floor + body.offset) < 0.0001);
                exp.force_exterior = true;
                assert!(visible(&exp, None).is_empty());
                exp.force_exterior = false;
            }
            exp.render_origin = origin;
            assert!(crate::toggle_rest(&mut exp));
            // Capacity returns on the command. The cloth stays under
            // the player for the rest of the stand, then disappears.
            assert!(exp.world.agent_bedroll(id).is_none());
            assert!(exp.world.player_active_fixture_action().is_none());
            let released = visible(&exp, None);
            assert_eq!(released.len(), 1);
            assert_eq!(released[0].0.span, span);
            crate::assembly_view::GettingUp::advance(&mut exp, 0.35);
            assert_eq!(visible(&exp, None).len(), 1);
            crate::assembly_view::GettingUp::advance(&mut exp, 2.);
            assert!(visible(&exp, None).is_empty());
            assert!(crate::toggle_rest(&mut exp));
            exp.world.advance_time(WORLD_TICK * u32::from(total));
            assert!(visible(&exp, None).is_empty());
            assert!(exp.world.player_active_fixture_action().is_none());
            assert!(exp.world.agent_bedroll(id).is_none());
            let back = town_visit::follow_to(&mut exp.world, start);
            assert_eq!(exp.world.agent_position(id), start);
            eprintln!("{seed} {name} steps/stairs {out:?} and {back:?} at {span:?}");
            steps += out.0 + back.0;
        }
        assert!(
            steps > 0 && floors.len() > 1 && families.len() > 1,
            "{steps} {floors:?} {families:?}"
        );
    }
}
