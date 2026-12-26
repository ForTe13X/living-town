//! Building geometry, exterior level shells, regional facades, and interior/doorway tiles.
use super::*;

/// Authentic `0.18 m` recessed architectural window reveal depth (`0.16–0.22 m` target band)
/// emitted on near/mid regional & fallback facade openings (`facade.rs`).
pub(crate) const FACADE_OPENING_REVEAL_DEPTH_M: f32 = 0.18;
/// Projecting weathered sloped stone sill overhang (`+5.0 cm` past jamb face) paired with a dark
/// under-sill shadow drip groove.
pub(crate) const FACADE_OPENING_SILL_PROJECTION_M: f32 = 0.05;

/// Emit genuine `18 cm` recessed architectural reveal geometry around a `RegionalFacade` opening:
/// dressed left/right stone jamb reveals, dark-shadowed top soffit overhang, projecting sloped
/// stone sill (`+5 cm` past jambs) with dark under-sill shadow drip, clean architectural lintel
/// header, and parallax `Surface::FacadeGlass` interior backing behind non-shopfront sashes.
pub(super) fn emit_recessed_facade_opening_surround(
    batch: &mut Batch,
    face: &FacadeFace,
    opening: Opening,
    frame: Tint,
    glazing: Tint,
    lod: Lod,
    has_balcony: bool,
) {
    if lod == Lod::Far {
        return;
    }
    let detail = face.outward_detail(batch);
    let at = |lx: f32, ly: f32, lz: f32| face.base + face.rotation * Vec3::new(lx, ly, lz);
    let shade = |t: Tint, k: f32| [t[0] * k, t[1] * k, t[2] * k, 1.0];
    let w = opening.width;
    let h = opening.height;
    let cy = opening.center;
    let hw = w * 0.5;
    let hh = h * 0.5;

    // Outward wall face is at `z = -0.50` (`-Z` outward); glazing sits at `z = -0.451`.
    // Dressed stone jambs span `-0.451 .. -0.631` (`FACADE_OPENING_REVEAL_DEPTH_M = 0.18 m` deep).
    let glass_z = -0.451_f32;
    let outer_z = glass_z - FACADE_OPENING_REVEAL_DEPTH_M;
    let mid_z = 0.5 * (glass_z + outer_z);
    let jamb_w = (0.082_f32).min(((0.98 - w) * 0.5).max(0.052));
    let stone = shade(frame, 0.96);
    let soffit_dark = color([0.055, 0.060, 0.068], 1.0);
    let cheek_dark = color([0.095, 0.102, 0.114], 1.0);
    let drip_dark = color([0.065, 0.070, 0.078], 1.0);

    // 1. Left/right dressed stone jamb reveals + recessed dark inner cheeks.
    for sign in [-1.0_f32, 1.0] {
        detail.surface_oriented_box(
            at(sign * (hw + jamb_w * 0.5 - 0.008), cy, mid_z),
            Vec3::new(jamb_w, h + 0.06, FACADE_OPENING_REVEAL_DEPTH_M),
            face.rotation,
            stone,
            Surface::TowerDressedStone,
        );
        detail.surface_oriented_box(
            at(sign * (hw - 0.012), cy, mid_z + 0.004),
            Vec3::new(0.028, h - 0.01, FACADE_OPENING_REVEAL_DEPTH_M - 0.008),
            face.rotation,
            cheek_dark,
            Surface::ResidentialLimestone,
        );
    }

    // 2. Dark-shadowed top soffit overhang + clean architectural lintel header & cornice fillet.
    detail.surface_oriented_box(
        at(0.0, cy + hh - 0.014, mid_z),
        Vec3::new(w + 0.02, 0.044, FACADE_OPENING_REVEAL_DEPTH_M),
        face.rotation,
        soffit_dark,
        Surface::ResidentialLimestone,
    );
    let lintel_w = (w + jamb_w * 2.0 + 0.06).min(0.99);
    let lintel_d = FACADE_OPENING_REVEAL_DEPTH_M + 0.032;
    let lintel_z = glass_z - lintel_d * 0.5;
    detail.surface_oriented_box(
        at(0.0, cy + hh + 0.062, lintel_z),
        Vec3::new(lintel_w, 0.118, lintel_d),
        face.rotation,
        shade(frame, 1.04),
        Surface::TowerDressedStone,
    );
    detail.surface_oriented_box(
        at(0.0, cy + hh + 0.132, lintel_z - 0.012),
        Vec3::new((lintel_w + 0.04).min(0.995), 0.036, lintel_d + 0.024),
        face.rotation,
        shade(frame, 1.09),
        Surface::ResidentialLimestone,
    );

    // 3. Projecting sloped weathered stone sill (`+5 cm` past outer jamb face) + dark under-sill drip.
    if !has_balcony {
        let sill_d = FACADE_OPENING_REVEAL_DEPTH_M + FACADE_OPENING_SILL_PROJECTION_M;
        let sill_z = glass_z - sill_d * 0.5;
        let sill_w = (w + jamb_w * 2.0 + 0.05).min(0.99);
        let sill_y = cy - hh - 0.042;
        detail.surface_oriented_box(
            at(0.0, sill_y, sill_z),
            Vec3::new(sill_w, 0.078, sill_d),
            face.rotation,
            shade(frame, 1.06),
            Surface::TowerDressedStone,
        );
        // Sloped outward water-shedding wash top catching sunlit specular edge.
        let slope_rot = face.rotation * Quat::from_rotation_x(-0.14);
        detail.surface_oriented_box(
            at(0.0, sill_y + 0.034, sill_z - 0.008),
            Vec3::new(sill_w - 0.016, 0.022, sill_d * 0.92),
            slope_rot,
            shade(frame, 1.12),
            Surface::ResidentialLimestone,
        );
        // Crisp dark under-sill shadow drip undercut.
        let drip_d = FACADE_OPENING_REVEAL_DEPTH_M + 0.022;
        detail.surface_oriented_box(
            at(0.0, sill_y - 0.048, glass_z - drip_d * 0.5),
            Vec3::new(sill_w - 0.03, 0.028, drip_d),
            face.rotation,
            drip_dark,
            Surface::ResidentialLimestone,
        );
    }

    // 4. Deep parallax `Surface::FacadeGlass` interior backing seated cleanly behind the window sash
    //    (`z = -0.404`, in front of flat grey recess backing `-0.388` and behind curtains `-0.412`).
    if !matches!(opening.sash, Sash::Stocked | Sash::Domestic | Sash::Privacy) {
        let pw = (w - 0.09).max(0.24) * 0.5;
        let ph = (h - 0.09).max(0.24) * 0.5;
        let pane_z = -0.404_f32;
        let p = |x: f32, y: f32| at(x, cy + y, pane_z);
        let pane_top = [
            (glazing[0] * 0.65 + 0.06).clamp(0.06, 0.44),
            (glazing[1] * 0.65 + 0.09).clamp(0.08, 0.44),
            (glazing[2] * 0.65 + 0.12).clamp(0.10, 0.48),
            1.0,
        ];
        let pane_bot = shade(pane_top, 0.72);
        detail.projected_surface_face_colors(
            [p(pw, -ph), p(-pw, -ph), p(-pw, ph), p(pw, ph)],
            [pane_bot, pane_bot, pane_top, pane_top],
            Surface::FacadeGlass,
            super::surfaces::SurfaceProjection {
                origin: p(pw, ph),
                u: face.rotation * Vec3::NEG_X,
                v: Vec3::NEG_Y,
            },
        );
    }
}

/// Crisp matte charcoal-black architectural poché cut-plane albedo (LINDEN style, rendered via
/// existing PBR `Surface::Concrete` handle with `0` new untextured `StandardMaterial`s).
pub(super) const LINDEN_POCHE_RGB: [f32; 3] = [0.025, 0.028, 0.032];
/// Raised back/side cutaway wall height (`m`) for crisp architectural-model room legibility.
pub(super) const CUTAWAY_BACK_WALL_H: f32 = 1.48;
/// Stepped camera-facing front cutaway wall height (`m`) keeping foreground furniture clear.
pub(super) const CUTAWAY_FRONT_WALL_H: f32 = 0.96;
/// Interior partition cutaway wall height (`m`) matching architectural model proportions.
pub(super) const CUTAWAY_PARTITION_H: f32 = 1.28;

#[derive(Default)]
pub(super) struct BuildingGeometry {
    pub(super) retail_sign: Option<retail_front::Front>,
    pub(super) room_faces: surfaces::SurfaceBatches,
    pub(super) interior_lights: Vec<work_block::office::Light>,
    pub(super) party_walls: std::collections::BTreeMap<(Point, i8), Batch>,
    pub(super) exterior: ExteriorLevels,
    pub(super) cutaway: Batch,
    pub(super) interior: Batch,
    pub(super) models: Vec<ModelPlacement>,
    pub(super) exterior_models: Vec<ModelPlacement>,
    pub(super) exterior_imports: Vec<ImportedFixture>,
    pub(super) trade_interior: Vec<tract_trade::Placement>,
    pub(super) interior_imports: Vec<ImportedFixture>,
    pub(super) trade_exterior: Vec<tract_trade::Placement>,
}

/// Foundations, entry surrounds, and ground facade stay in the base batch.
/// A roof is indexed by the number of storeys below it.
#[derive(Default)]
pub(super) struct ExteriorLevels {
    pub(super) ordinary_shop: bool,
    pub(super) workshop_height: Option<f32>,
    pub(super) ground: Batch,
    pub(super) raised: Vec<Batch>,
}

impl ExteriorLevels {
    pub(super) fn new(storeys: u8) -> Self {
        Self {
            ordinary_shop: false,
            workshop_height: None,
            ground: Batch::default(),
            raised: (0..storeys).map(|_| Batch::default()).collect(),
        }
    }

    pub(super) fn at(&mut self, level: u8) -> &mut Batch {
        if level == 0 {
            &mut self.ground
        } else {
            &mut self.raised[usize::from(level) - 1]
        }
    }

    pub(super) fn prebuild(&mut self, live: bool, origin: Point) {
        super::weathering::bake_batch_vertical_ao(&mut self.ground, 0.0);
        self.ground.prebuild(live, origin);
        for batch in &mut self.raised {
            batch.prebuild(live, origin);
        }
    }

    pub(super) fn attach(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        (root, origin): (Entity, Point),
        cutaway_state: (Point, Option<Point>),
    ) {
        let (building, active) = cutaway_state;
        let storeys = self.raised.len() as u8;
        let regional = storeys > 0;
        for (level, mut batch) in std::iter::once(self.ground).chain(self.raised).enumerate() {
            if !batch.has_any_content() {
                continue;
            }
            if level == 0 && batch.prebuilt.is_none() {
                super::weathering::bake_batch_vertical_ao(&mut batch, 0.0);
            }
            let bounds = if regional { batch.bounds() } else { None };
            let attach = |commands: &mut Commands, entity, bounds: Option<Aabb>| {
                mark_cutaway(commands, entity, building, false, active);
                if let Some(height) = self.workshop_height {
                    commands
                        .entity(entity)
                        .insert(workshop_section::StreetSection::new(
                            origin,
                            level as u8,
                            storeys,
                            height,
                        ));
                }
                if self.ordinary_shop && self.workshop_height.is_none() && level == 1 {
                    commands
                        .entity(entity)
                        .insert(retail_front::sight::Roof::new(origin));
                }
                if regional && let Some(bounds) = bounds {
                    commands.entity(entity).insert((
                        RegionalOccluder {
                            level: level as i8,
                            storeys,
                        },
                        bounds,
                    ));
                }
            };
            if let Some(prebuilt_surfaces) = batch.prebuilt_surfaces.take() {
                surfaces::spawn_prebuilt_meshes(
                    prebuilt_surfaces,
                    commands,
                    meshes,
                    assets,
                    root,
                    attach,
                );
            } else if assets.live.is_some() {
                batch
                    .extract_surfaces()
                    .spawn(commands, meshes, assets, root, origin, attach);
            }
            if batch.has_any_content()
                && let Some(entity) = batch.spawn(commands, meshes, assets, root)
            {
                attach(commands, entity, bounds);
            }
        }
    }
}

