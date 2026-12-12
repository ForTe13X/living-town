//! Public shop windows and sign cabinets fitted to the existing sales room and street door.
use super::*;
use std::sync::Arc;
use worldgen::regional::{HighStreetFacade, HighStreetFacadeOpening};

#[path = "retail_sight.rs"]
pub(in crate::assembly_view) mod sight;

#[derive(Default)]
pub(super) struct Signs([Handle<WorldAsset>; 10]);

impl Signs {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self(
            [
                "retail-sign-books-0",
                "retail-sign-books-1",
                "retail-sign-grocery-0",
                "retail-sign-grocery-1",
                "retail-sign-clothing-0",
                "retail-sign-clothing-1",
                "retail-sign-pottery-0",
                "tract69-produce-sign",
                "tract69-repair-sign",
                "highstreet100-hardware-sign",
            ]
            .map(|name| {
                server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
            }),
        )
    }
}

#[derive(Component, Clone)]
pub(crate) struct Front {
    entrance: Point,
    side: usize,
    first: i32,
    last: i32,
    display: Option<(i32, i32)>,
    signed_panes: Option<Arc<[(i32, f32)]>>,
    goods: ShopGoods,
    tract: Option<worldgen::regional::TractShopKind>,
    pottery: bool,
    variant: usize,
}

impl Front {
    fn eligible(plan: &BuildingPlan) -> bool {
        plan.kind == BuildingKind::Shop
            && plan.storeys == 1
            && plan.dwellings.is_empty()
            && plan.storefront.is_none()
            && plan.room_tiles.iter().any(|&(_, r)| r == RoomKind::Retail)
    }

    pub(super) fn for_world(plan: &BuildingPlan, world: &Sandbox) -> Option<Self> {
        if let Some(elevation) = highstreet_facade::at(world, plan.id) {
            return Self::signed(plan, world, elevation);
        }
        let mut front = Self::fit(plan, world.seed(), pottery::shop(world, plan).is_some())?;
        front.goods = world.shop_goods_at(plan.id);
        front.tract = world.tract_shop_kind(plan.id);
        front.display = tract_trade::compound(world, plan.id).and_then(|site| {
            let window = site
                .shop_windows
                .iter()
                .find(|window| window.shop == plan.id)?;
            let [dx, dy] = window.inward;
            let bay = front.bay(window.wall, front.side)?;
            let depth = site
                .displays
                .iter()
                .filter(|slot| slot.shop == plan.id)
                .filter_map(|slot| {
                    let x = slot.point.x - window.wall.x;
                    let y = slot.point.y - window.wall.y;
                    (x * dy == y * dx).then_some(x * dx + y * dy)
                })
                .filter(|&depth| depth > 0)
                .min()?;
            Some((bay, depth))
        });
        Some(front)
    }

    fn signed(plan: &BuildingPlan, world: &Sandbox, elevation: &HighStreetFacade) -> Option<Self> {
        if !Self::eligible(plan) {
            return None;
        }
        let entry = elevation.bays.iter().find(|bay| {
            bay.wall.level == 0
                && matches!(bay.opening, HighStreetFacadeOpening::PublicEntry { anchor } if anchor == plan.door)
        })?;
        let [dx, dy] = entry.outward;
        let side = SIDES.iter().position(|&axis| axis == (dx, dy))?;
        let mut front = Self::new(plan, side, 0, 0, world.seed(), false);
        front.goods = world.shop_goods_at(plan.id);
        front.tract = world.tract_shop_kind(plan.id);
        let mut panes = Vec::new();
        for bay in &elevation.bays {
            let HighStreetFacadeOpening::ShopPane { display_depth } = bay.opening else {
                continue;
            };
            if bay.outward != [dx, dy] {
                continue;
            }
            let x = bay.wall.point.x - front.entrance.x;
            let y = bay.wall.point.y - front.entrance.y;
            let offset = -x * dy + y * dx;
            let [width, _, _] = bay.shop_dimensions_mm()?;
            panes.push((offset, f32::from(width) / 2000.0 - 0.054));
            if let Some(depth) = display_depth {
                front.display = Some((offset, i32::from(depth)));
            }
        }
        panes.sort_unstable_by_key(|&(offset, _)| offset);
        front.first = panes.first().map_or(0, |&(offset, _)| offset.min(0));
        front.last = panes.last().map_or(0, |&(offset, _)| offset.max(0));
        front.signed_panes = Some(panes.into());
        Some(front)
    }

