//! Open market halls fitted to signed decks, counters and column bases.
use super::*;
use worldgen::regional::{MarketPavilion, MarketPavilionKind, MarketPavilionTile, MarketStallKind};

pub(super) const DECK: (Vec3, Vec2) = (Vec3::new(0., 0.85, -0.13), Vec2::new(0.70, 0.33));
const EAVE: f32 = 3.45;
const FRAME: [f32; 3] = [0.17, 0.30, 0.29];
const TRIM: [f32; 3] = [0.47, 0.55, 0.47];

pub(super) struct ChunkMarkets<'a> {
    coord: ChunkCoord,
    sites: Vec<&'a MarketPavilion>,
}

impl<'a> ChunkMarkets<'a> {
    pub(super) fn new(world: &'a Sandbox, coord: ChunkCoord) -> Self {
        let sites = match world.worldgen() {
            WorldSource::Region(region) => region.market_pavilions_in_chunk(coord).collect(),
            WorldSource::Expedition(_) => Vec::new(),
        };
        Self { coord, sites }
    }

    pub(super) fn draw_tile(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        lod: Lod,
        kit: &Kit,
        seed: u64,
    ) -> bool {
        let Some(site) = self.sites.iter().find(|site| site.contains_roof(point)) else {
            return false;
        };
        let Some(role) = site.tile(point) else {
            return false;
        };
        let at = ground(point) - ground(self.coord.origin()) + Vec3::Y * PAVEMENT_HEIGHT;
        let key = visual_sample(seed, point);
        let public_width = match site.kind {
            MarketPavilionKind::Compact => 1,
            MarketPavilionKind::Extended => 2,
        };
        let public = point.y.abs_diff(site.court.id.y) <= public_width;
        let (finish, tint) = if public {
            (Surface::ParkSetts, [0.75, 0.65, 0.55])
        } else {
            (Surface::FrontageBroomConcrete, [0.69, 0.71, 0.66])
        };
        let paving = if geom.habitat_trees {
            geom.ground_surfaces.with(finish)
        } else {
            &mut geom.ground
        };
        paving.horizontal(at, Vec2::ONE, color(tint, 0.97 + 0.05 * unit(key)));

        if lod != Lod::Far && public && point.y.abs_diff(site.court.id.y) == public_width {
            let edge = (point.y - site.court.id.y).signum() as f32;
            geom.decor.horizontal(
                at + Vec3::new(0., 0.004, edge * 0.47),
                Vec2::new(1., 0.060),
                color(TRIM, 1.15),
            );
        }
        match role {
            MarketPavilionTile::Post => post(&mut geom.decor, at, lod),
            MarketPavilionTile::Bench => courts::bench(
                &mut geom.decor,
                at,
                market_facing(point, site.court.id),
                &courts::Palette::new(worldgen::CourtKind::Market, kit),
                lod,
            ),
            MarketPavilionTile::Stall => {
                if let Some(stall) = site.stall_front_at(point) {
                    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(stall.facing));
                    let (name, tone) = match stall.kind {
                        MarketStallKind::Produce => {
                            ("kits/models/market161-produce.glb", [0.34, 0.49, 0.32])
                        }
                        MarketStallKind::Pantry => {
                            ("kits/models/market161-pantry.glb", [0.54, 0.25, 0.20])
                        }
                        MarketStallKind::Craft => {
                            ("kits/models/market161-craft.glb", [0.27, 0.34, 0.49])
                        }
                    };
                    if point == stall.point && lod != Lod::Far {
                        geom.outdoor_stock.push(outdoor_worktop::Worktop {
                            point,
                            path: name,
                            pose: Transform::from_translation(at).with_rotation(turn),
                            support: DECK,
                        });
                    } else {
                        side_table(
                            &mut geom.decor,
                            at,
                            turn,
                            tone,
                            point.x < stall.point.x,
                            lod,
                        );
                    }
                }
            }
            MarketPavilionTile::Walk | MarketPavilionTile::Lawn | MarketPavilionTile::Planter => {}
        }
        true
    }

    pub(super) fn attach_roofs(
        &self,
        world: &Sandbox,
        (commands, meshes, assets, parent): (&mut Commands, &mut Assets<Mesh>, &ViewAssets, Entity),
        lod: Lod,
    ) {
        let origin = self.coord.origin();
        for site in self
            .sites
            .iter()
            .copied()
            .filter(|site| site.court.id.chunk() == self.coord)
        {
            let cover = RoofCover {
                min: site.min,
                max: site.max,
            };
            let visible = cover.visibility(world);
            let mut structure = Batch::default();
            let use_sheet = assets.live.is_some();
            roof(site, origin, &mut structure, lod, use_sheet);
            let surfaces = structure.extract_surfaces();
            surfaces.spawn(
                commands,
                meshes,
                assets,
                parent,
                origin,
                |commands, entity, _| {
                    commands.entity(entity).insert((cover, visible));
                },
            );
            if let Some(entity) = structure.spawn(commands, meshes, assets, parent) {
                commands.entity(entity).insert((cover, visible));
            }
        }
    }
}

