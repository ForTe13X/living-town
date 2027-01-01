use super::*;
#[path = "gameplay/harvest_view.rs"]
mod harvest_view;
mod ledger;
use crate::shop_menu::BagCommand;
pub(crate) use ledger::BagAccess;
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
        .init_resource::<crate::InputBuffer>()
        .init_resource::<crate::ExplorerLocomotion>()
        .init_resource::<crate::CameraTrauma>()
        .init_resource::<crate::IsoCameraFeelState>()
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
                crate::move_explorer,
                advance_clock,
                controls,
                crate::shop_menu::update,
                update_panel,
                update_location,
            )
                .chain()
                .in_set(crate::SimSet::SimClock)
                .run_if(native_movie::fixed::gameplay_step),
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
#[derive(Component)]
pub(super) struct RoomHeading;

type LocationReadout = (
    u64,
    u32,
    Point,
    i8,
    u64,
    Option<sandbox_world::VehicleCutawayKind>,
);

pub(crate) fn non_grid_role_label(role: worldgen::regional::NonGridBuildingRole) -> &'static str {
    use worldgen::regional::NonGridBuildingRole as R;
    match role {
        R::ResidentialHouse => "House",
        R::ApartmentBlock => "Apartment",
        R::GroceryShop => "Grocery",
        R::DinerCafe => "Bakery & Cafe",
        R::BarLounge => "Neighborhood Lounge",
        R::CinemaEntertainment => "Cinema & Lounge",
        R::WorkshopIndustrial => "Workshop",
        R::WarehouseDepot => "Warehouse",
        R::CivicHall => "Civic Hall",
        R::ClinicApothecary => "Clinic",
        R::HotelLodging => "Hotel",
    }
}

fn room_name(kind: worldgen::RoomKind) -> &'static str {
    use worldgen::RoomKind;
    match kind {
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
    }
}