impl BuildingGeometry {
    pub(super) fn assemble(
        plan: &BuildingPlan,
        world: &Sandbox,
        coord: ChunkCoord,
        lod: Lod,
        cfg: &assets::ChunkBuildConfig,
        sites: (Option<IndustrialSite>, Option<FringeSite>),
        reserve: Option<&worldgen::regional::RetailReservePlan>,
    ) -> Self {
        if let WorldSource::Region(region) = world.worldgen() {
            if let Some(unit) = region.nts_micro_at_building(plan.id) {
                return super::nts_micro::build_unit_geometry(world, unit, coord);
            }
            if let Some(site) = region.third_place_at_building(plan.id) {
                return super::third_places::build_site_geometry(world, site, coord);
            }
            if let Some(site) = region.modular_variant_at_building(plan.id) {
                return super::modular_venues::build_variant_geometry(world, site, coord);
            }
        }
        let (industry_site, fringe_site) = sites;
        let kit = &cfg.kit;
        let furnishings = cfg.furnishings(world, plan).at_floor(0, lod);
        let hall = neighborhood_hall::at(world, plan.id)
            .and_then(|site| neighborhood_hall::HallView::new(site, furnishings.school));
        let training = vocational::at(world, plan.id);
        let upper = plan.resolved_storeys.as_ref().and_then(|s| s.floor(1));
        let hall_upper = hall.as_ref().and(upper);
        let campus = campus_shell::fitted(world, plan);
        let lift = hospital_lift::layout(world, plan.id);
        let compound = tract_trade::compound(world, plan.id);
        let fitted = (plan.kind == BuildingKind::Shop && compound.is_none())
            .then(|| world.shop_access_at(plan.id))
            .flatten();
        let footprint = plan
            .tiles
            .iter()
            .copied()
            .filter(|p| {
                !fitted
                    .as_ref()
                    .is_some_and(|a| a.is_exterior_stair_cell(*p, 0))
            })
            .collect::<HashSet<_>>();
        let origin = ground(coord.origin());
        let floor = kit.style(Role::Floor);
        let wall = kit.style(Role::Wall);
        let door = kit.style(Role::Door);
        let mut facade = RegionalFacade::new(plan, &footprint, wall, door, world.seed());
        if cfg.live
            && let Some(facade) = &mut facade
        {
            facade.fit_tower_windows(world, plan);
            facade.retail = retail_front::Front::for_world(plan, world);
            if let Some(elevation) = highstreet_facade::at(world, plan.id) {
                facade.upper_front =
                    upper_windows::Facades::for_highstreet(plan, world.seed(), elevation);
                facade.highstreet = Some(elevation.clone());
            }
        }
        let studio = StudioDoors::for_building(world, plan);
        let is_studio = studio.is_some();
        if let (Some(doors), Some(facade)) = (studio, &mut facade) {
            facade.dress_studio(plan, doors);
        }
        let tract_parcel = tract::parcel(world, plan.id);
        let service = hall.is_some()
            || training.is_some()
            || tract_parcel
                .is_some_and(|parcel| parcel.kind == worldgen::regional::TractParcelKind::Service)
            || (compound.is_some() && plan.kind == BuildingKind::Shop);
        if let (Some(parcel), Some(facade)) = (tract_parcel, &mut facade) {
            tract::dress(parcel, facade, kit, world.seed());
        }
        if let (Some(site), Some(facade)) = (fringe_site, &mut facade) {
            fringe::dress_facade(site, facade, kit, world.seed());
        }
        let bay = world.attached_bay_at(plan.id);
        if let (Some(bay), Some(facade)) = (bay, facade.as_mut()) {
            attached::dress(bay, facade, kit);
        }
        if let (Some(facade), Some(school)) = (&mut facade, furnishings.school) {
            design::dress_facade(facade, school);
        }
        let house_finish = (cfg.live && bay.is_none() && !is_studio)
            .then(|| house_finish::HouseFinish::for_world(world, plan))
            .flatten();
        if let (Some(facade), Some(finish)) = (&mut facade, house_finish) {
            finish.paint(facade);
        }
        if cfg.live
            && let Some(facade) = &mut facade
            && plan.kind == BuildingKind::Shop
            && frontage::fitted_planting(world, plan.kind)
            && facade.highstreet.is_none()
            && !is_studio
            && tract_parcel.is_none()
            && compound.is_none()
            && bay.is_none()
            && fringe_site.is_none()
        {
            let (dx, dz) = SIDES[facade.street_face];
            facade.window_boxes = [-4, -3, -2, 2, 3, 4]
                .into_iter()
                .map(|x| Point::new(plan.door.x - x * dz, plan.door.y + x * dx))
                .filter(|&wall| {
                    let outside = Point::new(wall.x + dx, wall.y + dz);
                    footprint.contains(&wall)
                        && !footprint.contains(&outside)
                        && matches!(
                            world.tile(outside),
                            Tile {
                                terrain: Terrain::Pavement,
                                feature: None,
                                ..
                            }
                        )
                        && matches!(world.worldgen(), WorldSource::Region(region)
                            if !region.parking_pavement_at(outside)
                            && region.residential_front_walk_at(outside).is_none())
                })
                .collect();
        }
        if let (Some(facade), Some(hall)) = (&mut facade, &hall) {
            hall.facade(facade);
        }
        let lobby = compound.is_some_and(|c| plan.id == c.lobby);
        let compact_lobby_side = highstreet_facade::compact_lobby_side(compound, plan.door);
        let receiving = (world.generation_version()
            >= worldgen::regional::HIGHSTREET_ENTRY_REGION_GENERATOR_VERSION)
            .then(|| {
                highstreet_facade::receiving_at(facade.as_ref()?.highstreet.as_ref()?, compound?)
            })
            .flatten();
        let storeys = facade.as_ref().map_or(0, |facade| facade.storeys);
        if (lobby || hall_upper.is_some())
            && let Some(facade) = &mut facade
        {
            // The parcel pass below handles grade. These upper plates have their own perimeter.
            facade.storeys = 1;
        }
        let mut bounds = RoofProfile::from_plan(plan, kit, facade.as_ref());
        if let Some(finish) = house_finish {
            finish.finish_gable(&mut bounds);
        }
        let compact = fringe_site
            .and_then(|site| compact::Envelope::from_plan(site, plan))
            .or_else(|| {
                let parcel = tract_parcel?;
                compact::Envelope::from_program(parcel.forward, parcel.compact_family()?, plan)
            })
            .map(|roof| {
                let forward = fringe_site
                    .map(|site| site.forward)
                    .or_else(|| tract_parcel.map(|parcel| parcel.forward));
                match house_finish.zip(forward) {
                    Some((finish, forward)) => finish.compact(roof, forward),
                    None => roof,
                }
            });
        let domestic = (is_studio
            || bay.is_some()
            || compact.is_some()
            || lobby
            || tract_parcel.is_some() && plan.kind == BuildingKind::Apartment)
            .then(|| compact::Finishes::new(kit));
        let apartment = facade
            .as_ref()
            .filter(|_| !lobby)
            .and_then(|facade| apartment_setback::ApartmentExterior::from_plan(plan, facade));
        let maintenance_deck = apartment
            .as_ref()
            .and_then(|_| roof_service::for_plan(plan));
        let detached = facade
            .as_ref()
            .and_then(|facade| detached::DetachedExterior::from_plan(plan, kit, facade))
            .map(|shell| shell.with_house_finish(house_finish));
        let industrial = industry_site.map(|site| industry::IndustrialShell::new(site, plan, kit));
        let workcells = industry_site.and_then(industry::workcells::Fit::new);
        if (detached.is_some() || compact.is_some())
            && let Some(facade) = &mut facade
        {
            facade.storeys = 1;
        }
        let partitions = plan
            .resolved_storeys
            .as_deref()
            .and_then(|plan| plan.floor(0));
        let commercial_entry = cfg
            .live
            .then(|| commercial_entry::for_world(world, plan))
            .flatten();
        let fitted_apartment_side = cfg
            .live
            .then(|| commercial_entry::apartment_side(world, plan))
            .flatten();
        if let (Some(facade), Some(access), Some(grade)) = (&mut facade, &fitted, partitions) {
            facade.dress_shop(access, grade, wall, door, world.seed());
        }
        let mut output = Self {
            retail_sign: facade
                .as_ref()
                .and_then(|f| f.retail.clone())
                .filter(|_| plan.door.chunk() == coord),
            exterior: ExteriorLevels {
                ordinary_shop: facade.as_ref().is_some_and(|f| f.retail.is_some()),
                workshop_height: facade
                    .as_ref()
                    .filter(|f| f.storeys > 1 && pottery::shop(world, plan).is_some())
                    .map(|f| f.storey_height),
                ..ExteriorLevels::new(storeys)
            },
            ..default()
        };
        let postal = postal::branch(world, plan.id);
        let print_room = library_print::room(world, plan.id);
        if let Some(print_room) = print_room {
            output.retail_sign = None;
            if lod != Lod::Far
                && let Some(floor) = partitions
                && let Some(facade) = &facade
                && let Some(sign) = library_print::plaque(
                    print_room,
                    floor,
                    coord,
                    origin,
                    facade.storey_height,
                    furnishings.school,
                )
            {
                output.exterior_imports.push(sign);
            }
        }
        if lod != Lod::Far
            && let Some(postal) = postal
            && let Some(plaque) = postal::plaque(
                postal,
                partitions,
                coord,
                origin,
                world.generation_version(),
                furnishings.school,
            )
        {
            output.exterior_imports.push(plaque);
        }

        if let Some((hall, upper)) = hall.as_ref().zip(hall_upper) {
            neighborhood_hall::upper::exterior(
                hall,
                upper,
                &mut output.exterior,
                &bounds,
                coord,
                lod,
            );
        }
        if let (Some(workcells), Some(floor)) = (&workcells, partitions) {
            workcells.floor(&mut output, floor, coord, lod, furnishings.live);
        }
        if let Some((site, floor)) = industry_site
            .filter(|site| furnishings.live && site.has_stockist_floor())
            .zip(partitions)
        {
            industry::stockist::floor(&mut output, site, floor, coord, lod);
        }
        let reserve = reserve.filter(|_| lod != Lod::Far);
        if let Some(reserve) = reserve {
            retail_reserve::fixtures(&mut output, reserve, coord);
        }
        let reserve_rack_at = |point| {
            reserve.is_some_and(|fit| fit.racks.iter().any(|rack| rack.slot.point == point))
        };
        let preserves = preserves_market::site(world, plan.id).filter(|_| lod != Lod::Far);
        if let Some(market) = preserves {
            output.interior_imports.extend(preserves_market::fixtures(
                market,
                coord.origin(),
                coord,
            ));
        }
        let dry_fixture_at =
            |point| preserves.is_some_and(|market| preserves_market::replaces(market, point));
        let sales = partitions
            .filter(|_| furnishings.live && lod != Lod::Far)
            .and_then(|floor| retail_sales::fit(world, plan, floor, kit));
        if let Some(sales) = &sales {
            output.interior_imports.extend(
                sales
                    .slots
                    .iter()
                    .filter(|slot| slot.point.chunk() == coord && !dry_fixture_at(slot.point))
                    .filter_map(|slot| {
                        retail_sales::placement(
                            sales,
                            slot,
                            ground(slot.point) - origin + Vec3::Y * FLOOR,
                        )
                    }),
            );
        }
        let grocery = partitions
            .filter(|_| furnishings.live && lod != Lod::Far)
            .and_then(|_| compound_grocery::fit(world, plan));
        if let Some(fit) = &grocery {
            output.interior_imports.extend(compound_grocery::fixtures(
                fit,
                coord.origin(),
                |point| point.chunk() == coord,
            ));
        }
        let grocery_at = |point| {
            dry_fixture_at(point)
                || grocery
                    .as_ref()
                    .is_some_and(|fit| compound_grocery::replaces(fit, point))
        };
        let sales_shelf_at = |point| {
            grocery_at(point)
                || sales
                    .as_ref()
                    .is_some_and(|fit| fit.slots.iter().any(|slot| slot.point == point))
        };
        if let Some(compound) = compound {
            tract_trade::receiving_fixture(&mut output.trade_exterior, compound, plan, coord, lod);
            if lobby && let Some(facade) = facade.as_ref() {
                tract_trade::upper_shell(&mut output.exterior, plan, facade, coord, lod);
            }
            if lod != Lod::Far
                && let Some(floor) = partitions
            {
                tract_trade::fixtures(
                    &mut output.trade_interior,
                    world,
                    plan.id,
                    floor,
                    coord.origin(),
                    |point| point.chunk() == coord && !reserve_rack_at(point) && !grocery_at(point),
                );
            }
        }
        if let Some(shop) = pottery::shop(world, plan) {
            workshop_front::fit(
                &mut output.exterior,
                shop,
                coord,
                bounds.eave,
                storeys,
                wall,
            );
        }
        if let Some(site) = fringe_site.filter(|site| site.id.chunk() == coord) {
            fringe::porch(&mut output.exterior.ground, site, origin, kit);
        }
        if let Some(parcel) = tract_parcel.filter(|parcel| {
            hall.is_none()
                && parcel.id.chunk() == coord
                && output.retail_sign.is_none()
                && compact_lobby_side.is_none()
                && commercial_entry.is_none_or(|entry| !entry.postal)
        }) {
            if worldgen::regional::venue::twin::is_twin(plan) {
                twin_cinema_front::draw(
                    &mut output.exterior.ground,
                    ground(parcel.id) - origin + Vec3::Y * FLOOR,
                    parcel.forward,
                    world.door_open(plan.door),
                    lod,
                );
            } else if matches!(world.worldgen(), WorldSource::Region(region) if region.urban_cinema_access(plan.id).is_some())
            {
                twin_cinema_front::draw_neighborhood(
                    &mut output.exterior.ground,
                    ground(parcel.id) - origin + Vec3::Y * FLOOR,
                    parcel.forward,
                    world.door_open(plan.door),
                    lod,
                );
            } else {
                let fitted_house = plan.kind == BuildingKind::House
                    && parcel.id == plan.door
                    && plan.storeys == 1
                    && world.generation_version()
                        >= worldgen::regional::POSTAL_COLLECTION_REGION_GENERATOR_VERSION
                    && partitions
                        .and_then(|floor| commercial_entry::supported_side(floor, plan.door))
                        == Some(tract::front(parcel.forward));
                let fitted = house_finish.is_some_and(|finish| {
                    finish.hood(
                        &mut output.exterior.ground,
                        plan,
                        origin,
                        tract::front(parcel.forward),
                    )
                });
                if !fitted {
                    if fitted_house {
                        tract::house_hood(&mut output.exterior.ground, parcel, origin, kit);
                    } else {
                        tract::shelter(&mut output.exterior.ground, parcel, origin, kit);
                    }
                }
            }
        }

        let display = fitted
            .as_ref()
            .zip(partitions)
            .and_then(|(a, f)| shop_service::ShopDisplay::at(world.generation_version(), a, f));
        if let Some(display) = display.as_ref().filter(|s| s.wall.chunk() == coord) {
            output.exterior_models.push(display.condenser(origin));
            display.brackets(&mut output.exterior.ground, origin, kit);
        }
        if let Some(a) = fitted
            .as_ref()
            .filter(|a| a.kind == worldgen::regional::ShopAccessKind::ExteriorStair)
            && let Some(stack) = &plan.resolved_storeys
            && let Some(flight) = stack.stairs.first()
            && flight.lower.point.chunk() == coord
        {
            storeys::outside_flight(
                &mut output.exterior.ground,
                flight,
                origin,
                kit,
                shop_service::rear_court(a),
                a.third_dwelling_door.is_some(),
            );
            if let Some(upper) = upper {
                storeys::outside_gallery(
                    &mut output.exterior.ground,
                    a,
                    upper,
                    flight,
                    origin,
                    kit,
                );
            }
        }
        if let (Some(bay), Some(facade), Some(stack)) = (
            bay.filter(|b| b.compact),
            facade.as_ref(),
            plan.resolved_storeys.as_ref(),
        ) {
            for floor in &stack.floors {
                let translation =
                    Vec3::Y * (FLOOR + f32::from(floor.level) * facade.storey_height) - origin;
                let walls = row_edges::RowWalls {
                    front_door: bay.door,
                    mirrored: bay.mirrored,
                    floor,
                    facade,
                    kit,
                    lod,
                };
                let include = |p: Point| p.chunk() == coord;
                let open = |point| {
                    world.door_open_at(worldgen::storeys::StoreyPosition {
                        point,
                        level: floor.level,
                    })
                };
                walls.exterior(&mut output, translation, coord, world, open);
                if floor.level == 0 {
                    walls.draw(
                        &mut output.cutaway,
                        translation,
                        true,
                        |p, q| {
                            include(p) && !residential_suite::is_partition(plan, floor.level, p, q)
                        },
                        open,
                    );
                } else {
                    let outline: HashSet<_> = floor.cells.iter().map(|c| c.point).collect();
                    for cell in floor.cells.iter().filter(|c| include(c.point)) {
                        let p = cell.point;
                        attached::roof(
                            output.exterior.at(2),
                            bay,
                            (p, exterior_faces(&outline, p)),
                            ground(p) - origin + Vec3::Y * FLOOR,
                            facade,
                            kit,
                            lod,
                        );
                    }
                }
            }
        }
        if let (true, Some(floor), Some(facade)) = (is_studio, partitions, facade.as_ref()) {
            row_edges::RowWalls {
                front_door: plan.door,
                mirrored: false,
                floor,
                facade,
                kit,
                lod,
            }
            .draw(
                &mut output.cutaway,
                Vec3::Y * FLOOR - origin,
                true,
                |p, q| {
                    p.chunk() == coord && !residential_suite::is_partition(plan, floor.level, p, q)
                },
                |p| world.door_open(p),
            );
        }
        let campus_shell = plan
            .resolved_storeys
            .as_deref()
            .zip(facade.as_ref())
            .filter(|_| campus)
            .map(|(stack, facade)| campus_shell::Shell {
                stack,
                lift: lift.map_or(&[], |lift| lift.shaft.as_slice()),
                facade,
                kit,
                origin,
                lod,
            });
        if let Some(shell) = &campus_shell {
            shell.draw(
                FacadeOutput::Levels(&mut output.exterior),
                plan.storeys as i8,
                |p| p.chunk() == coord,
                |at| world.door_open_at(at),
            );
        }
        for &point in plan.tiles.iter().filter(|point| point.chunk() == coord) {
            if let (Some(shell), Some(grade)) = (&campus_shell, partitions) {
                if !lift.is_some_and(|lift| lift.contains(point)) {
                    shell.ground_cutaway(
                        &mut output.cutaway,
                        grade,
                        point,
                        grade.cell(point) == Some(FloorCellKind::Door) && world.door_open(point),
                    );
                }
                continue;
            }
            let tile = world.tile(point);
            let base = ground(point) - origin + Vec3::Y * FLOOR;
            if fitted
                .as_ref()
                .is_some_and(|a| a.is_exterior_stair_cell(point, 0))
            {
                for m in [&mut output.exterior.ground, &mut output.cutaway] {
                    if let Some(a) = fitted.as_ref().filter(|a| shop_service::rear_court(a)) {
                        shop_service::pavement(m, a, point, base, kit);
                        continue;
                    }
                    m.horizontal(
                        base + Vec3::Y * 0.012,
                        Vec2::splat(0.99),
                        mix_color(floor.accent, [0.48, 0.45, 0.39], 0.73),
                    );
                }
                continue;
            }
            let gallery = fitted
                .as_ref()
                .filter(|a| a.has_shared_gallery())
                .zip(upper);
            let column = apartment
                .as_ref()
                .map(|shell| shell.column(point))
                .or_else(|| {
                    let (access, floor) = gallery?;
                    let height = |p: Point| {
                        if !footprint.contains(&p) {
                            0
                        } else if floor.cell(p).is_some_and(|c| c != FloorCellKind::Opening)
                            && !access.is_exterior_stair_cell(p, 1)
                        {
                            2
                        } else {
                            1
                        }
                    };
                    Some(apartment_setback::Column {
                        floors: height(point),
                        neighbors: SIDES
                            .map(|(dx, dy)| height(Point::new(point.x + dx, point.y + dy))),
                    })
                });
            let outer = column.map_or_else(
                || exterior_faces(&footprint, point),
                |column| column.exterior_at(0),
            );
            let is_door = !is_studio && tile.feature == Some(Feature::Door);
            if tile.feature == Some(Feature::Wall)
                && let (Some(access), Some(facade)) = (
                    fitted.as_ref().filter(|a| shop_service::rear_court(a)),
                    &facade,
                )
            {
                shop_service::lane_wall(
                    &mut output.exterior,
                    access,
                    point,
                    base,
                    facade.storey_height,
                    kit,
                );
            }
            let shed_tile = industry::ShellTile {
                point,
                base,
                outer,
                door: is_door,
            };
            if bay.is_some_and(|b| b.compact) {
                tile_foundation(
                    &mut output.exterior.ground,
                    base,
                    outer,
                    color(floor.color, 0.74),
                );
                tile_foundation(&mut output.cutaway, base, outer, color(floor.color, 0.74));
                continue;
            }
            if let (Some(bay), Some(facade), Some(upper)) = (bay, facade.as_ref(), upper) {
                attached::roof(
                    output.exterior.at(2),
                    bay,
                    (point, outer),
                    base,
                    facade,
                    kit,
                    lod,
                );
                attached::wall(
                    output.exterior.at(1),
                    bay,
                    upper,
                    (point, outer),
                    base + Vec3::Y * facade.storey_height,
                    facade,
                    lod,
                );
            } else if let Some((shell, facade)) = compact.as_ref().zip(facade.as_ref()) {
                shell.tile(&mut output.exterior, point, base, lod, kit, facade);
            } else if let Some(shed) = industrial {
                shed.roof(output.exterior.at(storeys), shed_tile, lod);
            } else if let Some((shell, column)) = apartment.as_ref().zip(column) {
                let cap = output.exterior.at(column.floors);
                let service = maintenance_deck
                    .as_ref()
                    .filter(|deck| deck.deck.level == column.floors as i8);
                if !service.is_some_and(|deck| deck.head.opening.contains(&point)) {
                    shell.cap(&bounds, cap, point, base, column, lod);
                }
                if let Some(service) = service {
                    let mut roof_imports = Vec::new();
                    roof_service::dress(
                        cap,
                        &mut roof_imports,
                        service,
                        point,
                        base + Vec3::Y * storey_elevation(plan.kind, service.deck.level),
                        (origin, kit),
                    );
                    cap.imported_fittings.extend(roof_imports);
                }
            } else if let Some(column) = column.filter(|_| gallery.is_some()) {
                if column.floors == 2 {
                    if let Some(house) = facade.as_ref().and_then(|f| f.gallery_house.as_ref()) {
                        house.roof(
                            output.exterior.at(2),
                            point,
                            base + Vec3::Y * bounds.eave,
                            column.exterior_at(1),
                            lod,
                        );
                    } else {
                        bounds.tile(
                            output.exterior.at(2),
                            point,
                            base,
                            column.exterior_at(1),
                            lod,
                        );
                    }
                } else if let Some(facade) = facade.as_ref() {
                    let h = facade.storey_height;
                    output.exterior.at(1).box_at(
                        base + Vec3::Y * (h - 0.13),
                        Vec3::new(1., 0.20, 1.),
                        color(kit.style(Role::Roof).color, 0.93),
                    );
                }
            } else if let Some(upper) = hall_upper {
                if upper.cell(point).is_none() {
                    bounds.tile(output.exterior.at(1), point, base, outer, lod);
                }
            } else if let Some((shell, facade)) = detached.as_ref().zip(facade.as_ref()) {
                shell.tile(&mut output.exterior, point, base, outer, lod, facade);
            } else if compound.is_none()
                || !matches!(world.worldgen(), WorldSource::Region(r)
                if r.tract_compound_owner_on(point, 1).is_some())
            {
                bounds.tile(
                    output.exterior.at(if lobby { 1 } else { storeys }),
                    point,
                    base,
                    outer,
                    lod,
                );
            }
            tile_foundation(
                &mut output.exterior.ground,
                base,
                outer,
                color(floor.color, 0.74),
            );
            tile_foundation(&mut output.cutaway, base, outer, color(floor.color, 0.74));
            if let Some(shed) = industrial {
                for level in 0..storeys {
                    shed.wall(output.exterior.at(level), shed_tile, level, lod);
                }
            } else if let Some(facade) = &facade {
                let grade = is_studio || is_door || tile.feature == Some(Feature::Wall);
                if let (Some(bay), Some(floor)) = (bay, partitions) {
                    attached::wall(
                        &mut output.exterior.ground,
                        bay,
                        floor,
                        (point, outer),
                        base,
                        facade,
                        lod,
                    );
                } else if compact.is_some()
                    && let Some(floor) = partitions
                {
                    compact::exterior_wall(
                        &mut output.exterior.ground,
                        floor,
                        point,
                        base,
                        outer,
                        facade,
                        lod,
                    );
                } else if let Some(mut column) = column {
                    if let Some((access, floor)) = gallery
                        && access
                            .dwelling_doors()
                            .chain(access.gallery_hall_door)
                            .any(|door| door.point == point)
                        && let Some(side) = SIDES.iter().position(|&(dx, dy)| {
                            let q = Point::new(point.x + dx, point.y + dy);
                            access.is_exterior_stair_cell(q, 1)
                                && floor.cell(q) == Some(FloorCellKind::Room(RoomKind::Circulation))
                        })
                    {
                        column.neighbors[side] = 2;
                        if let Some(house) = &facade.gallery_house {
                            let h = facade.storey_height;
                            let face = FacadeFace {
                                base,
                                rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                            };
                            face.wall(output.exterior.at(0), 0., h, house.finish.brick);
                            house.portal(
                                output.exterior.at(1),
                                base + Vec3::Y * h,
                                side,
                                access.dwelling_doors().position(|d| d.point == point),
                                world.door_open_at(StoreyPosition { point, level: 1 }),
                            );
                        } else {
                            storefront::gallery_plaque(
                                output.exterior.at(1),
                                base,
                                side,
                                facade.storey_height,
                                access
                                    .second_dwelling_door
                                    .is_some_and(|d| d.point == point),
                            );
                            storefront::gallery_entry(
                                &mut output.exterior,
                                base,
                                side,
                                facade.storey_height,
                                kit,
                                world.door_open_at(StoreyPosition { point, level: 1 }),
                            );
                        }
                    }
                    facade.draw_tile(
                        FacadeOutput::Levels(&mut output.exterior),
                        point,
                        base,
                        FacadeShape::Column { column, grade },
                        lod,
                        is_door,
                    );
                } else if let Some(access) = fitted.as_ref().filter(|a| {
                    a.kind == worldgen::regional::ShopAccessKind::ExteriorStair
                        && (a.dwelling_door.point == point
                            || a.second_dwelling_door
                                .is_some_and(|door| door.point == point))
                }) && let Some(side) = SIDES.iter().position(|&(dx, dy)| {
                    let q = Point::new(point.x + dx, point.y + dy);
                    access.is_exterior_stair_cell(q, 1)
                        && upper.and_then(|f| f.cell(q))
                            == Some(FloorCellKind::Room(RoomKind::Circulation))
                }) {
                    let mut others = outer;
                    others[side] = false;
                    facade.exterior_tile(&mut output.exterior, point, base, others, lod, is_door);
                    storefront::gallery_entry(
                        &mut output.exterior,
                        base,
                        side,
                        facade.storey_height,
                        kit,
                        world.door_open_at(StoreyPosition { point, level: 1 }),
                    );
                } else if grade {
                    facade.exterior_tile(&mut output.exterior, point, base, outer, lod, is_door);
                }
            }
            match tile.feature {
                Some(Feature::Wall) => {
                    if let Some(training) = training
                        && lod != Lod::Far
                        && vocational::draw_board(&mut output.cutaway, training, point, base)
                    {
                        continue;
                    }
                    if let Some(hall) = &hall {
                        hall.street_wall(&mut output.exterior.ground, point, base, outer);
                    }
                    if let Some(facade) = &facade {
                        if let Some(floor) = partitions {
                            cutaway_partition(
                                &mut output.cutaway,
                                floor,
                                point,
                                base,
                                outer,
                                facade,
                            );
                        } else {
                            facade.cutaway_wall(&mut output.cutaway, base, outer);
                        }
                    } else {
                        let detail = visual_sample(world.seed(), point);
                        wall_tile(&mut output.exterior.ground, base, outer, wall, lod, detail);
                        low_wall(&mut output.cutaway, base, outer, wall);
                    }
                }
                Some(Feature::Door) => {
                    if let Some(training) = training.filter(|site| point == site.entrance) {
                        vocational::draw_entrance(&mut output.exterior.ground, training, base);
                    }
                    if let Some((hall, facing)) = hall
                        .as_ref()
                        .and_then(|hall| hall.door_side(point, outer).map(|side| (hall, side)))
                        && let Some(facade) = &facade
                    {
                        let opening = Entry {
                            base,
                            facing,
                            exterior: true,
                            wall,
                            door,
                            open: world.door_open(point),
                        };
                        hall.entry(
                            &mut output.exterior.ground,
                            &mut output.cutaway,
                            &opening,
                            facade.storey_height,
                            lod,
                        );
                        continue;
                    }
                    if point == plan.door
                        && let Some(side) = compact_lobby_side
                    {
                        let opening = Entry {
                            base,
                            facing: side,
                            exterior: true,
                            wall,
                            door,
                            open: world.door_open(point),
                        };
                        highstreet_facade::compact_lobby_entry(
                            &mut output.exterior.ground,
                            &mut output.cutaway,
                            &opening,
                            facade.as_ref().map_or(wall.size[1], |f| f.storey_height),
                            lod,
                        );
                        continue;
                    }
                    let kitchen_side = fringe_site
                        .zip(partitions)
                        .and_then(|(site, floor)| compact::kitchen_side(site, floor, point));
                    let resident = facade
                        .as_ref()
                        .and_then(|facade| facade.resident_portal)
                        .and_then(|portal| portal.entry(point).map(|entry| (portal, entry)));
                    let storefront = facade
                        .as_ref()
                        .and_then(|facade| facade.storefront)
                        .and_then(|shop| {
                            [0, 2].into_iter().find_map(|side| {
                                shop.door_skin(point, side).map(|skin| (side, skin))
                            })
                        });
                    let receiving = receiving.filter(|entry| entry.anchor == point);
                    let opening = Entry {
                        base,
                        facing: receiving
                            .map(|entry| entry.side)
                            .or_else(|| industrial.and_then(|shed| shed.door_side(point)))
                            .or(kitchen_side)
                            .or_else(|| resident.map(|(_, (side, _))| side))
                            .or_else(|| storefront.map(|(side, _)| side))
                            .or_else(|| outer.iter().position(|&edge| edge))
                            .unwrap_or_else(|| {
                                partitions.map_or(0, |floor| partition_door_face(floor, point))
                            }),
                        exterior: receiving.is_some() || outer.contains(&true),
                        wall,
                        door,
                        open: world.door_open(point),
                    };
                    let height = facade
                        .as_ref()
                        .map_or(wall.size[1], |facade| facade.storey_height);
                    let signed_shell = partitions.is_some()
                        && world.generation_version()
                            >= worldgen::regional::COMPACT_TRADE_REGION_GENERATOR_VERSION;
                    let collection_door = postal
                        .and_then(|branch| branch.collection.as_ref())
                        .filter(|fit| fit.door == point && opening.exterior)
                        .map(|_| design::school(world, plan.id));
                    let apartment_entry = (point == plan.door
                        && opening.exterior
                        && fitted_apartment_side == Some(opening.facing))
                    .then(|| design::school(world, plan.id));
                    let solid_entry = (opening.exterior
                        && signed_shell
                        && commercial_entry::fits_solid_height(
                            plan.kind,
                            plan.storeys,
                            world.generation_version(),
                        )
                        && receiving.is_none()
                        && bay.is_none()
                        && industrial.is_none()
                        && kitchen_side.is_none()
                        && resident.is_none()
                        && storefront.is_none()
                        && collection_door.is_none()
                        && commercial_entry.is_none_or(|_| point != plan.door)
                        && facade.as_ref().is_some_and(|facade| {
                            facade.highstreet.is_none()
                                && facade.storey_height > commercial_entry::SOLID_HEAD
                        })
                        && partitions
                            .and_then(|floor| commercial_entry::supported_side(floor, point))
                            == Some(opening.facing))
                    .then(|| design::school(world, plan.id));
                    if opening.exterior || !signed_shell {
                        if let Some(entry) = receiving
                            && let Some(facade) = &facade
                        {
                            let face = FacadeFace {
                                base,
                                rotation: Quat::from_rotation_y(-FRAC_PI_2 * entry.side as f32),
                            };
                            highstreet_entry::receiving(
                                face.outward_detail(&mut output.exterior.ground),
                                &face,
                                facade,
                                opening.open,
                                entry,
                                kit.fixture_tier,
                                lod,
                            );
                        } else if let Some(bay) = bay.filter(|_| opening.exterior) {
                            attached::entry(
                                bay,
                                &opening,
                                &mut output.exterior.ground,
                                height,
                                lod,
                                point == bay.door,
                            );
                        } else if let Some(shed) = industrial {
                            shed.door(&mut output.exterior.ground, &opening, point, lod);
                        } else if kitchen_side.is_some() {
                            compact::kitchen_entry(
                                &opening,
                                &mut output.exterior.ground,
                                height,
                                lod,
                            );
                        } else if let Some((portal, (_, skin))) = resident {
                            opening.draw_with_skin(&mut output.exterior.ground, height, lod, skin);
                            portal.shelter(&mut output.exterior.ground, base, height, lod);
                            portal.threshold(&mut output.exterior.ground, base);
                        } else if let Some((_, skin)) = storefront {
                            opening.draw_with_skin(&mut output.exterior.ground, height, lod, skin);
                        } else if let Some(school) = collection_door
                            && let Some(facade) = &facade
                        {
                            if let Some(label) = commercial_entry::draw_collection_door(
                                &mut output.exterior.ground,
                                &opening,
                                facade,
                                school,
                                lod,
                            ) {
                                output.exterior_imports.push(label);
                            }
                        } else if let Some(entry) = commercial_entry.filter(|_| point == plan.door)
                            && let Some(facade) = &facade
                        {
                            commercial_entry::draw(
                                entry,
                                &mut output.exterior.ground,
                                &opening,
                                facade,
                                lod,
                            );
                        } else if let Some(school) = apartment_entry
                            && let Some(facade) = &facade
                        {
                            commercial_entry::draw_apartment(
                                &mut output.exterior.ground,
                                &opening,
                                facade,
                                school,
                                lod,
                            );
                        } else if let Some(school) = solid_entry
                            && let Some(facade) = &facade
                        {
                            commercial_entry::draw_solid(
                                &mut output.exterior.ground,
                                &opening,
                                facade,
                                school,
                                plan.kind,
                                lod,
                            );
                        } else {
                            let grade = &mut output.exterior.ground;
                            let target = if signed_shell
                                && facade.as_ref().is_some_and(|f| f.highstreet.is_some())
                            {
                                FacadeFace {
                                    base,
                                    rotation: Quat::from_rotation_y(
                                        -FRAC_PI_2 * opening.facing as f32,
                                    ),
                                }
                                .outward_detail(grade)
                            } else {
                                grade
                            };
                            opening.draw(target, height, lod);
                        }
                    }
                    if let Some(bay) = bay.filter(|_| opening.exterior) {
                        attached::entry(
                            bay,
                            &opening,
                            &mut output.cutaway,
                            0.25,
                            lod,
                            point == bay.door,
                        );
                    } else if kitchen_side.is_some() {
                        compact::kitchen_entry(&opening, &mut output.cutaway, 0.25, lod);
                    } else if let Some((portal, (_, skin))) = resident {
                        opening.draw_with_skin(
                            &mut output.cutaway,
                            CUTAWAY_FRONT_WALL_H,
                            lod,
                            skin,
                        );
                        portal.threshold(&mut output.cutaway, base);
                    } else if let Some(school) = collection_door {
                        commercial_entry::collection_slice(
                            &mut output.cutaway,
                            &opening,
                            school,
                            lod,
                        );
                    } else if let Some(entry) = commercial_entry.filter(|_| point == plan.door) {
                        commercial_entry::draw_slice(entry, &mut output.cutaway, &opening, lod);
                    } else if let Some(school) = apartment_entry {
                        commercial_entry::apartment_slice(&mut output.cutaway, &opening, school);
                    } else if let Some(school) = solid_entry {
                        commercial_entry::solid_slice(
                            &mut output.cutaway,
                            &opening,
                            school,
                            plan.kind,
                        );
                    } else {
                        let door_cut_h = if opening.exterior {
                            CUTAWAY_FRONT_WALL_H
                        } else {
                            CUTAWAY_PARTITION_H
                        };
                        opening.draw(&mut output.cutaway, door_cut_h, lod);
                    }
                }
                Some(Feature::Supply) if facade.is_some() => {
                    supply(&mut output.interior, base, kit.style(Role::Supply), lod);
                }
                _ => {}
            }
        }

        if let Some(print_room) = print_room {
            if lod != Lod::Far
                && let Some(partitions) = partitions
            {
                library_print::furnish(
                    &mut output,
                    print_room,
                    partitions,
                    coord,
                    origin,
                    kit,
                    furnishings.school,
                );
            }
        } else if let Some(postal) = postal {
            if lod != Lod::Far
                && let Some(partitions) = partitions
            {
                postal::interior(
                    &mut output,
                    postal,
                    partitions,
                    coord,
                    origin,
                    postal::dressing_school(world, plan.id),
                );
            }
        } else if let Some(finishes) = &domestic
            && let Some(partitions) = partitions
        {
            for cell in partitions
                .cells
                .iter()
                .filter(|cell| cell.point.chunk() == coord)
            {
                if let FloorCellKind::Room(kind) = cell.kind {
                    finishes.floor(
                        &mut output.interior,
                        ground(cell.point) - origin + Vec3::Y * (FLOOR + 0.008),
                        cell.point,
                        kind,
                        lod,
                    );
                }
            }
            for slot in partitions.props.iter().filter(|slot| {
                slot.role != PropRole::BedFoot
                    && slot.point.chunk() == coord
                    && !reserve_rack_at(slot.point)
                    && !sales_shelf_at(slot.point)
            }) {
                compact::place_fixture(
                    &mut output.interior,
                    &mut output.models,
                    partitions,
                    slot,
                    ground(slot.point) - origin + Vec3::Y * FLOOR,
                    finishes,
                    furnishings,
                );
            }
        } else if (service || campus)
            && let Some(partitions) = partitions
        {
            let admissions = admissions::at(world, plan);
            for cell in partitions
                .cells
                .iter()
                .filter(|cell| cell.point.chunk() == coord)
            {
                if let FloorCellKind::Room(room) = cell.kind {
                    let at = ground(cell.point) - origin + Vec3::Y * (FLOOR + 0.006);
                    if plan.kind == BuildingKind::Hospital {
                        clinical::floor(
                            &mut output.interior,
                            partitions,
                            cell.point,
                            at,
                            room,
                            floor,
                            lod,
                        );
                    } else if !furnishings.live
                        || hall.is_none()
                            && training.is_none()
                            && world.tract_shop_kind(plan.id).is_none()
                    {
                        tract::service_floor(&mut output.interior, at, room, floor, lod);
                    }
                }
            }
            admissions::signs(&mut output.interior, admissions, coord, origin, lod);
            if lod != Lod::Far {
                let porcelain = color([0.82, 0.82, 0.75], 1.0);
                for slot in partitions
                    .props
                    .iter()
                    .filter(|slot| slot.role != PropRole::BedFoot && slot.point.chunk() == coord)
                {
                    if reserve_rack_at(slot.point)
                        || sales_shelf_at(slot.point)
                        || tract_trade::replaces(world, plan.id, partitions, slot)
                    {
                        continue;
                    }
                    if let Some(fixture) = admissions::fixture(admissions, slot, origin) {
                        output.interior_imports.push(fixture);
                        continue;
                    }
                    let role = fixture_role(slot.role);
                    let placement = ModelPlacement {
                        role,
                        origin: ground(slot.point) - origin + Vec3::Y * FLOOR,
                        rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
                        scale: 1.0,
                    };
                    if let Some(studio) = training
                        && vocational::draw_fixture(
                            &mut output.interior,
                            studio,
                            slot.point,
                            placement.origin,
                            lod == Lod::Near,
                        )
                    {
                        continue;
                    }
                    if hall.as_ref().is_some_and(|hall| {
                        hall.fixture(
                            &mut output.interior,
                            partitions.cell(slot.point),
                            slot,
                            placement.origin,
                        )
                    }) {
                        continue;
                    }
                    if furnishings.live
                        && plan.kind == BuildingKind::Hospital
                        && clinical::equipment(
                            &mut output.models,
                            kit,
                            partitions,
                            slot,
                            placement.origin,
                        )
                    {
                        continue;
                    }
                    if furnishings.place(
                        &mut output.interior,
                        &mut output.models,
                        partitions.cell(slot.point),
                        slot,
                        placement.origin,
                    ) {
                        continue;
                    }
                    if partitions.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Bath))
                        && matches!(role, Role::Chair | Role::Counter)
                    {
                        civic::washroom_fixture(
                            &mut output.interior,
                            placement,
                            [
                                porcelain,
                                color(floor.color, 0.85),
                                color(wall.accent, 1.06),
                            ],
                        );
                    } else if kit.style(role).model.is_some() {
                        output.models.push(placement);
                    } else {
                        fixture(&mut output.interior, placement, kit.style(role));
                    }
                }
            }
        } else if fitted.is_some()
            && let Some(partitions) = partitions
        {
            let goods = world.shop_goods_at(plan.id);
            for cell in partitions
                .cells
                .iter()
                .filter(|cell| cell.point.chunk() == coord)
            {
                if let FloorCellKind::Room(kind) = cell.kind {
                    storefront::shop_floor(
                        &mut output.interior,
                        ground(cell.point) - origin + Vec3::Y * (FLOOR + 0.006),
                        cell.point,
                        kind,
                        floor,
                        lod,
                    );
                }
            }
            if lod != Lod::Far {
                for slot in partitions
                    .props
                    .iter()
                    .filter(|slot| slot.role != PropRole::BedFoot && slot.point.chunk() == coord)
                {
                    if reserve_rack_at(slot.point)
                        || sales_shelf_at(slot.point)
                        || tract_trade::replaces(world, plan.id, partitions, slot)
                    {
                        continue;
                    }
                    let role = fixture_role(slot.role);
                    let placement = ModelPlacement {
                        role,
                        origin: ground(slot.point) - origin + Vec3::Y * FLOOR,
                        rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
                        scale: 1.0,
                    };
                    if display.as_ref().is_some_and(|s| s.goods == slot.point) {
                        output.models.push(ModelPlacement {
                            role: Role::MarketCrates,
                            ..placement
                        });
                        continue;
                    }
                    let style = kit.style(role);
                    if furnishings.workshop
                        && let Some(import) = workshop_equipment::placement(
                            slot,
                            partitions.cell(slot.point),
                            placement.origin,
                        )
                    {
                        output.interior_imports.push(import);
                        continue;
                    }
                    if furnishings.place(
                        &mut output.interior,
                        &mut output.models,
                        partitions.cell(slot.point),
                        slot,
                        placement.origin,
                    ) {
                        continue;
                    }
                    if style.model.is_some() {
                        output.models.push(placement);
                    } else if let Some(FloorCellKind::Room(room)) = partitions.cell(slot.point)
                        && !shop_merchandise::fixture(
                            goods,
                            &mut output.interior,
                            placement,
                            room,
                            style,
                            slot.point,
                            lod,
                        )
                    {
                        fixture(&mut output.interior, placement, style);
                    }
                }
            }
        } else if lod != Lod::Far {
            for &(point, kind) in plan
                .room_tiles
                .iter()
                .filter(|(point, _)| point.chunk() == coord)
            {
                if kind != RoomKind::Circulation
                    && partitions.and_then(|floor| floor.cell(point))
                        != Some(FloorCellKind::Opening)
                {
                    interior_tile(&mut output.interior, ground(point) - origin, kind, floor);
                }
            }

            // Signed-floor plans are the stock and occupancy authority. Legacy
            // outposts carry equivalent grade slots and labels on the building.
            let props = if cfg.live {
                partitions.map_or(plan.props.as_slice(), |f| f.props.as_slice())
            } else {
                &plan.props
            };
            let racks = if furnishings.live {
                partitions.map_or_else(Default::default, |floor| {
                    industrial_racks::fit(world, plan, floor)
                })
            } else {
                Default::default()
            };
            let carton = carton_works::link(world, plan.id);
            for prop in props
                .iter()
                .filter(|prop| prop.role != PropRole::BedFoot && prop.point.chunk() == coord)
            {
                if carton.is_some_and(|link| carton_works::replaces(link, plan.id, prop.point))
                    || reserve_rack_at(prop.point)
                    || sales_shelf_at(prop.point)
                    || partitions
                        .is_some_and(|floor| tract_trade::replaces(world, plan.id, floor, prop))
                {
                    continue;
                }
                if let Some(support) = workcells
                    .as_ref()
                    .and_then(|workcells| workcells.placement(prop, origin))
                {
                    output.interior_imports.push(support);
                    continue;
                }
                if let Some(rack) = racks.get(&prop.point) {
                    industrial_racks::place(&mut output, *rack, origin);
                    continue;
                }
                if let Some(fixture) = industry_site
                    .filter(|_| furnishings.live)
                    .and_then(|site| industry::stockist::placement(site, prop, origin))
                {
                    output.interior_imports.push(fixture);
                    continue;
                }
                if furnishings.workshop
                    && let Some(import) = workshop_equipment::placement(
                        prop,
                        partitions.and_then(|floor| floor.cell(prop.point)),
                        ground(prop.point) - origin + Vec3::Y * FLOOR,
                    )
                {
                    output.interior_imports.push(import);
                    continue;
                }
                if let Some(shed) = industrial
                    && shed.draw_machine(
                        &mut output.interior,
                        prop,
                        ground(prop.point) - origin + Vec3::Y * FLOOR,
                        lod,
                        cfg.live,
                    )
                {
                    continue;
                }
                if super::r2_props::replaces_prop(world, plan, prop.point, prop.role) {
                    // Only suppress the kit mesh when `r2_props` mounts a bespoke replacement GLB
                    // on this exact tile so dressing props never float without a supporting surface.
                    continue;
                }
                if cfg.live {
                    let room = if let Some(floor) = partitions {
                        floor.cell(prop.point)
                    } else {
                        plan.room_tiles
                            .iter()
                            .find(|(p, _)| *p == prop.point)
                            .map(|(_, r)| FloorCellKind::Room(*r))
                    };
                    if furnishings.place(
                        &mut output.interior,
                        &mut output.models,
                        room,
                        prop,
                        ground(prop.point) - origin + Vec3::Y * FLOOR,
                    ) {
                        continue;
                    }
                }
                let role = fixture_role(prop.role);
                if lod == Lod::Mid && matches!(role, Role::Chair | Role::Lamp) {
                    continue;
                }
                output.models.push(ModelPlacement {
                    role,
                    origin: ground(prop.point) - origin + Vec3::Y * FLOOR,
                    rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing)),
                    scale: 1.0,
                });
            }
        }
        let surface_tops = (
            kit.style(Role::Table).size[1],
            kit.style(Role::Counter).size[1],
        );
        super::r2_props::populate_building(
            world,
            plan,
            coord,
            origin,
            lod,
            surface_tops,
            &mut output,
        );
        if lod == Lod::Near && plan.kind == BuildingKind::Apartment && plan.storeys >= 3 {
            let top_points: Vec<Point> = plan
                .resolved_storeys
                .as_deref()
                .and_then(|rs| {
                    let top_lvl = i8::try_from(plan.storeys - 1).ok()?;
                    let f = rs.floor(top_lvl)?;
                    (!f.cells.is_empty()).then(|| f.cells.iter().map(|c| c.point).collect())
                })
                .unwrap_or_else(|| plan.tiles.clone());
            if top_points.len() >= 15 {
                let min_x = top_points.iter().map(|p| p.x).min().unwrap_or(0);
                let max_x = top_points.iter().map(|p| p.x).max().unwrap_or(0);
                let min_y = top_points.iter().map(|p| p.y).min().unwrap_or(0);
                let max_y = top_points.iter().map(|p| p.y).max().unwrap_or(0);
                if (max_x - min_x) >= 4 && (max_y - min_y) >= 3 {
                    let cx = top_points.iter().map(|p| p.x as f32).sum::<f32>()
                        / top_points.len() as f32;
                    let cy = top_points.iter().map(|p| p.y as f32).sum::<f32>()
                        / top_points.len() as f32;
                    if let Some(&anchor) = top_points.iter().min_by(|a, b| {
                        let da = (a.x as f32 - cx).powi(2) + (a.y as f32 - cy).powi(2);
                        let db = (b.x as f32 - cx).powi(2) + (b.y as f32 - cy).powi(2);
                        da.total_cmp(&db)
                    }) && anchor.chunk() == coord
                    {
                        let roof_y = FLOOR + bounds.wall_top;
                        let yaw = if (max_x - min_x) >= (max_y - min_y) {
                            0.0
                        } else {
                            FRAC_PI_2
                        };
                        output.exterior_imports.push(ImportedFixture {
                            path: worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
                            pose: Transform::from_translation(
                                ground(anchor) - origin + Vec3::Y * roof_y,
                            )
                            .with_rotation(Quat::from_rotation_y(yaw)),
                        });
                    }
                }
            }
        }
        output
    }

    pub(super) fn prebuild(&mut self, live: bool, origin: Point) {
        self.room_faces.prebuild(origin, live);
        for batch in self.party_walls.values_mut() {
            batch.prebuild(live, origin);
        }
        self.exterior.prebuild(live, origin);
        super::weathering::bake_batch_vertical_ao(&mut self.cutaway, FLOOR);
        super::weathering::bake_batch_vertical_ao(&mut self.interior, FLOOR);
        self.cutaway.prebuild(live, origin);
        self.interior.prebuild(live, origin);
    }

    pub(super) fn attach(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        (root, origin): (Entity, Point),
        cutaway_state: (Point, Option<Point>),
        lod: Lod,
    ) {
        let (building, active) = cutaway_state;
        if let (Some(front), Some(live)) = (self.retail_sign, &assets.live) {
            front.attach(commands, &live.retail_signs, root, origin, active, building);
        }
        for ((other, level), batch) in self.party_walls {
            let bounds = batch.bounds();
            if let (Some(bounds), Some(entity)) =
                (bounds, batch.spawn(commands, meshes, assets, root))
            {
                mark_cutaway(commands, entity, building, false, active);
                commands.entity(entity).insert((
                    PartyWall(other),
                    RegionalOccluder {
                        level,
                        storeys: self.exterior.raised.len() as u8,
                    },
                    bounds,
                ));
            }
        }
        if !self.exterior_imports.is_empty() {
            let parent = commands
                .spawn((
                    Transform::IDENTITY,
                    ChildOf(root),
                    RegionalOccluder {
                        level: 0,
                        storeys: self.exterior.raised.len() as u8,
                    },
                ))
                .id();
            mark_cutaway(commands, parent, building, false, active);
            attach_imports(commands, parent, self.exterior_imports);
        }
        self.exterior
            .attach(commands, meshes, assets, (root, origin), cutaway_state);
        if !self.exterior_models.is_empty() || !self.trade_exterior.is_empty() {
            let parent = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
            mark_cutaway(commands, parent, building, false, active);
            let mut static_ext = Batch::default();
            for placement in self.exterior_models {
                if !super::append_static_fixture(&mut static_ext, assets, placement, lod) {
                    spawn_fixture(commands, meshes, assets, parent, placement, lod);
                }
            }
            static_ext.spawn(commands, meshes, assets, parent);
            for placement in self.trade_exterior {
                placement.spawn(commands, assets, parent);
            }
        }
        for (idx, lamp) in self.interior_lights.into_iter().enumerate() {
            let entity = commands
                .spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.92, 0.78),
                        intensity: lamp.lumens,
                        range: lamp.range,
                        radius: 0.42,
                        shadow_maps_enabled: idx < 4,
                        contact_shadows_enabled: true,
                        ..default()
                    },
                    Transform::from_translation(lamp.position),
                    ChildOf(root),
                ))
                .with_children(|children| {
                    children.spawn((
                        bevy::light::RectLight {
                            color: Color::srgb(0.96, 0.97, 1.0),
                            intensity: lamp.lumens * 0.42,
                            range: lamp.range,
                            width: 0.95,
                            height: 0.20,
                        },
                        Transform::IDENTITY.looking_at(Vec3::NEG_Y, Vec3::Z),
                    ));
                })
                .id();
            mark_cutaway(commands, entity, building, true, active);
        }
        self.room_faces.spawn(
            commands,
            meshes,
            assets,
            root,
            origin,
            |commands, entity, _| {
                mark_cutaway(commands, entity, building, true, active);
            },
        );
        if let Some(entity) = self.cutaway.spawn(commands, meshes, assets, root) {
            mark_cutaway(commands, entity, building, true, active);
        }

        // Check prebuilt/surface meshes too: `self.interior.prebuild()` empties `positions`.
        if self.interior.has_any_content()
            || !self.models.is_empty()
            || !self.trade_interior.is_empty()
            || !self.interior_imports.is_empty()
        {
            let interior = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
            mark_cutaway(commands, interior, building, true, active);
            self.interior.spawn(commands, meshes, assets, interior);
            let mut static_int = Batch::default();
            for placement in self.models {
                if !super::append_static_fixture(&mut static_int, assets, placement, lod) {
                    spawn_fixture(commands, meshes, assets, interior, placement, lod);
                }
            }
            static_int.spawn(commands, meshes, assets, interior);
            for placement in self.trade_interior {
                placement.spawn(commands, assets, interior);
            }
            attach_imports(commands, interior, self.interior_imports);
        }
    }
}