fn market_facing(point: Point, center: Point) -> Quat {
    if point.y > center.y {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(2. * FRAC_PI_2)
    }
}

fn post(mesh: &mut Batch, at: Vec3, lod: Lod) {
    let dark = color(FRAME, 0.74);
    let base = color([0.58, 0.54, 0.44], 0.94);
    mesh.surface_box(
        at + Vec3::Y * 0.20,
        Vec3::new(0.47, 0.40, 0.47),
        base,
        Surface::Concrete,
    );
    mesh.surface_box(
        at + Vec3::Y * 0.40,
        Vec3::new(0.51, 0.075, 0.51),
        color([0.73, 0.70, 0.58], 0.95),
        Surface::Concrete,
    );
    mesh.surface_box(
        at + Vec3::Y * ((EAVE + 0.40) * 0.5),
        Vec3::new(0.192, EAVE - 0.40, 0.192),
        dark,
        Surface::Concrete,
    );
    if lod != Lod::Far {
        mesh.surface_box(
            at + Vec3::Y * 0.47,
            Vec3::new(0.28, 0.045, 0.28),
            color(FRAME, 1.30),
            Surface::Sheet,
        );
        for x in [-0.111, 0.111] {
            for z in [-0.111, 0.111] {
                mesh.surface_box(
                    at + Vec3::new(x, 0.50, z),
                    Vec3::splat(0.035),
                    color(TRIM, 0.80),
                    Surface::Concrete,
                );
            }
        }
    }
}

fn side_table(mesh: &mut Batch, at: Vec3, turn: Quat, tone: [f32; 3], tray: bool, lod: Lod) {
    let wood = [0.62, 0.48, 0.29];
    let mut piece = |center: [f32; 3], size: [f32; 3], rgb, shade| {
        mesh.surface_oriented_box(
            at + turn * Vec3::from_array(center),
            Vec3::from_array(size),
            turn,
            color(rgb, shade),
            Surface::Concrete,
        );
    };
    piece([0., 0.725, 0.], [0.98, 0.08, 0.64], wood, 1.0);
    piece([0., 0.60, -0.278], [0.96, 0.18, 0.07], tone, 0.94);
    for x in [-0.41, 0.41] {
        for z in [-0.24, 0.24] {
            piece([x, 0.335, z], [0.07, 0.67, 0.07], wood, 0.78);
        }
    }
    if lod == Lod::Far {
        return;
    }
    piece([0., 0.24, 0.02], [0.90, 0.04, 0.48], tone, 0.72);
    let (y, x, z) = if tray {
        (0.81, 0.30, 0.23)
    } else {
        (0.34, 0.28, 0.20)
    };
    let inside = color(wood, 0.59);
    mesh.surface_oriented_box(
        at + turn * Vec3::new(0., y - 0.043, 0.035),
        Vec3::new(2. * x, 0.035, 2. * z),
        turn,
        inside,
        Surface::Concrete,
    );
    for side in [-1., 1.] {
        for (offset, size) in [
            (
                Vec3::new(side * x, y, 0.035),
                Vec3::new(0.035, 0.12, z * 2.),
            ),
            (
                Vec3::new(0., y, 0.035 + side * z),
                Vec3::new(x * 2., 0.12, 0.035),
            ),
        ] {
            mesh.surface_oriented_box(
                at + turn * offset,
                size,
                turn,
                color(wood, 0.99),
                Surface::Oak,
            );
        }
    }
}

