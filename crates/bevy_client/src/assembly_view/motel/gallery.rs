//! Open gallery access, its load-bearing structure and the independently cut numbered upper bays.
use super::*;
use worldgen::motel::MotelGallery;
use worldgen::storeys::StairFlight;

#[path = "gallery_finishes.rs"]
mod finishes;
#[path = "gallery_shell.rs"]
mod gallery_shell;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Deck,
    Shell,
    Ceiling,
    Interior,
    PrivateCap,
    CutEdge,
    Door {
        anchor: Point,
        open: bool,
        inside: bool,
    },
}

#[derive(Component)]
pub(crate) struct Piece {
    venue: Point,
    owner: Option<Point>,
    cells: Vec<Point>,
    part: Part,
}

pub(super) fn closed_owner(g: &MotelGallery, p: Point) -> Option<Point> {
    g.suite_entrance_at(p)
        .or_else(|| (g.room_at(p) == Some(RoomKind::Storage)).then_some(g.stairs[0].lower.point))
}
pub(super) fn section(g: &MotelGallery, p: Point) -> Point {
    closed_owner(g, p).unwrap_or(g.stairs[0].upper.point)
}

#[derive(Default)]
pub(super) struct Sight {
    key: Option<(u64, Point, StoreyPosition, u32, u32, u32)>,
    private: Option<Point>,
    hidden: BTreeSet<Point>,
    roof: BTreeSet<Point>,
    slabs: BTreeSet<Point>,
}
impl Sight {
    pub(super) fn update(
        &mut self,
        world: &Sandbox,
        parcel: Option<&MotelBuilding>,
        eye: &Transform,
    ) {
        let Some((parcel, g)) = parcel.and_then(|p| Some((p, p.gallery()?))) else {
            self.key = None;
            return;
        };
        let at = StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        };
        let toward = eye.back().as_vec3();
        let key = (
            world.seed(),
            parcel.site.entrance,
            at,
            toward.x.to_bits(),
            toward.y.to_bits(),
            toward.z.to_bits(),
        );
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.hidden.clear();
        self.roof.clear();
        self.slabs.clear();
        self.private = (at.level == 1).then(|| closed_owner(g, at.point)).flatten();
        let mut visible = vec![at.point];
        let on_flight = g.stairs.iter().any(|s| {
            s.lower.point == at.point || s.treads.contains(&at.point) || s.upper.point == at.point
        });
        if on_flight {
            visible = g
                .stairs
                .iter()
                .flat_map(|s| {
                    [
                        s.lower.point,
                        s.treads[0],
                        s.treads[1],
                        s.treads[2],
                        s.upper.point,
                    ]
                })
                .collect();
        } else if let Some(id) = self.private {
            visible = parcel
                .floor_on(1)
                .unwrap()
                .cells
                .iter()
                .filter_map(|c| (closed_owner(g, c.point) == Some(id)).then_some(c.point))
                .collect();
        } else if at.level == 0
            && let Some(floor) = parcel.floor_on(0)
            && parcel.site.space_at(world.seed(), at.point).is_some()
        {
            let rooms = parcel.site.guest_rooms(world.seed());
            let own = section_at(world, at.point);
            visible = floor
                .cells
                .iter()
                .filter_map(|c| {
                    parcel.site.space_at(world.seed(), c.point).and_then(|s| {
                        (Some(owner(&parcel.site, &rooms, s)) == own).then_some(c.point)
                    })
                })
                .collect();
        }
        let slope = Vec2::new(toward.x, toward.z) / toward.y.max(0.2);
        for p in visible {
            for step in 0..=if at.level == 0 { 15 } else { 8 } {
                let h = step as f32 * 0.36;
                let d = slope * h;
                for x in [d.x.floor() as i32, d.x.ceil() as i32] {
                    for z in [d.y.floor() as i32, d.y.ceil() as i32] {
                        let q = Point::new(p.x + x, p.y + z);
                        self.hidden.insert(q);
                        if at.level == 0 && h <= top() + 0.24 {
                            self.slabs.insert(q);
                        }
                    }
                }
            }
        }
        // Make a square-ended roof reveal within each structural bay. Its walls and closed
        // doors retain their own tighter visibility, so the adjacent suites still have a facade.
        let mut cuts = BTreeMap::<Point, (Point, Point)>::new();
        for &p in &self.hidden {
            if let Some(id) = closed_owner(g, p) {
                let (lo, hi) = cuts.entry(id).or_insert((p, p));
                *lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
                *hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
            }
        }
        for (id, (lo, hi)) in cuts {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = Point::new(x, y);
                    if closed_owner(g, p) == Some(id) {
                        self.roof.insert(p);
                    }
                }
            }
        }
        if on_flight {
            // The two sloping stair lanes terminate on one level landing. The landing and its
            // first supported squares stay joined to the top nosing when viewed from below.
            for s in &g.stairs {
                let dx = (s.upper.point.x - s.lower.point.x).signum();
                let dy = (s.upper.point.y - s.lower.point.y).signum();
                for n in 0..=2 {
                    self.slabs.remove(&Point::new(
                        s.upper.point.x + n * dx,
                        s.upper.point.y + n * dy,
                    ));
                }
            }
        }
    }
    pub(super) fn visible(&self, world: &Sandbox, piece: &Piece) -> bool {
        let active = self
            .key
            .is_some_and(|(_, venue, _, _, _, _)| venue == piece.venue);
        let own = active && self.private.is_some() && self.private == piece.owner;
        let obscures = active && piece.cells.iter().any(|p| self.hidden.contains(p));
        let blocks_slab = active && piece.cells.iter().any(|p| self.slabs.contains(p));
        let roof_cut = active && piece.cells.iter().any(|p| self.roof.contains(p));
        let ground_level = self.key.is_some_and(|(_, _, at, _, _, _)| at.level == 0);
        match piece.part {
            Part::Deck => !blocks_slab,
            Part::Shell => !own && !obscures,
            Part::Ceiling => !own && !roof_cut,
            Part::PrivateCap => !own && roof_cut && !blocks_slab,
            // Suppress upper-bay cut-edge rims when inspecting level 0 so no floating stubs linger.
            Part::CutEdge => !ground_level && !own && obscures && !blocks_slab,
            Part::Interior => own,
            Part::Door {
                anchor,
                open,
                inside,
            } => {
                (if inside { own } else { !own && !obscures })
                    && world.door_open_at(StoreyPosition {
                        point: anchor,
                        level: 1,
                    }) == open
            }
        }
    }
}