pub(in crate::assembly_view) fn cutaway_partition(
    batch: &mut Batch,
    floor: &FloorPlan,
    point: Point,
    base: Vec3,
    outer: [bool; 4],
    facade: &RegionalFacade,
) {
    // Architectural model interior partition (`1.28 m`) with crisp bright warm plaster,
    // dark-oak baseboard plinth, and matte charcoal-black LINDEN poché section cap.
    const HALF_WALL_H: f32 = CUTAWAY_PARTITION_H;
    const CAP_H: f32 = 0.056;
    const SKIRT_H: f32 = 0.115;
    let plaster_rgb = [
        facade.skin[0] * 0.24 + 0.68,
        facade.skin[1] * 0.24 + 0.66,
        facade.skin[2] * 0.24 + 0.61,
    ];
    let tint = color(plaster_rgb, 0.98);
    let skirt = color([0.36, 0.24, 0.16], 1.0);
    let cap = color(LINDEN_POCHE_RGB, 1.0);
    let center = base + Vec3::Y * (HALF_WALL_H * 0.5);
    let skirt_center = base + Vec3::Y * (SKIRT_H * 0.5 + 0.001);
    let cap_center = base + Vec3::Y * (HALF_WALL_H + CAP_H * 0.5 + 0.003);
    let neighbor = |dx, dy| floor.cell(Point::new(point.x + dx, point.y + dy));
    if outer.contains(&true) {
        facade.cutaway_wall(batch, base, outer);
        if outer.iter().filter(|&&edge| edge).count() == 1 {
            for (index, (dx, dy)) in SIDES.into_iter().enumerate() {
                if outer[index] && neighbor(-dx, -dy) == Some(FloorCellKind::Wall) {
                    let axis = Vec3::new(dx as f32, 0.0, dy as f32);
                    let size = Vec3::new(0.115, HALF_WALL_H, 0.115) + axis.abs() * 0.785;
                    let skirt_size = Vec3::new(0.136, SKIRT_H, 0.136) + axis.abs() * 0.785;
                    let cap_size = Vec3::new(0.140, CAP_H, 0.140) + axis.abs() * 0.785;
                    batch.surface_box(center - axis * 0.04, size, tint, Surface::UpperLimewash);
                    batch.surface_box(
                        skirt_center - axis * 0.04,
                        skirt_size,
                        skirt,
                        Surface::DoorTimber,
                    );
                    batch.surface_box(cap_center - axis * 0.04, cap_size, cap, Surface::Concrete);
                }
            }
        }
        return;
    }

    batch.surface_box(
        center,
        Vec3::new(0.115, HALF_WALL_H, 0.115),
        tint,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        skirt_center,
        Vec3::new(0.136, SKIRT_H, 0.136),
        skirt,
        Surface::DoorTimber,
    );
    batch.surface_box(
        cap_center,
        Vec3::new(0.140, CAP_H, 0.140),
        cap,
        Surface::Concrete,
    );
    for (dx, dy) in SIDES {
        if matches!(
            neighbor(dx, dy),
            Some(FloorCellKind::Wall | FloorCellKind::Door)
        ) {
            let axis = Vec3::new(dx as f32, 0.0, dy as f32);
            let size = Vec3::new(0.115, HALF_WALL_H, 0.115) + axis.abs() * 0.385;
            let skirt_size = Vec3::new(0.136, SKIRT_H, 0.136) + axis.abs() * 0.385;
            let cap_size = Vec3::new(0.140, CAP_H, 0.140) + axis.abs() * 0.385;
            batch.surface_box(center + axis * 0.25, size, tint, Surface::UpperLimewash);
            batch.surface_box(
                skirt_center + axis * 0.25,
                skirt_size,
                skirt,
                Surface::DoorTimber,
            );
            batch.surface_box(cap_center + axis * 0.25, cap_size, cap, Surface::Concrete);
        }
    }
}

