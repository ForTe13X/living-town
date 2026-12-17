//! Detailed fittings mounted to the signed HighStreet elevation.
use super::*;
use worldgen::regional::{
    HighStreetDoorFrame, HighStreetFacade, HighStreetFacadeOpening, HighStreetFacadeSide,
    TractCompound,
};

/// Furthest projection from the owning tile's center, including the stepped jamb.
pub(super) const SHOP_FRAME_OUTER_M: f32 = 0.6425;

pub(super) fn at(world: &Sandbox, building: Point) -> Option<&HighStreetFacade> {
    match world.worldgen() {
        WorldSource::Region(region) => region.highstreet_facade(building),
        WorldSource::Expedition(_) => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct ReceivingEntry {
    pub anchor: Point,
    pub side: usize,
    pub produce: bool,
    pub frame: HighStreetDoorFrame,
}

/// The goods door inherits its anchor, outward normal and frame from the admitted bay.
pub(super) fn receiving_at(
    facade: &HighStreetFacade,
    site: &TractCompound,
) -> Option<ReceivingEntry> {
    let produce = facade.building == site.produce.entrance;
    let shop = if produce {
        site.produce
    } else if facade.building == site.stationery.entrance {
        site.stationery
    } else {
        return None;
    };
    let bay = facade.bays.iter().find(|bay| {
        bay.wall
            == (StoreyPosition {
                point: shop.receiving,
                level: 0,
            })
            && bay.opening
                == (HighStreetFacadeOpening::ReceivingEntry {
                    anchor: shop.receiving,
                })
    })?;
    let side = SIDES.iter().position(|&(x, y)| [x, y] == bay.outward)?;
    Some(ReceivingEntry {
        anchor: shop.receiving,
        side,
        produce,
        frame: bay.receiving_frame()?,
    })
}

pub(super) fn compact_lobby_side(site: Option<&TractCompound>, door: Point) -> Option<usize> {
    let site = site.filter(|site| site.is_compact() && site.lobby == door)?;
    let [x, y] = site.forward;
    let normal = (-x, -y);
    let outside = Point::new(door.x + normal.0, door.y + normal.1);
    site.public_approach.binary_search(&outside).ok()?;
    if let Some(frontage) = site.highstreet_frontage
        && !frontage
            .parcels?
            .addresses
            .iter()
            .any(|a| a.entrance == door && a.outside == outside)
    {
        return None;
    }
    SIDES.iter().position(|&side| side == normal)
}

pub(super) fn compact_lobby_entry(
    exterior: &mut Batch,
    cutaway: &mut Batch,
    entry: &Entry,
    height: f32,
    lod: Lod,
) {
    const HEAD: f32 = 2.16;
    let door = color([0.19, 0.34, 0.31], 1.05);
    entry.draw_with_skin(cutaway, 0.25, lod, door);
    let face = FacadeFace {
        base: entry.base,
        rotation: Quat::from_rotation_y(-FRAC_PI_2 * entry.facing as f32),
    };
    let exterior = face.outward_detail(exterior);
    entry.draw_with_skin(exterior, HEAD, lod, door);
    let backing = color([0.62, 0.58, 0.49], 0.94);
    exterior.surface_oriented_box(
        face.base + face.rotation * Vec3::new(0., (HEAD + height) * 0.5, -0.278),
        Vec3::new(1., height - HEAD, 0.432),
        face.rotation,
        backing,
        Surface::Concrete,
    );

    let detail = exterior;
    let cream = color([0.88, 0.83, 0.71], 1.0);
    let glaze = color([0.80, 0.75, 0.64], 1.0);
    let plinth = color([0.16, 0.24, 0.23], 1.0);
    for side in [-1., 1.] {
        let x = side * 0.446;
        face.panel(
            detail,
            Vec3::new(x, 0.12, -0.501),
            Vec2::new(0.106, 0.24),
            plinth,
        );
        let first = 0.24;
        let count = if lod == Lod::Far { 1 } else { 8 };
        let course = (HEAD - first) / count as f32;
        for row in 0..count {
            let bottom = first + row as f32 * course + 0.003;
            let top = bottom + course - 0.006;
            let tint = if row % 3 == 2 { glaze } else { cream };
            face.panel(
                detail,
                Vec3::new(x, (bottom + top) * 0.5, -0.501),
                Vec2::new(0.104, top - bottom),
                tint,
            );
            let at = |y, z| face.base + face.rotation * Vec3::new(side * 0.389, y, z);
            let mut reveal = [
                at(bottom, -0.500),
                at(bottom, -0.454),
                at(top, -0.454),
                at(top, -0.500),
            ];
            if side < 0.0 {
                reveal.reverse();
            }
            detail.face(reveal, glaze);
        }
    }
    let course = (height - HEAD) / 2.0;
    for row in 0..2 {
        for col in 0..4 {
            let center = Vec3::new(
                -0.375 + col as f32 * 0.25,
                HEAD + (row as f32 + 0.5) * course,
                -0.502,
            );
            let tint = if (row + col) % 3 == 2 { glaze } else { cream };
            face.panel(detail, center, Vec2::new(0.243, course - 0.007), tint);
        }
    }
    let fixture = |b: &mut Batch, center, size, tint| {
        b.surface_oriented_box(
            face.base + face.rotation * center,
            size,
            face.rotation,
            tint,
            Surface::Concrete,
        );
    };
    let enamel = color([0.14, 0.25, 0.23], 1.0);
    let plate = Vec3::new(0., 2.245, -0.521);
    fixture(detail, plate, Vec3::new(0.758, 0.17, 0.032), plinth);
    face.panel(
        detail,
        plate - Vec3::Z * 0.019,
        Vec2::new(0.726, 0.145),
        enamel,
    );
    if lod != Lod::Far {
        work_block::lettering::letters(
            detail,
            &face,
            "FLATS",
            plate - Vec3::Z * 0.021,
            0.129,
            [0.94, 0.88, 0.73],
        );
        let lamp = Vec3::new(0., 2.405, -0.550);
        fixture(detail, lamp, Vec3::new(0.22, 0.111, 0.1), plinth);
        fixture(
            detail,
            lamp - Vec3::Z * 0.058,
            Vec3::new(0.182, 0.074, 0.017),
            color([0.95, 0.81, 0.52], 1.08),
        );
        for x in [-0.048, 0.0, 0.048] {
            fixture(
                detail,
                lamp + Vec3::new(x, 0., -0.068),
                Vec3::new(0.009, 0.079, 0.012),
                plinth,
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Fitting {
    ShopFrame,
    UpperSash,
}

#[derive(Default)]
pub(super) struct Models([Handle<WorldAsset>; 2]);

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self(
            ["highstreet79-shop-frame", "highstreet79-upper-sash"].map(|name| {
                server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{name}.glb")))
            }),
        )
    }
}

pub(super) struct Mount {
    pub(super) fitting: Fitting,
    pub(super) pose: Transform,
}

impl Mount {
    pub(super) fn spawn(self, commands: &mut Commands, assets: &ViewAssets, parent: Entity) {
        let index = match self.fitting {
            Fitting::ShopFrame => 0,
            Fitting::UpperSash => 1,
        };
        commands.spawn((
            WorldAssetRoot(assets.highstreet.0[index].clone()),
            self.pose,
            Visibility::Inherited,
            ChildOf(parent),
        ));
    }
}

pub(super) fn grade(
    batch: &mut Batch,
    face: &FacadeFace,
    point: Point,
    side: usize,
    facade: &RegionalFacade,
    lod: Lod,
) {
    let (dx, dy) = SIDES[side];
    let bay = facade
        .highstreet
        .as_ref()
        .and_then(|plan| plan.bay(StoreyPosition { point, level: 0 }, [dx, dy]));
    let class = bay.map(|bay| bay.side);
    let skin = color(
        facade.skin,
        match class {
            Some(HighStreetFacadeSide::Public) => 1.06,
            Some(HighStreetFacadeSide::Party) => 0.93,
            _ => 0.98,
        },
    );
    if let Some(bay) = bay
        && matches!(bay.opening, HighStreetFacadeOpening::ShopPane { .. })
    {
        let [width, sill, head] = bay
            .shop_dimensions_mm()
            .expect("a signed shop pane has dimensional limits")
            .map(|dimension| f32::from(dimension) / 1000.0);
        let opening = Opening::new(Sash::Stocked, width, head - sill, (head + sill) * 0.5);
        opening.wall(batch, face, 0.0, facade.storey_height, skin, facade.finish);
        opening.fit_architecture(
            batch,
            face,
            (point, lod),
            (facade.frame, facade.glazing),
            Fitting::ShopFrame,
        );
    } else {
        face.wall_finish(batch, 0.0, facade.storey_height, skin, facade.finish);
        if class == Some(HighStreetFacadeSide::Public) {
            let base = mix_color(facade.skin, [0.25, 0.24, 0.21], 0.46);
            face.panel(
                batch,
                Vec3::new(0.0, 0.15, -0.504),
                Vec2::new(1.0, 0.29),
                base,
            );
        }
    }
}
