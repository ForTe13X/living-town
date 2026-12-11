//! Room furniture controls and the short visual handoff between its support and the explorer.
use super::{Expedition, ViewAssets, assembly_view::dressing, footfall_audio::Cue, sound};
use bevy::prelude::*;
use sandbox_world::houseplants::{PlacedPlant, PlantId};
use serde::Deserialize;
use worldgen::{Point, furnishing::houseplants::PlantSpecies, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Lift,
    Place,
}

pub(crate) fn name(species: PlantSpecies) -> &'static str {
    use PlantSpecies::*;
    match species {
        SnakePlant => "snake plant",
        ChineseEvergreen => "Chinese evergreen",
        DragonTree => "dragon tree",
        CastIronPlant => "cast iron plant",
        Ficus => "ficus",
        Bonsai => "bonsai",
        VioletFlowers => "violets",
        VenusFlytrap => "Venus flytrap",
        Roses => "roses",
        OrangePlant => "orange tree",
        Cactus => "cactus",
    }
}

impl Action {
    pub(crate) fn apply(self, exp: &mut Expedition, at: StoreyPosition) -> bool {
        if exp.plant_motion.is_some() {
            return false;
        }
        let placed = match self {
            Self::Lift
                if exp.world.player_level() == at.level && exp.world.carried_plant().is_none() =>
            {
                exp.world
                    .nearby_houseplants()
                    .into_iter()
                    .find(|p| p.plant.anchor == at.point)
            }
            Self::Lift => None,
            Self::Place => exp.world.preview_plant_placement(at),
        };
        let Some(placed) = placed else {
            return false;
        };
        exp.path.clear();
        exp.shelf_reach = None;
        exp.plant_motion = Some(TransferMotion {
            action: self,
            placed,
            stand: exp.world.player(),
            tick: exp.world.inhabitant_tick(),
            phase: exp.world.tick_fraction(),
        });
        let species = name(placed.plant.species);
        exp.status = match self {
            Self::Lift => format!("Lifting {species}…"),
            Self::Place => format!("Setting down {species}…"),
        };
        true
    }
}