pub(in crate::assembly_view) fn partition_door_face(floor: &FloorPlan, point: Point) -> usize {
    let walls = SIDES.map(|(dx, dy)| {
        usize::from(floor.cell(Point::new(point.x + dx, point.y + dy)) == Some(FloorCellKind::Wall))
    });
    usize::from(walls[0] + walls[2] > walls[1] + walls[3])
}

pub(super) fn mark_cutaway(
    commands: &mut Commands,
    entity: Entity,
    building: Point,
    inside: bool,
    active: Option<Point>,
) {
    let cutaway = Cutaway { building, inside };
    let visibility = cutaway.visibility(active);
    commands.entity(entity).insert((cutaway, visibility));
}

pub(super) fn exterior_faces(footprint: &HashSet<Point>, point: Point) -> [bool; 4] {
    SIDES.map(|(dx, dy)| !footprint.contains(&Point::new(point.x + dx, point.y + dy)))
}

pub(super) fn tile_foundation(batch: &mut Batch, center: Vec3, outer: [bool; 4], tint: Tint) {
    let mut a = Vec3::new(0.5, 0.0, -0.5);
    let mut b = Vec3::new(-0.5, 0.0, -0.5);
    for edge in outer {
        if edge {
            let top_a = center + a;
            let top_b = center + b;
            let drop = Vec3::Y * FLOOR;
            batch.face([top_a, top_a - drop, top_b - drop, top_b], tint);
        }
        a = Vec3::new(-a.z, a.y, a.x);
        b = Vec3::new(-b.z, b.y, b.x);
    }
}

