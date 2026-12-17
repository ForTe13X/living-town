//! HUD panels, visibility toggle (`F2`), and live status readout.
#![warn(clippy::unwrap_used)]

pub(crate) mod guide;
#[path = "hud/interact.rs"]
pub mod interact;
pub(crate) mod print;

use bevy::prelude::*;

use crate::{
    ActiveKit, Expedition, PANEL_BORDER, PANEL_SHADOW, SimSet, airport, airport_coach,
    airport_link, airport_passenger_hall, assembly_view, bank_service, construction, corrugated,
    gameplay, ground, home_activity, hotel_reception, houseplants, laundry, library_print,
    manhattan, native_movie, oilseed, postal, pottery, preserves_market, rail,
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
        app.init_resource::<print::Print>()
            .insert_resource(HudVisibility(if self.hidden {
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
            )
            .add_systems(
                Update,
                (guide::update, crate::shop_encounter::sync_caption)
                    .chain()
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(update_hud)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(native_movie::fixed::gameplay_step),
            );
        app.add_systems(
            PostUpdate,
            fit_hud
                .after(bevy::camera::CameraUpdateSystems)
                .before(bevy::ui::UiSystems::Prepare)
                .run_if(resource_exists::<UiScale>),
        );
        app.add_systems(Startup, crate::shop_encounter::caption);
        interact::install(app);
        crate::shop_menu::install(app);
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
        top: Color::srgba(0.84, 0.92, 0.98, 0.28),
        right: PANEL_BORDER,
        bottom: PANEL_BORDER,
    }
}

pub fn card_shadow() -> BoxShadow {
    BoxShadow::new(PANEL_SHADOW, px(0), px(10), px(0), px(22))
}

pub(crate) fn setup_hud(
    mut commands: Commands,
    expedition: Res<Expedition>,
    visibility: Res<HudVisibility>,
    tour_hud: Option<Res<TourHudOverride>>,
    ink: Res<print::Print>,
    // The bag is a HudPanel too and already exists after asynchronous loading.
    existing: Query<(), With<gameplay::LocationHeading>>,
) {
    if !existing.is_empty() {
        return;
    }
    let is_tour = tour_hud.as_ref().is_some_and(|t| t.active);
    // A shallow fade keeps the middle clear on bright interiors and night streets.
    commands.spawn((
        HudPanel,
        visibility.0,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            height: px(136),
            ..default()
        },
        print::shade(true),
        GlobalZIndex(-3),
    ));
    commands
        .spawn((
            HudPanel,
            visibility.0,
            Node {
                position_type: PositionType::Absolute,
                left: px(24),
                top: px(18),
                max_width: percent(54),
                column_gap: px(13),
                align_items: AlignItems::FlexStart,
                ..default()
            },
        ))
        .with_children(|bar| {
            bar.spawn(ink.mark(print::Mark::Place, 42., print::SUN));
            bar.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                ..default()
            })
            .with_children(|panel| {
                panel.spawn((
                    ink.title(
                        if is_tour {
                            "Regional road survey"
                        } else {
                            "Living world"
                        },
                        21.,
                        print::IVORY,
                    ),
                    print::shadow(),
                    gameplay::LocationHeading,
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: px(9),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|meta| {
                        meta.spawn((
                            ink.label("", 13., print::SUN),
                            print::shadow(),
                            gameplay::RoomHeading,
                        ));
                        meta.spawn((
                            ink.label("", 13., print::HAZE),
                            print::shadow(),
                            HudField::Objective,
                        ));
                    });
                panel.spawn((
                    ink.label("", 11.5, print::HAZE),
                    print::shadow(),
                    HudField::Details,
                ));
            });
        });
    let studio_walk = expedition.studio_camera_offset.is_some();
    commands.spawn((
        HudPanel,visibility.0,GlobalZIndex(-2),
        Node{
            position_type:PositionType::Absolute,left:px(0),right:px(0),bottom:px(0),
            min_height:px(112),flex_direction:FlexDirection::Column,justify_content:JustifyContent::FlexEnd,
            align_items:if studio_walk{AlignItems::FlexEnd}else{AlignItems::Center},
            padding:UiRect{left:px(26),right:px(26),bottom:px(18),top:px(28)},row_gap:px(10),
            ..default()
        },print::shade(false)
    )).with_children(|panel|{
        panel.spawn((ink.label("",15.,print::IVORY), print::shadow(),TextLayout::justify(Justify::Center),HudField::Status));
        if !is_tour&&!studio_walk{
            let controls = if expedition.world.atlas().is_some() {
                "WASD  Move     E  Use     I  Bag     K  Talk     J  Rest     M  Map     V  View     F5 / F9  Save & load"
            }else{
                "WASD  Move     E  Use     I  Bag     M  Overview     Wheel  Zoom     F5 / F9  Save & load"
            };
            panel.spawn((ink.label(controls,13.,print::HAZE),print::shadow(),TextLayout::justify(Justify::Center),HudField::Controls(controls)));
            guide::legend(panel,&ink,guide::Legend::Walk);
        }
    });
}

// Work in logical pixels so OS scaling, the camera and projected labels
// agree. Small resizes must not keep re-rasterizing every font in the UI.
fn reading_scale(size: Vec2) -> f32 {
    if !size.is_finite() || size.min_element() <= 0. {
        return 1.;
    }
    let fit = (size.x / 1248.).min(size.y / 702.);
    ((fit * 8.).round() / 8.).clamp(0.625, 3.)
}

