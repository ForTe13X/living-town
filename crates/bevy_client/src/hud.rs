//! HUD panels, visibility toggle (`F8`), and live status readout.
#![warn(clippy::unwrap_used)]

#[path = "hud/interact.rs"]
pub mod interact;

use bevy::prelude::*;

use crate::{
    ACCENT, ActiveKit, Expedition, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet, airport,
    airport_coach, airport_link, airport_passenger_hall, assembly_view, bank_service, construction,
    corrugated, gameplay, ground, home_activity, hotel_reception, houseplants, laundry,
    library_print, manhattan, native_movie, oilseed, postal, pottery, preserves_market, rail,
    regional_exploration, subway, subway_transfer, target, television, transit,
};

#[derive(Component)]
pub struct HudPanel;

#[derive(Resource)]
pub struct HudVisibility(pub Visibility);

impl Default for HudVisibility {
    fn default() -> Self {
        Self(Visibility::Inherited)
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct TourHudOverride {
    pub active: bool,
    pub objective: Option<String>,
    pub details: Option<String>,
}

#[derive(Component)]
pub enum HudField {
    Objective,
    Details,
    Status,
    Controls(&'static str),
}

#[derive(Default)]
pub struct HudPlugin {
    pub hidden: bool,
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(HudVisibility(if self.hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }))
        .init_resource::<TourHudOverride>()
        .add_systems(Startup, setup_hud.run_if(resource_exists::<Expedition>))
        .add_systems(
            Update,
            (toggle_hud, update_hud)
                .chain()
                .in_set(SimSet::Hud)
                .run_if(native_movie::fixed::gameplay_step),
        );
        interact::install(app);
    }
}

pub fn label(value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

pub fn card_border(accent: Color) -> BorderColor {
    BorderColor {
        left: accent,
        top: PANEL_BORDER,
        right: PANEL_BORDER,
        bottom: PANEL_BORDER,
    }
}

pub fn card_shadow() -> BoxShadow {
    BoxShadow::new(PANEL_SHADOW, px(0), px(8), px(0), px(18))
}

pub fn setup_hud(
    mut commands: Commands,
    expedition: Res<Expedition>,
    visibility: Res<HudVisibility>,
    tour_hud: Option<Res<TourHudOverride>>,
    existing: Query<(), With<HudPanel>>,
) {
    if !existing.is_empty() {
        return;
    }
    let is_tour = tour_hud.as_ref().is_some_and(|t| t.active);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(16),
                width: px(344),
                padding: UiRect {
                    left: px(14),
                    right: px(14),
                    top: px(11),
                    bottom: px(11),
                },
                border: UiRect {
                    left: px(3),
                    right: px(1),
                    top: px(1),
                    bottom: px(1),
                },
                border_radius: BorderRadius::all(px(10)),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            BackgroundColor(PANEL),
            card_border(ACCENT),
            card_shadow(),
            HudPanel,
            visibility.0,
        ))
        .with_children(|panel| {
            panel.spawn((
                label(
                    if is_tour {
                        "REGIONAL ROAD SURVEY"
                    } else {
                        "FIELD EXPEDITION"
                    },
                    12.0,
                    ACCENT,
                ),
                gameplay::LocationHeading,
            ));
            panel.spawn((label("", 18.5, INK), HudField::Objective));
            panel.spawn((label("", 11.5, MUTED), HudField::Details));
        });
    let studio_walk = expedition.studio_camera_offset.is_some();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: px(14),
                justify_content: if studio_walk {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::Center
                },
                padding: UiRect::horizontal(px(22)),
                ..default()
            },
            HudPanel,
            visibility.0,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect {
                        left: px(16),
                        right: px(16),
                        top: px(8),
                        bottom: px(8),
                    },
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(10)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    ..default()
                },
                BackgroundColor(PANEL),
                BorderColor::all(PANEL_BORDER),
                card_shadow(),
            ))
            .with_children(|panel| {
                panel.spawn((label("", 13.5, INK), HudField::Status));
                if !is_tour && !studio_walk {
                    let controls = if expedition.world.generation_version()
                        >= worldgen::regional::MEDICAL_STRETCHER_REGION_GENERATOR_VERSION
                    {
                        "[WASD] Move   [E] Use   [I] Bag   [K] Talk   [J] Rest   [G] Stretcher   [X] Speed   [Q] Turn   [Wheel] Zoom   [F5/F9] Save/Load   [F8] HUD"
                    } else if expedition.world.generation_version()
                        >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION
                    {
                        "[WASD] Move   [E] Use   [I] Bag   [K] Talk   [J] Rest   [P] Plant   [X] Speed   [Wheel] Zoom   [F5/F9] Save/Load   [F8] HUD"
                    } else if expedition.world.atlas().is_some() {
                        "[WASD] Move   [E] Use   [I] Bag   [J] Rest   [M] Overview   [X] Speed   [Wheel] Zoom   [F5/F9] Save/Load   [F8] HUD"
                    } else {
                        "[WASD] Move   [E] Use   [I] Bag   [M] Overview   [Wheel] Zoom   [F5/F9] Save/Load   [F8] HUD"
                    };
                    panel.spawn((label(controls, 11.0, MUTED), HudField::Controls(controls)));
                }
            });
        });
}