pub(super) struct RegionalFacade {
    pub(super) upper_front: upper_windows::Facades,
    pub(super) retail: Option<retail_front::Front>,
    pub(super) highstreet: Option<worldgen::regional::HighStreetFacade>,
    pub(super) finish: Surface,
    pub(super) kind: BuildingKind,
    pub(super) door: Point,
    pub(super) street_face: usize,
    pub(super) school: Option<worldgen::design::DesignSchool>,
    pub(super) window_boxes: Vec<Point>,
    pub(super) storeys: u8,
    pub(super) storey_height: f32,
    pub(super) skin: [f32; 3],
    pub(super) frame: Tint,
    pub(super) glazing: Tint,
    pub(super) accent: Tint,
    pub(super) cadence: i32,
    pub(super) compact_home: bool,
    pub(super) flat_finish: bool,
    pub(super) gallery_house: Option<gallery_house::GalleryHouse>,
    pub(super) studio: Option<studio::StudioSkin>,
    pub(super) storefront: Option<storefront::StorefrontFacade>,
    pub(super) resident_portal: Option<storefront::ResidentPortal>,
    pub(super) tower: Option<tower::TowerSkin>,
    pub(super) tower_schedule: Option<tower::FacadeSchedule>,
}

pub(super) enum FacadeOutput<'a> {
    Whole(&'a mut Batch),
    Levels(&'a mut ExteriorLevels),
}

#[derive(Clone, Copy)]
pub(super) enum FacadeShape {
    Uniform([bool; 4]),
    Column {
        column: apartment_setback::Column,
        grade: bool,
    },
}

impl FacadeShape {
    fn exterior_at(self, storey: u8) -> [bool; 4] {
        match self {
            Self::Uniform(outer) => outer,
            Self::Column { column, grade } => {
                if storey == 0 && !grade {
                    [false; 4]
                } else {
                    column.exterior_at(storey)
                }
            }
        }
    }

    fn storeys(self, limit: u8) -> u8 {
        match self {
            Self::Uniform(_) => limit,
            Self::Column { column, .. } => column.floors.min(limit),
        }
    }
}

impl FacadeOutput<'_> {
    pub(super) fn at(&mut self, level: u8) -> &mut Batch {
        match self {
            Self::Whole(batch) => batch,
            Self::Levels(levels) => levels.at(level),
        }
    }
}

