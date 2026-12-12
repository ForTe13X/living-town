//! Geometry for the one interior currently exposed by the cutaway.

use std::collections::{BTreeSet, HashSet};

use worldgen::{
    FringeSite, IndustrialSite, RoomKind,
    regional::{EstateBuilding, ShopAccess, TractParcel},
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{
    Batch, BuildingKind, BuildingPlan, Commands, Entity, Entry, FLOOR, FacadeOutput, FacadeShape,
    Kit, Lod, Mesh, ModelPlacement, Point, Quat, RegionalFacade, Role, RoofProfile, SIDES, Style,
    Surface, Tint, Transform, Vec2, Vec3, ViewAssets, Visibility,
    apartment_setback::ApartmentExterior,
    cellar, color, compact, cutaway_partition,
    detached::DetachedExterior,
    exterior_faces, fixture_role, fringe, ground,
    industry::{IndustrialShell, ShellTile},
    mix_color, neighborhood_hall, partition_door_face, shop_service, spawn_fixture,
    tile_foundation, unit, visual_sample,
};
use bevy::asset::Assets;

#[path = "storeys/mill_gallery.rs"]
mod mill_gallery;
#[path = "storeys/mill_sight.rs"]
mod mill_sight;
pub(crate) use mill_sight::install as install_mill_sight;

const SLAB: f32 = 0.14;
const TREADS_PER_TILE: usize = 4;

/// The signed vertical distance between the ground and a storey's floor.
pub(crate) fn storey_elevation(kind: BuildingKind, level: i8) -> f32 {
    if kind == BuildingKind::Hotel && level > 0 {
        return 3.85 + 2.9 * f32::from(level - 1);
    }
    let height = match kind {
        BuildingKind::Outpost(_) => 0.0,
        BuildingKind::House => 2.42,
        BuildingKind::Workshop => 3.25,
        BuildingKind::Shop => 2.88,
        BuildingKind::Apartment => 2.62,
        BuildingKind::Civic => super::civic::WALL_HEIGHT,
        BuildingKind::Motel => 2.64,
        BuildingKind::Hospital => 3.20,
        BuildingKind::Hotel => 3.85,
    };
    height * f32::from(level)
}

pub(crate) struct StoreyView<'a> {
    pub building: &'a BuildingPlan,
    pub storeys: &'a BuildingStoreys,
    pub level: i8,
    pub studio: Option<super::StudioDoors>,
    pub hotel: Option<(super::HotelLayout, super::HotelCutaway)>,
    pub render_origin: Point,
    pub seed: u64,
    pub opened: &'a BTreeSet<StoreyPosition>,
    pub industry: Option<IndustrialSite>,
    pub fringe: Option<FringeSite>,
    pub attached: Option<(worldgen::regional::AttachedBay, [bool; 2])>,
    /// Front and kitchen-yard doors below the current compact interior.
    pub fringe_doors: [bool; 2],
    pub shop_access: Option<&'a ShopAccess>,
    pub shop_doors: [bool; 2],
    pub flat_room: Option<(RoomKind, Point)>,
    /// Signs of the active camera offset along world X and Z.
    pub view_sign: Point,
    pub gallery_unit: Option<Point>,
    pub room_focus: Point,
    pub clinical_view: Option<(Point, Point)>,
    pub estate: Option<(EstateBuilding, [bool; 2])>,
    pub tract: Option<(&'a TractParcel, bool)>,
    /// Personnel and loading doors in the grade geometry below the mezzanine.
    pub industry_doors: [bool; 2],
    /// Pad elevation in metres for PCG v2 (`0.0` in legacy worlds).
    pub pad_y: f32,
}

pub(crate) fn draw_active_storey(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    world: &sandbox_world::Sandbox,
    view: StoreyView<'_>,
) -> Entity {
    let root = commands
        .spawn((
            Transform::from_translation(
                ground(view.building.id) - ground(view.render_origin) + Vec3::Y * view.pad_y,
            ),
            Visibility::Inherited,
        ))
        .id();
    if let Some(site) = view.industry
        && let Some(gallery) = site.mill_gallery()
    {
        mill_gallery::draw(&view, site, gallery, world, assets, root, commands, meshes);
        return root;
    }
    if assets.live.is_some() {
        super::room_floors::upper_lights(commands, root, &view);
        super::upper_windows::spawn_room_windows(commands, meshes, assets, root, &view, world);
    }
    let campus = super::campus_shell::fitted(world, view.building);
    let commons = assets
        .live
        .is_some()
        .then(|| super::apartment_commons::Commons::new(world, view.building, view.level))
        .flatten();
    let apartment = (assets.live.is_some() && view.level > 0)
        .then(|| super::commercial_entry::apartment_side(world, view.building))
        .flatten()
        .map(|side| (world, side));
    let library = (view.level > 0 && view.building.kind == BuildingKind::Civic)
        .then(|| world.civic_site_at(view.building.id))
        .flatten()
        .filter(|site| site.id == view.building.id && site.has_upper());
    let mut furnishings = assets.furnishings(world, view.building);
    if world.generation_version() >= worldgen::regional::SEATING_GROUP_REGION_GENERATOR_VERSION
        && let Some(binding) = &mut furnishings.dressing
    {
        binding.level = view.level;
    }
    let hall = (view.level == 1)
        .then(|| neighborhood_hall::at(world, view.building.id))
        .flatten()
        .and_then(|site| neighborhood_hall::HallView::new(site, furnishings.school));
    let house_finish = (assets.live.is_some() && view.attached.is_none() && view.studio.is_none())
        .then(|| super::house_finish::HouseFinish::for_world(world, view.building))
        .flatten();
    let mut scene = StoreyGeometry::assemble(
        &view,
        furnishings,
        StoreySupport {
            campus,
            apartment,
            commons: commons.as_ref(),
            house_finish,
        },
        library.as_ref().map(|site| (site, world)),
        hall.as_ref().map(|hall| (hall, world)),
        super::hospital_lift::layout(world, view.building.id)
            .map_or(&[], |lift| lift.shaft.as_slice()),
        view.hotel
            .and_then(|_| super::laundry::fit(world, view.building.id, view.level)),
    );
    let floor_base_y = storey_elevation(view.building.kind, view.level) + FLOOR;
    super::weathering::bake_batch_vertical_ao(&mut scene.mesh, floor_base_y);
    if (campus
        || library.is_some()
        || hall.is_some()
        || apartment.is_some()
        || commons.is_some()
        || house_finish.is_some())
        && assets.live.is_some()
    {
        scene.mesh.extract_surfaces().spawn(
            commands,
            meshes,
            assets,
            root,
            view.building.id,
            |_, _, _| {},
        );
    }
    scene.floors.spawn(
        commands,
        meshes,
        assets,
        root,
        view.building.id,
        |_, _, _| {},
    );
    scene.mesh.spawn(commands, meshes, assets, root);
    super::hotel::windows::spawn(commands, meshes, assets, root, &view);
    super::hotel::spawn_luminaires(world, &view, assets, root, commands, meshes);
    super::attach_imports(commands, root, scene.imports);
    for placement in scene.props {
        spawn_fixture(commands, meshes, assets, root, placement, Lod::Near);
    }
    root
}

// An industrial mezzanine overlooks the working hall on grade.
pub(super) fn shows_lower_hall(level: i8, industry: Option<IndustrialSite>) -> bool {
    level > 0 && industry.is_some()
}

#[derive(Default)]
struct StoreyGeometry {
    mesh: Batch,
    floors: super::surfaces::SurfaceBatches,
    props: Vec<ModelPlacement>,
    imports: Vec<super::ImportedFixture>,
}

#[derive(Default)]
struct StoreySupport<'a> {
    campus: bool,
    apartment: Option<(&'a sandbox_world::Sandbox, usize)>,
    commons: Option<&'a super::apartment_commons::Commons>,
    house_finish: Option<super::house_finish::HouseFinish>,
}

impl StoreyGeometry {
    fn assemble(
        view: &StoreyView<'_>,
        furnishings: super::Furnishings,
        support: StoreySupport<'_>,
        library: Option<(&worldgen::CivicSite, &sandbox_world::Sandbox)>,
        hall: Option<(&neighborhood_hall::HallView<'_>, &sandbox_world::Sandbox)>,
        lift: &[Point],
        laundry: Option<&worldgen::hall_hotel::LaundryPlan>,
    ) -> Self {
        let kit = furnishings.kit;
        let mut scene = Self::default();
        let civic_fittings = hall
            .map(|(_, world)| world)
            .or(library.map(|(_, world)| world))
            .is_some_and(|world| {
                furnishings.live && super::civic_interiors::enabled(world.generation_version())
            });
        let building = view.building;
        if building.kind == BuildingKind::Motel
            && building
                .resolved_storeys
                .as_ref()
                .is_some_and(|s| s.floor(1).is_some())
        {
            return scene;
        }
        let origin = ground(building.id);
        let y = storey_elevation(building.kind, view.level) + FLOOR;
        let step_finish = kit.style(Role::Floor);
        let railing = kit.style(Role::Wall);

        if let Some((site, guest)) = view.hotel {
            if let Some(floor) = view.storeys.floor(view.level) {
                super::hotel::interior(
                    (
                        &mut scene.mesh,
                        &mut scene.props,
                        &mut scene.imports,
                        &mut scene.floors,
                    ),
                    site,
                    floor,
                    guest,
                    view,
                    furnishings,
                    laundry,
                );
            }
        } else if view.level != 0
            && let Some(floor) = view.storeys.floor(view.level)
        {
            let facade = if view.level > 0 {
                let footprint: HashSet<_> = building
                    .tiles
                    .iter()
                    .copied()
                    .filter(|p| {
                        !view
                            .shop_access
                            .is_some_and(|a| a.is_exterior_stair_cell(*p, 0))
                    })
                    .collect();
                let mut facade = RegionalFacade::new(
                    building,
                    &footprint,
                    railing,
                    kit.style(Role::Door),
                    view.seed,
                );
                if let Some(facade) = &mut facade {
                    let apartment_entry = support.apartment.map(|(world, side)| {
                        facade.fit_tower_windows(world, building);
                        let school = super::design::school(world, building.id);
                        super::design::dress_facade(facade, school);
                        (side, school, world.door_open(building.door))
                    });
                    if let Some(doors) = view.studio {
                        facade.dress_studio(building, doors);
                    }
                    if let Some((bay, _)) = view.attached {
                        super::attached::dress(bay, facade, kit);
                    }
                    if let Some(site) = view.fringe {
                        fringe::dress_facade(site, facade, kit, view.seed);
                    }
                    if let Some((parcel, _)) = view.tract {
                        super::tract::dress(parcel, facade, kit, view.seed);
                    }
                    if let Some(finish) = support.house_finish {
                        finish.paint(facade);
                    }
                    if let (Some(access), Some(grade)) = (view.shop_access, view.storeys.floor(0)) {
                        facade.dress_shop(access, grade, railing, kit.style(Role::Door), view.seed);
                    }
                    if support.campus {
                        super::campus_shell::Shell {
                            stack: view.storeys,
                            lift,
                            facade,
                            kit,
                            origin,
                            lod: Lod::Mid,
                        }
                        .draw(
                            FacadeOutput::Whole(&mut scene.mesh),
                            view.level,
                            |_| true,
                            |at| view.opened.contains(&at),
                        );
                    } else if let Some((site, world)) = library {
                        super::civic::support(&mut scene.mesh, site, view, kit, world);
                    } else if let Some((hall, world)) = hall {
                        neighborhood_hall::upper::support(
                            hall,
                            facade,
                            &mut scene.mesh,
                            view,
                            world,
                            kit,
                        );
                    } else {
                        assemble_support(
                            &mut scene.mesh,
                            view,
                            origin,
                            &footprint,
                            facade,
                            kit,
                            (apartment_entry, support.house_finish),
                        );
                    }
                }
                facade
            } else {
                cellar::section(&mut scene.mesh, building, floor, origin, y, kit);
                None
            };
            if let (Some(house), Some(access)) = (
                facade.as_ref().and_then(|f| f.gallery_house.as_ref()),
                view.shop_access,
            ) {
                super::gallery_house::interior(
                    (&mut scene.mesh, &mut scene.props, &mut scene.floors),
                    view,
                    floor,
                    house,
                    access,
                    furnishings,
                );
                if let [flight] = view.storeys.stairs.as_slice() {
                    outside_flight(&mut scene.mesh, flight, origin, kit, true, true);
                    outside_gallery(&mut scene.mesh, access, floor, flight, origin, kit);
                }
                return scene;
            }
            let private = (view.gallery_unit.is_some() || building.kind == BuildingKind::Hospital)
                .then(|| {
                    let patients = building.patient_rooms();
                    let mut others: BTreeSet<_> = building
                        .dwellings
                        .iter()
                        .chain(&patients)
                        .filter(|u| {
                            u.entrance.level == view.level
                                && Some(u.entrance.point) != view.gallery_unit
                        })
                        .flat_map(|u| u.cells.iter().copied())
                        .collect();
                    let boundary: Vec<_> = floor
                        .cells
                        .iter()
                        .filter(|c| {
                            c.kind == FloorCellKind::Wall
                                && SIDES.iter().any(|&(dx, dy)| {
                                    others.contains(&Point::new(c.point.x + dx, c.point.y + dy))
                                })
                        })
                        .map(|c| c.point)
                        .collect();
                    others.extend(boundary);
                    if let Some(entrance) = view.gallery_unit
                        && let Some(unit) = building
                            .dwellings
                            .iter()
                            .find(|u| u.entrance.point == entrance)
                        && let Some(access) = view.shop_access
                        && let Some(inside) = access.gallery_latch_side(unit.entrance)
                        && let Some(side) = SIDES.iter().position(|&(dx, dy)| {
                            inside.x + dx == entrance.x && inside.y + dy == entrance.y
                        })
                    {
                        super::storefront::gallery_leaf(
                            &mut scene.mesh,
                            ground(entrance) - origin + Vec3::Y * FLOOR,
                            side,
                            y - FLOOR,
                            kit,
                            view.opened.contains(&unit.entrance),
                        );
                    }
                    let translation = Vec3::Y * y - origin;
                    if building.kind == BuildingKind::Hospital {
                        let mut entrances = BTreeSet::new();
                        for bay in &patients {
                            if bay.entrance.level == view.level
                                && Some(bay.entrance.point) != view.gallery_unit
                            {
                                entrances.insert(bay.entrance.point);
                            }
                        }
                        others.extend(&entrances);
                        let near = clinical_cap(
                            furnishings.dressing.map_or(&[][..], |f| f.nursing),
                            view.level,
                            view.clinical_view,
                        );
                        covered_ward(
                            &mut scene.mesh,
                            floor,
                            (&others, &near),
                            &entrances,
                            translation,
                            kit,
                            view.opened,
                        );
                    } else {
                        let roof = color(kit.style(Role::Roof).color, 0.86);
                        let near = view
                            .storeys
                            .upper_home
                            .get(&view.level)
                            .into_iter()
                            .flatten()
                            .find(|r| {
                                !r.activities.is_empty()
                                    && Some(r.entrance.point) == view.gallery_unit
                            })
                            .map(|r| foreground_cap(&r.cells, view.view_sign))
                            .unwrap_or_default();
                        for &p in &others {
                            let height = if near.contains(&p) { 0.24 } else { 1.88 };
                            scene.mesh.surface_box(
                                ground(p) + translation + Vec3::Y * height,
                                Vec3::new(1., 0.16, 1.),
                                roof,
                             Surface::Slate,);
                        }
                    }
                    let mut section = floor.clone();
                    section.props.retain(|p| !others.contains(&p.point));
                    section.cells.retain(|c| !others.contains(&c.point));
                    section
                });
            let floor = private.as_ref().unwrap_or(floor);
            if furnishings.live
                && let Some((hall, _)) = hall
            {
                neighborhood_hall::upper::room_finishes(
                    hall,
                    &mut scene.floors,
                    floor,
                    building.id,
                    y,
                );
            } else if furnishings.live && library.is_some() {
                super::civic::reading_floor(&mut scene.floors, floor, building.id, y);
            } else if furnishings.live && view.level > 0 {
                super::room_floors::draw(
                    &mut scene.floors,
                    building,
                    floor,
                    building.id,
                    y,
                    furnishings.dressing,
                    |p| !support.commons.is_some_and(|common| common.contains(p)),
                );
                if let Some(commons) = support.commons {
                    commons.floors(&mut scene.floors, floor, building.id, y, |p| {
                        floor.cell(p).is_some()
                    });
                    commons.dress(&mut scene.mesh, floor, building.id, y, |p| {
                        floor.cell(p).is_some()
                    });
                }
            }
            assemble_floor(
                &mut scene.mesh,
                floor,
                Vec3::Y * y - origin,
                kit,
                facade.as_ref(),
                (&view.storeys.stairs, lift),
                |point| {
                    view.opened.contains(&StoreyPosition {
                        point,
                        level: view.level,
                    })
                },
            );
            if !floor.edges.is_empty()
                && let Some(facade) = facade.as_ref()
            {
                let walls = super::row_edges::RowWalls {
                    front_door: building.door,
                    mirrored: view.attached.is_some_and(|(bay, _)| bay.mirrored),
                    floor,
                    facade,
                    kit,
                    lod: Lod::Near,
                };
                walls.draw(
                    &mut scene.mesh,
                    Vec3::Y * y - origin,
                    true,
                    |a, b| !super::residential_suite::is_partition(building, floor.level, a, b),
                    |point| {
                        view.opened.contains(&StoreyPosition {
                            point,
                            level: floor.level,
                        })
                    },
                );
            }
            if view.level > 0
                && building.kind == BuildingKind::Civic
                && !support.campus
                && library.is_none()
                && hall.is_none()
                && !floor.edges.is_empty()
                && floor.cells.iter().all(|c| c.kind != FloorCellKind::Wall)
            {
                super::r2_props::draw_r2_venue_cutaway_walls(
                    &mut scene.mesh,
                    floor,
                    origin,
                    y,
                    worldgen::config::R2VenueKind::PartyHall,
                    true,
                    building.door,
                    None,
                );
            }
            if civic_fittings && hall.is_some() {
                super::civic_interiors::wall_groups(
                    &mut scene.mesh,
                    floor,
                    origin,
                    y,
                    furnishings.school,
                );
                super::civic_interiors::meeting_textile(
                    &mut scene.mesh,
                    floor,
                    origin,
                    y,
                    furnishings.school,
                );
            }
            let show_hall = if furnishings.live {
                shows_lower_hall(view.level, view.industry)
            } else {
                view.industry.is_some()
            };
            let lower_hall = show_hall
                .then(|| view.storeys.floor(0))
                .flatten()
                .map(|grade| (grade, FLOOR));
            if let Some((room, eye)) = view.flat_room {
                if view.shop_access.is_some_and(shop_service::rear_court) {
                    super::shop_service::flat_finish(
                        &mut scene.mesh,
                        floor,
                        Vec3::Y * y - origin,
                        room,
                        kit,
                    );
                }
                super::storefront::flat_room(
                    &mut scene.mesh,
                    building,
                    floor,
                    Vec3::Y * y - origin,
                    room,
                    eye,
                    kit,
                );
            }
            if facade.as_ref().is_some_and(|facade| {
                facade.flat_finish
                    || facade.compact_home
                    || facade.resident_portal.is_some()
                    || facade.studio.is_some()
            }) {
                let finishes = compact::Finishes::new(kit);
                for slot in &floor.props {
                    compact::place_fixture(
                        &mut scene.mesh,
                        &mut scene.props,
                        floor,
                        slot,
                        ground(slot.point) - origin + Vec3::Y * y,
                        &finishes,
                        furnishings,
                    );
                }
            } else {
                for (visible, elevation) in std::iter::once((floor, y)).chain(lower_hall) {
                    for prop in visible
                        .props
                        .iter()
                        .filter(|p| p.role != worldgen::PropRole::BedFoot)
                    {
                        let at = ground(prop.point) - origin + Vec3::Y * elevation;
                        if furnishings
                            .dressing
                            .is_some_and(|binding| binding.ward_station(visible.level, prop.point))
                        {
                            continue;
                        }
                        if let Some((hall, _)) = hall
                            && neighborhood_hall::upper::chair(
                                hall,
                                &mut scene.mesh,
                                visible,
                                prop,
                                at,
                            )
                        {
                            continue;
                        }
                        if civic_fittings
                            && super::civic_interiors::fixture(
                                &mut scene.mesh,
                                visible,
                                prop,
                                at,
                                furnishings.at_floor(visible.level, Lod::Near),
                            )
                        {
                            continue;
                        }
                        if furnishings.live
                            && super::clinical::equipment(&mut scene.props, kit, visible, prop, at)
                        {
                            continue;
                        }
                        if furnishings.workshop
                            && let Some(import) = super::workshop_equipment::placement(
                                prop,
                                visible.cell(prop.point),
                                at,
                            )
                        {
                            scene.imports.push(import);
                            continue;
                        }
                        if furnishings.at_floor(visible.level, Lod::Near).place(
                            &mut scene.mesh,
                            &mut scene.props,
                            visible.cell(prop.point),
                            prop,
                            at,
                        ) {
                            continue;
                        }
                        scene.props.push(ModelPlacement {
                            role: fixture_role(prop.role),
                            origin: ground(prop.point) - origin + Vec3::Y * elevation,
                            rotation: Quat::from_rotation_y(
                                -std::f32::consts::FRAC_PI_2 * f32::from(prop.facing),
                            ),
                            scale: 1.0,
                        });
                    }
                }
            }
        } else if view.level == 0
            && let (Some(grade), Some(below)) = (view.storeys.floor(0), view.storeys.floor(-1))
        {
            assemble_cellar_opening(&mut scene.mesh, view, grade, below, origin, kit);
        }

        for flight in &view.storeys.stairs {
            let up = flight.lower.level == view.level;
            let down = flight.upper.level == view.level;
            if up || down {
                assemble_flight(
                    &mut scene.mesh,
                    flight,
                    building.kind,
                    origin,
                    step_finish,
                    railing,
                    (
                        view.shop_access.is_some_and(shop_service::rear_court),
                        support.commons.map(super::apartment_commons::Commons::skin),
                    ),
                );
                let landing = if up { flight.lower } else { flight.upper };
                let toward = if up {
                    flight.upper.point
                } else {
                    flight.lower.point
                };
                mark_landing(
                    &mut scene.mesh,
                    ground(landing.point) - origin + Vec3::Y * y,
                    (ground(toward) - ground(landing.point)).normalize_or_zero(),
                    up,
                );
            }
        }
        scene
    }
}

fn assemble_cellar_opening(
    mesh: &mut Batch,
    view: &StoreyView<'_>,
    grade: &FloorPlan,
    below: &FloorPlan,
    origin: Vec3,
    kit: &Kit,
) {
    let wall = kit.style(Role::Wall);
    let finish = kit.style(Role::Floor);
    let below_y = storey_elevation(view.building.kind, below.level) + FLOOR;
    for cell in &grade.cells {
        if cell.kind == FloorCellKind::Opening {
            let at = ground(cell.point) - origin + Vec3::Y * FLOOR;
            cellar::opening_edge(
                mesh,
                grade,
                cell.point,
                at,
                SLAB,
                color(finish.accent, 0.95),
            );
            opening_guard(mesh, grade, cell.point, at, wall, &view.storeys.stairs);
        }
    }
    for cell in &below.cells {
        if cell.kind != FloorCellKind::Opening {
            let at = ground(cell.point) - origin + Vec3::Y * below_y;
            mesh.horizontal(at, Vec2::ONE, color(finish.color, 0.68));
        }
    }
}

fn assemble_support(
    mesh: &mut Batch,
    view: &StoreyView<'_>,
    origin: Vec3,
    footprint: &HashSet<Point>,
    facade: &mut RegionalFacade,
    kit: &Kit,
    (apartment_entry, house_finish): (
        Option<(usize, worldgen::design::DesignSchool, bool)>,
        Option<super::house_finish::HouseFinish>,
    ),
) {
    if let Some((building, open)) = view.estate {
        super::estate::mezzanine_support(mesh, view, origin, footprint, building, open, kit);
        return;
    }
    if let Some(site) = view.fringe {
        fringe::porch(mesh, site, origin, kit);
    }
    if let Some((parcel, _)) = view.tract
        && !house_finish.is_some_and(|finish| {
            finish.hood(
                mesh,
                view.building,
                origin,
                super::tract::front(parcel.forward),
            )
        })
    {
        super::tract::shelter(mesh, parcel, origin, kit);
    }
    if let Some((bay, doors)) = view.attached.filter(|(b, _)| b.compact)
        && let Some(floor) = view.storeys.floor(0)
    {
        let walls = super::row_edges::RowWalls {
            front_door: bay.door,
            mirrored: bay.mirrored,
            floor,
            facade,
            kit,
            lod: Lod::Near,
        };
        walls.draw(
            mesh,
            Vec3::Y * FLOOR - origin,
            false,
            |_, _| true,
            |anchor| {
                if anchor == bay.door {
                    doors[0]
                } else {
                    doors[1]
                }
            },
        );
        return;
    }
    let detached = DetachedExterior::from_plan(view.building, kit, facade)
        .map(|shell| shell.with_house_finish(house_finish));
    let compact = view
        .fringe
        .and_then(|site| compact::Envelope::from_plan(site, view.building))
        .or_else(|| {
            let (parcel, _) = view.tract?;
            compact::Envelope::from_program(parcel.forward, parcel.compact_family()?, view.building)
        })
        .map(|roof| {
            let forward = view
                .fringe
                .map(|site| site.forward)
                .or_else(|| view.tract.map(|(parcel, _)| parcel.forward));
            match house_finish.zip(forward) {
                Some((finish, forward)) => finish.compact(roof, forward),
                None => roof,
            }
        });
    let industrial = view
        .industry
        .map(|site| (site, IndustrialShell::new(site, view.building, kit)));
    let apartment = ApartmentExterior::from_plan(view.building, facade).map(|shell| {
        (
            shell,
            RoofProfile::from_plan(view.building, kit, Some(facade)),
        )
    });
    facade.storeys = view.level as u8;
    let ground_floor = view.storeys.floor(0);
    let floor = kit.style(Role::Floor);
    for &point in &view.building.tiles {
        if view
            .shop_access
            .is_some_and(|a| a.is_exterior_stair_cell(point, 0))
        {
            continue;
        }
        let column = apartment.as_ref().map(|(shell, _)| shell.column(point));
        let outer = column.map_or_else(
            || exterior_faces(footprint, point),
            |column| column.exterior_at(0),
        );
        let base = ground(point) - origin + Vec3::Y * FLOOR;
        let doorway = ground_floor.and_then(|floor| floor.cell(point)) == Some(FloorCellKind::Door);
        if let Some(shell) = &compact {
            shell.lower_roof(mesh, point, base, kit, facade);
        } else if let Some(shell) = &detached {
            shell.lower_roof(mesh, point, base, outer);
        }
        if let Some((site, shed)) = industrial {
            shed.wall(
                mesh,
                ShellTile {
                    point,
                    base,
                    outer,
                    door: doorway,
                },
                0,
                Lod::Mid,
            );
            if let Some(facing) = shed.door_side(point) {
                let opening = Entry {
                    base,
                    facing,
                    exterior: true,
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open: view.industry_doors[usize::from(site.is_loading_door(point))],
                };
                shed.door(mesh, &opening, point, Lod::Mid);
            }
        } else if let Some(((shell, roof), column)) = apartment.as_ref().zip(column) {
            if column.floors <= facade.storeys {
                shell.cap(roof, mesh, point, base, column, Lod::Mid);
            }
            facade.draw_tile(
                FacadeOutput::Whole(mesh),
                point,
                base,
                FacadeShape::Column {
                    column,
                    grade: true,
                },
                Lod::Mid,
                doorway,
            );
        } else if let (Some((bay, _)), Some(grade)) = (view.attached, ground_floor) {
            super::attached::wall(mesh, bay, grade, (point, outer), base, facade, Lod::Mid);
        } else if compact.is_some()
            && let Some(floor) = ground_floor
        {
            compact::exterior_wall(mesh, floor, point, base, outer, facade, Lod::Mid);
        } else if outer.contains(&true) {
            facade.tile(mesh, point, base, outer, Lod::Mid, doorway);
        }
        if !outer.contains(&true) {
            continue;
        }
        tile_foundation(mesh, base, outer, color(floor.color, 0.74));
        if doorway && industrial.is_none() {
            if let Some((facing, school, open)) = apartment_entry
                && point == view.building.door
            {
                let opening = Entry {
                    base,
                    facing,
                    exterior: true,
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open,
                };
                super::commercial_entry::apartment_below_cutaway(mesh, &opening, facade, school);
                continue;
            }
            if let Some((bay, open)) = view.attached {
                let front = point == bay.door;
                let facing = if front {
                    facade.street_face
                } else {
                    (facade.street_face + 2) % 4
                };
                let opening = Entry {
                    base,
                    facing,
                    exterior: true,
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open: open[usize::from(!front)],
                };
                super::attached::entry(bay, &opening, mesh, facade.storey_height, Lod::Mid, front);
                continue;
            }
            if let Some((parcel, open)) = view.tract
                && point == parcel.id
            {
                Entry {
                    base,
                    facing: super::tract::front(parcel.forward),
                    exterior: true,
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open,
                }
                .draw(mesh, facade.storey_height, Lod::Mid);
                continue;
            }
            if let Some(access) = view.shop_access {
                let skin = facade
                    .resident_portal
                    .and_then(|portal| portal.entry(point))
                    .map(|(side, skin)| (side, skin, 1))
                    .or_else(|| {
                        let shop = facade.storefront?;
                        shop.door_skin(point, shop.side())
                            .map(|skin| (shop.side(), skin, 0))
                    });
                if let Some((side, skin, door_index)) = skin {
                    let entry = Entry {
                        base,
                        facing: side,
                        exterior: true,
                        wall: kit.style(Role::Wall),
                        door: kit.style(Role::Door),
                        open: view.shop_doors[door_index],
                    };
                    entry.draw_with_skin(mesh, facade.storey_height, Lod::Mid, skin);
                    if point == access.resident_entrance
                        && let Some(portal) = facade.resident_portal
                    {
                        portal.shelter(mesh, base, facade.storey_height, Lod::Mid);
                        portal.threshold(mesh, base);
                    }
                    continue;
                }
            }
            if let Some((site, floor)) = view.fringe.zip(ground_floor)
                && site.compact_family().is_some()
            {
                let kitchen = compact::kitchen_side(site, floor, point);
                if point == site.id || kitchen.is_some() {
                    let entry = Entry {
                        base,
                        facing: kitchen.unwrap_or(facade.street_face),
                        exterior: true,
                        wall: kit.style(Role::Wall),
                        door: kit.style(Role::Door),
                        open: view.fringe_doors[usize::from(kitchen.is_some())],
                    };
                    if kitchen.is_some() {
                        compact::kitchen_entry(&entry, mesh, facade.storey_height, Lod::Mid);
                    } else {
                        entry.draw(mesh, facade.storey_height, Lod::Mid);
                    }
                    continue;
                }
            }
            // Close the section below the visible floor with a recessed portal
            // surround. Ground-floor door visibility stays with the normal view.
            let rotation =
                Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * facade.street_face as f32);
            let height = facade.storey_height;
            mesh.surface_oriented_box(
                base + rotation * Vec3::new(0.0, height * 0.5, -0.30),
                Vec3::new(1.0, height, 0.12),
                rotation,
                facade.accent,
             Surface::Oak,);
        }
    }
}

fn assemble_floor(
    mesh: &mut Batch,
    floor: &FloorPlan,
    translation: Vec3,
    kit: &Kit,
    facade: Option<&RegionalFacade>,
    (stairs, lift): (&[StairFlight], &[Point]),
    is_open: impl Fn(Point) -> bool,
) {
    let finish = kit.style(Role::Floor);
    let wall = kit.style(Role::Wall);
    let apartment = facade.is_some_and(|facade| facade.kind == BuildingKind::Apartment);
    let domestic = facade
        .filter(|facade| {
            facade.flat_finish
                || facade.compact_home
                || facade.resident_portal.is_some()
                || facade.studio.is_some()
        })
        .map(|_| compact::Finishes::new(kit));
    let footprint: HashSet<_> = floor.cells.iter().map(|cell| cell.point).collect();
    for cell in &floor.cells {
        let at = ground(cell.point) + translation;
        if cell.kind == FloorCellKind::Opening {
            if !lift.contains(&cell.point) {
                opening_guard(mesh, floor, cell.point, at, wall, stairs);
            }
            continue;
        }
        if facade.is_some_and(|f| f.kind == BuildingKind::Hospital)
            && let FloorCellKind::Room(room) = cell.kind
        {
            super::clinical::floor(mesh, floor, cell.point, at, room, finish, Lod::Near);
        } else if let (Some(finishes), FloorCellKind::Room(room)) = (&domestic, cell.kind) {
            finishes.floor(mesh, at, cell.point, room, Lod::Near);
        } else if apartment
            && let FloorCellKind::Room(room) = cell.kind
            && let Some(rgb) = kit.apartment_floor(room)
        {
            apartment_finish(mesh, at, cell.point, room, rgb);
        } else {
            let shade = match cell.kind {
                FloorCellKind::Room(RoomKind::Rest) => 1.08,
                FloorCellKind::Room(RoomKind::Storage | RoomKind::Bath) => 0.82,
                FloorCellKind::Room(RoomKind::Workshop) => 0.91,
                FloorCellKind::Room(RoomKind::Living) => 1.10,
                _ => 0.99,
            };
            let panel = if (cell.point.x + cell.point.y).rem_euclid(2) == 0 {
                1.0
            } else {
                0.97
            };
            mesh.horizontal(at, Vec2::ONE, color(finish.color, shade * panel));
        }
        let outer = exterior_faces(&footprint, cell.point);
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let next = Point::new(cell.point.x + dx, cell.point.y + dy);
            if outer[side] || floor.cell(next) == Some(FloorCellKind::Opening) {
                let rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * side as f32);
                let edge = |x, y| at + rotation * Vec3::new(x, y, -0.5);
                mesh.face(
                    [
                        edge(0.5, 0.0),
                        edge(0.5, -SLAB),
                        edge(-0.5, -SLAB),
                        edge(-0.5, 0.0),
                    ],
                    color(finish.accent, 0.95),
                );
            }
        }
        match cell.kind {
            FloorCellKind::Wall => {
                if let Some(facade) = facade {
                    cutaway_partition(mesh, floor, cell.point, at, outer, facade);
                } else {
                    super::low_wall(mesh, at, wall);
                }
            }
            FloorCellKind::Door => Entry {
                base: at,
                facing: partition_door_face(floor, cell.point),
                exterior: false,
                wall,
                door: kit.style(Role::Door),
                open: is_open(cell.point),
            }
            .draw(mesh, 0.78, Lod::Near),
            _ => {}
        }
    }
}

