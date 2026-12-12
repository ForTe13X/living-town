use super::*;
#[path = "gameplay/harvest_view.rs"]
mod harvest_view;
#[path = "gameplay/wall_transfer.rs"]
mod wall_transfer;
use sandbox_world::{
    inhabitants::Resident,
    stock::{ItemKind, ItemStack, StockContainer},
};
pub(crate) use wall_transfer::WallTransfer;
use worldgen::storeys::StoreyPosition;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ObserveWorld;

#[derive(Resource, Default)]
pub(super) struct ObservedPerson(pub Option<u64>);

#[derive(Default)]
pub struct GameplayPlugin {
    pub open_inventory: bool,
}

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        harvest_view::install(app);
        super::household_desk::install(app);
        app.insert_resource(InventoryPanel {
            open: self.open_inventory,
            ..default()
        })
        .init_resource::<ObservedPerson>()
        .configure_sets(
            Update,
            ObserveWorld
                .in_set(crate::SimSet::SimClock)
                .after(controls)
                .before(update_panel)
                .run_if(native_movie::fixed::gameplay_step),
        )
        .add_systems(Startup, setup_panel)
        .add_systems(
            Update,
            crate::input
                .in_set(crate::SimSet::Input)
                .run_if(native_movie::fixed::gameplay_step),
        )
        .add_systems(
            Update,
            (
                assembly_view::surfaces::wind_on_water
                    .in_set(crate::SimSet::SimClock)
                    .after(update_location)
                    .run_if(native_movie::fixed::gameplay_step),
                (
                    crate::move_explorer,
                    advance_clock,
                    controls,
                    update_panel,
                    update_location,
                )
                    .chain()
                    .in_set(crate::SimSet::SimClock)
                    .run_if(native_movie::fixed::gameplay_step),
            ),
        );
    }
}

/// Use the fitted interior projection both in ordinary play and on recorded lodging visits.
#[cfg(feature = "demos")]
pub(crate) fn install_room_view(app: &mut App) {
    crate::assembly_view::install_room_view(app);
}

#[derive(Component)]
pub(super) struct LocationHeading;

type LocationReadout = (
    u64,
    u32,
    Point,
    i8,
    u64,
    Option<sandbox_world::VehicleCutawayKind>,
);