impl RegionalFacade {
    pub(super) fn new(
        plan: &BuildingPlan,
        footprint: &HashSet<Point>,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) -> Option<Self> {
        let finishes = match plan.kind {
            BuildingKind::Outpost(_) => return None,
            BuildingKind::House => [[0.72, 0.66, 0.52], [0.59, 0.68, 0.64], [0.77, 0.76, 0.68]],
            BuildingKind::Workshop => [[0.58, 0.61, 0.55], [0.57, 0.46, 0.42], [0.48, 0.53, 0.56]],
            BuildingKind::Shop => [[0.73, 0.67, 0.53], [0.56, 0.63, 0.59], [0.75, 0.61, 0.53]],
            BuildingKind::Apartment => [[0.70, 0.46, 0.38], [0.74, 0.66, 0.54], [0.64, 0.46, 0.43]],
            BuildingKind::Motel | BuildingKind::Hotel => return None,
            BuildingKind::Civic => [[0.66, 0.59, 0.50]; 3],
            BuildingKind::Hospital => [[0.78, 0.80, 0.72], [0.67, 0.72, 0.70], [0.83, 0.76, 0.65]],
        };
        let key = visual_sample(seed, plan.id);
        let mut finish = finishes[(key % finishes.len() as u64) as usize];
        let material = match plan.kind {
            BuildingKind::House if !key.is_multiple_of(5) => Surface::Siding,
            BuildingKind::House | BuildingKind::Shop | BuildingKind::Apartment if key & 4 == 0 => {
                finish = [[0.62, 0.40, 0.30], [0.54, 0.36, 0.30], [0.71, 0.49, 0.36]]
                    [(key % 3) as usize];
                Surface::StripBrick
            }
            BuildingKind::Workshop => Surface::Sheet,
            _ => Surface::Brick,
        };
        Some(Self {
            kind: plan.kind,
            upper_front: upper_windows::Facades::new(plan, seed),
            retail: None,
            highstreet: None,
            finish: material,
            door: plan.door,
            school: None,
            window_boxes: Vec::new(),
            street_face: exterior_faces(footprint, plan.door)
                .into_iter()
                .position(|edge| edge)
                .unwrap_or(0),
            storeys: plan.storeys.max(1),
            storey_height: storey_elevation(plan.kind, 1),
            skin: std::array::from_fn(|i| finish[i] * 0.76 + wall.color[i] * 0.24),
            frame: mix_color(wall.accent, [0.69, 0.66, 0.59], 0.63),
            glazing: mix_color(door.color, [0.19, 0.31, 0.32], 0.77),
            accent: mix_color(door.color, [0.42, 0.28, 0.20], 0.48),
            cadence: worldgen::windows::window_cadence(seed, plan.id),
            compact_home: false,
            flat_finish: false,
            gallery_house: gallery_house::GalleryHouse::new(plan, seed),
            studio: None,
            storefront: storefront::StorefrontFacade::new(plan, footprint, wall, door, seed),
            resident_portal: None,
            tower: tower::TowerSkin::from_plan(plan, wall, door, seed),
            tower_schedule: None,
        })
    }

    pub(super) fn wall_top(&self) -> f32 {
        self.storey_height * f32::from(self.storeys)
    }

    pub(in crate::assembly_view) fn fit_tower_windows(
        &mut self,
        world: &Sandbox,
        plan: &BuildingPlan,
    ) {
        if self.tower.is_some() && fitted_apartment_facade(world, plan) {
            self.tower_schedule = Some(tower::FacadeSchedule::from_plan(plan, world.seed()));
        }
    }

    pub(in crate::assembly_view) fn dress_studio(
        &mut self,
        building: &BuildingPlan,
        doors: StudioDoors,
    ) {
        self.studio = studio::StudioSkin::new(building, doors);
        self.tower = None;
    }

    pub(in crate::assembly_view) fn dress_shop(
        &mut self,
        access: &ShopAccess,
        grade: &FloorPlan,
        wall: &Style,
        door: &Style,
        seed: u64,
    ) {
        self.storefront = storefront::StorefrontFacade::fitted(access, grade, wall, door, seed);
        self.flat_finish = matches!(
            access.kind,
            worldgen::regional::ShopAccessKind::ExteriorStair
                | worldgen::regional::ShopAccessKind::ThroughSales
        );
        self.resident_portal = storefront::ResidentPortal::new(access, wall, door);
    }

    pub(super) fn tile(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        outer: [bool; 4],
        lod: Lod,
        door: bool,
    ) {
        self.draw_tile(
            FacadeOutput::Whole(batch),
            point,
            base,
            FacadeShape::Uniform(outer),
            lod,
            door,
        );
    }

    pub(super) fn exterior_tile(
        &self,
        levels: &mut ExteriorLevels,
        point: Point,
        base: Vec3,
        outer: [bool; 4],
        lod: Lod,
        door: bool,
    ) {
        self.draw_tile(
            FacadeOutput::Levels(levels),
            point,
            base,
            FacadeShape::Uniform(outer),
            lod,
            door,
        );
    }

    pub(super) fn draw_tile(
        &self,
        mut output: FacadeOutput<'_>,
        point: Point,
        base: Vec3,
        shape: FacadeShape,
        lod: Lod,
        door: bool,
    ) {
        let grade = shape.exterior_at(0);
        let height = self.storey_height;
        let separate_walls = matches!(&output, FacadeOutput::Levels(_))
            || matches!(shape, FacadeShape::Column { .. })
            || self.tower.is_some();
        let storeys = shape.storeys(self.storeys);
        let visible_sides = shape.exterior_at(storeys.saturating_sub(1));
        for (side, ground_edge) in grade.into_iter().enumerate() {
            if !visible_sides[side] {
                continue;
            }
            let face = FacadeFace {
                base,
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
            };
            let street = side == self.street_face;
            let retail = self
                .retail
                .as_ref()
                .and_then(|f| f.bay(point, side).map(|bay| (f, bay)))
                .filter(|_| ground_edge);
            let storefront = self
                .storefront
                .filter(|shop| ground_edge && shop.covers(point, side));
            let axis = if side % 2 == 0 {
                point.x - self.door.x
            } else {
                point.y - self.door.y
            };
            let school_entry = self.school.is_some() && street && axis.abs() <= 1;
            if let Some(school) = self.school
                && retail.is_none()
                && self.highstreet.is_none()
                && ground_edge
                && street
                && axis.abs() > 1
                && !door
            {
                design::street_bay(output.at(0), &face, height, axis, self, school);
            }
            let first_floor = u8::from(door);
            let skin = color(self.skin, if street { 1.04 } else { 0.96 });
            for storey in first_floor..storeys {
                let exterior = shape.exterior_at(storey);
                if !exterior[side] {
                    continue;
                }
                let corner = exterior.into_iter().filter(|edge| *edge).count() > 1;
                let bottom = height * f32::from(storey);
                let batch = output.at(storey);
                if storey == 0 && self.highstreet.is_some() {
                    highstreet_facade::grade(batch, &face, point, side, self, lod);
                    continue;
                }
                if self.upper_front.draw(
                    batch,
                    &face,
                    point,
                    (storey as i8, side, bottom),
                    self,
                    lod,
                ) {
                    continue;
                }
                if !separate_walls
                    && (self.studio.is_some() || (storey == 1 && self.gallery_house.is_some()))
                {
                    face.wall_finish(batch, bottom, bottom + height, skin, self.finish);
                }
                if storey == 1
                    && let Some(house) = &self.gallery_house
                {
                    house.upper_bay(batch, &face, point, side, height, lod);
                    continue;
                }
                if let Some(studio) = &self.studio {
                    studio.bay(batch, &face, (storey, height), (point, side), lod);
                    continue;
                }
                let tower = self
                    .tower
                    .as_ref()
                    .filter(|_| storey != 0 || storefront.is_none());
                if let Some((tower, schedule)) = tower.zip(self.tower_schedule.as_ref()) {
                    tower.fitted_bay(
                        batch,
                        &face,
                        tower::Bay {
                            level: storey,
                            height,
                            axis,
                            corner,
                            lod,
                        },
                        schedule.at(point, storey, side),
                        self.finish,
                        street,
                    );
                    continue;
                }
                let display = self.kind == BuildingKind::Shop
                    && self.resident_portal.is_none()
                    && street
                    && storey == 0;
                let shop_window =
                    storey == 0 && storefront.is_some() && self.gallery_house.is_none();
                let multi_storey_articulated =
                    self.storeys >= 3 && tower.is_none() && self.kind != BuildingKind::Workshop;
                let podium_glazed = storey == 0
                    && multi_storey_articulated
                    && storefront.is_none()
                    && retail.is_none()
                    && !corner
                    && !door
                    && self.gallery_house.is_none();
                let regular = !corner
                    && (display
                        || podium_glazed
                        || (multi_storey_articulated && storey >= 1 && !door)
                        || ((self.kind != BuildingKind::Workshop || storey == 0)
                            && axis.rem_euclid(self.cadence) == 0
                            && !door));
                let window = (tower.is_none()
                    && (shop_window || (regular && (storey != 0 || storefront.is_none()))))
                .then(|| {
                    if storey == 0 && (retail.is_some() || (podium_glazed && street)) {
                        Opening::retail(bottom)
                    } else {
                        self.opening(bottom, display || shop_window || podium_glazed)
                    }
                });
                let wall = if shop_window {
                    storefront.map_or(skin, |shop| shop.facing())
                } else {
                    tower.map_or(skin, |tower| tower.wall(storey, street))
                };
                if let Some(opening) = window {
                    opening.wall(batch, &face, bottom, bottom + height, wall, self.finish);
                } else {
                    face.wall_finish(batch, bottom, bottom + height, wall, self.finish);
                }
                fenestration::corner(batch, &face, exterior, side, bottom, self, lod);
                if storey == 0
                    && let Some(shop) = storefront
                {
                    if self.gallery_house.is_none() {
                        shop.plinth(batch, &face, height);
                        let [frame, glass] = shop.window_colors();
                        self.opening(bottom, true)
                            .fit(batch, &face, point, lod, frame, glass);
                    }
                    continue;
                }
                if let Some(tower) = tower {
                    tower.bay(
                        batch,
                        &face,
                        tower::Bay {
                            level: storey,
                            height,
                            axis,
                            corner,
                            lod,
                        },
                    );
                    continue;
                }
                if lod != Lod::Far || storey == 0 {
                    face.panel(
                        batch,
                        Vec3::new(0.0, bottom + 0.11, -0.505),
                        Vec2::new(1.0, 0.19),
                        self.frame,
                    );
                }
                if storey == 0
                    && multi_storey_articulated
                    && storefront.is_none()
                    && lod != Lod::Far
                {
                    face.panel(
                        face.outward_detail(batch),
                        Vec3::new(0.0, bottom + height - 0.11, -0.528),
                        Vec2::new(1.0, 0.16),
                        self.frame,
                    );
                }
                if let Some(opening) = window {
                    let has_balcony = multi_storey_articulated
                        && storey >= 1
                        && storey + 1 < self.storeys
                        && lod != Lod::Far
                        && (axis + i32::from(storey)).rem_euclid(2) == 0
                        && !(display && self.window_boxes.contains(&point));
                    opening.fit(batch, &face, point, lod, self.frame, self.glazing);
                    emit_recessed_facade_opening_surround(
                        batch,
                        &face,
                        opening,
                        self.frame,
                        self.glazing,
                        lod,
                        has_balcony,
                    );
                    if display && self.window_boxes.contains(&point) {
                        frontage::planting_view::window_box(
                            face.outward_detail(batch),
                            &face,
                            opening,
                            lod,
                            self.school == Some(worldgen::design::DesignSchool::ArtsAndCrafts),
                        );
                    } else if has_balcony {
                        let detail = face.outward_detail(batch);
                        let iron = color([0.16, 0.16, 0.18], 1.0);
                        let sill_y = opening.center - opening.height * 0.5 - 0.03;
                        let at_b = |lx: f32, ly: f32, lz: f32| {
                            face.base + face.rotation * Vec3::new(lx, ly, lz)
                        };
                        detail.surface_oriented_box(
                            at_b(0.0, sill_y, -0.565),
                            Vec3::new(opening.width + 0.14, 0.055, 0.13),
                            face.rotation,
                            self.frame,
                            Surface::TowerDressedStone,
                        );
                        detail.surface_oriented_box(
                            at_b(0.0, sill_y + 0.52, -0.618),
                            Vec3::new(opening.width + 0.12, 0.026, 0.026),
                            face.rotation,
                            iron,
                            Surface::Concrete,
                        );
                        for bx in [-0.30, -0.15, 0.0, 0.15, 0.30] {
                            detail.surface_oriented_box(
                                at_b(bx, sill_y + 0.27, -0.618),
                                Vec3::new(0.018, 0.48, 0.018),
                                face.rotation,
                                iron,
                                Surface::Concrete,
                            );
                        }
                    }
                }
            }
            if storeys == self.storeys
                && lod != Lod::Far
                && (self.storeys >= 3
                    || matches!(self.finish, Surface::Brick | Surface::StripBrick))
                && matches!(
                    self.kind,
                    BuildingKind::Shop | BuildingKind::Civic | BuildingKind::Apartment
                )
                && self.studio.is_none()
                && self.tower.is_none()
            {
                fenestration::cornice(
                    output.at(storeys - 1),
                    &face,
                    height * f32::from(storeys),
                    self.frame,
                );
            }
            if ground_edge && street && point == self.door && self.kind == BuildingKind::Hospital {
                clinical::entry(output.at(0), &face, lod);
            }
            if ground_edge
                && point == self.door
                && street
                && let Some(studio) = &self.studio
            {
                studio.entrance(output.at(0), &face, height);
            }
            if let Some((front, bay)) = retail {
                front.trim(output.at(0), &face, bay, lod);
            } else if let Some(shop) = storefront {
                let base = output.at(0);
                if let Some(house) = &self.gallery_house {
                    house.shopfront(base, &face, point, height, door, !school_entry);
                    if door && shop.door_skin(point, side).is_some() {
                        shop.entrance_frame(base, &face, height);
                    }
                    continue;
                }
                if !school_entry {
                    shop.canopy(base, &face, height);
                }
                if door && shop.door_skin(point, side).is_some() {
                    shop.entrance_frame(base, &face, height);
                }
            } else if ground_edge
                && street
                && self.highstreet.is_none()
                && self.kind == BuildingKind::Shop
                && self.resident_portal.is_none()
                && axis.abs() <= 2
                && !school_entry
            {
                self.awning(output.at(0), &face, height - 0.10, axis);
            }
        }
    }

    pub(super) fn opening(&self, bottom: f32, display: bool) -> Opening {
        if display {
            Opening::new(Sash::Shopfront, 0.90, 1.56, bottom + 1.27)
        } else if self.kind == BuildingKind::Workshop {
            Opening::new(Sash::Steel, 0.81, 0.62, bottom + self.storey_height * 0.67)
        } else {
            Opening::new(
                Sash::DoubleHung,
                0.78,
                1.18,
                bottom + self.storey_height * 0.62,
            )
        }
    }

    fn awning(&self, batch: &mut Batch, face: &FacadeFace, height: f32, axis: i32) {
        let canopy = if axis.rem_euclid(2) == 0 {
            self.accent
        } else {
            self.frame
        };
        let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
        batch.face(
            [
                at(-0.5, height - 0.29, -1.19),
                at(-0.5, height, -0.50),
                at(0.5, height, -0.50),
                at(0.5, height - 0.29, -1.19),
            ],
            canopy,
        );
        face.panel(
            batch,
            Vec3::new(0.0, height - 0.32, -1.19),
            Vec2::new(1.0, 0.11),
            canopy,
        );
    }