/// Only the near strip of a sealed neighbour projects in front of an occupied room.
fn foreground_cap(cells: &[Point], view: Point) -> BTreeSet<Point> {
    cells
        .iter()
        .flat_map(|p| {
            [(0, 1), (1, 0), (1, 1), (2, 1), (1, 2), (2, 2)]
                .map(|(x, z)| Point::new(p.x + x * view.x, p.y + z * view.y))
        })
        .collect()
}

/// A 1.96 m cap projects just under two floor tiles toward the standard 43° camera.
fn clinical_cap(
    rooms: &[worldgen::regional::ClinicalAlcove],
    level: i8,
    view: Option<(Point, Point)>,
) -> BTreeSet<Point> {
    let mut cut = BTreeSet::new();
    let Some((key, camera)) = view else {
        return cut;
    };
    let mut project = |p: Point| {
        for (x, z) in [(0, 1), (1, 0), (1, 1), (2, 1), (1, 2), (2, 2)] {
            cut.insert(Point::new(p.x + camera.x * x, p.y + camera.y * z));
        }
    };
    let around =
        |p: Point| std::iter::once(p).chain(SIDES.map(|(dx, dz)| Point::new(p.x + dx, p.y + dz)));
    for a in rooms.iter().filter(|a| a.level == level) {
        if a.public_door == key {
            a.work_cells
                .iter()
                .copied()
                .chain(around(a.public_door))
                .for_each(&mut project);
        } else if a.store_door == key {
            a.store_cells
                .iter()
                .copied()
                .chain(around(a.store_door))
                .for_each(&mut project);
        } else if a
            .notice_table
            .into_iter()
            .chain(a.desk_computer)
            .chain(a.hall_plant)
            .any(|s| s.point == key)
        {
            around(key).for_each(&mut project);
        } else if let Some(w) = &a.waiting
            && w.sofa[0].point == key
        {
            w.sofa
                .into_iter()
                .chain(w.facing_seats.into_iter().flatten())
                .chain(w.bookcase)
                .chain(w.low_table)
                .map(|s| s.point)
                .chain(w.rug.iter().copied())
                .for_each(&mut project);
        }
    }
    cut
}