    fn fit(plan: &BuildingPlan, seed: u64, pottery: bool) -> Option<Self> {
        if !pottery && !Self::eligible(plan) {
            return None;
        }
        let entrance = plan.door;
        let side = SIDES.iter().position(|&(dx, dy)| {
            !plan
                .tiles
                .contains(&Point::new(entrance.x + dx, entrance.y + dy))
                && plan.room_tiles.contains(&(
                    Point::new(entrance.x - dx, entrance.y - dy),
                    RoomKind::Retail,
                ))
        })?;
        let (dx, dy) = SIDES[side];
        // Local X is clockwise around the outside face. Continue only along the
        // grade wall with a sales square immediately behind it.
        let bay = |n| {
            let at = Point::new(entrance.x - dy * n, entrance.y + dx * n);
            let behind = Point::new(at.x - dx, at.y - dy);
            plan.tiles.contains(&at)
                && !plan.tiles.contains(&Point::new(at.x + dx, at.y + dy))
                && plan.room_tiles.contains(&(behind, RoomKind::Retail))
                && !plan.room_tiles.iter().any(|&(p, _)| p == at)
        };
        let span = |sign| (1..).take_while(|n| bay(n * sign)).count() as i32;
        let first = -span(-1);
        let last = span(1);
        (last - first >= 2).then(|| Self::new(plan, side, first, last, seed, pottery))
    }

    fn new(
        plan: &BuildingPlan,
        side: usize,
        first: i32,
        last: i32,
        seed: u64,
        pottery: bool,
    ) -> Self {
        Self {
            entrance: plan.door,
            side,
            first,
            last,
            display: None,
            signed_panes: None,
            goods: ShopGoods::at(seed, plan.id),
            tract: None,
            pottery,
            variant: ((visual_sample(seed ^ 0xc9ef_4650, plan.id) >> 32) & 1) as usize,
        }
    }

    pub(super) fn bay(&self, at: Point, side: usize) -> Option<i32> {
        let (dx, dy) = SIDES[self.side];
        let (x, y) = (at.x - self.entrance.x, at.y - self.entrance.y);
        let across = -x * dy + y * dx;
        (side == self.side
            && x * dx + y * dy == 0
            && (self.first..=self.last).contains(&across)
            && (across == 0 || self.clear_half(across).is_some()))
        .then_some(across)
    }

    fn clear_half(&self, bay: i32) -> Option<f32> {
        if let Some(panes) = &self.signed_panes {
            let index = panes
                .binary_search_by_key(&bay, |&(offset, _)| offset)
                .ok()?;
            return Some(panes[index].1);
        }
        (bay != 0 && (self.first..=self.last).contains(&bay))
            .then(|| Opening::retail(0.).width / 2. - 0.054)
    }

    fn colors(&self) -> ([f32; 3], [f32; 3]) {
        if self.pottery {
            return ([0.40, 0.35, 0.26], [0.84, 0.63, 0.39]);
        }
        use worldgen::regional::TractShopKind;
        match self.tract {
            Some(TractShopKind::Produce) => return ([0.34, 0.40, 0.25], [0.83, 0.67, 0.42]),
            Some(TractShopKind::Stationery) => return ([0.20, 0.30, 0.39], [0.84, 0.68, 0.41]),
            Some(TractShopKind::Hardware) => return ([0.37, 0.19, 0.13], [0.88, 0.69, 0.40]),
            None => {}
        }
        match (self.goods, self.variant) {
            (ShopGoods::Books, 0) => ([0.13, 0.29, 0.25], [0.92, 0.76, 0.45]),
            (ShopGoods::Books, _) => ([0.39, 0.20, 0.15], [0.87, 0.65, 0.39]),
            (ShopGoods::Groceries, 0) => ([0.17, 0.37, 0.27], [0.97, 0.84, 0.54]),
            (ShopGoods::Groceries, _) => ([0.12, 0.31, 0.23], [0.93, 0.71, 0.42]),
            (ShopGoods::Clothing, 0) => ([0.18, 0.27, 0.38], [0.89, 0.73, 0.60]),
            (ShopGoods::Clothing, _) => ([0.39, 0.17, 0.22], [0.87, 0.72, 0.54]),
            (ShopGoods::Hardware, _) => ([0.37, 0.19, 0.13], [0.88, 0.69, 0.40]),
        }
    }