pub fn toggle_hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut setting: ResMut<HudVisibility>,
    mut panels: Query<&mut Visibility, With<HudPanel>>,
) {
    if keys.just_pressed(KeyCode::F8) {
        setting.0 = if setting.0 == Visibility::Hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for mut panel in &mut panels {
            *panel = setting.0;
        }
    }
}

type CachedSchool = ((u64, u32, worldgen::Point), &'static str);

#[derive(Default)]
pub struct StatusDecay {
    last: String,
    age_secs: f32,
}

fn is_transient_status(text: &str) -> bool {
    matches!(
        text,
        "Door opened."
            | "Door closed."
            | "Saved expedition restored."
            | "Expedition saved."
            | "Curtain opened."
            | "Curtain drawn."
    )
}

pub fn update_hud(
    expedition: Res<Expedition>,
    time: Res<Time>,
    kit: Res<ActiveKit>,
    tour_hud: Option<Res<TourHudOverride>>,
    mut last_design: Local<Option<CachedSchool>>,
    mut status_decay: Local<StatusDecay>,
    mut fields: Query<(&HudField, &mut Text)>,
) {
    if status_decay.last != expedition.status {
        status_decay.last.clone_from(&expedition.status);
        status_decay.age_secs = 0.0;
    } else {
        status_decay.age_secs += time.delta_secs();
    }
    let stale_indoor_banner = expedition.world.active_building_plan().is_none()
        && expedition.status.starts_with("Explore the building");
    let live_status = if stale_indoor_banner
        || (is_transient_status(&expedition.status) && status_decay.age_secs > 4.5)
    {
        if expedition.world.active_building_plan().is_some() {
            "Explore the building, inspect fixtures with I, or talk to nearby residents."
        } else {
            "Right-click to walk a route, scroll to zoom, or press X to cycle time speed."
        }
    } else {
        expedition.status.as_str()
    };
    let player = expedition.world.player();
    let objective = target(&expedition.world);
    let distance = manhattan(player, objective);
    let browsing = regional_exploration(&expedition, distance);
    let farm = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => region
            .livestock_farm_at(player)
            .and_then(|(site, _)| expedition.world.livestock_farm_stock(site.id)),
        _ => None,
    };
    let mill = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => region
            .feed_mill_at(player)
            .and_then(|(site, _)| expedition.world.feed_mill_stock(site.id)),
        _ => None,
    };
    let materials = construction::yard(&expedition.world).and_then(|yard| {
        expedition
            .world
            .construction_status(yard.id)
            .map(|stock| (yard.kind, stock))
    });
    let cartons = preserves_market::display(&expedition.world)
        .or_else(|| corrugated::display(&expedition.world));
    let seedworks = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => {
            region.oilseed_at(player).and_then(|(site, _)| {
                expedition
                    .world
                    .oilseed_status(site.id)
                    .map(|stock| (site.tier, stock))
            })
        }
        _ => None,
    };
    let design = expedition
        .world
        .active_building_plan()
        .filter(|_| expedition.ordinary_play)
        .map(|building| {
            let address = (
                expedition.world.seed(),
                expedition.world.generation_version(),
                building.id,
            );
            if let Some((previous, label)) = *last_design
                && address == previous
            {
                return label;
            }
            let label = assembly_view::design_school(&expedition.world, building.id).label();
            *last_design = Some((address, label));
            label
        });
    let direction = match (objective.x.cmp(&player.x), objective.y.cmp(&player.y)) {
        (std::cmp::Ordering::Equal, std::cmp::Ordering::Equal) => "HERE".into(),
        (dx, dy) => format!(
            "{}{}",
            if dy.is_lt() {
                "N"
            } else if dy.is_gt() {
                "S"
            } else {
                ""
            },
            if dx.is_lt() {
                "W"
            } else if dx.is_gt() {
                "E"
            } else {
                ""
            }
        ),
    };
    let tour_objective = tour_hud.as_ref().and_then(|t| t.objective.as_deref());
    let tour_details = tour_hud.as_ref().and_then(|t| t.details.as_deref());
    let _ = ground(player);
    for (field, mut text) in &mut fields {
        let value = match field {
            HudField::Objective if let Some(title) = tour_objective => title.to_owned(),
            HudField::Objective if let Some(kind) = expedition.world.vehicle_cutaway_target() => {
                match kind {
                    sandbox_world::VehicleCutawayKind::Bus => "Prairie Loop shuttle",
                    sandbox_world::VehicleCutawayKind::SurfaceRail => "Surface railcar",
                    sandbox_world::VehicleCutawayKind::Subway => "Subway shuttle",
                    sandbox_world::VehicleCutawayKind::Airplane => "Commercial airliner",
                    sandbox_world::VehicleCutawayKind::Car => "Passenger sedan",
                    sandbox_world::VehicleCutawayKind::Rv => "Camper motorhome",
                    sandbox_world::VehicleCutawayKind::Ferry => "Harbor ferry",
                }
                .into()
            }
            HudField::Objective if let Some(title) = airport::title(&expedition.world) => {
                title.into()
            }
            HudField::Objective if let Some(branch) = postal::active_branch(&expedition.world) => {
                match branch.tier {
                    worldgen::regional::PostalTier::Local => "Prairie Post / Local branch",
                    worldgen::regional::PostalTier::District => "Prairie Post / District branch",
                }
                .into()
            }
            HudField::Objective if laundry::active_plan(&expedition.world).is_some() => {
                format!(
                    "Hotel laundry / Floor {}",
                    expedition.world.player_level() + 1
                )
            }
            HudField::Objective if expedition.world.riding_train().is_some() => {
                "Subway shuttle".into()
            }
            HudField::Objective if expedition.world.active_subway_station().is_some() => {
                subway::level_name(expedition.world.player_level()).into()
            }
            HudField::Objective if expedition.world.player_level() == -1 => "Explore cellar".into(),
            HudField::Objective if expedition.world.player_level() > 0 => {
                format!("Explore floor {}", expedition.world.player_level() + 1)
            }
            HudField::Objective if let Some(label) = expedition.survey_label => label.into(),
            HudField::Objective if let Some((title, _)) = &cartons => title.clone(),
            HudField::Objective if farm.is_some() => "Livestock barn".into(),
            HudField::Objective if mill.is_some() => "Feed mill".into(),
            HudField::Objective if let Some((kind, _)) = materials => match kind {
                worldgen::regional::ConstructionKind::Reclamation => {
                    "Prairie Reclamation / Aggregate yard".into()
                }
                worldgen::regional::ConstructionKind::Precast => {
                    "Prairie Precast / Casting works".into()
                }
            },
            HudField::Objective if let Some((tier, _)) = seedworks => match tier {
                worldgen::regional::OilseedTier::Compact => {
                    "Prairie Oilseed Works / Compact press".into()
                }
                worldgen::regional::OilseedTier::Expanded => {
                    "Prairie Oilseed Works / Expanded press".into()
                }
            },
            HudField::Objective
                if browsing || (expedition.ordinary_play && expedition.world.atlas().is_some()) =>
            {
                "Explore the region".into()
            }
            HudField::Objective if expedition.world.relay_active() => "Relay online".into(),
            HudField::Objective if expedition.world.supplies() > 0 => {
                format!("Restore relay  /  {distance} {direction}")
            }
            HudField::Objective if expedition.world.door_open(expedition.world.first_outpost()) => {
                format!("Search cache  /  {distance} {direction}")
            }
            HudField::Objective => format!("Reach the outpost  /  {distance} {direction}"),
            HudField::Details if let Some(details) = tour_details => details.to_owned(),
            HudField::Details if let Some(details) = airport::details(&expedition.world) => details,
            HudField::Details if let Some((_, details)) = &cartons => details.clone(),
            HudField::Details if let Some(y) = subway::elevation(&expedition.world) => {
                format!(
                    "{:+.1} m relative to street   /   Seed {}",
                    y - assembly_view::FLOOR,
                    expedition.world.seed()
                )
            }
            HudField::Details if let Some(stock) = farm => format!(
                "Feed storage {}   Pen portions served {}\n{}",
                stock.storage,
                stock.consumed,
                if stock.returning {
                    "Feed truck leaving"
                } else if stock.delivery.is_some() {
                    "Feed delivery due"
                } else {
                    "No delivery in transit"
                }
            ),
            HudField::Details if let Some((kind, stock)) = materials => match kind {
                worldgen::regional::ConstructionKind::Reclamation => format!(
                    "Rubble {}   Graded {}   Fines {}\n{}",
                    stock.rubble,
                    stock.graded_aggregate,
                    stock.fines,
                    if stock.shipment.is_some() {
                        "Aggregate in transit"
                    } else {
                        "Aggregate yard"
                    },
                ),
                worldgen::regional::ConstructionKind::Precast => format!(
                    "Aggregate {}   Binder/water {}   Kerbs {}\n{} received",
                    stock.aggregate, stock.allotments, stock.kerbs, stock.aggregate_received,
                ),
            },
            HudField::Details if let Some((_, stock)) = seedworks => format!(
                "Soybeans {}   Meal {}   Crude oil {}\nMeal dispatched {}",
                stock.raw, stock.meal, stock.oil, stock.meal_dispatched
            ),
            HudField::Details if let Some(stock) = mill => format!(
                "Corn {}   Soybean meal {}   Finished feed {}\n{}",
                stock.corn,
                stock.meal,
                stock.finished,
                if stock.batch.is_some() {
                    "Batch processing"
                } else if stock.delivery.is_some() {
                    "Truck delivering ingredients"
                } else {
                    "Mill idle"
                },
            ),
            HudField::Details if let Some(school) = design => format!(
                "{school}  /  {}\nSeed {}  /  Tile {}, {}",
                kit.0.name(),
                expedition.world.seed(),
                player.x,
                player.y
            ),
            HudField::Details if browsing || expedition.survey_label.is_some() => format!(
                "{}   /   Seed {}\nTile {}, {}   /   {} chunks",
                kit.0.name(),
                expedition.world.seed(),
                player.x,
                player.y,
                expedition.views.len()
            ),
            HudField::Details => format!(
                "{}   /   Seed {}\nTile {}, {}\nBattery {}   /   {} chunks",
                kit.0.name(),
                expedition.world.seed(),
                player.x,
                player.y,
                expedition.world.supplies(),
                expedition.views.len()
            ),
            HudField::Status
                if let Some(lift) = expedition
                    .world
                    .hospital_lift_rider()
                    .and_then(|hospital| expedition.world.hospital_lift_status(hospital)) =>
            {
                match lift.destination {
                    Some(floor) => format!("Service lift travelling to level {floor}."),
                    None => format!(
                        "Lift at level {}   /   Number keys select a floor   /   E exits",
                        lift.floor
                    ),
                }
            }
            HudField::Status if let Some(kind) = expedition.world.vehicle_cutaway_target() => {
                match kind {
                    sandbox_world::VehicleCutawayKind::Bus => {
                        "Aboard Prairie Loop shuttle  /  Cutaway interior view"
                    }
                    sandbox_world::VehicleCutawayKind::SurfaceRail => {
                        "Aboard surface railcar  /  Cutaway interior view"
                    }
                    sandbox_world::VehicleCutawayKind::Subway => {
                        "Aboard Prairie Loop subway  /  Station & cabin cutaway"
                    }
                    sandbox_world::VehicleCutawayKind::Airplane => {
                        "Aboard commercial airliner  /  Cutaway interior view"
                    }
                    sandbox_world::VehicleCutawayKind::Car => {
                        "Inside passenger sedan  /  Cabin cutaway view"
                    }
                    sandbox_world::VehicleCutawayKind::Rv => {
                        "Inside camper motorhome  /  Living & cab cutaway view"
                    }
                    sandbox_world::VehicleCutawayKind::Ferry => {
                        "Aboard harbor ferry  /  Deck & cabin cutaway view"
                    }
                }
                .into()
            }
            HudField::Status if let Some(hint) = airport_link::hint(&expedition.world) => hint,
            HudField::Status
                if let Some(hint) = airport_passenger_hall::hint(&expedition.world) =>
            {
                hint
            }
            HudField::Status if let Some(hint) = airport::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = airport_coach::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = rail::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = subway_transfer::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = subway::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = transit::hint(&expedition.world) => hint,
            HudField::Status if expedition.world.riding_hotel_escalator() => {
                "Escalator to transfer concourse".into()
            }
            HudField::Status if expedition.world.nearby_hotel_escalator().is_some() => {
                "E boards escalator to transfer concourse".into()
            }
            HudField::Status if expedition.plant_motion.is_some() => expedition.status.clone(),
            HudField::Status if let Some(p) = expedition.world.carried_plant() => format!(
                "Carrying {}   /   P place nearby   /   Shift + right click select square",
                houseplants::name(p.plant.species)
            ),
            HudField::Status if let Some(hint) = home_activity::hint(&expedition.world) => {
                format!("{}   /   {hint}", expedition.status)
            }
            HudField::Status if let Some(hint) = pottery::hint(&expedition.world) => hint.into(),
            HudField::Status if let Some(hint) = postal::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = oilseed::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = construction::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = preserves_market::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = corrugated::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = laundry::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = library_print::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = bank_service::hint(&expedition.world) => {
                hint.into()
            }
            HudField::Status if let Some(hint) = hotel_reception::hint(&expedition.world) => {
                format!("{}   /   {hint}", expedition.status)
            }
            HudField::Status if let Some(at) = expedition.world.television_in_reach() => {
                television::hint(expedition.world.television_state(at))
            }
            HudField::Status if let Some(bay) = expedition.world.curtain_in_reach() => {
                let action = if expedition.world.curtain_closed(bay.wall) {
                    "open"
                } else {
                    "draw"
                };
                if expedition.world.player_level() > 0 {
                    let view = if expedition.world.can_see_through_upper_window(bay) {
                        "View outside"
                    } else {
                        "View obscured"
                    };
                    format!(
                        "{view}   /   B to {action} nearest curtain   Alt + right click a window square"
                    )
                } else {
                    format!("{}   /   B to {action} curtains", expedition.status)
                }
            }
            HudField::Status
                if expedition.in_furnished_dwelling() || expedition.in_hospital_reception() =>
            {
                format!("{live_status}   |   [Q] Turn room view")
            }
            HudField::Status => live_status.to_owned(),
            HudField::Controls(_) if expedition.world.riding_train().is_some() => {
                "E alight at the platform   Wheel zoom   F5 save   F8 HUD   F9 load".into()
            }
            HudField::Controls(_) if expedition.world.flying() => {
                "E disembark on arrival   F5 save   F8 HUD   F9 load".into()
            }
            HudField::Controls(_) if airport::active(&expedition.world).is_some() => {
                "WASD move   E interact   Right click route   Wheel zoom   F5 save   F9 load".into()
            }
            HudField::Controls(default) => (*default).into(),
        };
        if **text != value {
            **text = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f8_changes_both_hud_panels_from_the_clean_recording_state() {
        let mut app = App::new();
        app.insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(HudVisibility(Visibility::Inherited))
            .add_systems(Update, toggle_hud);
        let top = app
            .world_mut()
            .spawn((HudPanel, Visibility::Inherited))
            .id();
        let bottom = app
            .world_mut()
            .spawn((HudPanel, Visibility::Inherited))
            .id();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F8);
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(top)
                .expect("top hud panel visibility"),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world()
                .get::<Visibility>(bottom)
                .expect("bottom hud panel visibility"),
            Visibility::Hidden
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::F8);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F8);
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(top)
                .expect("top hud panel visibility"),
            Visibility::Inherited
        );
        assert_eq!(
            *app.world()
                .get::<Visibility>(bottom)
                .expect("bottom hud panel visibility"),
            Visibility::Inherited
        );
    }
}