/// The hallway sees the outside of each covered bay. Its working door occupies the
/// return below the roof; opening it exposes the shadowed threshold.
fn covered_ward(
    mesh: &mut Batch,
    floor: &FloorPlan,
    mask: (&BTreeSet<Point>, &BTreeSet<Point>),
    doors: &BTreeSet<Point>,
    translation: Vec3,
    kit: &Kit,
    opened: &BTreeSet<StoreyPosition>,
) {
    let (hidden, near) = mask;
    const CUT: f32 = 0.78;
    const SOFFIT: f32 = 1.80;
    const TOP: f32 = 1.96;
    let wall = kit.style(Role::Wall);
    let facing = mix_color(wall.color, [0.65, 0.71, 0.67], 0.57);
    let roof = color(kit.style(Role::Roof).color, 0.86);
    for &p in hidden {
        let center = ground(p) + translation;
        let top = if near.contains(&p) { CUT } else { TOP };
        mesh.horizontal(center + Vec3::Y * top, Vec2::ONE, roof);
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let next = Point::new(p.x + dx, p.y + dy);
            let rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * side as f32);
            let face = super::FacadeFace {
                base: center,
                rotation,
            };
            if hidden.contains(&next) {
                if top == TOP && near.contains(&next) {
                    face.wall(mesh, CUT, TOP, roof);
                }
                continue;
            }
            if top == CUT {
                face.wall(mesh, 0., CUT, facing);
                continue;
            }
            face.wall(mesh, SOFFIT, TOP, roof);
            if doors.contains(&p) && matches!(floor.cell(next), Some(FloorCellKind::Room(_))) {
                let toward = Vec3::new(dx as f32, 0., dy as f32);
                mesh.horizontal(center, Vec2::ONE, color(kit.style(Role::Floor).color, 0.97));
                Entry {
                    base: center + toward * 0.30,
                    facing: side,
                    exterior: false,
                    wall,
                    door: kit.style(Role::Door),
                    open: opened.contains(&StoreyPosition {
                        point: p,
                        level: floor.level,
                    }),
                }
                .draw(mesh, SOFFIT, Lod::Near);
                let recess = super::FacadeFace {
                    base: center - toward * 0.97,
                    rotation,
                };
                recess.wall(mesh, 0., SOFFIT, color(wall.accent, 0.34));
            } else {
                face.wall(mesh, 0., SOFFIT, facing);
            }
        }
    }
}