pub(crate) fn update_location(
    expedition: Res<Expedition>,
    mut previous: Local<Option<LocationReadout>>,
    mut headings: Query<&mut Text, With<LocationHeading>>,
) {
    let Ok(mut heading) = headings.single_mut() else {
        return;
    };
    use worldgen::{
        BuildingKind, OutpostKind, RoomKind,
        regional::{FactoryDepartment, FactorySector, ParkKind, ShopGoods, TractShopKind},
        storeys::FloorCellKind,
    };
    let world = &expedition.world;
    let point = world.player();
    let level = world.player_level();
    let vehicle = world.vehicle_cutaway_target();
    let position = (
        world.seed(),
        world.generation_version(),
        point,
        level,
        world.stock_revision(),
        vehicle,
    );
    if *previous == Some(position) {
        return;
    }
    *previous = Some(position);
    if let Some(kind) = vehicle {
        **heading = match kind {
            sandbox_world::VehicleCutawayKind::Bus => "ONBOARD TRANSIT  /  BUS",
            sandbox_world::VehicleCutawayKind::SurfaceRail => "ONBOARD TRANSIT  /  RAIL",
            sandbox_world::VehicleCutawayKind::Subway => "PRAIRIE LOOP SUBWAY",
            sandbox_world::VehicleCutawayKind::Airplane => "PRAIRIE AIR TERMINAL",
            sandbox_world::VehicleCutawayKind::Car => "ONBOARD VEHICLE  /  SEDAN",
            sandbox_world::VehicleCutawayKind::Rv => "ONBOARD VEHICLE  /  RV",
            sandbox_world::VehicleCutawayKind::Ferry => "ONBOARD TRANSIT  /  FERRY",
        }
        .into();
        return;
    }
    if world.active_subway_station().is_some() || world.riding_train().is_some() {
        **heading = "PRAIRIE LOOP SUBWAY".into();
        return;
    }
    if super::airport::title(world).is_some() {
        **heading = "PRAIRIE AIR TERMINAL".into();
        return;
    }
    let Some(building) = world.active_building_plan() else {
        **heading = if let Some(plot) = world.nearby_plots(point, 1).first() {
            format!(
                "{}  /  {} units on plot",
                plot.crop.label(),
                world.plot_remaining(*plot)
            )
        } else {
            match world.worldgen() {
                sandbox_world::WorldSource::Region(region) => {
                    match region.neighborhood_park_at(point).map(|p| p.kind) {
                        Some(ParkKind::VillageGreen) => "Village green",
                        Some(ParkKind::FormalGarden) => "Formal garden",
                        Some(ParkKind::NeighborhoodSquare) => "Neighborhood square",
                        None => "REGIONAL EXPLORATION",
                    }
                }
                sandbox_world::WorldSource::Expedition(_) => "FIELD EXPEDITION",
            }
            .into()
        };
        return;
    };
    let works = (building.kind == BuildingKind::Workshop)
        .then(|| world.industrial_site_at(building.id))
        .flatten()
        .filter(|s| s.factory.is_some());
    let site = match building.kind {
        BuildingKind::House => {
            if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(unit) = region.nts_micro_at_building(building.id)
            {
                unit.kind.title()
            } else {
                "House"
            }
        }
        BuildingKind::Apartment => "Apartments",
        BuildingKind::Civic => {
            if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(r2_kind) = region.building_r2_venue(building.id)
            {
                match r2_kind {
                    worldgen::config::R2VenueKind::Gym => "Fitness gym",
                    worldgen::config::R2VenueKind::SportsCourt => "Sports court",
                    worldgen::config::R2VenueKind::KaraokeLounge => "Karaoke lounge",
                    worldgen::config::R2VenueKind::Restaurant => "Neighborhood restaurant",
                    worldgen::config::R2VenueKind::PartyHall => "Event & party hall",
                }
            } else if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(civic_kind) = region.building_civic_archetype(building.id)
            {
                match civic_kind {
                    worldgen::config::CivicArchetypeKind::Supermarket => "Supermarket",
                    worldgen::config::CivicArchetypeKind::School => "Public school",
                    worldgen::config::CivicArchetypeKind::Church => "Neighborhood church",
                    worldgen::config::CivicArchetypeKind::GasStation => "Service station",
                    worldgen::config::CivicArchetypeKind::FireStation => "Fire station",
                    worldgen::config::CivicArchetypeKind::Cemetery => "Cemetery grounds",
                    worldgen::config::CivicArchetypeKind::Substation => "Power substation",
                }
            } else if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(tp) = region.third_place_at_building(building.id)
            {
                tp.kind.title()
            } else if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(mv) = region.modular_variant_at_building(building.id)
            {
                mv.variant.title.as_str()
            } else {
                match building.civic_venue() {
                    Some(worldgen::regional::CivicVenue::Bank) => "Neighborhood bank",
                    Some(worldgen::regional::CivicVenue::Cinema) => "Neighborhood cinema",
                    None => "Civic building",
                }
            }
        }
        BuildingKind::Workshop => match works.and_then(|s| s.factory) {
            Some(FactorySector::TextileMill) => "Textile mill",
            Some(FactorySector::WoodProducts) => "Wood-products plant",
            Some(FactorySector::FoodProcessing) => "Food-processing plant",
            Some(FactorySector::Metalworking) => "Machine shop",
            None => "Workshop",
        },
        BuildingKind::Hotel => {
            if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(mv) = region.modular_variant_at_building(building.id)
            {
                mv.variant.title.as_str()
            } else {
                "Hotel"
            }
        }
        BuildingKind::Hospital if building.is_outpatient_clinic() => "Outpatient clinic",
        BuildingKind::Hospital => "Community hospital",
        BuildingKind::Motel => "Motel",
        BuildingKind::Shop if world.pottery_workshop().is_some() || building.is_pottery_shop() => {
            "Pottery workshop"
        }
        BuildingKind::Shop if crate::library_print::active_room(world).is_some() => "Print & Copy",
        BuildingKind::Shop => {
            if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(tp) = region.third_place_at_building(building.id)
            {
                tp.kind.title()
            } else if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && let Some(mv) = region.modular_variant_at_building(building.id)
            {
                mv.variant.title.as_str()
            } else {
                match world.tract_shop_kind(building.id) {
                    Some(TractShopKind::Produce) => "Produce cooperative",
                    Some(TractShopKind::Stationery) => "Stationery and repair",
                    Some(TractShopKind::Hardware) => "Hardware and building supplies",
                    None => match world.shop_goods_at(building.id) {
                        ShopGoods::Books => "Bookshop",
                        ShopGoods::Groceries => "Grocery",
                        ShopGoods::Clothing => "Clothing shop",
                        ShopGoods::Hardware => "Hardware shop",
                    },
                }
            }
        }
        BuildingKind::Outpost(OutpostKind::FieldStation) => "Field station",
        BuildingKind::Outpost(OutpostKind::Storehouse) => "Storehouse",
    };
    let room = world
        .active_interior()
        .and_then(|plan| plan.floor(level))
        .and_then(|floor| floor.cell(point));
    let department = works
        .filter(|_| level == 0)
        .and_then(|s| s.department_at(point));
    let r2_venue_room = match world.worldgen() {
        sandbox_world::WorldSource::Region(region) => {
            region.building_r2_venue(building.id).map(|k| {
                if level > 0 {
                    "Upper mezzanine"
                } else {
                    match k {
                        worldgen::config::R2VenueKind::Restaurant => "Dining hall",
                        worldgen::config::R2VenueKind::Gym => "Workout floor",
                        worldgen::config::R2VenueKind::KaraokeLounge => "Main lounge",
                        worldgen::config::R2VenueKind::PartyHall => "Banquet hall",
                        worldgen::config::R2VenueKind::SportsCourt => "Main court",
                    }
                }
            })
        }
        _ => None,
    };
    let room = match (r2_venue_room, department, room) {
        (Some(label), _, _) => label,
        (_, _, Some(FloorCellKind::Room(RoomKind::Circulation)))
            if building.kind == BuildingKind::Motel && level == 1 =>
        {
            "Exterior gallery"
        }
        (_, Some(dept), _) => match dept {
            FactoryDepartment::Receiving => "Receiving",
            FactoryDepartment::Production => "Production",
            FactoryDepartment::Finishing => "Finishing",
            FactoryDepartment::Packing => "Packing",
            FactoryDepartment::FinishedGoods => "Finished goods",
            FactoryDepartment::Staff => "Staff room",
        },
        (_, _, Some(FloorCellKind::Room(kind))) => match kind {
            RoomKind::Circulation => "Hall",
            RoomKind::Storage => "Storeroom",
            RoomKind::Workshop => "Workroom",
            RoomKind::Rest => "Sleeping quarters",
            RoomKind::Living => "Living room",
            RoomKind::Kitchen => "Kitchen",
            RoomKind::Bath => "Bathroom",
            RoomKind::Retail => "Sales floor",
            RoomKind::Reading => "Reading room",
            RoomKind::Meeting => "Meeting room",
            RoomKind::Staff => "Staff room",
            RoomKind::Service => "Service room",
            RoomKind::Reception => "Reception",
            RoomKind::Examination => "Exam room",
            RoomKind::Nursing => "Nurses' station",
            RoomKind::Ward => "Patient room",
        },
        (_, _, Some(FloorCellKind::Door)) => "Doorway",
        _ => "Landing",
    };
    **heading = if level == 0 {
        format!("{site}  /  {room}")
    } else {
        format!("{site}  /  {room}  /  {level:+}")
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InventoryViewKey {
    at: StoreyPosition,
    seed: u64,
    generation_version: u32,
    view_restore_epoch: u64,
    stock_revision: u64,
    plant_revision: u64,
    inhabitant_tick: u64,
    observed: Option<u64>,
}

#[derive(Resource, Default)]
struct InventoryPanel {
    open: bool,
    fixture: Option<StoreyPosition>,
    shelf_row: usize,
    pocket_row: usize,
    last_view: Option<InventoryViewKey>,
}

const MAX_FRAME_DELTA: std::time::Duration = std::time::Duration::from_millis(250);

fn clamp_frame_delta(delta: std::time::Duration) -> std::time::Duration {
    delta.min(MAX_FRAME_DELTA)
}

pub(crate) fn advance_clock(
    time: Res<Time>,
    mut expedition: ResMut<Expedition>,
    observer: Option<Res<crate::site_observation::Observation>>,
) {
    if observer.is_none_or(|o| o.render_ready()) {
        let riding = expedition.world.riding_hotel_escalator();
        expedition
            .world
            .advance_scaled_time(clamp_frame_delta(time.delta()));
        if riding && !expedition.world.riding_hotel_escalator() {
            expedition.status = "Reached the transfer concourse.".into();
        }
        houseplants::finish_transfer(&mut expedition);
        wall_transfer::finish(&mut expedition);
    }
}

#[derive(Component)]
struct Ledger;
#[derive(Component)]
enum Field {
    Fixture,
    Shelf,
    Bag,
    Neighbor,
}

fn setup_panel(mut commands: Commands, state: Res<InventoryPanel>, hud: Res<HudVisibility>) {
    let divider = || {
        (
            Node {
                width: percent(100),
                height: px(1),
                margin: UiRect::vertical(px(2)),
                ..default()
            },
            BackgroundColor(crate::PANEL_DIVIDER),
        )
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(18),
                top: px(16),
                width: px(274),
                padding: UiRect {
                    left: px(15),
                    right: px(15),
                    top: px(11),
                    bottom: px(11),
                },
                border: UiRect {
                    left: px(3),
                    right: px(1),
                    top: px(1),
                    bottom: px(1),
                },
                border_radius: BorderRadius::all(px(12)),
                row_gap: px(5),
                flex_direction: FlexDirection::Column,
                display: if state.open {
                    Display::Flex
                } else {
                    Display::None
                },
                ..default()
            },
            BackgroundColor(PANEL),
            crate::hud::card_border(crate::ACCENT_COOL),
            crate::hud::card_shadow(),
            HudPanel,
            hud.0,
            Ledger,
        ))
        .with_children(|panel| {
            panel.spawn((label("", 15.0, crate::ACCENT_COOL), Field::Fixture));
            panel.spawn((label("", 13.0, INK), Field::Shelf));
            panel.spawn(divider());
            panel.spawn(label("CARRYING", 11.0, ACCENT));
            panel.spawn((label("", 13.0, INK), Field::Bag));
            panel.spawn(divider());
            panel.spawn(label("ON THIS FLOOR", 11.0, crate::ACCENT_WARM));
            panel.spawn((label("", 12.5, INK), Field::Neighbor));
            panel.spawn(divider());
            panel.spawn(label(
                "[Tab] Fixture  [T] Take  [R] Return\n[C] Eat  [G] Share  [I] Close",
                10.0,
                MUTED,
            ));
        });
}