fn beam(m: &mut Batch, a: Vec3, b: Vec3, w: f32, h: f32, t: Tint) {
    let line = b - a;
    if line.length_squared() > 0.00001 {
        m.surface_oriented_box(
            (a + b) * 0.5,
            Vec3::new(w, h, line.length()),
            Quat::from_rotation_arc(Vec3::Z, line.normalize()),
            t,
            Surface::Concrete,
        );
    }
}

#[derive(Clone, Copy)]
struct Finish {
    paint: Tint,
    steel: Tint,
    trim: Tint,
    slab: Tint,
    wall: Tint,
    glass: Tint,
    brick: Tint,
}
impl Finish {
    fn new(seed: u64, p: Point) -> Self {
        let teal = (p.x ^ p.y ^ (seed as i32)).rem_euclid(2) == 0;
        Self {
            paint: color(
                if teal {
                    [0.239, 0.450, 0.416]
                } else {
                    [0.312, 0.388, 0.368]
                },
                1.,
            ),
            steel: color([0.235, 0.271, 0.266], 1.),
            trim: color([0.816, 0.793, 0.668], 1.),
            slab: color([0.615, 0.597, 0.525], 1.),
            wall: color(
                if teal {
                    [0.795, 0.746, 0.605]
                } else {
                    [0.810, 0.742, 0.643]
                },
                1.,
            ),
            glass: color([0.311, 0.465, 0.497], 1.),
            brick: color([0.435, 0.367, 0.306], 1.),
        }
    }
}
fn top() -> f32 {
    FLOOR + storey_elevation(BuildingKind::Motel, 1)
}

fn guard(m: &mut Batch, center: Vec3, tangent: Vec3, f: Finish) {
    for (y, w, h, tint) in [
        (0.147, 0.041, 0.047, f.paint),
        (0.865, 0.033, 0.037, f.paint),
        (0.984, 0.078, 0.058, f.trim),
    ] {
        beam(
            m,
            center - tangent * 0.505 + Vec3::Y * y,
            center + tangent * 0.505 + Vec3::Y * y,
            w,
            h,
            tint,
        );
    }
    for (x, w) in [
        (-0.474, 0.052),
        (-0.278, 0.026),
        (-0.084, 0.026),
        (0.110, 0.026),
        (0.307, 0.026),
    ] {
        let at = center + tangent * x;
        m.surface_box(
            at + Vec3::Y * 0.479,
            Vec3::new(w, 0.958, w),
            f.paint,
            Surface::Concrete,
        );
        if w > 0.04 {
            m.surface_box(
                at + Vec3::Y * 0.024,
                Vec3::new(0.084, 0.04, 0.084),
                f.steel,
                Surface::Sheet,
            );
        }
    }
}