pub(crate) fn non_grid_room_heading(world: &Sandbox, point: Point, level: i8) -> String {
    let floor_num = i32::from(level.max(0)) + 1;
    let label = world.active_non_grid_building().and_then(|b| {
        let fx = world.active_non_grid_fixtures()?;
        if point == fx.door {
            return Some("Doorway");
        }
        if point == fx.stair_tile && fx.storey_count > 1 {
            return Some("Stairs");
        }
        let floor = fx.floor(level)?;
        let room = floor.room_at(b.interior_point_mm(point))?;
        Some(room_name(room.kind))
    });
    match label {
        Some(zone) if level > 0 => format!("{zone} · Floor {floor_num}"),
        Some(zone) => zone.to_owned(),
        None => format!("Floor {floor_num}"),
    }
}
pub(crate) fn update_location(
    expedition: Res<Expedition>,
    mut previous: Local<Option<LocationReadout>>,
    mut headings: Query<&mut Text, With<LocationHeading>>,
    mut rooms: Query<&mut Text, (With<RoomHeading>, Without<LocationHeading>)>,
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
    if let Ok(mut room) = rooms.single_mut()
        && !room.0.is_empty()
    {
        room.0.clear()
    }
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
        if let Some(ng) = world.active_non_grid_building() {
            let site = non_grid_role_label(ng.role());
            let room = non_grid_room_heading(world, point, level);
            if let Ok(mut field) = rooms.single_mut() {
                field.0 = room;
                if heading.0 != site {
                    heading.0 = site.into();
                }
            } else {
                **heading = format!("{site}  /  {room}");
            }
            return;
        }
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
        (_, _, Some(FloorCellKind::Room(kind))) => room_name(kind),
        (_, _, Some(FloorCellKind::Door)) => "Doorway",
        _ => "Landing",
    };
    if let Ok(mut field) = rooms.single_mut() {
        field.0 = if level == 0 {
            room.to_owned()
        } else {
            format!("{room} · {level:+}")
        };
        if heading.0 != site {
            heading.0 = site.into()
        }
    } else {
        **heading = if level == 0 {
            format!("{site}  /  {room}")
        } else {
            format!("{site}  /  {room}  /  {level:+}")
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InventoryViewKey {
    at: StoreyPosition,
    seed: u64,
    generation_version: u32,
    view_restore_epoch: u64,
    protagonist_id: u32,
    stock_revision: u64,
    plant_revision: u64,
    inhabitant_tick: u64,
    observed: Option<u64>,
}

#[derive(Resource, Default)]
pub(crate) struct InventoryPanel {
    pub(crate) open: bool,
    fixture: Option<StoreyPosition>,
    shelf_row: usize,
    pocket_row: usize,
    pub(crate) last_view: Option<InventoryViewKey>,
    pub(super) access: BagAccess,
}

impl InventoryPanel {
    /// Invalidate cached `[I]` bag/shelf panel rows (used on `[P]` live protagonist switch).
    pub(crate) fn invalidate_view(&mut self) {
        self.last_view = None;
        self.shelf_row = 0;
        self.pocket_row = 0;
    }
}

const MAX_FRAME_DELTA: std::time::Duration = std::time::Duration::from_millis(250);

fn clamp_frame_delta(delta: std::time::Duration) -> std::time::Duration {
    delta.min(MAX_FRAME_DELTA)
}

// At the first contact the loaf moves off its tray. Start the second
// sample during the descent so its low impact lands at the bottom of
// the bag. The two crossings are more than a capped game frame apart.
fn pickup_sound(before: f32, after: f32, bag: bool) -> Option<footfall_audio::Cue> {
    use explorer_figure::ShelfReach;
    use footfall_audio::{Cue, STOW_DELAY};
    let crossed = |mark| before < mark && after >= mark;
    if crossed(ShelfReach::CONTACT) {
        return Some(Cue::ShelfHandling);
    }
    let fall = (ShelfReach::DROP / 4.905).sqrt();
    let pack = ShelfReach::RELEASE + (fall - STOW_DELAY) / ShelfReach::PICKUP_DURATION;
    (bag && crossed(pack)).then_some(Cue::ShelfToBag)
}

pub(crate) fn advance_clock(
    time: Res<Time>,
    mut expedition: ResMut<Expedition>,
    observer: Option<Res<crate::site_observation::Observation>>,
) {
    if observer.is_none_or(|o| o.render_ready()) {
        let exp = &mut *expedition;
        if let Some(r) = exp.shelf_reach.as_mut() {
            let start = r.presentation(&exp.world);
            if r.finish_pickup(&exp.world, time.delta_secs()) {
                exp.shelf_reach = None;
                exp.camera_snap = true;
            } else if r.released(&exp.world) {
                exp.shelf_reach = None;
            } else if let (Some((_, before)), Some((_, after))) =
                (start, r.presentation(&exp.world))
                && let Some(cue) = pickup_sound(
                    before,
                    after,
                    crate::character_cast::carries_shopping_bag(exp),
                )
            {
                sound(exp, cue);
            }
        }
        let playing = exp.bread.beat.is_some();
        if let Some(cue) = exp.bread.update(&exp.world, time.delta_secs()) {
            sound(exp, cue);
        }
        if playing && exp.bread.beat.is_none() && exp.is_archviz() {
            exp.camera_snap = true;
        }
        // The card has a resident's permission to stay. Its handoff runs
        // on the live shop clock. A standalone shortcut has no such hold.
        if exp.bread.busy() && !exp.visit.open() {
            return;
        }
        let riding = expedition.world.riding_hotel_escalator();
        let actor = expedition.world.active_protagonist_id();
        let earning = expedition.world.agent_work_session(actor).and_then(|job| {
            Some((
                job.wage_cents,
                expedition.world.agent_routine(actor)?.work_shifts_completed,
            ))
        });
        expedition
            .world
            .advance_scaled_time(clamp_frame_delta(time.delta()));
        if let Some((wage, prior)) = earning
            && expedition.world.agent_work_session(actor).is_none()
        {
            expedition.status = if expedition
                .world
                .agent_routine(actor)
                .is_some_and(|r| r.work_shifts_completed > prior)
            {
                format!("Shift complete. Earned ${}.{:02}.", wage / 100, wage % 100)
            } else {
                "Shift interrupted. Check the post before clocking in again.".into()
            };
        }
        if riding && !expedition.world.riding_hotel_escalator() {
            expedition.status = "Reached the transfer concourse.".into();
        }
        houseplants::finish_transfer(&mut expedition);
        wall_transfer::finish(&mut expedition);
    }
}

#[derive(Component)]
pub(crate) struct Ledger;
#[derive(Component)]
enum Field {
    Fixture,
    Shelf,
    Bag,
    Neighbor,
    Guide,
}

fn setup_panel(
    mut commands: Commands,
    state: Res<InventoryPanel>,
    hud: Res<HudVisibility>,
    ink: Res<crate::hud::print::Print>,
) {
    use crate::hud::print::{self, HAZE, IVORY, Mark, SEA, SUN};
    let divider = || {
        (
            Node {
                width: percent(100),
                height: px(1),
                margin: UiRect::vertical(px(5)),
                ..default()
            },
            BackgroundColor(print::RULE),
        )
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(24),
                top: px(102),
                width: px(302),
                max_width: percent(43),
                padding: UiRect::axes(px(18), px(15)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(10)),
                row_gap: px(5),
                flex_direction: FlexDirection::Column,
                display: if state.open {
                    Display::Flex
                } else {
                    Display::None
                },
                ..default()
            },
            print::panel(),
            BorderColor::all(print::RULE),
            crate::hud::card_shadow(),
            HudPanel,
            hud.0,
            Ledger,
            GlobalZIndex(4),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(9),
                    ..default()
                })
                .with_children(|top| {
                    top.spawn(ink.mark(Mark::Bag, 24., SUN));
                    top.spawn(ink.title("Your bag", 20., IVORY));
                });
            panel.spawn((ink.label("", 14., IVORY), Field::Bag));
            panel.spawn(divider());
            panel.spawn((ink.label("", 13., SUN), Field::Fixture));
            panel.spawn((ink.label("", 13., IVORY), Field::Shelf));
            panel.spawn(divider());
            panel.spawn(ink.label("NEARBY", 11., SEA));
            panel.spawn((ink.label("", 13.5, IVORY), Field::Neighbor));
            panel.spawn(divider());
            panel.spawn((ink.label("", 12., HAZE), Field::Guide));
            crate::hud::guide::legend(panel, &ink, crate::hud::guide::Legend::Bag);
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
    fn cue(self, expedition: &Expedition, item: ItemKind) -> footfall_audio::Cue {
        use footfall_audio::{Cue, ShelfObject};
        use sandbox_world::interaction_fx::InteractionVerb;
        let handling =
            crate::sku_interaction_fx::sku_fx_for_item(item, InteractionVerb::Pickup, false, false)
                .cue;
        let setting_down = matches!(self, Self::Return);
        // A carried bag has its own second impact. A direct shelf
        // exchange ends at the object, including in shared storage.
        let stow = handling == Cue::ShelfToBag
            && !setting_down
            && crate::character_cast::carries_shopping_bag(expedition);
        if !stow && let Some(object) = ShelfObject::for_item(item) {
            return Cue::Handle {
                object,
                setting_down,
            };
        }
        match handling {
            Cue::ShelfToBag if !stow => Cue::ShelfHandling,
            cue => cue,
        }
    }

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
            let cue = self.cue(expedition, item);
            expedition.shelf_reach = assembly_view::shelf_grip(&expedition.world, fixture, item)
                .map(|grip| {
                    explorer_figure::ShelfReach::display(
                        &expedition.world,
                        grip,
                        fixture,
                        cue,
                        None,
                    )
                });
            if expedition.shelf_reach.is_none() {
                sound(expedition, cue);
            }
        }
        transferred
    }
}

