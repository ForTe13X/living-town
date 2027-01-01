//! The root owns the transient geometry for its installed fittings. A
//! signed, current user supplies the action and clock, even after load or
//! a switch of protagonist. Rendering never acquires a claim or moves stock.
use super::*;
use crate::assembly_view::ViewAssets;
use sandbox_world::routines::{FixtureUse, atomic::AtomicKind};
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

pub(in crate::assembly_view) trait Effect: Send + Sync + 'static {
    fn accepts(&self, activity: AtomicKind) -> bool;
    fn material<'a>(&self, assets: &'a ViewAssets) -> &'a Handle<StandardMaterial> {
        &assets.material
    }
    fn draw(&self, batch: &mut Batch, user: FixtureUse, time: f32);
    fn active(&self, user: FixtureUse) -> bool {
        self.accepts(user.activity)
    }
    /// An attachment held by a person may also need their stature
    /// and seat relative to the installation.
    fn draw_for(
        &self,
        batch: &mut Batch,
        user: FixtureUse,
        time: f32,
        _world: &sandbox_world::Sandbox,
    ) {
        self.draw(batch, user, time);
    }
    /// Most fittings leave an empty surface after use. An integrated
    /// moving part can instead put its closed assembly back here.
    fn idle(&self, _batch: &mut Batch, _held: bool) {}
    /// A continuous interaction can keep a fitting open independently
    /// of the timed action queue, including after a reload.
    fn held(&self, _world: &sandbox_world::Sandbox, _at: StoreyPosition) -> bool {
        false
    }
    fn sample(&self, user: FixtureUse) -> f32 {
        elapsed(user)
    }
    fn frame(&self, time: f32) -> u32 {
        time.to_bits()
    }
}

#[derive(PartialEq, Eq)]
enum State {
    New,
    Idle(bool),
    Active(u32, AtomicKind, u32),
}

#[derive(Component)]
pub(crate) struct Live<T> {
    pub(crate) at: StoreyPosition,
    site: Point,
    pub(in crate::assembly_view) effect: T,
    frame: State,
}

impl<T> Live<T> {
    pub(crate) fn running(&self) -> bool {
        matches!(self.frame, State::Active(..))
    }
}

pub(in crate::assembly_view) fn install_one<T: Effect>(
    commands: &mut Commands,
    root: Entity,
    site: Point,
    at: StoreyPosition,
    effect: T,
) {
    commands.spawn((
        Live {
            at,
            site,
            effect,
            frame: State::New,
        },
        Transform::default(),
        Visibility::Hidden,
        ChildOf(root),
    ));
}

/// Use the same height as the resident or player mesh.
pub(super) fn operator_scale(
    world: &sandbox_world::Sandbox,
    id: sandbox_world::agents::AgentId,
) -> Option<f32> {
    Some(if world.active_protagonist_id() == id {
        crate::explorer_figure::CC0_PLAYER_HEIGHT_SCALE
    } else {
        crate::character_cast::living_height_scale(world.agent_store().dna_or_derive(id)?.seed)
    })
}

pub(in crate::assembly_view) fn fraction(user: FixtureUse, elapsed: f32) -> f32 {
    (elapsed / (f32::from(user.total_ticks.max(1)) * sandbox_world::WORLD_TICK.as_secs_f32()))
        .clamp(0., 1.)
}

pub(in crate::assembly_view) fn elapsed(user: FixtureUse) -> f32 {
    // Retain authored contact windows over the available working time.
    user.timing.fraction() * f32::from(user.total_ticks) * sandbox_world::WORLD_TICK.as_secs_f32()
}

pub(in crate::assembly_view) fn run<T: Effect>(
    exp: Res<crate::Expedition>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    mut effects: Query<(Entity, &mut Live<T>, Option<&Mesh3d>, &mut Visibility)>,
) {
    let world = &exp.world;
    for (entity, mut live, mesh, mut visibility) in &mut effects {
        let use_now = world
            .fixture_users(live.site, live.at)
            .find(|u| live.effect.active(*u))
            .map(|u| (u, live.effect.sample(u)))
            .or_else(|| {
                // A live user always wins over a released carriage.
                let (user, t) = super::bedding::GettingUp::carriage(&exp, live.site, live.at)?;
                live.effect.active(user).then_some((user, t))
            });
        let frame = use_now.map_or_else(
            || State::Idle(live.effect.held(world, live.at)),
            |(u, t)| State::Active(u.actor.0, u.activity, live.effect.frame(t)),
        );
        if live.frame == frame {
            continue;
        }
        live.frame = frame;
        let mut batch = Batch::default();
        if let Some((user, time)) = use_now {
            live.effect.draw_for(&mut batch, user, time, world);
        } else {
            live.effect
                .idle(&mut batch, matches!(live.frame, State::Idle(true)));
        }
        if batch.positions.is_empty() {
            *visibility = Visibility::Hidden;
            continue;
        }
        let shape = batch.into_mesh();
        if let Some(mut existing) = mesh.and_then(|m| meshes.get_mut(&m.0)) {
            *existing = shape;
        } else {
            commands.entity(entity).insert((
                Mesh3d(meshes.add(shape)),
                MeshMaterial3d(live.effect.material(&assets).clone()),
            ));
        }
        *visibility = Visibility::Inherited;
    }
}