fn flight(
    mesh: &mut Batch,
    flight: &StairFlight,
    adjacent: &[StairFlight],
    is_indoor: impl Fn(Point) -> bool,
    origin: Vec3,
    f: Finish,
) {
    let dir = (ground(flight.upper.point) - ground(flight.lower.point)).normalize();
    let across = Vec3::new(-dir.z, 0., dir.x);
    // Inset treads/stringers 0.08 m clear whenever a flight lane hugs the motel exterior wall
    // (whose outer face sits 0.05 m past the tile seam in assembly_view/motel.rs:242,336).
    let wall_shift = [-1.0_f32, 1.0].into_iter().fold(Vec3::ZERO, |acc, k| {
        let out = across * k;
        let side = Point::new(
            flight.treads[1].x + out.x.round() as i32,
            flight.treads[1].y + out.z.round() as i32,
        );
        if is_indoor(side) {
            acc - out * 0.08
        } else {
            acc
        }
    });
    let tread_scale = if wall_shift.length_squared() > 0.0 {
        0.91
    } else {
        1.0
    };
    let rot = Quat::from_rotation_y(dir.x.atan2(dir.z));
    let start = ground(flight.treads[0]) - origin - dir * 0.5 + wall_shift;
    let n = flight.treads.len() * 4;
    let height = storey_elevation(BuildingKind::Motel, 1);
    for i in 0..n {
        let rise =
            height * sandbox_world::compat_math::flight_rise((i as f32 + 0.5) / n as f32, true);
        let at = start + dir * (0.25 * (i as f32 + 0.5)) + Vec3::Y * (FLOOR + rise);
        mesh.surface_oriented_box(
            at - Vec3::Y * 0.033,
            Vec3::new(0.977 * tread_scale, 0.066, 0.257),
            rot,
            f.slab,
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            at - dir * 0.106 + Vec3::Y * 0.004,
            Vec3::new(0.963 * tread_scale, 0.010, 0.027),
            rot,
            f.trim,
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            at + dir * 0.098 - Vec3::Y * 0.091,
            Vec3::new(0.929 * tread_scale, 0.101, 0.039),
            rot,
            f.steel,
            Surface::Sheet,
        );
    }
    let half_span = 0.475 * tread_scale;
    for k in [-1., 1.] {
        let outside = across * k;
        let side_cell = Point::new(
            flight.lower.point.x + outside.x.round() as i32,
            flight.lower.point.y + outside.z.round() as i32,
        );
        let a = start + outside * half_span + Vec3::Y * FLOOR;
        let b = a + dir * flight.treads.len() as f32 + Vec3::Y * (top() - FLOOR);
        beam(
            mesh,
            a - Vec3::Y * 0.052,
            b - Vec3::Y * 0.052,
            0.073,
            0.183,
            f.steel,
        );
        // Paired stair lanes share a continuous flight. The handrails border its outer edges.
        if adjacent.iter().any(|s| s.lower.point == side_cell) {
            continue;
        }
        beam(
            mesh,
            a + Vec3::Y * 0.963,
            b + Vec3::Y * 0.963,
            0.064,
            0.057,
            f.trim,
        );
        beam(
            mesh,
            a + Vec3::Y * 0.464,
            b + Vec3::Y * 0.464,
            0.033,
            0.037,
            f.paint,
        );
        for i in 0..=10 {
            let post = a.lerp(b, i as f32 * 0.1);
            let w = if i % 5 == 0 { 0.049 } else { 0.029 };
            mesh.surface_box(
                post + Vec3::Y * 0.457,
                Vec3::new(w, 0.938, w),
                f.paint,
                Surface::Concrete,
            );
        }
    }
}