fn buy_loaf(
    expedition: &mut Expedition,
    fixture: Option<StoreyPosition>,
    shelves: &Query<(&assembly_view::inhabited::DisplayedLoaf, &Visibility)>,
) -> Result<String, &'static str> {
    if expedition.bread.busy() {
        return Err("Finish the handoff first.");
    }
    if expedition.wall_transfer.is_some()
        || expedition.shelf_reach.as_ref().is_some_and(|r| {
            r.pickup(&expedition.world).is_some() || r.before_contact(&expedition.world).is_some()
        })
    {
        return Err("Finish reaching for the shelf first.");
    }
    let (bin, cost) = expedition.world.buy_displayed_bread(fixture)?;
    expedition.bread.beat = None;
    let target = shelves
        .iter()
        .filter(|(_, visibility)| **visibility != Visibility::Hidden)
        .find_map(|(shelf, _)| shelf.pose(expedition, &bin))
        .or_else(|| {
            assembly_view::shelf_grip(&expedition.world, &bin, ItemKind::Bread).map(|p| {
                Transform::from_translation(p.point).with_rotation(Quat::from_rotation_y(
                    -std::f32::consts::FRAC_PI_2 * (f32::from(bin.facing) - 1.),
                ))
            })
        });
    // If no grip is visible, the world's receipt still gives immediate
    // feedback. A staged purchase owns the gesture and the sound.
    expedition.shelf_reach = target.map(|grip| {
        use explorer_figure::ShelfReach;
        if expedition.is_archviz() {
            ShelfReach::close_pickup(&expedition.world, grip, &bin)
        } else {
            ShelfReach::display(
                &expedition.world,
                grip.translation,
                &bin,
                StockTransfer::Take.cue(expedition, ItemKind::Bread),
                Some(ItemKind::Bread),
            )
        }
    });
    Ok(format!("Bought bread for ${:.2}", cost as f64 / 100.0))
}

/// The world resolves the transfer and its one purchase event. Here
/// the selected display supplies the target for the character's reach.
fn buy_retail_shelf_item(
    expedition: &mut Expedition,
    fixture: StoreyPosition,
    item: ItemKind,
) -> Result<String, String> {
    if expedition.bread.busy() {
        return Err("Finish the handoff first.".into());
    }
    if expedition.wall_transfer.is_some()
        || expedition.shelf_reach.as_ref().is_some_and(|r| {
            r.pickup(&expedition.world).is_some() || r.before_contact(&expedition.world).is_some()
        })
    {
        return Err("Finish reaching for the shelf first.".into());
    }
    // An outpost kiosk has no regional display containers. Bind its
    // order to the registered address within reach, just like a shelf.
    let world = &mut expedition.world;
    if matches!(world.worldgen(), sandbox_world::WorldSource::Expedition(_))
        && world.active_building_plan().is_none()
        && fixture.level == world.player_level()
        && fixture.level == 0
        && crate::manhattan(fixture.point, world.player()) <= 2
        && world.economy().grocery_sites.contains(&fixture.point)
    {
        let cost = world
            .purchase_retail_item_for_agent(fixture.point, world.protagonist_economy_id(), item, 1)
            .map_err(|e| format!("Unable to purchase {} ({e:?})", item.label()))?;
        return Ok(format!(
            "Bought {} for ${:.2}",
            item.label().to_lowercase(),
            cost as f64 / 100.0
        ));
    }
    let (bin, cost) = expedition
        .world
        .buy_displayed_item(Some(fixture), item)
        .map_err(str::to_owned)?;
    if bin.display_capacity.is_some() {
        expedition.shelf_reach =
            assembly_view::shelf_grip(&expedition.world, &bin, item).map(|grip| {
                explorer_figure::ShelfReach::display(
                    &expedition.world,
                    grip,
                    &bin,
                    StockTransfer::Take.cue(expedition, item),
                    Some(item),
                )
            });
    }
    Ok(format!(
        "Bought {} for ${:.2}",
        item.label().to_lowercase(),
        cost as f64 / 100.0
    ))
}