fn apartment_finish(mesh: &mut Batch, at: Vec3, point: Point, room: RoomKind, rgb: [f32; 3]) {
    // The finishes meet on the metre grid. The grout and board joints are
    // small insets in the same batched mesh, with a continuous surface below.
    match room {
        RoomKind::Bath | RoomKind::Kitchen => {
            mesh.horizontal(at - Vec3::Y * 0.003, Vec2::ONE, color(rgb, 0.78));
            for (index, (x, z)) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]
                .into_iter()
                .enumerate()
            {
                let tone = 0.96 + 0.08 * unit(visual_sample(index as u64, point));
                mesh.horizontal(
                    at + Vec3::new(x, 0.0, z),
                    Vec2::splat(0.487),
                    color(rgb, tone),
                );
            }
        }
        RoomKind::Living => {
            mesh.horizontal(at - Vec3::Y * 0.003, Vec2::ONE, color(rgb, 0.78));
            for band in 0..3 {
                let row = 3 * point.y + band;
                let span = point.x + row.rem_euclid(2);
                let tone =
                    0.92 + 0.16 * unit(visual_sample(0x8c12, Point::new(span.div_euclid(2), row)));
                let inset = if span.rem_euclid(2) == 0 {
                    0.004
                } else {
                    -0.004
                };
                mesh.horizontal(
                    at + Vec3::new(inset, 0.0, (band - 1) as f32 / 3.0),
                    Vec2::new(0.992, 0.326),
                    color(rgb, tone),
                );
            }
        }
        _ => mesh.horizontal(at, Vec2::ONE, color(rgb, 1.0)),
    }
}