    pub(super) fn cutaway_wall(&self, batch: &mut Batch, base: Vec3, outer: [bool; 4]) {
        const CAP_H: f32 = 0.056;
        const SKIRT_H: f32 = 0.115;
        let tint = color(self.skin, 0.88);
        let plaster = color(
            [
                self.skin[0] * 0.24 + 0.68,
                self.skin[1] * 0.24 + 0.66,
                self.skin[2] * 0.24 + 0.61,
            ],
            0.98,
        );
        let skirt = color([0.36, 0.24, 0.16], 1.0);
        let cap = color(LINDEN_POCHE_RGB, 1.0);
        if !outer.into_iter().any(|edge| edge) {
            let h = CUTAWAY_PARTITION_H;
            batch.surface_box(
                base + Vec3::Y * (h * 0.5),
                Vec3::new(1.0, h, 0.115),
                plaster,
                Surface::UpperLimewash,
            );
            batch.surface_box(
                base + Vec3::Y * (SKIRT_H * 0.5 + 0.001),
                Vec3::new(1.0, SKIRT_H, 0.136),
                skirt,
                Surface::DoorTimber,
            );
            batch.surface_box(
                base + Vec3::Y * (h + CAP_H * 0.5 + 0.003),
                Vec3::new(1.0, CAP_H, 0.140),
                cap,
                Surface::Concrete,
            );
        }
        const EXT_WALL_T: f32 = 0.19;
        for (side, edge) in outer.into_iter().enumerate() {
            if edge {
                // Default ISO camera views from SE (`+X, +Z`), so North (`side 0`) and West
                // (`side 3`) back walls rise cleanly to architectural-model height (`1.48 m`)
                // while camera-facing East (`side 1`) and South (`side 2`) front walls step to
                // `0.96 m` with matching pitch-black poché top caps.
                let wall_h = if side == 0 || side == 3 {
                    CUTAWAY_BACK_WALL_H
                } else {
                    CUTAWAY_FRONT_WALL_H
                };
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                // Trim East/West (`side 1/3`) runs cleanly inside any perpendicular North/South
                // (`side 0/2`) exterior wall on the same corner tile so corner faces never overlap.
                let (trim_neg, trim_pos) = match side {
                    1 => (
                        if outer[0] { EXT_WALL_T + 0.002 } else { 0.0 },
                        if outer[2] { EXT_WALL_T + 0.002 } else { 0.0 },
                    ),
                    3 => (
                        if outer[2] { EXT_WALL_T + 0.002 } else { 0.0 },
                        if outer[0] { EXT_WALL_T + 0.002 } else { 0.0 },
                    ),
                    _ => (0.0, 0.0),
                };
                let width = (1.0 - trim_neg - trim_pos).max(0.08);
                let x_shift = (trim_neg - trim_pos) * 0.5;
                let position = base + rotation * Vec3::new(x_shift, wall_h * 0.5, -0.405);
                // Separate interior plaster & walnut skirt cleanly inward from wall inner face (-0.310).
                let inner_pos = base + rotation * Vec3::new(x_shift, wall_h * 0.5, -0.298);
                let skirt_pos = base + rotation * Vec3::new(x_shift, SKIRT_H * 0.5 + 0.001, -0.281);
                // Lift poché cap bottom 3 mm above wall top so wall top & cap bottom never Z-fight.
                let cap_pos =
                    base + rotation * Vec3::new(x_shift, wall_h + CAP_H * 0.5 + 0.003, -0.405);
                batch.surface_oriented_box(
                    position,
                    Vec3::new(width, wall_h, EXT_WALL_T),
                    rotation,
                    tint,
                    Surface::ResidentialLimestone,
                );
                batch.surface_oriented_box(
                    inner_pos,
                    Vec3::new(width, wall_h - 0.008, 0.016),
                    rotation,
                    plaster,
                    Surface::UpperLimewash,
                );
                batch.surface_oriented_box(
                    skirt_pos,
                    Vec3::new(width, SKIRT_H, 0.016),
                    rotation,
                    skirt,
                    Surface::DoorTimber,
                );
                batch.surface_oriented_box(
                    cap_pos,
                    Vec3::new(width, CAP_H, 0.224),
                    rotation,
                    cap,
                    Surface::Concrete,
                );
            }
        }
    }
}

pub(in crate::assembly_view) fn fitted_apartment_facade(
    world: &Sandbox,
    plan: &BuildingPlan,
) -> bool {
    plan.kind == BuildingKind::Apartment
        && world.generation_version()
            >= worldgen::regional::RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION
        && matches!(world.worldgen(), WorldSource::Region(_))
}

pub(super) struct FacadeFace {
    pub(super) base: Vec3,
    pub(super) rotation: Quat,
}

/// Projecting joinery belongs to the outward side of a single-sided wall. The
/// entire assembly follows that normal, including return faces and the sill top.
#[derive(Component)]
#[require(Visibility)]
pub(crate) struct ExteriorDetailFacing(pub(in crate::assembly_view) Vec3);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn face_exterior_detail(
    cameras: Query<(&Transform, Option<&Camera>), With<Camera3d>>,
    expedition: Option<Res<crate::Expedition>>,
    foreground: Option<Res<ForegroundCutaway>>,
    mut cutaway_epoch: Option<ResMut<CutawayEpoch>>,
    mut details: Query<(&ExteriorDetailFacing, &mut Visibility)>,
    mut non_grid_shells: Query<
        (&NonGridShellPiece, &mut Visibility),
        Without<ExteriorDetailFacing>,
    >,
) {
    // Runs right after `update_cutaway` and before `update_occlusion_cue`: apply ray-tested
    // `ForegroundCutaway` cuts to `v400` `NonGridShellPiece` roofs/shells in ISO mode so active
    // multi-storey apartments and homes are never buried by neighboring `v400` buildings.
    if let (Some(exp), Some(fg)) = (expedition.as_deref(), foreground.as_deref()) {
        let archviz = exp.is_archviz();
        let active_ng = if exp.force_exterior {
            None
        } else {
            exp.world.active_non_grid_building().map(|b| b.id)
        };
        let mut ng_changed = false;
        for (shell, mut vis) in &mut non_grid_shells {
            let hide = active_ng == Some(shell.0)
                || (!archviz && !exp.force_exterior && fg.hidden_non_grid(shell.0));
            let next = if hide {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            if vis.set_if_neq(next) {
                ng_changed = true;
            }
        }
        if ng_changed && let Some(epoch) = cutaway_epoch.as_deref_mut() {
            epoch.bump();
        }
    }

    if expedition.is_some_and(|e| e.is_archviz()) {
        for (_, mut visible) in &mut details {
            visible.set_if_neq(Visibility::Inherited);
        }
        return;
    }
    let Some((camera, _)) = cameras
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| cameras.iter().next())
    else {
        return;
    };
    let toward_viewer = camera.back().as_vec3();
    for (normal, mut visible) in &mut details {
        visible.set_if_neq(if normal.0.dot(toward_viewer) > 0.0001 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

impl FacadeFace {
    pub(super) fn outward_detail<'a>(&self, batch: &'a mut Batch) -> &'a mut Batch {
        let n = self.rotation * Vec3::NEG_Z;
        let side = if n.x > 0.5 {
            1
        } else if n.z > 0.5 {
            2
        } else if n.x < -0.5 {
            3
        } else {
            0
        };
        batch.exterior_details.entry(side).or_default()
    }

    pub(super) fn wall(&self, batch: &mut Batch, bottom: f32, top: f32, tint: Tint) {
        self.wall_finish(batch, bottom, top, tint, Surface::Concrete);
    }

    pub(super) fn wall_finish(
        &self,
        batch: &mut Batch,
        bottom: f32,
        top: f32,
        tint: Tint,
        finish: Surface,
    ) {
        let at = |x, y| self.base + self.rotation * Vec3::new(x, y, -0.50);
        // Use the exact same elevation for both sides of a storey seam.
        batch.surface_face(
            [
                at(0.5, bottom),
                at(-0.5, bottom),
                at(-0.5, top),
                at(0.5, top),
            ],
            tint,
            finish,
        );
    }

    pub(super) fn panel(&self, batch: &mut Batch, center: Vec3, size: Vec2, tint: Tint) {
        let half = size * 0.5;
        let at = |x, y| self.base + self.rotation * (center + Vec3::new(x, y, 0.0));
        batch.face(
            [
                at(half.x, -half.y),
                at(-half.x, -half.y),
                at(-half.x, half.y),
                at(half.x, half.y),
            ],
            tint,
        );
    }
}

pub(super) fn wall_tile(
    batch: &mut Batch,
    base: Vec3,
    outer: [bool; 4],
    style: &Style,
    lod: Lod,
    detail: u64,
) {
    let height = style.size[1];
    batch.surface_box(
        base + Vec3::Y * height * 0.5,
        Vec3::new(1.0, height, 1.0),
        color(style.color, 1.0),
        Surface::ResidentialLimestone,
    );
    if lod == Lod::Far {
        return;
    }
    let frame = color(style.accent, 0.82);
    let glazing = color([0.22, 0.43, 0.44], 1.10);
    for (turn, exposed) in outer.into_iter().enumerate() {
        if !exposed {
            continue;
        }
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * turn as f32);
        let face = |x, y, z| base + rotation * Vec3::new(x, y, z);
        let mut panel = |x, y, z, width, height, thickness, shade| {
            batch.surface_oriented_box(
                face(x, y, z),
                Vec3::new(width, height, thickness),
                rotation,
                shade,
                Surface::ResidentialLimestone,
            );
        };
        panel(0.0, 0.1, -0.507, 1.0, 0.19, 0.022, frame);
        panel(0.0, height - 0.04, -0.511, 1.0, 0.10, 0.033, frame);
        if lod == Lod::Near && matches!(style.variant, Variant::Planked) {
            let line = color(style.color, 0.70);
            for h in [0.34, 0.56, 0.78, 1.0] {
                panel(0.0, height * h, -0.506, 1.0, 0.017, 0.017, line);
            }
        } else if lod == Lod::Near && matches!(style.variant, Variant::Ribbed) {
            let line = mix_color(style.color, style.accent, 0.40);
            for x in [-0.34, -0.17, 0.0, 0.17, 0.34] {
                panel(x, height * 0.52, -0.508, 0.022, height * 0.76, 0.018, line);
            }
        }
        if detail % 5 < 2 {
            // Genuine `0.18 m` recessed window embrasure replacing flat surface-sticker boxes:
            // dressed stone jambs, dark top soffit, projecting sloped stone sill (+5 cm) with dark
            // drip shadow, architrave lintel, recessed cross mullions, and `Surface::FacadeGlass`.
            let cy = height * 0.60;
            let ww = 0.58_f32;
            let wh = (height * 0.34).clamp(0.72, 1.32);
            let hw = ww * 0.5;
            let hh = wh * 0.5;
            let glass_z = -0.506_f32;
            let outer_z = glass_z - FACADE_OPENING_REVEAL_DEPTH_M;
            let mid_z = 0.5 * (glass_z + outer_z);
            let jamb_w = 0.085_f32;
            let soffit_dark = color([0.055, 0.060, 0.068], 1.0);
            let cheek_dark = color([0.10, 0.11, 0.12], 1.0);
            for sign in [-1.0_f32, 1.0] {
                batch.surface_oriented_box(
                    face(sign * (hw + jamb_w * 0.5), cy, mid_z),
                    Vec3::new(jamb_w, wh + 0.06, FACADE_OPENING_REVEAL_DEPTH_M),
                    rotation,
                    frame,
                    Surface::TowerDressedStone,
                );
                batch.surface_oriented_box(
                    face(sign * (hw - 0.012), cy, mid_z + 0.004),
                    Vec3::new(0.026, wh, FACADE_OPENING_REVEAL_DEPTH_M - 0.008),
                    rotation,
                    cheek_dark,
                    Surface::ResidentialLimestone,
                );
            }
            // Dark top soffit overhang + clean stone lintel header.
            batch.surface_oriented_box(
                face(0.0, cy + hh - 0.015, mid_z),
                Vec3::new(ww + 0.02, 0.044, FACADE_OPENING_REVEAL_DEPTH_M),
                rotation,
                soffit_dark,
                Surface::ResidentialLimestone,
            );
            let lintel_d = FACADE_OPENING_REVEAL_DEPTH_M + 0.032;
            batch.surface_oriented_box(
                face(0.0, cy + hh + 0.060, glass_z - lintel_d * 0.5),
                Vec3::new(ww + jamb_w * 2.0 + 0.08, 0.115, lintel_d),
                rotation,
                color(style.accent, 0.90),
                Surface::TowerDressedStone,
            );
            // Projecting sloped stone sill (`+5 cm` past jamb face) + dark under-sill shadow drip.
            let sill_d = FACADE_OPENING_REVEAL_DEPTH_M + FACADE_OPENING_SILL_PROJECTION_M;
            let sill_y = cy - hh - 0.040;
            let sill_w = ww + jamb_w * 2.0 + 0.07;
            batch.surface_oriented_box(
                face(0.0, sill_y, glass_z - sill_d * 0.5),
                Vec3::new(sill_w, 0.076, sill_d),
                rotation,
                color(style.accent, 0.94),
                Surface::TowerDressedStone,
            );
            let slope_rot = rotation * Quat::from_rotation_x(-0.14);
            batch.surface_oriented_box(
                face(0.0, sill_y + 0.032, glass_z - sill_d * 0.52),
                Vec3::new(sill_w - 0.016, 0.022, sill_d * 0.92),
                slope_rot,
                color(style.accent, 1.02),
                Surface::ResidentialLimestone,
            );
            let drip_d = FACADE_OPENING_REVEAL_DEPTH_M + 0.022;
            batch.surface_oriented_box(
                face(0.0, sill_y - 0.046, glass_z - drip_d * 0.5),
                Vec3::new(sill_w - 0.04, 0.028, drip_d),
                rotation,
                soffit_dark,
                Surface::ResidentialLimestone,
            );
            // Recessed sash central mullion & upper transom rail.
            batch.surface_oriented_box(
                face(0.0, cy, glass_z - 0.026),
                Vec3::new(0.032, wh - 0.02, 0.034),
                rotation,
                frame,
                Surface::ResidentialLimestone,
            );
            batch.surface_oriented_box(
                face(0.0, cy + wh * 0.12, glass_z - 0.026),
                Vec3::new(ww - 0.02, 0.032, 0.034),
                rotation,
                frame,
                Surface::ResidentialLimestone,
            );
            // Deep-recessed parallax `Surface::FacadeGlass` pane.
            let p = |x: f32, y: f32| face(x, cy + y, glass_z);
            let pane_bot = [glazing[0] * 0.72, glazing[1] * 0.72, glazing[2] * 0.72, 1.0];
            batch.projected_surface_face_colors(
                [p(hw, -hh), p(-hw, -hh), p(-hw, hh), p(hw, hh)],
                [pane_bot, pane_bot, glazing, glazing],
                Surface::FacadeGlass,
                super::surfaces::SurfaceProjection {
                    origin: p(hw, hh),
                    u: rotation * Vec3::NEG_X,
                    v: Vec3::NEG_Y,
                },
            );
        }
    }
}

pub(super) struct Entry<'a> {
    pub(super) base: Vec3,
    pub(super) facing: usize,
    pub(super) exterior: bool,
    pub(super) wall: &'a Style,
    pub(super) door: &'a Style,
    pub(super) open: bool,
}