pub(super) fn counter_action(
    expedition: &mut Expedition,
    action: Shortcut,
    shelves: &Query<(&assembly_view::inhabited::DisplayedLoaf, &Visibility)>,
    cycle: bool,
) {
    if !expedition.ordinary_play
        || expedition.proc_interior.is_some()
        || expedition.desk_draft.is_some()
    {
        return;
    }
    // Repeated input cannot replace either the answer or its status.
    if expedition.bread.busy() {
        return;
    }
    let result = match action {
        Shortcut::BuyBread => buy_loaf(expedition, None, shelves),
        Shortcut::ShareBread => shop_encounter::address(expedition, cycle),
        Shortcut::Relief => expedition
            .world
            .reopen_nearby_delivery()
            .map(|()| "Reopened grocery route. Awaiting delivery.".to_owned()),
        _ => return,
    };
    expedition.status = result.unwrap_or_else(str::to_owned);
}

fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Option<Res<Time>>,
    hud: Option<Res<HudVisibility>>,
    visuals: Option<Res<LaunchVisuals>>,
    shelves: Query<(&assembly_view::inhabited::DisplayedLoaf, &Visibility)>,
    map: Option<Res<region_map_ui::RegionMapState>>,
    mut input_buffer: Option<ResMut<crate::InputBuffer>>,
    mut camera_trauma: Option<ResMut<crate::CameraTrauma>>,
    mut state: ResMut<InventoryPanel>,
    mut expedition: ResMut<Expedition>,
) {
    let queued = expedition.visit.bag.take();
    let now_secs = time.as_deref().map_or(0.0, Time::elapsed_secs_f64);
    let demo_active = visuals.is_some_and(|v| v.demo_active);
    let control_state = crate::ClientControlState::evaluate(
        &expedition,
        demo_active,
        region_map_ui::is_open(map.as_deref()),
    );
    if !control_state.allows_inventory_toggle()
        || keys.just_pressed(KeyCode::KeyM)
        || expedition.visit.consumed
    {
        return;
    }
    if keys.any_just_pressed([
        KeyCode::F5,
        KeyCode::F9,
        KeyCode::F10,
        KeyCode::F11,
        KeyCode::KeyU,
    ]) {
        state.last_view = None;
        return;
    }
    let direct_command = queued.or_else(|| ledger::keyboard(&keys));
    let shop = shop_encounter::in_shop(&expedition);
    let toggle = direct_command == Some(BagCommand::Toggle);
    if shop && hud.is_some_and(|v| v.0 == Visibility::Hidden) && !(state.open && toggle) {
        return;
    }
    if toggle {
        if shop && !state.open {
            if shop_encounter::performing(&expedition) {
                return;
            }
            // Capture the person under the prompt before cancelling the
            // conversation or allowing the rest of the shop to move.
            if expedition.bread.partner(&expedition.world).is_none()
                && let Some(id) = expedition.visit.target()
            {
                let at = StoreyPosition {
                    point: expedition.world.player(),
                    level: expedition.world.player_level(),
                };
                expedition.bread.select(at, id);
            }
            expedition.path.clear();
        }
        state.open = !state.open;
        state.last_view = None;
        state.access = default();
        return;
    }
    if keys.just_pressed(KeyCode::KeyE) {
        state.last_view = None;
    }
    if !state.open {
        return;
    }
    // The panel is invisible during the exchange or shelf reach. Buffer brief Take/Store
    // presses for 0.12 s so pressing right before a pickup finishes executes cleanly instead
    // of dropping, while never firing a stray second unit during the hidden animation.
    let transfer_locked =
        !control_state.allows_inventory_transfer() || (shop && expedition.wall_transfer.is_some());
    if transfer_locked {
        if let Some(buf) = input_buffer.as_deref_mut() {
            match direct_command {
                Some(BagCommand::Take) => buf.push(crate::BufferedAction::BagTake, now_secs),
                Some(BagCommand::Store) => buf.push(crate::BufferedAction::BagStore, now_secs),
                _ => {}
            }
        }
        return;
    }
    let command = direct_command.or_else(|| {
        let buf = input_buffer.as_deref_mut()?;
        if buf.consume(crate::BufferedAction::BagTake, now_secs) {
            Some(BagCommand::Take)
        } else if buf.consume(crate::BufferedAction::BagStore, now_secs) {
            Some(BagCommand::Store)
        } else {
            None
        }
    });
    let Some(command) = command else { return };
    let shift = matches!(command, BagCommand::Person(_));
    state.last_view = None;
    let bins = expedition.world.stock_within_reach();
    let mut index = selected_fixture(&bins, state.fixture);
    if command == BagCommand::Fixture && !bins.is_empty() {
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
        command == BagCommand::Stock(-1),
        command == BagCommand::Stock(1),
    );
    cursor(
        &mut state.pocket_row,
        bag.len(),
        command == BagCommand::Pocket(-1),
        command == BagCommand::Pocket(1),
    );
    let selected = bag.get(state.pocket_row).map(|s| s.item);
    if shop {
        if !state.access.matches(
            command,
            shelf,
            rows.get(state.shelf_row).map(|row| row.item),
            selected,
        ) {
            expedition.status = "Check the selected item and who is in reach.".into();
            return;
        }
        if selected.is_some_and(ItemKind::is_food) {
            if matches!(command, BagCommand::Offer | BagCommand::Person(_))
                && let Some(id) = state.access.recipient
            {
                let at = StoreyPosition {
                    point: expedition.world.player(),
                    level: expedition.world.player_level(),
                };
                expedition.bread.select(at, id);
            }
            if let BagCommand::Person(by) = command {
                expedition.status =
                    shop_encounter::cycle_person(&mut expedition, by).unwrap_or_else(str::to_owned);
                return;
            }
        }
    }
    if command == BagCommand::Take {
        let mut succeeded = false;
        expedition.status = match shelf.zip(rows.get(state.shelf_row)) {
            Some((s, row))
                if expedition.ordinary_play
                    && expedition.proc_interior.is_none()
                    && s.room == worldgen::RoomKind::Retail =>
            {
                let res = if row.item == ItemKind::Bread {
                    buy_loaf(&mut expedition, Some(s.at), &shelves).map_err(str::to_owned)
                } else {
                    buy_retail_shelf_item(&mut expedition, s.at, row.item)
                };
                match res {
                    Ok(msg) => {
                        succeeded = true;
                        msg
                    }
                    Err(msg) => msg,
                }
            }
            Some((s, row)) if StockTransfer::Take.apply(&mut expedition, s, row.item) => {
                succeeded = true;
                if s.wall_mounted {
                    format!("Reaching for {}.", row.item.label().to_lowercase())
                } else {
                    format!("Took one {}.", row.item.label().to_lowercase())
                }
            }
            _ => match expedition.world.harvest_nearby() {
                Some(item) => {
                    succeeded = true;
                    format!("Collected one {}.", item.label().to_lowercase())
                }
                None => "Move beside a stocked fixture or harvest plot.".into(),
            },
        };
        if succeeded && let Some(trauma) = camera_trauma.as_deref_mut() {
            trauma.add_interaction_recoil(Vec3::new(0.0, -0.015, 0.0), 0.12);
        }
    } else if command == BagCommand::Store {
        let mut succeeded = false;
        expedition.status = match shelf.zip(selected) {
            Some((s, item)) if StockTransfer::Return.apply(&mut expedition, s, item) => {
                succeeded = true;
                if s.wall_mounted {
                    format!("Placing {} on the ledge.", item.label().to_lowercase())
                } else {
                    format!("Returned one {}.", item.label().to_lowercase())
                }
            }
            _ => "Stand beside a fixture that carries the selected item.".into(),
        };
        if succeeded && let Some(trauma) = camera_trauma.as_deref_mut() {
            trauma.add_interaction_recoil(Vec3::new(0.0, 0.012, 0.0), 0.10);
        }
    } else if command == BagCommand::Eat {
        expedition.status = match selected {
            Some(item) if expedition.world.eat_item(item) => {
                let actor = expedition.world.active_protagonist_id();
                let tick = expedition.world.inhabitant_tick();
                let pos = StoreyPosition {
                    point: expedition.world.player(),
                    level: expedition.world.player_level(),
                };
                let verb = if matches!(
                    item,
                    ItemKind::Tea
                        | ItemKind::WaterMeasure
                        | ItemKind::OrangeJuice
                        | ItemKind::Milk
                        | ItemKind::BrewedCoffee
                        | ItemKind::CraftSoda
                ) {
                    sandbox_world::interaction_fx::InteractionVerb::ConsumeDrink
                } else {
                    sandbox_world::interaction_fx::InteractionVerb::ConsumeEat
                };
                expedition.world.push_interaction_fx(
                    sandbox_world::interaction_fx::SkuInteractionEvent {
                        tick,
                        actor,
                        target_actor: None,
                        pos,
                        verb,
                        item: Some(item),
                        hs_family: None,
                        settled_service: false,
                        cents_delta: 0,
                    },
                );
                format!("Ate one {}.", item.label().to_lowercase())
            }
            _ => "Select food in your bag to eat.".into(),
        };
    } else if command == BagCommand::Offer || (!shop && shift) {
        if selected == Some(ItemKind::Bread)
            && expedition.ordinary_play
            && expedition.proc_interior.is_none()
        {
            counter_action(&mut expedition, Shortcut::ShareBread, &shelves, shift);
            return;
        }
        if shop
            && let Some(id) = state.access.recipient
            && !crate::shop_menu::willing(&mut expedition, id)
        {
            if !expedition.visit.rebuffed() {
                expedition.status = "They moved away. Choose another neighbor.".into();
            }
            return;
        }
        let accepted = selected.and_then(|item| {
            let world = &mut expedition.world;
            let mut people = world.inhabitants();
            people.sort_by_key(|r| (manhattan(world.player(), r.at.point), r.id));
            people
                .into_iter()
                .filter(|r| !shop || state.access.recipient == Some(r.id))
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
    stack_list_with_prices(rows, selected, empty, None)
}

fn stack_list_with_prices(
    rows: &[ItemStack],
    selected: usize,
    empty: &str,
    retail_pricing: Option<(&Sandbox, Point)>,
) -> String {
    if rows.is_empty() {
        return empty.into();
    }
    // Keep both inventories and the recipient in view. Slide over
    // long shelves with the selection, without losing the row number.
    let start = selected.saturating_sub(1).min(rows.len().saturating_sub(3));
    rows.iter()
        .enumerate()
        .skip(start)
        .take(3)
        .map(|(i, row)| {
            let marker = if i == selected { "◆" } else { "  " };
            let count = if rows.len() > 3 && i == selected {
                format!("     {} / {}", i + 1, rows.len())
            } else {
                String::new()
            };
            if let Some((world, shop_id)) = retail_pricing {
                let cat = crate::sku_interaction_fx::item_category_badge(row.item);
                let cents = world.economy().prices.price_cents(shop_id, row.item);
                format!(
                    "{marker}  [{}] {}  × {}  ${:.2}{count}",
                    cat,
                    row.item.label(),
                    row.quantity,
                    cents as f64 / 100.0
                )
            } else {
                format!("{marker}  {}   × {}{count}", row.item.label(), row.quantity)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn update_panel(
    observer: Res<ObservedPerson>,
    mut state: ResMut<InventoryPanel>,
    expedition: Res<Expedition>,
    map: Option<Res<region_map_ui::RegionMapState>>,
    mut ledger: Query<&mut Node, With<Ledger>>,
    mut fields: Query<(&Field, &mut Text)>,
) {
    let Ok(mut node) = ledger.single_mut() else {
        return;
    };
    if !state.open {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    }
    let world = &expedition.world;
    // Auto-hide the shelf/stock panel outdoors when away from shelves, plots & plants
    // so carrying a bought item outdoors does not leave an empty "Nearby stock" card open.
    let outdoors_relevant = world.active_building_plan().is_some()
        || world.carried_plant().is_some()
        || !world.stock_within_reach().is_empty()
        || !world.nearby_plots(world.player(), 1).is_empty();
    let display = if !shop_encounter::performing(&expedition)
        && !region_map_ui::is_open(map.as_deref())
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
    let shop = shop_encounter::in_shop(&expedition);
    let partner = expedition
        .bread
        .partner(world)
        .or_else(|| expedition.visit.target());
    let observed = partner.or(observer.0);
    let key = InventoryViewKey {
        at: StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        },
        seed: world.seed(),
        generation_version: world.generation_version(),
        view_restore_epoch: expedition.view_restore_epoch,
        protagonist_id: world.active_protagonist_id().0,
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
    let selected = bag.get(state.pocket_row).map(|v| v.item);
    let choosing_food = expedition.ordinary_play
        && expedition.proc_interior.is_none()
        && (selected == Some(ItemKind::Bread) || shop && selected.is_some_and(ItemKind::is_food));
    let mut can_cycle = false;
    let resident = if choosing_food {
        let people = world.bread_neighbors();
        can_cycle = people.len() > 1
            || (partner.is_some() && people.first().is_some_and(|p| Some(p.id) != partner));
        people
            .into_iter()
            .find(|p| partner.is_none_or(|id| p.id == id))
    } else {
        observed_person(world, observer.0)
    };
    let take = rows
        .get(state.shelf_row)
        .filter(|r| r.quantity > 0)
        .map(|r| r.item);
    let buy = expedition.ordinary_play
        && expedition.proc_interior.is_none()
        && take.is_some()
        && shelf.is_some_and(|s| s.room == worldgen::RoomKind::Retail);
    state.access = BagAccess {
        fixtures: bins.len(),
        stock: rows.len(),
        stacks: bag.len(),
        shelf: shelf.map(|s| s.at),
        take,
        held: selected,
        buy,
        put: shop
            && shelf
                .zip(selected)
                .is_some_and(|(s, item)| world.can_put_item(s.at, item)),
        can_cycle,
        recipient: resident.as_ref().filter(|_| choosing_food).map(|p| p.id),
    };
    let plot = world
        .active_building_plan()
        .is_none()
        .then(|| world.nearby_plots(world.player(), 1).into_iter().next())
        .flatten();
    for (field, mut text) in &mut fields {
        let value = match field {
            Field::Guide if shop => String::new(),
            Field::Guide => {
                "Tab  Fixture    T  Take    R  Return\nC  Eat    G  Share    I  Close".into()
            }
            Field::Fixture if let Some(plot) = plot => plot.crop.label().into(),
            Field::Shelf if let Some(plot) = plot => format!(
                "{} units available\nT  Collect one",
                world.plot_remaining(plot)
            ),
            Field::Fixture => shelf.map_or("Shelf".into(), |s| {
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
            Field::Shelf => {
                let retail_pricing = shelf
                    .filter(|s| s.room == worldgen::RoomKind::Retail)
                    .and_then(|s| {
                        world
                            .active_building_plan()
                            .map(|b| (world, b.id))
                            .or(Some((world, s.at.point)))
                    });
                let mut items = stack_list_with_prices(
                    rows,
                    state.shelf_row,
                    if shelf.is_some() {
                        "Empty"
                    } else {
                        "Move closer to a shelf or counter."
                    },
                    retail_pricing,
                );
                if buy
                    && let Some(item) = take
                    && let Some(shop) = world.active_building_plan()
                {
                    let cents = world.economy().prices.price_cents(shop.id, item);
                    if item == ItemKind::Bread {
                        items.push_str(&format!("\nOne loaf    ${:.2}", cents as f64 / 100.0));
                    } else {
                        items.push_str(&format!(
                            "\nBuy {}    ${:.2}",
                            item.label().to_lowercase(),
                            cents as f64 / 100.0
                        ));
                    }
                }
                items
            }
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
            Field::Neighbor if choosing_food && let Some(person) = resident.as_ref() => {
                format!(
                    "Offer to {}\n{}    ·    Hunger {}",
                    person.name,
                    person.activity.label(),
                    person.hunger
                )
            }
            Field::Neighbor if choosing_food && resident.is_none() && partner.is_some() => {
                "Out of reach. Choose another person.".into()
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickup_sound_lands_on_the_load_and_fall_at_mixed_cadence() {
        use explorer_figure::ShelfReach as Reach;
        use footfall_audio::{Cue, STOW_DELAY};
        for hz in [4., 17., 24., 30., 60., 90., 120.] {
            let mut before = 0.;
            let mut heard = Vec::new();
            let mut loose = Vec::new();
            for frame in 1..=(hz * 1.6) as usize {
                let s = frame as f32 / hz;
                let after = s / Reach::PICKUP_DURATION;
                assert_eq!(pickup_sound(after, after, true), None);
                if let Some(cue) = pickup_sound(before, after, true) {
                    heard.push((cue, s));
                }
                if let Some(cue) = pickup_sound(before, after, false) {
                    loose.push(cue);
                }
                before = after;
            }
            assert_eq!(heard.len(), 2);
            assert_eq!(loose, [Cue::ShelfHandling]);
            let impact = Reach::RELEASE * Reach::PICKUP_DURATION + (Reach::DROP / 4.905).sqrt();
            let tolerance = 1. / hz + 0.00001;
            assert_eq!(heard[0].0, Cue::ShelfHandling);
            assert_eq!(heard[1].0, Cue::ShelfToBag);
            assert!(
                (0.0..=tolerance).contains(&(heard[0].1 - Reach::CONTACT * Reach::PICKUP_DURATION))
            );
            assert!((0.0..=tolerance).contains(&(heard[1].1 + STOW_DELAY - impact)));
        }
    }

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
            protagonist_id: exp.world.active_protagonist_id().0,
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

    #[test]
    fn controls_consumes_unexpired_buffered_bag_transfer_and_honors_fsm_modal_lock() {
        let world = Sandbox::new(42);
        let exp = Expedition::test_instance(world);
        let mut buffer = crate::InputBuffer::default();
        buffer.push(crate::BufferedAction::BagTake, 0.0);

        // When RegionMap modal is open, controls must ignore both direct and buffered transfers.
        let mut app = App::new();
        let mut map = region_map_ui::RegionMapState::default();
        map.open = true;
        app.init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(map)
            .insert_resource(buffer)
            .insert_resource(InventoryPanel {
                open: true,
                ..default()
            })
            .insert_resource(exp)
            .add_systems(Update, controls);
        app.update();
        assert!(
            app.world()
                .resource::<crate::InputBuffer>()
                .has_pending(crate::BufferedAction::BagTake, 0.0),
            "buffered bag action must remain untouched while RegionMap modal owns focus"
        );

        // Once RegionMap closes, controls consumes the unexpired buffered BagTake action.
        app.world_mut()
            .resource_mut::<region_map_ui::RegionMapState>()
            .open = false;
        app.update();
        assert!(
            !app.world()
                .resource::<crate::InputBuffer>()
                .has_pending(crate::BufferedAction::BagTake, 0.0),
            "unexpired buffered BagTake must be consumed when returning to FreeRoam"
        );
    }

    #[test]
    fn generalized_retail_buy_handles_non_bread_goods_with_cent_conservation() {
        let mut world = Sandbox::new(42);
        let shop = world.ensure_playable_town_loop_seeded();
        world.seed_expanded_market_stock(shop);
        world
            .economy_mut()
            .spoilage
            .record_produced(shop, ItemKind::BlankPaper, 8, false);
        let mut exp = Expedition::test_instance(world);
        let start_cents = exp.world.player_cents();
        let fixture = StoreyPosition {
            point: shop,
            level: 0,
        };

        for item in [
            ItemKind::Milk,
            ItemKind::Soap,
            ItemKind::BlankPaper,
            ItemKind::Bandage,
            ItemKind::Tea,
        ] {
            let msg = buy_retail_shelf_item(&mut exp, fixture, item)
                .expect("non-bread retail purchase must succeed");
            assert!(msg.starts_with("Bought "), "{msg}");
            assert!(
                exp.world
                    .inventory()
                    .iter()
                    .any(|s| s.item == item && s.quantity >= 1),
                "bought item {item:?} must be deposited in player inventory"
            );
        }
        assert!(
            exp.world.player_cents() < start_cents,
            "player wallet must decrease after generalized retail purchases"
        );
        assert_eq!(
            exp.world.economy().accounts.sum_all_balances(),
            exp.world.economy().accounts.total_cents_issued,
            "generalized retail purchases must preserve exact integer-cent conservation"
        );
    }

    #[test]
    fn non_grid_building_updates_location_and_room_headings_instead_of_regional_exploration() {
        use worldgen::regional::NonGridBuildingRole as R;
        assert_eq!(non_grid_role_label(R::ResidentialHouse), "House");
        assert_eq!(non_grid_role_label(R::ApartmentBlock), "Apartment");
        assert_eq!(non_grid_role_label(R::DinerCafe), "Bakery & Cafe");
        assert_eq!(non_grid_role_label(R::ClinicApothecary), "Clinic");
        assert_eq!(non_grid_role_label(R::WorkshopIndustrial), "Workshop");

        let mut world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        let target_bldg = match world.worldgen() {
            sandbox_world::WorldSource::Region(region) => region
                .non_grid_towns()
                .iter()
                .flat_map(|t| t.buildings.iter().copied())
                .find_map(|b| {
                    let fix = region.non_grid_interior_fixtures(b.id)?;
                    let interior = fix.anchors.first().map(|a| a.point).unwrap_or(fix.entry);
                    Some((b, interior))
                }),
            _ => None,
        };
        let (bldg, interior_pt) = target_bldg.expect("v400 seed 42 has non-grid building");
        assert!(world.teleport_to_storey(StoreyPosition {
            point: interior_pt,
            level: 0,
        }));
        assert!(
            world.active_non_grid_building().is_some() && world.is_indoors(),
            "player inside v400 non-grid building must resolve active_non_grid_building()"
        );

        let mut app = App::new();
        app.insert_resource(Expedition::test_instance(world))
            .add_systems(Update, update_location);
        app.world_mut().spawn((Text::new(""), LocationHeading));
        app.world_mut().spawn((Text::new(""), RoomHeading));
        app.update();

        let loc = app
            .world_mut()
            .query_filtered::<&Text, With<LocationHeading>>()
            .single(app.world())
            .expect("LocationHeading")
            .0
            .clone();
        let room = app
            .world_mut()
            .query_filtered::<&Text, With<RoomHeading>>()
            .single(app.world())
            .expect("RoomHeading")
            .0
            .clone();
        assert_eq!(loc, non_grid_role_label(bldg.role()));
        assert_ne!(loc, "REGIONAL EXPLORATION");
        assert!(
            !room.is_empty(),
            "RoomHeading must reflect the active room or floor"
        );
    }

    #[test]
    fn gameplay_schedule_has_zero_redundant_sim_clock_tail_hierarchy_edges() {
        use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::ensure_headless_primitives(&mut app);
        crate::configure_sim_sets(&mut app);
        app.edit_schedule(Update, |schedule| {
            schedule.set_build_settings(ScheduleBuildSettings {
                hierarchy_detection: LogLevel::Error,
                ..default()
            });
        });
        app.add_plugins(GameplayPlugin::default());

        let world = app.world_mut();
        world
            .schedule_scope(Update, |world, schedule| schedule.initialize(world))
            .expect("GameplayPlugin Update schedule must have zero redundant hierarchy edges");
    }
}