fn observed_person(world: &Sandbox, selected: Option<u64>) -> Option<Resident> {
    world.inhabitants().into_iter().min_by_key(|r| {
        (
            Some(r.id) != selected,
            manhattan(world.player(), r.at.point),
            r.id,
        )
    })
}

fn selected_fixture(bins: &[StockContainer], at: Option<StoreyPosition>) -> usize {
    bins.iter().position(|s| Some(s.at) == at).unwrap_or(0)
}

fn cursor(row: &mut usize, len: usize, left: bool, right: bool) {
    if len == 0 {
        *row = 0;
    } else {
        *row = (*row).min(len - 1);
        if left {
            *row = (*row + len - 1) % len;
        }
        if right {
            *row = (*row + 1) % len;
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StockTransfer {
    Take,
    Return,
}

impl StockTransfer {
    pub(super) fn apply(
        self,
        expedition: &mut Expedition,
        fixture: &StockContainer,
        item: ItemKind,
    ) -> bool {
        if fixture.wall_mounted {
            return WallTransfer::start(expedition, self, fixture, item);
        }
        let transferred = match self {
            Self::Take => expedition.world.take_item(fixture.at, item),
            Self::Return => expedition.world.put_item(fixture.at, item),
        };
        if transferred && fixture.display_capacity.is_some() {
            expedition.shelf_reach = assembly_view::shelf_grip(&expedition.world, fixture, item)
                .map(|grip| explorer_figure::ShelfReach::new(&expedition.world, grip, fixture));
            sound(
                expedition,
                match self {
                    Self::Take => footfall_audio::Cue::ShelfToBag,
                    Self::Return => footfall_audio::Cue::ShelfHandling,
                },
            );
        }
        transferred
    }
}

fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<InventoryPanel>,
    mut expedition: ResMut<Expedition>,
) {
    if expedition.desk_draft.is_some()
        || expedition.world.riding_hotel_escalator()
        || expedition.world.riding_bus().is_some()
        || expedition.world.riding_train().is_some()
        || expedition.world.flying()
        || expedition.world.subway_lift_rider().is_some()
    {
        return;
    }
    if keys.just_pressed(KeyCode::KeyI) {
        state.open = !state.open;
        state.last_view = None;
    }
    if keys.any_just_pressed([KeyCode::KeyE, KeyCode::F9]) {
        state.last_view = None;
    }
    if !state.open {
        return;
    }
    if !keys.any_just_pressed([
        KeyCode::Tab,
        KeyCode::BracketLeft,
        KeyCode::BracketRight,
        KeyCode::Comma,
        KeyCode::Period,
        KeyCode::KeyT,
        KeyCode::KeyR,
        KeyCode::KeyC,
        KeyCode::KeyG,
    ]) {
        return;
    }
    state.last_view = None;
    let bins = expedition.world.stock_within_reach();
    let mut index = selected_fixture(&bins, state.fixture);
    if keys.just_pressed(KeyCode::Tab) && !bins.is_empty() {
        index = (index + 1) % bins.len();
        state.shelf_row = 0;
    }
    let shelf = bins.get(index);
    state.fixture = shelf.map(|s| s.at);
    let bag = expedition.world.inventory();
    let rows = shelf.map_or(&[][..], |s| s.stacks.as_slice());
    cursor(
        &mut state.shelf_row,
        rows.len(),
        keys.just_pressed(KeyCode::BracketLeft),
        keys.just_pressed(KeyCode::BracketRight),
    );
    cursor(
        &mut state.pocket_row,
        bag.len(),
        keys.just_pressed(KeyCode::Comma),
        keys.just_pressed(KeyCode::Period),
    );
    let selected = bag.get(state.pocket_row).map(|s| s.item);
    if keys.just_pressed(KeyCode::KeyT) {
        expedition.status = match shelf.zip(rows.get(state.shelf_row)) {
            Some((s, row)) if StockTransfer::Take.apply(&mut expedition, s, row.item) => {
                if s.wall_mounted {
                    format!("Reaching for {}.", row.item.label().to_lowercase())
                } else {
                    format!("Took one {}.", row.item.label().to_lowercase())
                }
            }
            _ => match expedition.world.harvest_nearby() {
                Some(item) => format!("Collected one {}.", item.label().to_lowercase()),
                None => "Move beside a stocked fixture or harvest plot.".into(),
            },
        };
    } else if keys.just_pressed(KeyCode::KeyR) {
        expedition.status = match shelf.zip(selected) {
            Some((s, item)) if StockTransfer::Return.apply(&mut expedition, s, item) => {
                if s.wall_mounted {
                    format!("Placing {} on the ledge.", item.label().to_lowercase())
                } else {
                    format!("Returned one {}.", item.label().to_lowercase())
                }
            }
            _ => "Stand beside a fixture that carries the selected item.".into(),
        };
    } else if keys.just_pressed(KeyCode::KeyC) {
        expedition.status = match selected {
            Some(item) if expedition.world.eat_item(item) => {
                format!("Ate one {}.", item.label().to_lowercase())
            }
            _ => "Select food in your bag to eat.".into(),
        };
    } else if keys.just_pressed(KeyCode::KeyG) {
        let accepted = selected.and_then(|item| {
            let world = &mut expedition.world;
            let mut people = world.inhabitants();
            people.sort_by_key(|r| (manhattan(world.player(), r.at.point), r.id));
            people
                .into_iter()
                .find(|r| world.offer_meal(r.id, item))
                .map(|r| (r, item))
        });
        expedition.status = match accepted {
            Some((person, item)) => format!(
                "Shared {} with {}.",
                item.label().to_lowercase(),
                person.name
            ),
            _ => "Stand next to a hungry neighbor with food selected.".into(),
        };
    }
}

fn stack_list(rows: &[ItemStack], selected: usize, empty: &str) -> String {
    if rows.is_empty() {
        return empty.into();
    }
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            format!(
                "{} {}   x{}",
                if i == selected { ">" } else { " " },
                row.item.label(),
                row.quantity
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn update_panel(
    observer: Res<ObservedPerson>,
    mut state: ResMut<InventoryPanel>,
    expedition: Res<Expedition>,
    mut ledger: Query<&mut Node, With<Ledger>>,
    mut fields: Query<(&Field, &mut Text)>,
) {
    let Ok(mut node) = ledger.single_mut() else {
        return;
    };
    let world = &expedition.world;
    // Auto-hide the shelf/stock panel outdoors when away from shelves, plots & plants
    // so carrying a bought item outdoors does not leave an empty "Nearby stock" card open.
    let outdoors_relevant = world.active_building_plan().is_some()
        || world.carried_plant().is_some()
        || !world.stock_within_reach().is_empty()
        || !world.nearby_plots(world.player(), 1).is_empty();
    let display = if state.open
        && outdoors_relevant
        && world.active_subway_station().is_none()
        && world.riding_bus().is_none()
        && world.riding_train().is_none()
        && !world.flying()
    {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    if display == Display::None {
        return;
    }
    let world = &expedition.world;
    let observed = observer.0;
    let key = InventoryViewKey {
        at: StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        },
        seed: world.seed(),
        generation_version: world.generation_version(),
        view_restore_epoch: expedition.view_restore_epoch,
        stock_revision: world.stock_revision(),
        plant_revision: world.plant_revision(),
        inhabitant_tick: world.inhabitant_tick(),
        observed,
    };
    if state.last_view == Some(key) {
        return;
    }
    state.last_view = Some(key);
    let bins = world.stock_within_reach();
    let index = selected_fixture(&bins, state.fixture);
    let shelf = bins.get(index);
    if shelf.map(|s| s.at) != state.fixture {
        state.shelf_row = 0;
        state.fixture = shelf.map(|s| s.at);
    }
    let bag = expedition.world.inventory();
    let rows = shelf.map_or(&[][..], |s| s.stacks.as_slice());
    cursor(&mut state.shelf_row, rows.len(), false, false);
    cursor(&mut state.pocket_row, bag.len(), false, false);
    let resident = observed_person(world, observed);
    let plot = world
        .active_building_plan()
        .is_none()
        .then(|| world.nearby_plots(world.player(), 1).into_iter().next())
        .flatten();
    for (field, mut text) in &mut fields {
        let value = match field {
            Field::Fixture if let Some(plot) = plot => plot.crop.label().into(),
            Field::Shelf if let Some(plot) = plot => format!(
                "{} units available\nT  Collect one",
                world.plot_remaining(plot)
            ),
            Field::Fixture => shelf.map_or("Nearby stock".into(), |s| {
                let kind = split_camel_lower(&format!("{:?}", s.role));
                let room_lbl = split_camel_title(&format!("{:?}", s.room));
                let name = if let Some(capacity) = s.weight_capacity() {
                    format!(
                        "Wooden wall shelf  {:.2}/{capacity} weight",
                        s.contents_weight_hundredths() as f64 / 100.
                    )
                } else {
                    format!("{room_lbl} {kind}")
                };
                if bins.len() > 1 {
                    format!("{name}  {}/{}", index + 1, bins.len())
                } else {
                    name
                }
            }),
            Field::Shelf => stack_list(
                rows,
                state.shelf_row,
                if shelf.is_some() {
                    "Empty"
                } else {
                    "Walk beside a shelf or counter."
                },
            ),
            Field::Bag if let Some(plant) = world.carried_plant() => {
                let mut items = stack_list(&bag, state.pocket_row, "");
                if !items.is_empty() {
                    items.push('\n');
                }
                items.push_str(&format!(
                    "{}  x1  /  weight {}",
                    houseplants::name(plant.plant.species),
                    plant.inventory_weight()
                ));
                items
            }
            Field::Bag => stack_list(&bag, state.pocket_row, "Empty"),
            Field::Neighbor => resident.as_ref().map_or("Nobody in view".into(), |p| {
                let activity = p.watching.map_or_else(
                    || p.activity.label().to_owned(),
                    |station| format!("Watching {}", station.label()),
                );
                let carrying = p.carrying.map_or(String::new(), |item| {
                    format!(" / carrying {}", item.label())
                });
                let company = p.social.as_ref().map_or(String::new(), |m| {
                    format!(
                        "\n{} / {} / {} greetings",
                        m.name, m.relationship, m.greetings
                    )
                });
                format!(
                    "{}, {} / {}\n{}{} / hunger {}{}",
                    p.name, p.age_years, p.occupation, activity, carrying, p.hunger, company
                )
            }),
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
    fn frame_delta_is_clamped_to_250_ms() {
        assert_eq!(
            clamp_frame_delta(std::time::Duration::from_millis(16)),
            std::time::Duration::from_millis(16)
        );
        assert_eq!(
            clamp_frame_delta(std::time::Duration::from_secs(300)),
            std::time::Duration::from_millis(250)
        );
    }

    #[test]
    fn f9_invalidates_inventory_cache_while_panel_is_closed_and_view_key_tracks_restore_epoch() {
        let world = Sandbox::new(42);
        let mut exp = Expedition::test_instance(world);
        let key_before = InventoryViewKey {
            at: StoreyPosition {
                point: exp.world.player(),
                level: exp.world.player_level(),
            },
            seed: exp.world.seed(),
            generation_version: exp.world.generation_version(),
            view_restore_epoch: exp.view_restore_epoch,
            stock_revision: exp.world.stock_revision(),
            plant_revision: exp.world.plant_revision(),
            inhabitant_tick: exp.world.inhabitant_tick(),
            observed: None,
        };
        exp.view_restore_epoch = exp.view_restore_epoch.wrapping_add(1);
        let key_after = InventoryViewKey {
            view_restore_epoch: exp.view_restore_epoch,
            ..key_before
        };
        assert_ne!(key_before, key_after);

        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(InventoryPanel {
                open: false,
                last_view: Some(key_before),
                ..default()
            })
            .insert_resource(exp)
            .add_systems(Update, controls);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F9);
        app.update();
        assert!(app.world().resource::<InventoryPanel>().last_view.is_none());
    }
}

fn split_camel_lower(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        for lc in ch.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

fn split_camel_title(raw: &str) -> String {
    let lower = split_camel_lower(raw);
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => lower,
    }
}