impl Entry<'_> {
    pub(super) fn draw(&self, batch: &mut Batch, height: f32, lod: Lod) {
        self.draw_with_skin(batch, height, lod, color(self.door.color, 1.0));
    }

    pub(super) fn draw_with_skin(&self, batch: &mut Batch, height: f32, lod: Lod, skin: Tint) {
        let angle = -FRAC_PI_2 * self.facing as f32;
        let rotation = Quat::from_rotation_y(angle);
        let base = self.base;
        let frame = color(self.wall.accent, 0.90);
        let casing = color(self.wall.accent, 1.06);
        let cut_cap = color(LINDEN_POCHE_RGB, 1.0);
        let recess = if self.exterior { -0.28 } else { 0.0 };
        let jamb_depth = if self.exterior || height > 1.55 {
            0.43
        } else {
            0.22
        };
        for x in [-0.445, 0.445] {
            batch.surface_oriented_box(
                base + rotation * Vec3::new(x, height * 0.5, recess),
                Vec3::new(0.11, height, jamb_depth),
                rotation,
                frame,
                Surface::Sheet,
            );
            // Protruding interior/exterior architrave casing trim flanking each jamb.
            let trim_x = x + x.signum() * 0.022;
            batch.surface_oriented_box(
                base + rotation * Vec3::new(trim_x, height * 0.5, recess),
                Vec3::new(0.062, height, jamb_depth + 0.032),
                rotation,
                casing,
                Surface::ResidentialLimestone,
            );
            if height <= 1.55 {
                batch.surface_oriented_box(
                    base + rotation * Vec3::new(x, height + 0.026, recess),
                    Vec3::new(0.136, 0.052, jamb_depth + 0.044),
                    rotation,
                    cut_cap,
                    Surface::Concrete,
                );
            }
        }
        // Jamb-depth door sill bar replacing the oversized 0.84 x 0.84 m flat threshold square.
        batch.surface_oriented_box(
            base + rotation * Vec3::new(0.0, 0.009, recess),
            Vec3::new(0.82, 0.018, jamb_depth + 0.028),
            rotation,
            color(self.door.accent, 0.68),
            Surface::Oak,
        );
        // Only cap full-height portals with an overhead lintel; sliced cutaway doorways stay open
        // above with clean waist-height jambs and a slender hinged leaf panel.
        if height > 1.55 {
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, height - 0.08, recess),
                Vec3::new(0.83, 0.16, jamb_depth),
                rotation,
                frame,
                Surface::Sheet,
            );
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, height - 0.036, recess),
                Vec3::new(0.99, 0.072, jamb_depth + 0.036),
                rotation,
                casing,
                Surface::ResidentialLimestone,
            );
        }

        let leaf_height = if height > 1.55 {
            height - 0.17
        } else {
            (height - 0.04).max(0.18)
        };
        let leaf_rotation = if self.open {
            Quat::from_rotation_y(angle - FRAC_PI_2)
        } else {
            rotation
        };
        let hinge_z = if self.exterior || height > 1.55 {
            recess - 0.16
        } else {
            recess - 0.04
        };
        let hinge = base + rotation * Vec3::new(-0.39, 0.0, hinge_z);
        let thickness = self.door.size[2].min(0.075);
        batch.surface_oriented_box(
            hinge + leaf_rotation * Vec3::new(0.39, leaf_height * 0.5, 0.0),
            Vec3::new(0.78, leaf_height, thickness),
            leaf_rotation,
            skin,
            Surface::ResidentialLimestone,
        );
        if height <= 1.55 {
            batch.surface_oriented_box(
                hinge + leaf_rotation * Vec3::new(0.39, leaf_height + 0.020, 0.0),
                Vec3::new(0.790, 0.040, thickness + 0.014),
                leaf_rotation,
                cut_cap,
                Surface::Concrete,
            );
        }
        if lod != Lod::Far {
            let paint = [
                (skin[0] * 1.16 + 0.016).min(1.0),
                (skin[1] * 1.16 + 0.013).min(1.0),
                (skin[2] * 1.16 + 0.010).min(1.0),
                1.,
            ];
            let block = |b: &mut Batch, p: Vec3, size, t| {
                b.surface_oriented_box(
                    hinge + leaf_rotation * p,
                    size,
                    leaf_rotation,
                    t,
                    Surface::ResidentialLimestone,
                )
            };
            if self.exterior && height > 1.0 {
                let face = -(thickness * 0.5 + 0.007);
                for x in [0.205, 0.575] {
                    for (y, h) in [
                        (leaf_height * 0.28, leaf_height * 0.34),
                        (leaf_height * 0.70, leaf_height * 0.38),
                    ] {
                        block(
                            batch,
                            Vec3::new(x, y, face),
                            Vec3::new(0.285, h, 0.020),
                            paint,
                        );
                        block(
                            batch,
                            Vec3::new(x, y, face - 0.016),
                            Vec3::new(0.239, h - 0.044, 0.016),
                            skin,
                        );
                    }
                }
            } else if leaf_height > 0.35 {
                // Subtle dual-face stile/panel molding on interior & sliced cutaway door leaves.
                for side in [-1.0_f32, 1.0] {
                    let face = side * (thickness * 0.5 + 0.006);
                    for x in [0.21, 0.57] {
                        block(
                            batch,
                            Vec3::new(x, leaf_height * 0.48, face),
                            Vec3::new(0.26, leaf_height * 0.62, 0.012),
                            paint,
                        );
                    }
                }
            }
            if lod == Lod::Near && height > 1.45 {
                let brass = color([0.72, 0.62, 0.38], 1.0);
                let hy = leaf_height * 0.49;
                for side in [-1.0_f32, 1.0] {
                    let z_plate = side * (thickness * 0.5 + 0.006);
                    let z_lever = side * (thickness * 0.5 + 0.036);
                    block(
                        batch,
                        Vec3::new(0.695, hy, z_plate),
                        Vec3::new(0.038, 0.145, 0.012),
                        brass,
                    );
                    block(
                        batch,
                        Vec3::new(0.695, hy, side * (thickness * 0.5 + 0.021)),
                        Vec3::new(0.020, 0.020, 0.028),
                        brass,
                    );
                    block(
                        batch,
                        Vec3::new(0.648, hy, z_lever),
                        Vec3::new(0.114, 0.020, 0.018),
                        brass,
                    );
                }
                for frac in [0.16_f32, 0.50, 0.84] {
                    block(
                        batch,
                        Vec3::new(0.006, leaf_height * frac, 0.0),
                        Vec3::new(0.022, 0.088, thickness + 0.016),
                        brass,
                    );
                }
            }
        }
    }
}

fn interior_tile(batch: &mut Batch, base: Vec3, kind: RoomKind, style: &Style) {
    let shade = match kind {
        RoomKind::Circulation => return,
        RoomKind::Storage | RoomKind::Bath | RoomKind::Service => 0.81,
        RoomKind::Workshop | RoomKind::Staff => 0.89,
        RoomKind::Kitchen | RoomKind::Examination | RoomKind::Nursing => 0.94,
        RoomKind::Reception | RoomKind::Ward => 1.04,
        RoomKind::Rest
        | RoomKind::Living
        | RoomKind::Retail
        | RoomKind::Reading
        | RoomKind::Meeting => 1.10,
    };
    batch.horizontal(
        base + Vec3::Y * (FLOOR + 0.002),
        Vec2::new(0.98, 0.98),
        color(style.color, shade),
    );
}

pub(super) fn supply(batch: &mut Batch, base: Vec3, style: &Style, lod: Lod) {
    let size = Vec3::from_array(style.size);
    let body = color(style.color, 1.0);
    let trim = color(style.accent, 1.15);
    batch.surface_box(
        base + Vec3::Y * (size.y * 0.5),
        size,
        body,
        Surface::ResidentialLimestone,
    );
    if lod != Lod::Far {
        batch.surface_box(
            base + Vec3::Y * (size.y * 0.94),
            Vec3::new(size.x * 1.06, size.y * 0.18, size.z * 1.06),
            trim,
            Surface::ResidentialLimestone,
        );
        batch.surface_box(
            base + Vec3::new(0.0, size.y * 0.64, size.z * 0.52),
            Vec3::new(size.x * 0.20, size.y * 0.27, 0.04),
            trim,
            Surface::ResidentialLimestone,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutaway_walls_use_charcoal_black_poche_and_stepped_back_front_heights() {
        let kit = Kit::default();
        let door = Point::new(0, 0);
        let tiles = vec![door, Point::new(1, 0), Point::new(0, 1), Point::new(1, 1)];
        let footprint: HashSet<Point> = tiles.iter().copied().collect();
        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Apartment,
            storeys: 4,
            door,
            supply: door,
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            42,
        )
        .expect("regional facade");

        // Back wall (North, side 0) rises cleanly to architectural-model height (`>= 1.48 m`).
        let mut back = Batch::default();
        facade.cutaway_wall(&mut back, Vec3::ZERO, [true, false, false, false]);
        let back_max_y = back
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            back_max_y >= CUTAWAY_BACK_WALL_H + 0.04,
            "back wall must reach >= {:.2} m with poché cap, got {back_max_y:.3}",
            CUTAWAY_BACK_WALL_H + 0.04
        );

        // Front camera-facing wall (South, side 2) steps lower than back wall while staying above curb height.
        let mut front = Batch::default();
        facade.cutaway_wall(&mut front, Vec3::ZERO, [false, false, true, false]);
        let front_max_y = front
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            front_max_y < back_max_y - 0.35 && front_max_y >= CUTAWAY_FRONT_WALL_H,
            "front wall must step cleanly below back wall: front={front_max_y:.3}, back={back_max_y:.3}"
        );

        // Verify pitch-black charcoal poché cap color (`<= 0.04` linear RGB) on Concrete surface.
        let expected_poche = color(LINDEN_POCHE_RGB, 1.0);
        let has_poche = back.colors.iter().any(|c| {
            (c[0] - expected_poche[0]).abs() < 1e-4
                && (c[1] - expected_poche[1]).abs() < 1e-4
                && (c[2] - expected_poche[2]).abs() < 1e-4
        });
        assert!(has_poche, "cutaway wall cap must emit charcoal-black poché");
        assert!(
            back.surface_quads
                .iter()
                .any(|&(_, surf)| surf == Surface::Concrete),
            "poché cap must reuse existing PBR Surface::Concrete handle"
        );
    }

    #[test]
    fn face_exterior_detail_syncs_foreground_cut_non_grid_shells_and_restores_in_archviz() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<ForegroundCutaway>()
            .init_resource::<CutawayEpoch>()
            .insert_resource(crate::Expedition::test_instance(Sandbox::new(42)))
            .add_systems(
                Update,
                (super::super::solve_foreground, face_exterior_detail).chain(),
            );

        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 2.0, 12.0)));
        let chunk_root = app
            .world_mut()
            .spawn(Transform::from_xyz(0.0, 0.0, 5.0))
            .id();
        let mut batch = Batch::default();
        batch.box_at(Vec3::Y * 3.0, Vec3::new(3.0, 6.0, 3.0), [1.0; 4]);
        let bounds =
            Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array)).unwrap();
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(batch.into_mesh());
        let shell_ent = app
            .world_mut()
            .spawn((
                NonGridShellPiece(777),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(chunk_root),
            ))
            .id();
        app.world_mut().spawn((
            Mesh3d(mesh),
            bounds,
            Transform::IDENTITY,
            ChildOf(shell_ent),
        ));

        // ISO mode with probe behind shell -> shell hides cleanly.
        app.world_mut()
            .resource_mut::<ForegroundCutaway>()
            .replace_subject(Some(Point::new(10, 10)), &[Vec3::new(0.0, 2.0, 0.0)]);
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(shell_ent).unwrap(),
            Visibility::Hidden
        );

        // Switching to ArchViz immediately restores neighbor shell visibility.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .camera_mode = crate::CameraMode::ArchVizPerspective;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(shell_ent).unwrap(),
            Visibility::Inherited
        );
    }

    #[test]
    fn recessed_facade_opening_surround_and_wall_tile_emit_deep_reveals_and_facade_glass() {
        assert!(
            (0.16..=0.22).contains(&FACADE_OPENING_REVEAL_DEPTH_M),
            "facade reveal depth must sit in [0.16, 0.22] m"
        );
        assert!(
            (0.04..=0.06).contains(&FACADE_OPENING_SILL_PROJECTION_M),
            "facade sloped sill projection must sit in [0.04, 0.06] m"
        );

        let mut batch = Batch::default();
        let face = FacadeFace {
            base: Vec3::ZERO,
            rotation: Quat::IDENTITY, // outward normal is -Z
        };
        let opening = Opening::new(Sash::DoubleHung, 0.78, 1.18, 1.85);
        emit_recessed_facade_opening_surround(
            &mut batch,
            &face,
            opening,
            color([0.74, 0.71, 0.64], 1.0),
            color([0.22, 0.34, 0.42], 1.0),
            Lod::Near,
            false,
        );
        let detail = batch
            .exterior_details
            .get(&0)
            .expect("north (-Z) outward detail batch populated");
        assert!(
            detail
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::FacadeGlass),
            "recessed opening surround must emit Surface::FacadeGlass interior backing"
        );
        assert!(
            detail
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::TowerDressedStone),
            "recessed opening surround must emit dressed stone jambs, sill, and lintel"
        );
        let glass_z = detail
            .surface_quads
            .iter()
            .filter(|&&(_, s)| s == Surface::FacadeGlass)
            .flat_map(|&(ii, _)| {
                (ii..ii + 6).map(|k| detail.positions[detail.indices[k] as usize][2])
            })
            .fold(f32::INFINITY, f32::min);
        let sill_min_z = detail
            .positions
            .iter()
            .filter(|p| p[1] < opening.center - opening.height * 0.5 - 0.04)
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        let lintel_min_z = detail
            .positions
            .iter()
            .filter(|p| p[1] > opening.center + opening.height * 0.5 + 0.04)
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        let jamb_min_z = detail
            .positions
            .iter()
            .filter(|p| (p[1] - (opening.center + opening.height * 0.5 + 0.03)).abs() < 0.005)
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);

        assert!(
            glass_z - jamb_min_z >= 0.16,
            "jamb reveal must project >= 0.16 m outward from recessed glass (glass={glass_z:.3}, jamb={jamb_min_z:.3})"
        );
        assert!(
            jamb_min_z - sill_min_z >= 0.04,
            "sloped sill must project >= 0.04 m past outer jamb face (jamb={jamb_min_z:.3}, sill={sill_min_z:.3})"
        );
        assert!(
            lintel_min_z <= jamb_min_z - 0.02,
            "architectural lintel header must project past jamb face (jamb={jamb_min_z:.3}, lintel={lintel_min_z:.3})"
        );

        // Fallback `wall_tile` windows must also emit >= 0.16 m recessed reveals & `Surface::FacadeGlass`.
        let mut wall_batch = Batch::default();
        let kit = Kit::default();
        wall_tile(
            &mut wall_batch,
            Vec3::ZERO,
            [true, false, false, false],
            kit.style(Role::Wall),
            Lod::Near,
            1, // `1 % 5 < 2` -> emits window
        );
        assert!(
            wall_batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == Surface::FacadeGlass),
            "wall_tile window must emit recessed Surface::FacadeGlass instead of flat limestone"
        );
        let wt_min_z = wall_batch
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        assert!(
            wt_min_z <= -0.506 - FACADE_OPENING_REVEAL_DEPTH_M - 0.04,
            "wall_tile window must emit deep reveal + projecting sill (min_z={wt_min_z:.3})"
        );
    }
}