    pub(super) fn attach(
        &self,
        commands: &mut Commands,
        signs: &Signs,
        root: Entity,
        origin: Point,
        active: Option<Point>,
        building: Point,
    ) {
        let room_width = (self.last - self.first + 1) as f32;
        let width = room_width.min(4.12);
        let offset = 0.0_f32.clamp(
            self.first as f32 - 0.5 + width * 0.5,
            self.last as f32 + 0.5 - width * 0.5,
        );
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * self.side as f32);
        let owner = commands
            .spawn((self.clone(), Transform::IDENTITY, ChildOf(root)))
            .id();
        mark_cutaway(commands, owner, building, false, active);
        let base = ground(self.entrance) - ground(origin) + Vec3::Y * FLOOR;
        for bay in (self.first..=self.last)
            .filter(|&n| n.rem_euclid(3) == 1 || Some(n) == self.display_bay())
            .filter(|&n| self.clear_half(n).is_some())
        {
            let depth = self
                .display
                .filter(|&(n, _)| n == bay)
                .map(|(_, depth)| depth);
            let ceiling = base + turn * Vec3::new(bay as f32, 2.55, 0.84);
            let shelf = base + turn * Vec3::new(bay as f32, 0.77, depth.map_or(2.35, |d| d as f32));
            commands.spawn((
                SpotLight {
                    color: Color::srgb(1.0, 0.92, 0.78),
                    intensity: if depth.is_some() { 9400.0 } else { 7200.0 },
                    range: 6.25,
                    inner_angle: 0.35,
                    outer_angle: 1.04,
                    contact_shadows_enabled: true,
                    ..default()
                },
                Transform::from_translation(ceiling).looking_at(shelf, Vec3::Y),
                ChildOf(owner),
            ));
            commands.spawn((
                bevy::light::RectLight {
                    color: Color::srgb(1.0, 0.94, 0.84),
                    intensity: if depth.is_some() { 32_000.0 } else { 24_000.0 },
                    range: 5.5,
                    width: 1.15,
                    height: 0.18,
                },
                Transform::from_translation(ceiling).looking_at(shelf, Vec3::Y),
                ChildOf(owner),
            ));
        }
        let index = match self.goods {
            ShopGoods::Books => self.variant,
            ShopGoods::Groceries => 2 + self.variant,
            ShopGoods::Clothing => 4 + self.variant,
            ShopGoods::Hardware => 9,
        };
        use worldgen::regional::TractShopKind;
        let (model, translation, scale) = match self.tract {
            Some(kind) => (
                match kind {
                    TractShopKind::Produce => 7,
                    TractShopKind::Stationery => 8,
                    TractShopKind::Hardware => 9,
                },
                Vec3::new(offset, 2.28, -0.59),
                Vec3::new(width.min(3.10), 1., 1.),
            ),
            None => (
                if self.pottery { 6 } else { index },
                Vec3::new(offset, 2.80, -0.80),
                Vec3::new(width / 4.12, 0.88, 1.0),
            ),
        };
        commands.spawn((
            WorldAssetRoot(signs.0[model].clone()),
            ExteriorDetailFacing(turn * Vec3::NEG_Z),
            Transform::from_translation(base + turn * translation)
                .with_rotation(turn)
                .with_scale(scale),
            Visibility::Inherited,
            ChildOf(owner),
        ));
        // Warm circadian storefront window-wash light: spills onto the sidewalk at dusk/night
        // and shuts off cleanly at clear midday or during a district power outage.
        commands.spawn((
            crate::lighting_cycle::NightWindowLamp {
                base_intensity: 22_000.0,
            },
            PointLight {
                color: Color::srgb(1.0, 0.82, 0.54),
                intensity: 0.0,
                radius: 0.22,
                range: 5.8,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(base + turn * Vec3::new(offset, 2.15, -0.82)),
            Visibility::Inherited,
            ChildOf(owner),
        ));
    }