struct Patch<'a, 'w, 's> {
    cmd: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    assets: &'a ViewAssets,
    root: Entity,
    venue: Point,
}
impl Patch<'_, '_, '_> {
    fn attach(&mut self, mesh: Batch, owner: Option<Point>, cells: &[Point], part: Part) {
        if let Some(e) = mesh.spawn(self.cmd, self.meshes, self.assets, self.root) {
            self.cmd.entity(e).insert((
                Piece {
                    venue: self.venue,
                    owner,
                    cells: cells.to_vec(),
                    part,
                },
                if matches!(part, Part::Interior | Part::PrivateCap | Part::CutEdge) {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
            ));
        }
    }
}

pub(super) fn draw(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    root: Entity,
    world: &Sandbox,
    parcel: &MotelBuilding,
    coord: ChunkCoord,
) {
    let Some(g) = parcel.gallery() else { return };
    let Some(floor) = parcel.floor_on(1) else {
        return;
    };
    let id = parcel.site.entrance;
    let f = Finish::new(world.seed(), id);
    let origin = ground(coord.origin());
    let mut chunk = Patch {
        cmd: commands,
        meshes,
        assets,
        root,
        venue: id,
    };
    for &p in &g.posts {
        if p.chunk() != coord {
            continue;
        }
        let mut post = Batch::default();
        let at = ground(p) - origin;
        post.surface_box(
            at + Vec3::Y * 0.098,
            Vec3::new(0.254, 0.154, 0.254),
            f.slab,
            Surface::Concrete,
        );
        post.surface_box(
            at + Vec3::Y * (top() * 0.5),
            Vec3::new(0.126, top() - 0.1, 0.126),
            f.paint,
            Surface::Concrete,
        );
        post.surface_box(
            at + Vec3::Y * (top() - 0.169),
            Vec3::new(0.229, 0.146, 0.229),
            f.trim,
            Surface::Concrete,
        );
        chunk.attach(post, None, &[p], Part::Deck);
    }
    // Bind paired stair flights to their combined footprint union so both lanes hide atomically.
    let all_stair_cells: Vec<Point> = g
        .stairs
        .iter()
        .flat_map(|st| {
            [
                st.lower.point,
                st.treads[0],
                st.treads[1],
                st.treads[2],
                st.upper.point,
            ]
        })
        .collect();
    for s in &g.stairs {
        if s.lower.point.chunk() == coord {
            let mut run = Batch::default();
            flight(
                &mut run,
                s,
                &g.stairs,
                |pt| parcel.site.space_at(world.seed(), pt).is_some(),
                origin,
                f,
            );
            chunk.attach(run, None, &all_stair_cells, Part::Deck);
        }
    }
    for &p in &g.deck {
        if p.chunk() != coord {
            continue;
        }
        let at = ground(p) - origin + Vec3::Y * top();
        let mut deck = Batch::default();
        deck.surface_box(
            at - Vec3::Y * 0.080,
            Vec3::new(1., 0.160, 1.),
            shade(f.slab, 0.76),
            Surface::Concrete,
        );
        finishes::surface(&mut deck, p, at, &parcel.site, g, f);
        if let Some(c) = g.deck_chairs.iter().find(|c| c.point == p) {
            finishes::chair(&mut deck, at + Vec3::Y * 0.020, c.facing, f);
        }
        if let Some(slot) = g.deck_fixtures.iter().find(|s| s.point == p) {
            let index = usize::from(slot.role == PropRole::LitterBin);
            chunk.cmd.spawn((
                WorldAssetRoot(assets.gallery_exteriors[index].clone()),
                Transform::from_translation(at + Vec3::Y * 0.020)
                    .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing))),
                Piece {
                    venue: id,
                    owner: None,
                    cells: vec![p],
                    part: Part::Deck,
                },
                ChildOf(root),
            ));
        }
        deck.surface_box(
            at - Vec3::Y * 0.168,
            Vec3::new(0.965, 0.027, 0.965),
            f.trim,
            Surface::Concrete,
        );
        for edge in &g.rails {
            let other = if edge.a == p {
                edge.b
            } else if edge.b == p {
                edge.a
            } else {
                continue;
            };
            let normal = ground(other) - ground(p);
            let mid = at + normal * 0.458;
            let along = Vec3::new(-normal.z, 0., normal.x);
            guard(&mut deck, mid, along, f);
            beam(
                &mut deck,
                mid - along * 0.50 - Vec3::Y * 0.124,
                mid + along * 0.50 - Vec3::Y * 0.124,
                0.113,
                0.207,
                f.paint,
            );
        }
        chunk.attach(deck, None, &[p], Part::Deck);
    }
    gallery_shell::build(&mut chunk, world, parcel, g, floor, coord, f);
}