fn roof(site: &MarketPavilion, origin: Point, mesh: &mut Batch, lod: Lod, use_sheet: bool) {
    let middle = ground(site.court.id) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let x = (site.max.x - site.min.x) as f32 * 0.5;
    let z = (site.max.y - site.min.y) as f32 * 0.5;
    let peak = EAVE + z * 0.26;
    let at = |u, y, v| middle + Vec3::new(u, y, v);
    let sheets = [
        [
            at(-x, EAVE, -z),
            at(-x, peak, 0.),
            at(x, peak, 0.),
            at(x, EAVE, -z),
        ],
        [
            at(-x, peak, 0.),
            at(-x, EAVE, z),
            at(x, EAVE, z),
            at(x, peak, 0.),
        ],
    ];
    let tint = color([0.36, 0.53, 0.48], 1.);
    for sheet in sheets {
        if use_sheet {
            mesh.surface_face(sheet, tint, Surface::Sheet);
        } else {
            mesh.face(sheet, tint);
        }
        mesh.face([sheet[3], sheet[2], sheet[1], sheet[0]], color(FRAME, 0.76));
    }
    let frame = color(FRAME, 1.04);
    for end in [-1., 1.] {
        mesh.surface_box(
            at(0., EAVE - 0.06, end * z),
            Vec3::new(2. * x, 0.16, 0.19),
            frame,
            Surface::Sheet,
        );
        mesh.surface_box(
            at(0., EAVE - 0.205, end * (z - 0.50)),
            Vec3::new(2. * x - 0.75, 0.26, 0.17),
            frame,
            Surface::Sheet,
        );
        if lod != Lod::Far {
            for fraction in [0.32, 0.67] {
                mesh.surface_box(
                    at(
                        0.,
                        peak - (peak - EAVE) * fraction - 0.09,
                        end * z * fraction,
                    ),
                    Vec3::new(2. * x - 0.30, 0.10, 0.096),
                    frame,
                    Surface::Sheet,
                );
            }
            mesh.surface_box(
                at(0., EAVE - 0.01, end * (z + 0.10)),
                Vec3::new(2. * x, 0.092, 0.15),
                color(TRIM, 0.92),
                Surface::Concrete,
            );
        }
    }
    for &post in &site.posts {
        if post.y != site.min.y {
            continue;
        }
        let u = (post.x - site.court.id.x) as f32;
        mesh.surface_box(
            at(u, EAVE - 0.20, 0.),
            Vec3::new(0.138, 0.17, 2. * z - 0.82),
            frame,
            Surface::Sheet,
        );
        for end in [-1., 1.] {
            bar(
                mesh,
                at(u, EAVE - 0.10, end * (z - 0.37)),
                at(u, peak - 0.08, 0.),
                0.11,
                frame,
            );
            if lod != Lod::Far {
                bar(
                    mesh,
                    at(u, EAVE - 0.20, 0.),
                    at(u, EAVE + (peak - EAVE) * 0.49, end * z * 0.48),
                    0.079,
                    frame,
                );
                let fixture = at(u, EAVE - 0.33, end * z * 0.44);
                mesh.surface_box(
                    fixture,
                    Vec3::new(0.23, 0.10, 0.96),
                    color(FRAME, 0.66),
                    Surface::Sheet,
                );
                mesh.surface_box(
                    fixture - Vec3::Y * 0.055,
                    Vec3::new(0.17, 0.022, 0.87),
                    color([0.94, 0.87, 0.70], 1.),
                    Surface::Concrete,
                );
            }
        }
    }
    if lod != Lod::Far {
        mesh.surface_box(
            at(0., peak + 0.027, 0.),
            Vec3::new(2. * x, 0.055, 0.20),
            color(TRIM, 1.03),
            Surface::Concrete,
        );
    }
    for end in [-1., 1.] {
        let turn = Quat::from_rotation_y(-end * FRAC_PI_2);
        let face = FacadeFace {
            base: at(end * (x - 0.42), EAVE - 0.47, 0.),
            rotation: turn,
        };
        mesh.surface_oriented_box(
            face.base,
            Vec3::new(1.96, 0.56, 0.10),
            turn,
            frame,
            Surface::Sheet,
        );
        if lod != Lod::Far {
            face.panel(
                mesh,
                Vec3::new(0., 0., -0.052),
                Vec2::new(1.87, 0.48),
                color([0.88, 0.80, 0.61], 1.),
            );
            work_block::lettering::letters(
                mesh,
                &face,
                "MARKET",
                Vec3::new(0., 0., -0.055),
                0.29,
                FRAME,
            );
        }
    }
}

fn bar(mesh: &mut Batch, a: Vec3, b: Vec3, gauge: f32, tint: Tint) {
    let axis = b - a;
    mesh.surface_oriented_box(
        (a + b) * 0.5,
        Vec3::new(gauge, axis.length(), gauge),
        Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
        tint,
        Surface::Concrete,
    );
}

#[derive(Component, Clone, Copy)]
pub(crate) struct RoofCover {
    min: Point,
    max: Point,
}

impl RoofCover {
    pub(super) fn new(min: Point, max: Point) -> Self {
        Self { min, max }
    }

    pub(super) fn visibility(self, world: &Sandbox) -> Visibility {
        let point = world.player();
        if world.player_level() == 0
            && (self.min.x..self.max.x).contains(&point.x)
            && (self.min.y..self.max.y).contains(&point.y)
        {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }
}

pub(crate) fn sync_roofs(
    expedition: Res<crate::Expedition>,
    mut roofs: Query<(&RoofCover, &mut Visibility)>,
) {
    for (cover, mut visibility) in &mut roofs {
        visibility.set_if_neq(cover.visibility(&expedition.world));
    }
}