    fn display_bay(&self) -> Option<i32> {
        self.display.map(|(bay, _)| bay)
    }

    pub(super) fn trim(&self, batch: &mut Batch, face: &FacadeFace, bay: i32, lod: Lod) {
        let b = face.outward_detail(batch);
        let (paint, edge) = self.colors();
        let p = color(paint, 1.);
        let e = color(edge, 1.);
        let block = |b: &mut Batch, x, y, z, w, h, d, t| {
            b.oriented_box(
                face.base + face.rotation * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                face.rotation,
                t,
            )
        };
        block(b, 0., 2.51, -0.54, 1., 0.38, 0.09, p);
        for y in [2.31, 2.71] {
            block(b, 0., y, -0.58, 1., 0.045, 0.13, e);
        }
        if bay != 0 {
            block(b, 0., 0.25, -0.52, 1., 0.47, 0.075, p);
            block(b, 0., 0.43, -0.55, 0.92, 0.035, 0.075, e);
        }
        if bay.rem_euclid(3) == 1 && lod != Lod::Far {
            block(b, 0., 2.08, -0.71, 0.15, 0.05, 0.27, p);
            block(
                b,
                0.,
                2.055,
                -0.82,
                0.105,
                0.022,
                0.10,
                color([0.96, 0.90, 0.74], 1.2),
            );
        }
        if Some(bay) == self.display_bay()
            && lod != Lod::Far
            && !(self.signed_panes.is_some() && lod == Lod::Near)
        {
            // A timber sill and brass drip edge mark the fitted display window.
            block(b, 0., 0.45, -0.59, 0.93, 0.067, 0.17, p);
            block(b, 0., 0.435, -0.677, 0.94, 0.018, 0.016, e);
            for side in [-1., 1.] {
                block(b, side * 0.427, 1.30, -0.544, 0.036, 1.50, 0.052, p);
            }
        }
        if self.pottery
            || self.tract.is_some()
            || self.goods != ShopGoods::Groceries
            || lod == Lod::Far
        {
            return;
        }
        // The grocery's shallow striped canvas is one continuous run above the plate glass.
        for i in 0..4 {
            let x = -0.5 + 0.25 * i as f32;
            let at = |x, y, z| face.base + face.rotation * Vec3::new(x, y, z);
            b.face(
                [
                    at(x, 2.16, -1.02),
                    at(x, 2.38, -0.52),
                    at(x + 0.25, 2.38, -0.52),
                    at(x + 0.25, 2.16, -1.02),
                ],
                if i % 2 == 0 { p } else { e },
            );
            face.panel(
                b,
                Vec3::new(x + 0.125, 2.12, -1.02),
                Vec2::new(0.25, 0.08),
                if i % 2 == 0 { p } else { e },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sales_wall_displays_respect_the_specialty_and_the_clear_doorway() {
        let region = worldgen::regional::RegionalWorld::with_version(42, 46).unwrap();
        let mut goods = std::collections::BTreeSet::new();
        for plan in region.neighborhood_shops() {
            let front = Front::fit(plan, 42, false).unwrap();
            assert_eq!(front.goods, ShopGoods::at(42, plan.id));
            goods.insert(front.goods);
            let (dx, dy) = SIDES[front.side];
            assert_eq!(front.bay(plan.door, front.side), Some(0));
            let frame = FacadeFace {
                base: Vec3::ZERO,
                rotation: Quat::IDENTITY,
            };
            let mut threshold = Batch::default();
            front.trim(&mut threshold, &frame, 0, Lod::Near);
            assert!(
                threshold
                    .exterior_details
                    .values()
                    .flat_map(|b| &b.positions)
                    .all(|p| p[1] >= 2.05)
            );
            for &point in &plan.tiles {
                if let Some(n) = front.bay(point, front.side)
                    && n != 0
                {
                    assert!(
                        plan.room_tiles
                            .contains(&(Point::new(point.x - dx, point.y - dy), RoomKind::Retail))
                    );
                    assert!(!plan.room_tiles.iter().any(|&(p, _)| p == point));
                }
            }
        }
        assert_eq!(goods.len(), 3);
    }
}