fn opening_guard(
    mesh: &mut Batch,
    floor: &FloorPlan,
    hole: Point,
    at: Vec3,
    wall: &Style,
    stairs: &[StairFlight],
) {
    for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
        let edge = Point::new(hole.x + dx, hole.y + dy);
        if !floor.cell(edge).is_some_and(FloorCellKind::walkable) {
            continue;
        }
        if stairs.iter().any(|flight| {
            flight.upper.level == floor.level
                && ((hole == flight.treads[0] && edge == flight.lower.point)
                    || (hole == flight.treads[2] && edge == flight.upper.point))
        }) {
            continue;
        }
        let rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * side as f32);
        let tint = mix_color(wall.accent, [0.27, 0.35, 0.34], 0.63);
        let rail = |x, y| at + rotation * Vec3::new(x, y, -0.54);
        mesh.surface_oriented_box(
            rail(0.0, 0.67),
            Vec3::new(1.01, 0.065, 0.07),
            rotation,
            tint,
         Surface::Oak,);
        mesh.surface_oriented_box(
            rail(0.0, 0.33),
            Vec3::new(1.0, 0.036, 0.045),
            rotation,
            tint,
         Surface::Oak,);
        mesh.surface_oriented_box(rail(0.5, 0.34), Vec3::new(0.07, 0.68, 0.07), rotation, tint, Surface::Oak);
        if floor.cell(Point::new(hole.x + dy, hole.y - dx)) != Some(FloorCellKind::Opening) {
            mesh.surface_oriented_box(
                rail(-0.5, 0.34),
                Vec3::new(0.07, 0.68, 0.07),
                rotation,
                tint,
             Surface::Oak,);
        }
    }
}