pub(crate) fn interact(exp: &mut Expedition, target: Option<Point>) {
    if exp.plant_motion.is_some() {
        return;
    }
    let held = exp.world.carried_plant().is_some();
    let level = exp.world.player_level();
    let at = target
        .map(|point| StoreyPosition { point, level })
        .or_else(|| {
            if held {
                exp.world.nearby_plant_destinations().into_iter().next()
            } else {
                exp.world
                    .nearby_houseplants()
                    .first()
                    .map(|p| StoreyPosition {
                        point: p.plant.anchor,
                        level,
                    })
            }
        });
    let action = if held { Action::Place } else { Action::Lift };
    if !at.is_some_and(|p| action.apply(exp, p)) {
        exp.status = if held {
            "Choose a reachable clear floor or a suitable table in a living room."
        } else {
            "Stand beside a household plant to lift it."
        }
        .into();
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TransferMotion {
    action: Action,
    placed: PlacedPlant,
    stand: Point,
    tick: u64,
    phase: f32,
}

impl TransferMotion {
    fn progress(self, exp: &Expedition) -> Option<f32> {
        let w = &exp.world;
        let ticks = w.inhabitant_tick().checked_sub(self.tick)?;
        if self.stand != w.player()
            || self.placed.plant.level != w.player_level()
            || w.player_bed_rest().is_some()
            || exp.stair_motion.is_some()
        {
            return None;
        }
        // Six steady-facing native completions were 2.33 s apart in the 42.22.2 room.
        let elapsed_ticks = ticks as f32 + w.tick_fraction() - self.phase;
        Some((elapsed_ticks * sandbox_world::WORLD_TICK.as_secs_f32() / 2.333).clamp(0., 1.))
    }
}

pub(crate) fn finish_transfer(exp: &mut Expedition) {
    let Some(motion) = exp.plant_motion else {
        return;
    };
    let Some(progress) = motion.progress(exp) else {
        exp.plant_motion = None;
        exp.status = "Stopped moving the plant.".into();
        return;
    };
    if progress < 1. {
        return;
    }
    exp.plant_motion = None;
    let p = motion.placed;
    let at = StoreyPosition {
        point: p.plant.anchor,
        level: p.plant.level,
    };
    let (done, cue, verb) = match motion.action {
        Action::Lift => (exp.world.lift_plant(at), Cue::LiftPlanter, "Lifted"),
        Action::Place => (exp.world.place_plant(at), Cue::SetPlanter, "Placed"),
    };
    if done {
        sound(exp, cue);
        exp.status = format!("{verb} {}.", name(p.plant.species));
    } else {
        exp.status = "The plant or its destination is no longer available.".into();
    }
}

pub(crate) fn hidden_placement(exp: &Expedition) -> Option<PlantId> {
    let m = exp.plant_motion?;
    (m.action == Action::Lift && m.progress(exp)? >= 0.22).then_some(m.placed.origin)
}

pub(crate) struct Grip {
    pub heading: f32,
    pub base: Vec3,
    pub bend: f32,
    pub arms: f32,
    pub specimen: PlacedPlant,
    pub visible: bool,
}

fn ease(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

pub(crate) fn grip(exp: &Expedition, assets: &ViewAssets, gait_heading: f32) -> Option<Grip> {
    let transfer = exp.plant_motion.and_then(|m| Some((m, m.progress(exp)?)));
    let specimen = transfer
        .map(|(m, _)| m.placed)
        .or_else(|| exp.world.carried_plant())?;
    let p = specimen.plant;
    let tall = p.species.floor_standing();
    let height = if tall { 0.74 } else { 0.88 };
    let carry = Vec3::new(0., height, if tall { 0.33 } else { 0.28 });
    let Some((motion, t)) = transfer else {
        return Some(Grip {
            heading: gait_heading,
            base: Quat::from_rotation_y(gait_heading) * carry,
            bend: 0.,
            arms: 1.,
            specimen,
            visible: true,
        });
    };
    let stand = exp.world.player();
    let offset = dressing::plant_offset(&exp.world, assets, p.level, &p);
    let target = Vec3::new(
        (p.anchor.x - stand.x) as f32,
        0.,
        (p.anchor.y - stand.y) as f32,
    ) + offset;
    let heading = if target.x.hypot(target.z) > 0.02 {
        target.x.atan2(target.z)
    } else {
        gait_heading
    };
    // Traverse the same path in reverse to put the pot down. Open the hands during approach/release.
    let lift = if motion.action == Action::Lift {
        t
    } else {
        1. - t
    };
    let carried_fraction = ease((lift - 0.22) / 0.66);
    let reach = ease(lift / 0.22);
    let mut base = target.lerp(Quat::from_rotation_y(heading) * carry, carried_fraction);
    base.y += 0.09 * (std::f32::consts::PI * carried_fraction).sin();
    Some(Grip {
        heading,
        base,
        bend: (1. - carried_fraction) * reach,
        arms: reach,
        specimen,
        visible: motion.action == Action::Place || t >= 0.22,
    })
}

#[derive(Component)]
pub(crate) struct HandPot(PlantSpecies);

/// The parent is the explorer's foot reference so the upright pot is independent of torso flex.
pub(crate) fn carry_model(
    mut commands: Commands,
    exp: Res<Expedition>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    explorer: Query<Entity, With<super::ExplorerView>>,
    body: Query<(&super::explorer_figure::Joint, &Transform), Without<HandPot>>,
    mut current: Query<(Entity, &HandPot, &mut Transform)>,
) {
    if exp.plant_motion.is_none() && exp.world.carried_plant().is_none() && current.is_empty() {
        return;
    }
    let heading = body
        .iter()
        .find_map(|(joint, t)| {
            matches!(joint, super::explorer_figure::Joint::Body).then(|| {
                let dir = t.rotation * Vec3::Z;
                dir.x.atan2(dir.z)
            })
        })
        .unwrap_or_default();
    let pose = grip(&exp, &assets, heading).filter(|g| g.visible);
    let mut found = false;
    for (entity, old, mut transform) in &mut current {
        if let Some(g) = &pose
            && old.0 == g.specimen.plant.species
        {
            *transform = pot_transform(g);
            found = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if !found
        && let Some(g) = pose
        && let Ok(parent) = explorer.single()
    {
        let species = g.specimen.plant.species;
        commands.spawn((
            HandPot(species),
            WorldAssetRoot(dressing::plant_scene(&server, species)),
            pot_transform(&g),
            ChildOf(parent),
        ));
    }
}

fn pot_transform(g: &Grip) -> Transform {
    let p = g.specimen.plant;
    let twist = [0., 0.19, -0.26, 0.35][usize::from(p.variant % 4)];
    Transform::from_translation(g.base).with_rotation(Quat::from_rotation_y(
        -std::f32::consts::FRAC_PI_2 * f32::from(p.facing) + twist,
    ))
}