pub(crate) fn fit_hud(
    exp: Option<Res<Expedition>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    cameras: Query<&Camera, (With<IsDefaultUiCamera>, With<Camera3d>)>,
    mut scale: ResMut<UiScale>,
    mut last: Local<Option<f32>>,
) {
    // A custom user scale takes precedence. Return the default scale when
    // leaving the venue or switching to a map with its own pointer mapping.
    if scale.0 != last.unwrap_or(1.) {
        *last = None;
        return;
    }
    let shop = exp.as_deref().is_some_and(crate::shop_encounter::in_shop)
        && !crate::region_map_ui::is_open(map.as_deref());
    let next = if shop {
        cameras
            .single()
            .ok()
            .and_then(Camera::logical_target_size)
            .map(reading_scale)
            .unwrap_or(1.)
    } else {
        1.
    };
    if scale.0 != next {
        scale.0 = next;
    }
    *last = Some(next);
}

#[test]
fn equal_framing_across_small_hd_and_uhd_displays() {
    for (w, h) in [
        (800., 450.),
        (1152., 648.),
        (1280., 720.),
        (1536., 864.),
        (1920., 1080.),
        (3840., 2160.),
    ] {
        let logical = Vec2::new(w, h) / reading_scale(Vec2::new(w, h));
        assert!((1170.0..=1320.).contains(&logical.x));
        assert!(logical.y > 650.);
    }
    assert_eq!(reading_scale(Vec2::new(2560., 1080.)), 1.5);
    assert_eq!(reading_scale(Vec2::new(0., 0.)), 1.);
    assert_eq!(reading_scale(Vec2::NAN), 1.);
}

pub fn toggle_hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut setting: ResMut<HudVisibility>,
    expedition: Option<Res<Expedition>>,
    mut panels: Query<(&mut Visibility, Has<interact::InteractHudPanel>), With<HudPanel>>,
) {
    if crate::shortcut(&keys) == Some(crate::Shortcut::Hud) {
        setting.0 = if setting.0 == Visibility::Hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let quiet = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::quiet_hud);
    let compact = expedition
        .as_deref()
        .is_some_and(|e| crate::shop_encounter::in_shop(e) && !e.visit.details);
    for (mut panel, detailed) in &mut panels {
        panel.set_if_neq(if quiet || (compact && detailed) {
            Visibility::Hidden
        } else {
            setting.0
        });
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
    mut fields: Query<(&HudField, &mut Text, &mut Node)>,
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
    let shop = crate::shop_encounter::in_shop(&expedition);
    for (field, mut text, mut node) in &mut fields {
        let hide = match field {
            HudField::Controls(_) => shop,
            HudField::Details => shop && !expedition.visit.details,
            HudField::Status if shop => {
                let v = &expedition.visit;
                // Don't echo a name already attached to the speaker. Events
                // are receipts, not permanent titles on the floor view.
                v.has_feedback()
                    || (v.target().is_some() && live_status.starts_with("Selected "))
                    || status_decay.age_secs > 4.5
                    || live_status.is_empty()
            }
            _ => false,
        };
        let display = if hide { Display::None } else { Display::Flex };
        if node.display != display {
            node.display = display
        }
        if hide {
            continue;
        }
        let value = match field {
            HudField::Objective if shop && !expedition.visit.details => {
                design.unwrap_or_default().to_owned()
            }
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
                if let Some(school) = design {
                    format!("{school} Architecture")
                } else if expedition.world.active_building_plan().is_some() {
                    "Neighborhood Interior".into()
                } else {
                    format!("{} District", kit.0.name())
                }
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
            HudField::Details if design.is_some() => {
                format!("{}  /  Seed {}", kit.0.name(), expedition.world.seed())
            }
            HudField::Details
                if browsing
                    || expedition.survey_label.is_some()
                    || (expedition.ordinary_play && expedition.world.atlas().is_some()) =>
            {
                format!("{}  /  Seed {}", kit.0.name(), expedition.world.seed())
            }
            HudField::Details => format!(
                "{}  /  Seed {}  /  Supplies {}",
                kit.0.name(),
                expedition.world.seed(),
                expedition.world.supplies(),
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
                "E alight at the platform   Wheel zoom   F5 save   F2 HUD   F9 load".into()
            }
            HudField::Controls(_) if expedition.world.flying() => {
                "E disembark on arrival   F5 save   F2 HUD   F9 load".into()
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
    fn f2_async_setup_creates_a_single_heading_even_if_the_bag_loaded_first() {
        let mut app = App::new();
        app.init_resource::<HudVisibility>()
            .init_resource::<print::Print>()
            .insert_resource(Expedition::test_instance(sandbox_world::Sandbox::new(42)))
            .add_systems(Update, setup_hud);
        app.world_mut().spawn((HudPanel, Visibility::Hidden));
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query::<&gameplay::LocationHeading>()
                .iter(world)
                .count(),
            1
        );
        assert_eq!(
            world.query::<&gameplay::RoomHeading>().iter(world).count(),
            1
        );
    }
    #[test]
    fn f2_changes_both_hud_panels_from_the_clean_recording_state() {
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
            .press(KeyCode::F2);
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
            .release(KeyCode::F2);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F2);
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