pub(super) fn outside_flight(
    mesh: &mut Batch,
    flight: &StairFlight,
    origin: Vec3,
    kit: &Kit,
    metal: bool,
    gallery: bool,
) {
    assemble_flight(
        mesh,
        flight,
        BuildingKind::Shop,
        origin,
        kit.style(Role::Floor),
        kit.style(Role::Wall),
        (metal, None),
    );
    let dir = (ground(flight.upper.point) - ground(flight.lower.point)).normalize_or_zero();
    let across = Vec3::new(dir.z, 0., -dir.x);
    let floor = kit.style(Role::Floor);
    let steel = mix_color(floor.accent, [0.27, 0.32, 0.31], 0.75);
    let low = ground(flight.treads[0]) - origin - dir * 0.49 + Vec3::Y * (FLOOR + 0.06);
    let high = ground(flight.treads[2]) - origin
        + dir * 0.49
        + Vec3::Y * (FLOOR + storey_elevation(BuildingKind::Shop, 1) - 0.08);
    if gallery {
        let safety = color([0.78, 0.68, 0.46], 1.);
        for side in [-0.42, 0.42] {
            let a = low + across * side;
            let b = high + across * side;
            rail_segment(mesh, a + Vec3::Y * 0.98, b + Vec3::Y * 0.98, 0.061, safety);
            for i in 0..=15 {
                let q = a.lerp(b, i as f32 / 15.);
                mesh.surface_box(q + Vec3::Y * 0.49, Vec3::new(0.036, 0.98, 0.036), steel, Surface::Sheet);
            }
        }
        let count = flight.treads.len() * TREADS_PER_TILE;
        let first = ground(flight.treads[0]) - origin - dir * 0.5;
        let rise = storey_elevation(BuildingKind::Shop, 1) / count as f32;
        for i in 0..count {
            let pos = first
                + dir * ((i as f32 + 0.15) / TREADS_PER_TILE as f32)
                + Vec3::Y * (FLOOR + (i + 1) as f32 * rise + 0.014);
            mesh.surface_oriented_box(
                pos,
                Vec3::new(0.76, 0.013, 0.042),
                Quat::from_rotation_y(dir.x.atan2(dir.z)),
                safety,
             Surface::Oak,);
        }
    }
    for side in [-0.37, 0.37] {
        rail_segment(mesh, low + across * side, high + across * side, 0.13, steel);
        for t in [0.33, 0.67] {
            let q = low.lerp(high, t) + across * side;
            mesh.surface_box(
                Vec3::new(q.x, q.y * 0.5, q.z),
                Vec3::new(0.075, q.y, 0.075),
                steel,
             Surface::Sheet,);
        }
    }
}

pub(super) fn outside_gallery(
    mesh: &mut Batch,
    access: &ShopAccess,
    floor: &FloorPlan,
    flight: &StairFlight,
    origin: Vec3,
    kit: &Kit,
) {
    let finish = kit.style(Role::Floor);
    let wall = kit.style(Role::Wall);
    let steel = mix_color(wall.accent, [0.25, 0.31, 0.30], 0.76);
    let y = FLOOR + storey_elevation(BuildingKind::Shop, floor.level);
    for cell in &floor.cells {
        if cell.kind != FloorCellKind::Room(RoomKind::Circulation)
            || !access.is_exterior_stair_cell(cell.point, floor.level)
        {
            continue;
        }
        let q = ground(cell.point) - origin + Vec3::Y * y;
        mesh.surface_box(q - Vec3::Y * 0.075, Vec3::new(1., 0.15, 1.), steel, Surface::Sheet);
        for strip in 0..5 {
            mesh.surface_box(
                q + Vec3::new(0., 0.009, -0.4 + strip as f32 * 0.2),
                Vec3::new(0.99, 0.035, 0.185),
                if shop_service::rear_court(access) {
                    mix_color(wall.accent, [0.45, 0.49, 0.49], 0.82)
                } else {
                    color(finish.color, 1.02)
                },
             Surface::UpperLimewash,);
        }
        for (dx, dy) in SIDES {
            let next = Point::new(cell.point.x + dx, cell.point.y + dy);
            if next == flight.treads[2]
                || floor
                    .cell(next)
                    .is_some_and(|c| c != FloorCellKind::Opening)
            {
                continue;
            }
            let out = Vec3::new(dx as f32, 0., dy as f32);
            let side = Vec3::new(out.z, 0., -out.x);
            let mid = q + out * 0.47;
            if access.third_dwelling_door.is_some() {
                rail_segment(
                    mesh,
                    mid - side * 0.5 + Vec3::Y * 1.02,
                    mid + side * 0.5 + Vec3::Y * 1.02,
                    0.065,
                    color([0.78, 0.68, 0.46], 1.),
                );
                for i in 0..5 {
                    mesh.surface_box(
                        mid + side * (-0.4 + i as f32 * 0.2) + Vec3::Y * 0.50,
                        Vec3::new(0.035, 1.0, 0.035),
                        steel,
                     Surface::Sheet,);
                }
                mesh.surface_box(
                    mid - Vec3::Y * 0.135,
                    Vec3::new(
                        if dx == 0 { 1. } else { 0.09 },
                        0.23,
                        if dx == 0 { 0.09 } else { 1. },
                    ),
                    steel,
                 Surface::Sheet,);
            }
            for h in [0.45, 0.91] {
                rail_segment(
                    mesh,
                    mid - side * 0.5 + Vec3::Y * h,
                    mid + side * 0.5 + Vec3::Y * h,
                    0.052,
                    steel,
                );
            }
            for t in [-0.43, 0.43] {
                let post = mid + side * t;
                mesh.surface_box(post + Vec3::Y * 0.455, Vec3::new(0.07, 0.91, 0.07), steel, Surface::Sheet);
            }
            let leg = mid - out * 0.06 - side * 0.39 - Vec3::Y * (y * 0.5);
            mesh.surface_box(leg, Vec3::new(0.095, y, 0.095), steel, Surface::Sheet);
        }
    }
}

pub(super) fn roof_service_flight(mesh: &mut Batch, flight: &StairFlight, origin: Vec3, kit: &Kit) {
    assemble_flight(
        mesh,
        flight,
        BuildingKind::Apartment,
        origin,
        kit.style(Role::Floor),
        kit.style(Role::Wall),
        (true, None),
    );
}

fn assemble_flight(
    mesh: &mut Batch,
    flight: &StairFlight,
    kind: BuildingKind,
    origin: Vec3,
    finish: &Style,
    wall: &Style,
    (metal, common): (bool, Option<super::apartment_commons::Skin>),
) {
    let direction = (ground(flight.upper.point) - ground(flight.lower.point)).normalize_or_zero();
    let rotation = Quat::from_rotation_y(direction.x.atan2(direction.z));
    let across = rotation * Vec3::X;
    let lower = storey_elevation(kind, flight.lower.level) + FLOOR;
    let upper = storey_elevation(kind, flight.upper.level) + FLOOR;
    let tread_count = flight.treads.len() * TREADS_PER_TILE;
    let tread_depth = 1.0 / TREADS_PER_TILE as f32;
    let rise = (upper - lower) / tread_count as f32;
    let first = ground(flight.treads[0]) - origin - direction * 0.5;
    let finish = if let Some(skin) = common {
        skin.stair_riser()
    } else if metal {
        mix_color(wall.accent, [0.38, 0.43, 0.43], 0.77)
    } else {
        mix_color(finish.color, [0.48, 0.32, 0.22], 0.47)
    };
    let trim = common.map_or_else(
        || mix_color(wall.accent, [0.25, 0.30, 0.30], 0.70),
        super::apartment_commons::Skin::rail,
    );
    let mut last_top = lower;
    for index in 0..tread_count {
        let at = first + direction * (tread_depth * (index as f32 + 0.5));
        let top = if kind == BuildingKind::Hotel {
            lower
                + (upper - lower)
                    * sandbox_world::compat_math::flight_rise(
                        (index as f32 + 0.5) / tread_count as f32,
                        true,
                    )
        } else {
            lower + (index + 1) as f32 * rise
        };
        let riser_height = top - last_top + 0.055;
        last_top = top;
        mesh.surface_oriented_box(
            at + Vec3::Y * (top - riser_height * 0.5),
            Vec3::new(0.78, riser_height, tread_depth),
            rotation,
            finish,
         Surface::Oak,);
        if let Some(skin) = common {
            skin.stair_tread(
                mesh,
                at + Vec3::Y * (top + 0.0015),
                direction,
                across,
                tread_depth,
            );
        }
        let nose = at - direction * (tread_depth * 0.35) + Vec3::Y * (top + 0.003);
        mesh.surface_oriented_box(nose, Vec3::new(0.79, 0.014, 0.048), rotation, trim, Surface::Oak);
    }
    for side in [-0.42, 0.42] {
        let low = first + across * side + Vec3::Y * lower;
        let high = low + direction * (tread_count as f32 * tread_depth) + Vec3::Y * (upper - lower);
        rail_segment(mesh, low, high, 0.09, trim);
        rail_segment(
            mesh,
            low + Vec3::Y * 0.72,
            high + Vec3::Y * 0.72,
            0.054,
            trim,
        );
        for t in [0.0, 0.5, 1.0] {
            let at = low.lerp(high, t);
            mesh.surface_box(at + Vec3::Y * 0.36, Vec3::new(0.065, 0.72, 0.065), trim, Surface::Oak);
        }
    }
}

