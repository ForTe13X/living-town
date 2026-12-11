//! The entered auditorium or booth is seen from its player's floor and eye.
//! Outside the room, ordinary floor rays can pass a real open door. The upper
//! booth has a separate height-bounded ray through its porthole into the hall.
use super::*;
use bevy::{
    camera::visibility::NoFrustumCulling,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use std::collections::BTreeSet;
use worldgen::{regional::venue::twin::Auditorium, storeys::FloorEdgeKind};

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct CinemaShade {
    #[uniform(0)]
    grid: Vec4,
    #[uniform(1)]
    eye: Vec4,
    #[uniform(2)]
    port: Vec4,
    #[texture(3)]
    sight: Handle<Image>,
}

impl Material for CinemaShade {
    fn vertex_shader() -> ShaderRef {
        "shaders/cinema_sight.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn depth_bias(&self) -> f32 {
        201.
    }
}

fn through_floor(floor: &FloorPlan, eye: Point, to: Point, open: &impl Fn(Point) -> bool) -> bool {
    let (dx, dy) = (to.x - eye.x, to.y - eye.y);
    let pass = |from, next| {
        let across = match floor.edge_between(from, next).map(|e| e.kind) {
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
            Some(FloorEdgeKind::Door { anchor }) => open(anchor),
            None => true,
        };
        across
            && match floor.cell(next) {
                Some(FloorCellKind::Room(_)) => true,
                Some(FloorCellKind::Door) => open(next),
                _ => false,
            }
    };
    let mut here = eye;
    let (mut ix, mut iy) = (0, 0);
    while here != to {
        // Compare signed-free distances to the next X and Y grid crossings.
        let (tx, ty) = ((2 * ix + 1) * dy.abs(), (2 * iy + 1) * dx.abs());
        let ax = Point::new(here.x + dx.signum(), here.y);
        let ay = Point::new(here.x, here.y + dy.signum());
        if dx != 0 && (dy == 0 || tx < ty) {
            if !pass(here, ax) {
                return false;
            }
            here = ax;
            ix += 1;
        } else if dy != 0 && (dx == 0 || ty < tx) {
            if !pass(here, ay) {
                return false;
            }
            here = ay;
            iy += 1;
        } else {
            let diag = Point::new(ax.x, ay.y);
            if !(pass(here, ax) && pass(ax, diag) || pass(here, ay) && pass(ay, diag)) {
                return false;
            }
            here = diag;
            ix += 1;
            iy += 1;
        }
    }
    true
}

pub(super) struct Sight {
    min: Point,
    width: usize,
    image: Handle<Image>,
    material: Handle<CinemaShade>,
    below: BTreeSet<Point>,
    doors: Vec<(Point, bool)>,
    eye: Point,
}

#[allow(clippy::too_many_arguments)]
fn sample(
    floor: &FloorPlan,
    room: &BTreeSet<Point>,
    eye: Point,
    open: &impl Fn(Point) -> bool,
    below: &BTreeSet<Point>,
    min: Point,
    width: usize,
    pixels: &mut [u8],
) {
    for c in &floor.cells {
        let p = c.point;
        let at = 2 * ((p.x - min.x) as usize + width * (p.y - min.y) as usize);
        // A wall tile keeps the actual inside-facing masonry visible.
        let perimeter = matches!(c.kind, FloorCellKind::Wall | FloorCellKind::Door)
            && SIDES
                .iter()
                .any(|&(dx, dy)| room.contains(&Point::new(p.x + dx, p.y + dy)));
        let visible = room.contains(&p) || c.kind.walkable() && through_floor(floor, eye, p, open);
        pixels[at] = if visible || perimeter && c.kind == FloorCellKind::Door {
            255
        } else if perimeter {
            127
        } else {
            0
        };
        pixels[at + 1] = if below.contains(&p) { 255 } else { 0 };
    }
}

impl Sight {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn(
        floor: &FloorPlan,
        grade: &FloorPlan,
        hall: &Auditorium,
        room: &BTreeSet<Point>,
        eye: Point,
        open: impl Fn(Point) -> bool,
        origin: Point,
        y: f32,
        root: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<CinemaShade>,
    ) -> Option<Self> {
        let first = floor.cells.first()?.point;
        let (mut min, mut max) = (first, first);
        let mut doors = BTreeSet::new();
        for c in &floor.cells {
            min = Point::new(min.x.min(c.point.x), min.y.min(c.point.y));
            max = Point::new(max.x.max(c.point.x), max.y.max(c.point.y));
            if c.kind == FloorCellKind::Door {
                doors.insert(c.point);
            }
        }
        for e in &floor.edges {
            if let FloorEdgeKind::Door { anchor } = e.kind {
                doors.insert(anchor);
            }
        }
        let (width, height) = ((max.x - min.x + 1) as u32, (max.y - min.y + 1) as u32);
        let below = if floor.level > 0 {
            grade.room_region(hall.screen.point, |_| true)
        } else {
            BTreeSet::new()
        };
        let mut pixels = vec![0; (width * height * 2) as usize];
        sample(
            floor,
            room,
            eye,
            &open,
            &below,
            min,
            width as usize,
            &mut pixels,
        );
        let image = images.add(Image::new(
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rg8Unorm,
            RenderAssetUsages::default(),
        ));
        let local = |p: Point| Vec2::new((p.x - origin.x) as f32, (p.y - origin.y) as f32);
        let center = (local(hall.porthole.a) + local(hall.porthole.b)) * 0.5;
        let material = shades.add(CinemaShade {
            grid: Vec4::new(
                local(min).x - 0.5,
                local(min).y - 0.5,
                y,
                super::super::civic::WALL_HEIGHT + 0.16,
            ),
            eye: Vec4::new(local(eye).x, y + 1.60, local(eye).y, f32::from(floor.level)),
            port: Vec4::new(
                center.x,
                center.y,
                hall.facing[0] as f32,
                hall.facing[1] as f32,
            ),
            sight: image.clone(),
        });
        commands.spawn((
            Mesh3d(meshes.add(Rectangle::new(2., 2.))),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            NotShadowCaster,
            ChildOf(root),
        ));
        Some(Self {
            min,
            width: width as usize,
            image,
            material,
            below,
            doors: doors.into_iter().map(|p| (p, open(p))).collect(),
            eye,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn refresh(
        &mut self,
        floor: &FloorPlan,
        room: &BTreeSet<Point>,
        eye: Point,
        origin: Point,
        open: impl Fn(Point) -> bool,
        images: &mut Assets<Image>,
        shades: &mut Assets<CinemaShade>,
    ) {
        let mut changed = self.eye != eye;
        for (p, last) in &mut self.doors {
            let now = open(*p);
            changed |= *last != now;
            *last = now;
        }
        if !changed {
            return;
        }
        self.eye = eye;
        if let Some(mut m) = shades.get_mut(&self.material) {
            m.eye.x = (eye.x - origin.x) as f32;
            m.eye.z = (eye.y - origin.y) as f32;
        }
        let Some(mut image) = images.get_mut(&self.image) else {
            return;
        };
        sample(
            floor,
            room,
            eye,
            &open,
            &self.below,
            self.min,
            self.width,
            image.data.as_mut().unwrap(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{
        regional::{RegionalWorld, TWIN_CINEMA_REGION_GENERATOR_VERSION, venue::twin as layout},
        storeys::FloorEdgeKind,
    };
    #[test]
    fn twin_cinema_sight_follows_doors_and_blocks_sibling_halls_after_rotation() {
        for seed in [42, 97] {
            let region =
                RegionalWorld::with_version(seed, TWIN_CINEMA_REGION_GENERATOR_VERSION).unwrap();
            let plan = region.twin_cinemas().next().unwrap();
            let halls = layout::screens(plan).unwrap();
            let storeys = plan.resolved_storeys.as_ref().unwrap();
            let grade = storeys.floor(0).unwrap();
            for (i, h) in halls.iter().enumerate() {
                let [x, y] = h.facing;
                let p = |n| Point::new(h.door.x + n * x, h.door.y + n * y);
                assert!(!through_floor(grade, p(2), p(-2), &|_| false));
                assert!(through_floor(grade, p(2), p(-2), &|door| door == h.door));
                assert!(!through_floor(
                    grade,
                    h.screen.point,
                    halls[1 - i].screen.point,
                    &|_| true
                ));
                let booth = storeys.floor(h.projector.level).unwrap();
                assert_eq!(
                    booth.edge_between(h.porthole.a, h.porthole.b).unwrap().kind,
                    FloorEdgeKind::Window
                );
                assert!(!through_floor(booth, h.porthole.a, h.porthole.b, &|_| true));
                assert!(!through_floor(
                    booth,
                    h.projector.point,
                    halls[1 - i].projector.point,
                    &|_| false
                ));
            }
        }
    }
}