fn rail_segment(mesh: &mut Batch, a: Vec3, b: Vec3, thickness: f32, tint: Tint) {
    let segment = b - a;
    let rotation = Quat::from_rotation_arc(Vec3::Z, segment.normalize());
    mesh.surface_oriented_box(
        a.midpoint(b),
        Vec3::new(thickness, thickness, segment.length()),
        rotation,
        tint,
     Surface::Oak,);
}

fn mark_landing(mesh: &mut Batch, at: Vec3, direction: Vec3, ascending: bool) {
    let marker = if ascending {
        [0.91, 0.61, 0.29]
    } else {
        [0.47, 0.73, 0.67]
    };
    let rotation = Quat::from_rotation_y(direction.x.atan2(direction.z));
    let at = at + Vec3::Y * 0.022;
    for side in [-1.0, 1.0] {
        let arrow = rotation * Quat::from_rotation_y(-side * 0.70);
        mesh.surface_oriented_box(
            at + rotation * Vec3::new(0.12 * side, 0.0, -0.02),
            Vec3::new(0.055, 0.018, 0.32),
            arrow,
            color(marker, 1.12),
         Surface::Oak,);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{
        RoomKind,
        storeys::{FloorCell, StoreyPosition},
    };

    #[test]
    fn private_ward_caps_join_the_wall_and_follow_the_actual_door_leaf() {
        let entrance = Point::new(-48, 72);
        for (dx, dy) in SIDES {
            let hall = Point::new(entrance.x + dx, entrance.y + dy);
            let wing = Point::new(entrance.x + dy, entrance.y - dx);
            let mut cells = vec![
                FloorCell {
                    point: hall,
                    kind: FloorCellKind::Room(RoomKind::Circulation),
                },
                FloorCell {
                    point: entrance,
                    kind: FloorCellKind::Door,
                },
                FloorCell {
                    point: wing,
                    kind: FloorCellKind::Wall,
                },
            ];
            cells.sort_by_key(|c| c.point);
            let floor = FloorPlan {
                level: 1,
                cells,
                props: Vec::new(),
                edges: Vec::new(),
            };
            let hidden = [entrance, wing].into();
            let doors = [entrance].into();
            let toward = Vec3::new(dx as f32, 0., dy as f32);
            let across = Vec3::new(dy as f32, 0., -dx as f32);
            for kit in ["coastal", "survey"].map(|id| Kit::builtin(id).unwrap()) {
                for open in [false, true] {
                    let opened = if open {
                        [StoreyPosition {
                            point: entrance,
                            level: 1,
                        }]
                        .into()
                    } else {
                        BTreeSet::new()
                    };
                    let mut mesh = Batch::default();
                    covered_ward(
                        &mut mesh,
                        &floor,
                        (&hidden, &BTreeSet::new()),
                        &doors,
                        -ground(entrance),
                        &kit,
                        &opened,
                    );
                    let faces: Vec<_> = mesh
                        .positions
                        .chunks_exact(4)
                        .map(|f| {
                            let mut lo = Vec3::splat(f32::INFINITY);
                            let mut hi = Vec3::splat(f32::NEG_INFINITY);
                            for &vertex in f {
                                let p = Vec3::from_array(vertex);
                                let local = Vec3::new(p.dot(across), p.y, p.dot(toward));
                                lo = lo.min(local);
                                hi = hi.max(local);
                            }
                            (lo, hi)
                        })
                        .collect();
                    let hits = |x: f32, y: f32, near: f32, far: f32| {
                        faces.iter().any(|(a, b)| {
                            a.x < x && x < b.x && a.y < y && y < b.y && a.z > near && b.z < far
                        })
                    };
                    assert_eq!(hits(0., 0.9, 0.3, 0.6), !open);
                    assert!(hits(0., 0.9, -0.5, -0.45)); // A dark reveal behind an open threshold.
                    assert!(hits(1., 0.9, 0.49, 0.51)); // Public-facing wall below its cap.
                    assert!(hits(0., 1.9, 0.49, 0.51)); // Continuous fascia over the door.
                    assert!(faces.iter().any(|(a, b)| a.x < 0.
                        && b.x > 0.
                        && a.z < 0.
                        && b.z > 0.
                        && a.y > 1.95
                        && b.y < 1.97));
                }
            }
        }
    }
    #[test]
    fn clinical_foreground_caps_remain_opaque_with_a_closed_step_to_the_full_height_bay() {
        let clipped = Point::new(0, 0);
        let far = Point::new(1, 0);
        let hidden = [clipped, far].into();
        let floor = FloorPlan {
            level: 1,
            cells: vec![],
            props: vec![],
            edges: vec![],
        };
        let mut batch = Batch::default();
        covered_ward(
            &mut batch,
            &floor,
            (&hidden, &[clipped].into()),
            &BTreeSet::new(),
            -ground(clipped),
            &Kit::default(),
            &BTreeSet::new(),
        );
        let mut caps = Vec::new();
        let mut opaque_step = false;
        for face in batch.positions.chunks_exact(4) {
            let points = face.iter().map(|p| Vec3::from_array(*p));
            let lo = points.clone().fold(Vec3::splat(f32::INFINITY), Vec3::min);
            let hi = points.fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
            if (hi - lo).abs_diff_eq(Vec3::new(1., 0., 1.), 0.001) {
                caps.push((lo.x, lo.y));
            }
            if lo.abs_diff_eq(Vec3::new(0.5, 0.78, -0.5), 0.001)
                && hi.abs_diff_eq(Vec3::new(0.5, 1.96, 0.5), 0.001)
            {
                opaque_step = true;
            }
        }
        assert_eq!(caps, [(-0.5, 0.78), (0.5, 1.96)]);
        assert!(opaque_step);
    }

    #[test]
    fn upper_tower_support_keeps_the_podium_terrace_below_the_cut() {
        let kit = Kit::default();
        let plan = super::super::tower::fixture();
        let footprint = plan.tiles.iter().copied().collect::<HashSet<_>>();
        let mut facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            731,
        )
        .unwrap();
        let origin = ground(plan.id);
        let opened = BTreeSet::new();
        let view = StoreyView {
            building: &plan,
            storeys: plan.resolved_storeys.as_deref().unwrap(),
            level: 6,
            render_origin: plan.id.chunk().origin(),
            seed: 731,
            opened: &opened,
            industry: None,
            studio: None,
            hotel: None,
            attached: None,
            fringe: None,
            fringe_doors: [false; 2],
            shop_access: None,
            shop_doors: [false; 2],
            flat_room: None,
            view_sign: Point::new(1, 1),
            gallery_unit: None,
            room_focus: plan.id,
            clinical_view: None,
            estate: None,
            tract: None,
            industry_doors: [false; 2],
            pad_y: 0.0,
        };
        let mut support = Batch::default();
        assemble_support(
            &mut support,
            &view,
            origin,
            &footprint,
            &mut facade,
            &kit,
            (None, None),
        );
        let top = support
            .positions
            .iter()
            .map(|point| point[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((top - (FLOOR + storey_elevation(plan.kind, view.level))).abs() < 0.0001);
        let trim_height = FLOOR + storey_elevation(plan.kind, 2) + 0.26;
        assert!(support.positions.iter().any(|point| {
            (point[1] - trim_height).abs() < 0.0001 && (point[2] + 0.5).abs() < 0.0001
        }));
    }

    #[test]
    fn apartment_cutaway_support_keeps_terraces_and_uses_inset_walls() {
        let kit = Kit::default();
        let plan = super::super::apartment_setback::fixture();
        let footprint = plan.tiles.iter().copied().collect::<HashSet<_>>();
        let mut facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            731,
        )
        .unwrap();
        let storeys = plan.resolved_storeys.as_deref().unwrap();
        let origin = ground(plan.id);
        let opened = BTreeSet::new();
        let view = StoreyView {
            building: &plan,
            storeys,
            level: 3,
            render_origin: plan.id.chunk().origin(),
            seed: 731,
            opened: &opened,
            industry: None,
            studio: None,
            hotel: None,
            attached: None,
            fringe: None,
            fringe_doors: [false; 2],
            shop_access: None,
            shop_doors: [false; 2],
            flat_room: None,
            view_sign: Point::new(1, 1),
            gallery_unit: None,
            room_focus: plan.id,
            clinical_view: None,
            estate: None,
            tract: None,
            industry_doors: [false; 2],
            pad_y: 0.0,
        };
        let mut support = Batch::default();
        assemble_support(
            &mut support,
            &view,
            origin,
            &footprint,
            &mut facade,
            &kit,
            (None, None),
        );
        let height_for = |level| FLOOR + storey_elevation(plan.kind, level);
        let has_deck = |point: Point, level| {
            let center = ground(point) - origin;
            support.positions.chunks_exact(4).any(|face| {
                face.iter()
                    .all(|p| (p[1] - height_for(level)).abs() < 0.0001)
                    && [0, 2].into_iter().all(|axis| {
                        face.iter()
                            .any(|p| (p[axis] - center[axis] - 0.5).abs() < 0.0001)
                            && face
                                .iter()
                                .any(|p| (p[axis] - center[axis] + 0.5).abs() < 0.0001)
                    })
            })
        };
        assert!(has_deck(Point::new(0, -5), 2));
        assert!(has_deck(Point::new(0, -2), 3));
        assert!(!has_deck(Point::new(0, 1), 4));
        let inset = ground(Point::new(0, -2)) - origin;
        assert!(support.positions.chunks_exact(4).any(|face| {
            face.iter().all(|p| (p[2] - (inset.z - 0.5)).abs() < 0.0001)
                && face.iter().any(|p| (p[1] - height_for(2)).abs() < 0.0001)
                && face.iter().any(|p| (p[1] - height_for(3)).abs() < 0.0001)
        }));
        assert!(
            support
                .positions
                .iter()
                .all(|p| p[1] <= height_for(3) + 0.26)
        );
    }

    #[test]
    fn slab_leaves_the_stair_hole_and_meets_the_ascending_tread() {
        let kit = Kit::builtin("survey").unwrap();
        let slab_finish = kit.style(Role::Floor);
        let wall = kit.style(Role::Wall);
        let kind = BuildingKind::Apartment;
        let upper = storey_elevation(kind, 1) + FLOOR;
        let mut slab = Batch::default();
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 1,
            cells: (0..5)
                .map(|x| FloorCell {
                    point: Point::new(x, 0),
                    kind: if x == 0 || x == 4 {
                        FloorCellKind::Room(RoomKind::Circulation)
                    } else {
                        FloorCellKind::Opening
                    },
                })
                .collect(),
            props: Vec::new(),
        };
        let flight = StairFlight {
            lower: StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
            upper: StoreyPosition {
                point: Point::new(4, 0),
                level: 1,
            },
            treads: [Point::new(1, 0), Point::new(2, 0), Point::new(3, 0)],
        };
        assemble_floor(
            &mut slab,
            &floor,
            Vec3::Y * upper,
            &kit,
            None,
            (&[flight], &[]),
            |_| false,
        );
        let floor_centers: Vec<_> = slab
            .positions
            .chunks_exact(4)
            .filter(|face| face.iter().all(|position| position[1] == upper))
            .map(|face| face.iter().map(|p| p[0]).sum::<f32>() / 4.0)
            .collect();
        assert_eq!(floor_centers, [0.0, 4.0]);
        let mut stairs = Batch::default();
        assemble_flight(
            &mut stairs,
            &flight,
            kind,
            Vec3::ZERO,
            slab_finish,
            wall,
            (false, None),
        );
        assert!(stairs.positions.iter().any(|position| {
            (position[0] - 3.5).abs() < 0.0001 && (position[1] - upper).abs() < 0.0001
        }));
    }

    #[test]
    fn cellar_constructs_signed_floor_and_opening_without_a_grade_lid() {
        let kit = Kit::builtin("survey").unwrap();
        let id = Point::new(-1, -2);
        let kind = BuildingKind::House;
        let tiles = (-2..4)
            .flat_map(|x| (-3..2).map(move |y| Point::new(x, y)))
            .collect::<Vec<_>>();
        let treads = [Point::new(-1, 0), Point::new(0, 0), Point::new(1, 0)];
        let door = Point::new(2, -2);
        let fixture = Point::new(3, -2);
        let floor = |level| FloorPlan {
            edges: Vec::new(),
            level,
            cells: tiles
                .iter()
                .copied()
                .map(|point| FloorCell {
                    point,
                    kind: if level == 0 && treads.contains(&point) {
                        FloorCellKind::Opening
                    } else if level == -1 && point == door {
                        FloorCellKind::Door
                    } else {
                        FloorCellKind::Room(RoomKind::Storage)
                    },
                })
                .collect(),
            props: if level == -1 {
                vec![worldgen::PropSlot {
                    point: fixture,
                    role: worldgen::PropRole::Shelf,
                    facing: 0,
                }]
            } else {
                Vec::new()
            },
        };
        let storeys = BuildingStoreys {
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
            id,
            floors: vec![floor(-1), floor(0)],
            stairs: vec![StairFlight {
                lower: StoreyPosition {
                    point: Point::new(-2, 0),
                    level: -1,
                },
                upper: StoreyPosition {
                    point: Point::new(2, 0),
                    level: 0,
                },
                treads,
            }],
        };
        let building = BuildingPlan {
            id,
            kind,
            storeys: 1,
            door: id,
            supply: Point::new(1, -1),
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let no_open_doors = BTreeSet::new();
        let view = |level| StoreyView {
            building: &building,
            storeys: &storeys,
            level,
            render_origin: id.chunk().origin(),
            seed: 42,
            opened: &no_open_doors,
            industry: None,
            studio: None,
            hotel: None,
            attached: None,
            fringe: None,
            fringe_doors: [false; 2],
            shop_access: None,
            shop_doors: [false; 2],
            flat_room: None,
            view_sign: Point::new(1, 1),
            gallery_unit: None,
            room_focus: building.id,
            clinical_view: None,
            estate: None,
            tract: None,
            industry_doors: [false; 2],
            pad_y: 0.0,
        };
        let grade = StoreyGeometry::assemble(
            &view(0),
            super::super::Furnishings {
                clinical: None,
                dressing: None,
                workshop: false,
                venue: None,
                kit: &kit,
                live: false,
                school: None,
            },
            StoreySupport::default(),
            None,
            None,
            &[],
            None,
        );
        let cellar = StoreyGeometry::assemble(
            &view(-1),
            super::super::Furnishings {
                clinical: None,
                dressing: None,
                workshop: false,
                venue: None,
                kit: &kit,
                live: false,
                school: None,
            },
            StoreySupport::default(),
            None,
            None,
            &[],
            None,
        );
        let low = storey_elevation(kind, -1) + FLOOR;
        let origin = ground(id);
        assert!(grade.mesh.positions.iter().any(|vertex| vertex[1] == low));
        for hole in treads {
            let middle = ground(hole) - origin;
            let covered = grade.mesh.positions.chunks_exact(4).any(|face| {
                face.iter().all(|p| p[1] == FLOOR)
                    && [0, 2].into_iter().all(|axis| {
                        face.iter().any(|p| p[axis] == middle[axis] - 0.5)
                            && face.iter().any(|p| p[axis] == middle[axis] + 0.5)
                    })
            });
            assert!(!covered);
        }
        assert_eq!(cellar.props.len(), 1);
        assert_eq!(
            cellar.props[0].origin,
            ground(fixture) - origin + Vec3::Y * low
        );
        assert!(cellar.mesh.positions.iter().any(|p| p[1] == low));
        assert!(cellar.mesh.positions.iter().any(|p| p[1] == FLOOR));
        let opened = BTreeSet::from([StoreyPosition {
            point: door,
            level: -1,
        }]);
        let opened_view = StoreyView {
            opened: &opened,
            ..view(-1)
        };
        let open_cellar = StoreyGeometry::assemble(
            &opened_view,
            super::super::Furnishings {
                clinical: None,
                dressing: None,
                workshop: false,
                venue: None,
                kit: &kit,
                live: false,
                school: None,
            },
            StoreySupport::default(),
            None,
            None,
            &[],
            None,
        );
        assert_ne!(cellar.mesh.positions, open_cellar.mesh.positions);
    }
}
