//! Visible grade finishes on the occupied cells of an ordinary neighborhood hall.

use super::*;
use sandbox_world::stock::StockContainer;
use surfaces::SurfaceBatches;
use worldgen::{
    PropSlot,
    design::DesignSchool,
    regional::{NeighborhoodHall, NeighborhoodHallProgram as Program},
};

#[path = "neighborhood_hall/upper.rs"]
pub(super) mod upper;

const DOOR_TOP: f32 = 2.19;
const COUNTER_WIDTH: f32 = 0.92;
const COUNTER_DEPTH: f32 = 0.68;
const COUNTER_TOP: f32 = 0.872;
const COUNTER_TOP_THICKNESS: f32 = 0.09;

pub(super) fn at(world: &Sandbox, id: Point) -> Option<&NeighborhoodHall> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.neighborhood_hall(id)
}

pub(super) fn stock_top(
    world: &Sandbox,
    building: Point,
    bin: &StockContainer,
) -> Option<inhabited::stock::FittedTop> {
    use inhabited::stock::FittedTop;
    if bin.at.level != 0 {
        return None;
    }
    let site = at(world, building)?;
    if (bin.room, bin.role) == (RoomKind::Reception, PropRole::Counter) {
        reception_side(site, bin.at.point, bin.facing)?;
        return Some(FittedTop::Furniture(counter_stock_surface()));
    }
    let piece = RecordsPiece::at(site, bin.room, bin.at.point, bin.role, bin.facing)?;
    Some(FittedTop::Furniture(piece.stock_surface()))
}

pub(super) fn covers_dressing(
    site: &NeighborhoodHall,
    floor: &FloorPlan,
    mark: &worldgen::furnishing::dressing::RoomDressing,
) -> bool {
    use worldgen::furnishing::dressing::DressingMount;
    if floor.level != 0 || !matches!(mark.mount, DressingMount::Furniture { .. }) {
        return false;
    }
    let Some(FloorCellKind::Room(RoomKind::Reading)) = floor.cell(mark.anchor) else {
        return false;
    };
    floor.props.iter().any(|slot| {
        slot.point == mark.anchor
            && RecordsPiece::at(site, RoomKind::Reading, slot.point, slot.role, slot.facing)
                .is_some()
    })
}

fn counter_stock_surface() -> (Vec3, Vec2) {
    (
        Vec3::Y * COUNTER_TOP,
        Vec2::new(COUNTER_WIDTH - 0.10, COUNTER_DEPTH - 0.14),
    )
}

/// Match both the physical slot and the contact of a v143 records fixture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RecordsPiece {
    Desk,
    Shelf,
}

impl RecordsPiece {
    fn at(
        site: &NeighborhoodHall,
        room: RoomKind,
        point: Point,
        role: PropRole,
        facing: u8,
    ) -> Option<Self> {
        let (piece, fixture, stand) = match (room, role) {
            (RoomKind::Reading, PropRole::Table) => {
                (Self::Desk, site.records_counter, site.records_approach)
            }
            (RoomKind::Reading, PropRole::Shelf) => {
                (Self::Shelf, site.records_shelf, site.records_shelf_approach)
            }
            _ => return None,
        };
        (point == fixture && signed_side(point, stand, facing).is_some()).then_some(piece)
    }

    fn cover(self) -> [f32; 2] {
        match self {
            Self::Desk => [0.94, 0.71],
            Self::Shelf => [0.90, 0.65],
        }
    }

    fn stock_surface(self) -> (Vec3, Vec2) {
        match self {
            Self::Desk => (Vec3::new(0., 0.842, -0.165), Vec2::new(0.82, 0.30)),
            Self::Shelf => (Vec3::new(0., 1.075, -0.022), Vec2::new(0.81, 0.53)),
        }
    }
}

pub(super) struct HallView<'a> {
    site: &'a NeighborhoodHall,
    skin: Surface,
    wall: [f32; 3],
    stone: [f32; 3],
    enamel: [f32; 3],
    timber: [f32; 3],
    outward: usize,
}

impl<'a> HallView<'a> {
    pub(super) fn new(site: &'a NeighborhoodHall, school: Option<DesignSchool>) -> Option<Self> {
        let outward = outward_side(site.forward)?;
        let (wall, stone, enamel) = match site.program {
            Program::Local => ([0.62, 0.47, 0.36], [0.80, 0.73, 0.61], [0.19, 0.34, 0.26]),
            Program::District => ([0.68, 0.56, 0.48], [0.84, 0.77, 0.62], [0.25, 0.35, 0.43]),
            Program::Community => ([0.66, 0.60, 0.50], [0.84, 0.81, 0.72], [0.42, 0.24, 0.22]),
        };
        let (skin, timber) = match school {
            Some(DesignSchool::ArtsAndCrafts) => (Surface::Brick, [0.50, 0.34, 0.22]),
            Some(DesignSchool::ArtDeco) => (Surface::StripBrick, [0.48, 0.35, 0.27]),
            Some(DesignSchool::Bauhaus) => (Surface::Concrete, [0.58, 0.47, 0.34]),
            None => (Surface::Brick, [0.53, 0.39, 0.25]),
        };
        Some(Self {
            site,
            skin,
            wall,
            stone,
            enamel,
            timber,
            outward,
        })
    }

    pub(super) fn facade(&self, facade: &mut RegionalFacade) {
        facade.street_face = self.outward;
        facade.finish = self.skin;
        facade.skin = self.wall;
        facade.frame = color(self.stone, 1.);
        facade.accent = color(self.enamel, 1.);
        // The wall bays and public doorway use the same fitted grade band.
        facade.school = None;
    }

    pub(super) fn door_side(&self, point: Point, outer: [bool; 4]) -> Option<usize> {
        (point == self.site.entrance && outer[self.outward]).then_some(self.outward)
    }

    pub(super) fn street_wall(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        outer: [bool; 4],
    ) {
        if !outer[self.outward] || !same_front_line(point, self.site.entrance, self.site.forward) {
            return;
        }
        let face = self.face(base);
        let front = face.outward_detail(batch);
        self.band(front, &face);
        face.panel(
            front,
            Vec3::new(0., 0.26, -0.51),
            Vec2::new(1., 0.16),
            color(self.stone, 0.73),
        );
    }

    pub(super) fn entry(
        &self,
        exterior: &mut Batch,
        cutaway: &mut Batch,
        entry: &Entry<'_>,
        height: f32,
        lod: Lod,
    ) {
        self.entry_exterior(exterior, entry, height, lod);
        entry.draw_with_skin(cutaway, 0.25, lod, color(self.enamel, 1.14));
        self.entry_threshold(cutaway, entry.base);
    }

    fn entry_exterior(&self, exterior: &mut Batch, entry: &Entry<'_>, height: f32, lod: Lod) {
        let face = self.face(entry.base);
        entry.draw_with_skin(exterior, DOOR_TOP, lod, color(self.enamel, 1.14));
        face.wall_finish(
            exterior,
            DOOR_TOP,
            height,
            color(self.wall, 1.04),
            self.skin,
        );
        let front = face.outward_detail(exterior);
        self.band(front, &face);

        let panel = Vec3::new(0., 2.54, -0.518);
        face.panel(front, panel, Vec2::new(0.93, 0.49), color(self.stone, 0.91));
        face.panel(
            front,
            panel - Vec3::Z * 0.003,
            Vec2::new(0.88, 0.44),
            color(self.enamel, 0.88),
        );
        if lod != Lod::Far {
            use work_block::lettering::letters;
            let subtitle = match self.site.program {
                Program::Local => "LOCAL",
                Program::District => "DISTRICT",
                Program::Community => "CENTRE",
            };
            letters(
                front,
                &face,
                "HALL",
                Vec3::new(0., 2.60, -0.524),
                0.22,
                self.stone,
            );
            letters(
                front,
                &face,
                subtitle,
                Vec3::new(0., 2.41, -0.524),
                0.091,
                self.stone,
            );
        }
        self.entry_threshold(exterior, entry.base);
    }

    fn entry_threshold(&self, mesh: &mut Batch, at: Vec3) {
        mesh.horizontal(
            at + Vec3::Y * 0.010,
            Vec2::new(0.74, 0.76),
            color(self.stone, 0.86),
        );
    }

    fn band(&self, batch: &mut Batch, face: &FacadeFace) {
        for (y, tall, tint) in [
            (2.86, 0.20, color(self.enamel, 0.91)),
            (2.98, 0.042, color(self.stone, 1.10)),
            (2.74, 0.042, color(self.stone, 0.84)),
        ] {
            face.panel(batch, Vec3::new(0., y, -0.507), Vec2::new(1., tall), tint);
        }
    }

    fn face(&self, base: Vec3) -> FacadeFace {
        FacadeFace {
            base,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * self.outward as f32),
        }
    }

    pub(super) fn floors(&self, building: &BuildingPlan, coord: ChunkCoord) -> SurfaceBatches {
        let mut out = SurfaceBatches::default();
        let Some(floor) = building
            .resolved_storeys
            .as_ref()
            .and_then(|stack| stack.floor(0))
        else {
            return out;
        };
        let origin = ground(coord.origin());
        for cell in floor
            .cells
            .iter()
            .filter(|cell| cell.point.chunk() == coord)
        {
            let FloorCellKind::Room(room) = cell.kind else {
                continue;
            };
            let at = ground(cell.point) - origin + Vec3::Y * (FLOOR + room_floors::FINISH_HEIGHT);
            let (surface, tint) = self.floor_finish(room);
            let mesh = out.with(surface);
            mesh.horizontal(at, Vec2::ONE, tint);
            if cell.point == self.site.reception_approach {
                let delta = self.site.reception_counter;
                let toward_counter = Vec3::new(
                    (delta.x - cell.point.x) as f32,
                    0.,
                    (delta.y - cell.point.y) as f32,
                );
                let span = if toward_counter.x == 0. {
                    Vec2::new(0.70, 0.065)
                } else {
                    Vec2::new(0.065, 0.70)
                };
                mesh.horizontal(
                    at + toward_counter * 0.255 + Vec3::Y * 0.002,
                    span,
                    color(self.enamel, 1.13),
                );
            }
        }
        out
    }

    fn floor_finish(&self, room: RoomKind) -> (Surface, Tint) {
        match room {
            RoomKind::Reception => (Surface::Terrazzo, color(self.stone, 1.12)),
            RoomKind::Circulation => (Surface::Terrazzo, color(self.stone, 0.89)),
            RoomKind::Meeting => (Surface::LivingParquet, color(self.timber, 1.43)),
            RoomKind::Staff | RoomKind::Reading => (Surface::Oak, color(self.timber, 1.36)),
            RoomKind::Bath => (Surface::Terrazzo, color([0.74, 0.77, 0.72], 0.94)),
            _ => (Surface::ShopConcrete, color([0.70, 0.68, 0.62], 0.90)),
        }
    }

    pub(super) fn fixture(
        &self,
        batch: &mut Batch,
        cell: Option<FloorCellKind>,
        slot: &PropSlot,
        at: Vec3,
    ) -> bool {
        if let Some(FloorCellKind::Room(room)) = cell
            && let Some(piece) =
                RecordsPiece::at(self.site, room, slot.point, slot.role, slot.facing)
        {
            self.reading_fixture(batch, slot, at, piece);
            return true;
        }
        match cell {
            Some(FloorCellKind::Room(RoomKind::Reception)) if slot.role == PropRole::Counter => {
                self.reception(batch, slot, at)
            }
            Some(FloorCellKind::Room(room @ (RoomKind::Reception | RoomKind::Meeting)))
                if slot.role == PropRole::Chair =>
            {
                self.chair(batch, slot, at, room == RoomKind::Reception);
                true
            }
            _ => false,
        }
    }

    fn reading_fixture(&self, batch: &mut Batch, slot: &PropSlot, at: Vec3, piece: RecordsPiece) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
        let face = FacadeFace { base: at, rotation };
        let wood = color(self.timber, 1.17);
        let endgrain = color(self.timber, 0.75);
        let edge = color(self.timber, 1.46);
        let metal = color(self.enamel, 1.12);
        let brass = color([0.76, 0.58, 0.35], 1.);
        let paper = color([0.87, 0.83, 0.70], 1.);
        let mut block = |position: [f32; 3], dimensions: [f32; 3], tint| {
            batch.surface_oriented_box(
                at + rotation * Vec3::from_array(position),
                Vec3::from_array(dimensions),
                rotation,
                tint,
                Surface::Concrete,
            );
        };

        let [width, length] = piece.cover();
        let (support, _) = piece.stock_surface();
        let deck_depth = 0.046;
        block(
            [0., support.y - deck_depth * 0.5, 0.],
            [width, deck_depth, length],
            edge,
        );
        match piece {
            RecordsPiece::Desk => {
                for x in [-0.405, 0.405] {
                    for z in [-0.253, 0.256] {
                        block([x, 0.40, z], [0.053, 0.80, 0.060], endgrain);
                    }
                    block([x, 0.742, 0.], [0.053, 0.102, 0.62], wood);
                    block([x, 0.22, 0.01], [0.046, 0.066, 0.54], endgrain);
                }
                block([0., 0.732, 0.266], [0.79, 0.122, 0.08], wood);
                block([-0.252, 0.742, -0.264], [0.285, 0.103, 0.077], wood);
                block([-0.25, 0.743, -0.307], [0.085, 0.019, 0.016], brass);

                // Archive pigeonholes and lamp share a back strip beyond the live documents.
                block([-0.165, 0.861, 0.204], [0.55, 0.038, 0.251], wood);
                block([-0.165, 1.159, 0.203], [0.55, 0.028, 0.254], edge);
                block([-0.165, 1.014, 0.314], [0.546, 0.28, 0.031], endgrain);
                for x in [-0.421, -0.161, 0.096] {
                    block([x, 1.014, 0.207], [0.036, 0.278, 0.246], wood);
                }
                block([-0.165, 1.010, 0.206], [0.52, 0.025, 0.238], edge);
                for (x, y, w, tint) in [
                    (-0.292, 0.904, 0.182, paper),
                    (-0.294, 0.934, 0.161, color([0.69, 0.58, 0.36], 1.1)),
                    (-0.036, 1.041, 0.167, paper),
                ] {
                    block([x, y, 0.198], [w, 0.024, 0.168], tint);
                }
                block(
                    [-0.164, 1.156, 0.069],
                    [0.104, 0.030, 0.014],
                    color(self.stone, 0.99),
                );

                block([0.296, 0.858, 0.219], [0.185, 0.032, 0.167], metal);
                block([0.295, 0.989, 0.249], [0.028, 0.248, 0.028], brass);
                block([0.295, 1.102, 0.194], [0.028, 0.033, 0.115], brass);
                block([0.298, 1.101, 0.168], [0.238, 0.064, 0.15], metal);
                block([0.298, 1.068, 0.167], [0.213, 0.012, 0.125], paper);
            }
            RecordsPiece::Shelf => {
                for x in [-0.415, 0.415] {
                    block([x, 0.526, 0.], [0.060, 1.05, 0.638], wood);
                    block([x, 0.048, 0.], [0.069, 0.095, 0.611], endgrain);
                }
                block([0., 0.571, 0.297], [0.78, 0.947, 0.030], endgrain);
                for y in [0.141, 0.572] {
                    block([0., y, 0.], [0.79, 0.033, 0.638], edge);
                    block([0., y - 0.018, -0.309], [0.79, 0.049, 0.032], wood);
                }
                // Closed document cases occupy lower compartments. The upper display
                // remains a continuous, unobstructed support for transferable volumes.
                for (x, deck, w, label) in [
                    (-0.199, 0.158, 0.319, color([0.66, 0.57, 0.42], 1.)),
                    (0.195, 0.158, 0.286, metal),
                    (-0.214, 0.589, 0.249, metal),
                ] {
                    block([x, deck + 0.130, 0.012], [w, 0.260, 0.463], label);
                    block([x, deck + 0.249, 0.01], [w + 0.023, 0.032, 0.477], endgrain);
                    block([x, deck + 0.148, -0.226], [0.116, 0.057, 0.013], paper);
                    block([x, deck + 0.148, -0.234], [0.055, 0.013, 0.010], brass);
                }
                block([0.19, 0.610, -0.014], [0.251, 0.042, 0.414], metal);
                block([0.196, 0.643, 0.004], [0.226, 0.025, 0.337], paper);
            }
        }
        if piece == RecordsPiece::Desk {
            work_block::lettering::letters(
                batch,
                &face,
                "FILE",
                Vec3::new(-0.164, 1.156, 0.061),
                0.022,
                self.enamel,
            );
        }
    }

    fn reception(&self, batch: &mut Batch, slot: &PropSlot, at: Vec3) -> bool {
        let Some(side) = reception_side(self.site, slot.point, slot.facing) else {
            return false;
        };
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let face = FacadeFace { base: at, rotation };
        let mut piece = |x, y, z, w, h, d, tint| {
            batch.surface_oriented_box(
                at + rotation * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                rotation,
                tint,
                Surface::Concrete,
            );
        };
        let wood = color(self.timber, 1.19);
        let edge = color(self.timber, 0.72);
        piece(0., 0.065, 0.012, 0.76, 0.13, 0.56, edge);
        piece(0., 0.44, -0.009, 0.81, 0.68, 0.57, wood);
        piece(
            0.,
            COUNTER_TOP - COUNTER_TOP_THICKNESS * 0.5,
            0.,
            COUNTER_WIDTH,
            COUNTER_TOP_THICKNESS,
            COUNTER_DEPTH,
            color(self.stone, 0.99),
        );
        piece(0., 0.45, -0.305, 0.71, 0.45, 0.04, color(self.enamel, 1.07));
        for x in [-0.39, 0.39] {
            piece(x, 0.45, -0.311, 0.037, 0.66, 0.032, edge);
        }
        for y in [0.20, 0.70] {
            piece(0., y, -0.321, 0.72, 0.029, 0.022, color(self.stone, 0.80));
        }
        work_block::lettering::letters(
            batch,
            &face,
            "INFO",
            Vec3::new(0., 0.51, -0.327),
            0.138,
            self.stone,
        );
        true
    }

    fn chair(&self, batch: &mut Batch, slot: &PropSlot, at: Vec3, waiting: bool) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
        let mut piece = |at_local, size, tint| {
            batch.surface_oriented_box(
                at + rotation * at_local,
                size,
                rotation,
                tint,
                Surface::Concrete,
            );
        };
        let frame = color(self.timber, 0.79);
        let fabric = color(self.enamel, if waiting { 1.48 } else { 1.24 });
        for x in [-0.183, 0.183] {
            for z in [-0.169, 0.165] {
                piece(Vec3::new(x, 0.205, z), Vec3::new(0.041, 0.41, 0.040), frame);
            }
            piece(
                Vec3::new(x, 0.628, 0.172),
                Vec3::new(0.042, 0.40, 0.045),
                frame,
            );
        }
        piece(Vec3::new(0., 0.40, 0.), Vec3::new(0.46, 0.061, 0.42), frame);
        piece(
            Vec3::new(0., 0.442, -0.006),
            Vec3::new(0.42, 0.051, 0.38),
            fabric,
        );
        piece(
            Vec3::new(0., 0.726, 0.172),
            Vec3::new(0.39, 0.162, 0.062),
            fabric,
        );
        if waiting {
            for x in [-0.224, 0.224] {
                piece(Vec3::new(x, 0.62, 0.), Vec3::new(0.037, 0.038, 0.37), frame);
                piece(
                    Vec3::new(x, 0.52, -0.126),
                    Vec3::new(0.036, 0.18, 0.041),
                    frame,
                );
            }
        }
    }
}

fn reception_side(site: &NeighborhoodHall, point: Point, facing: u8) -> Option<usize> {
    if point != site.reception_counter {
        return None;
    }
    signed_side(point, site.reception_approach, facing)
}

fn signed_side(point: Point, stand: Point, facing: u8) -> Option<usize> {
    let side = usize::from(facing);
    let (x, y) = *SIDES.get(side)?;
    (Point::new(point.x + x, point.y + y) == stand).then_some(side)
}

fn outward_side([x, y]: [i32; 2]) -> Option<usize> {
    SIDES.iter().position(|&side| side == (-x, -y))
}

fn same_front_line(point: Point, door: Point, forward: [i32; 2]) -> bool {
    (point.x - door.x) * forward[0] + (point.y - door.y) * forward[1] == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_hall() -> NeighborhoodHall {
        NeighborhoodHall {
            entrance: Point::new(-20, -48),
            approach: Point::new(-20, -49),
            forward: [0, 1],
            program: Program::Local,
            min: Point::new(-25, -48),
            max: Point::new(-13, -39),
            reception_counter: Point::new(-17, -46),
            reception_approach: Point::new(-18, -46),
            reception_staff: Point::new(-16, -46),
            records_counter: Point::new(-16, -43),
            records_approach: Point::new(-17, -43),
            records_shelf: Point::new(-16, -41),
            records_shelf_approach: Point::new(-17, -41),
            meeting_door: Point::new(-21, -45),
            staff_door: Point::new(-18, -43),
            bath_door: Point::new(-21, -41),
        }
    }

    #[test]
    fn visible_reception_stock_fits_the_actual_countertop() {
        let site = local_hall();
        let counter = site.reception_counter;
        assert_eq!(reception_side(&site, counter, 3), Some(3));
        assert_eq!(reception_side(&site, counter, 1), None);
        assert_eq!(reception_side(&site, site.records_counter, 3), None);

        let view = HallView::new(&site, None).expect("south-facing hall");
        let mut mesh = Batch::default();
        assert!(view.fixture(
            &mut mesh,
            Some(FloorCellKind::Room(RoomKind::Reception)),
            &PropSlot {
                point: counter,
                facing: 3,
                role: PropRole::Counter
            },
            Vec3::ZERO,
        ));
        let (top, area) = counter_stock_surface();
        let deck = mesh
            .positions
            .iter()
            .fold(Vec2::ZERO, |extent, &[x, y, z]| {
                if (y - top.y).abs() < 0.000_01 {
                    extent.max(Vec2::new(z.abs(), x.abs()))
                } else {
                    extent
                }
            });
        assert_eq!(top, Vec3::Y * COUNTER_TOP);
        assert!((deck * 2. - Vec2::new(COUNTER_WIDTH, COUNTER_DEPTH)).length() < 0.000_01);
        assert!(deck.cmpgt(area * 0.5).all());
    }

    #[test]
    fn records_decks_fit_live_stock_and_exclude_static_dressing() {
        use worldgen::furnishing::dressing::{DressingKind, DressingMount, RoomDressing};
        use worldgen::storeys::FloorCell;

        let site = local_hall();
        let view = HallView::new(&site, Some(DesignSchool::ArtsAndCrafts)).unwrap();
        for (fixture, point, role, generic_mark) in [
            (
                RecordsPiece::Desk,
                site.records_counter,
                PropRole::Table,
                DressingKind::Computer,
            ),
            (
                RecordsPiece::Shelf,
                site.records_shelf,
                PropRole::Shelf,
                DressingKind::Bookcase,
            ),
        ] {
            let slot = PropSlot {
                point,
                facing: 3,
                role,
            };
            let mark = RoomDressing {
                kind: generic_mark,
                anchor: point,
                facing: slot.facing,
                mount: DressingMount::Furniture {
                    lateral: 0,
                    depth: 0,
                },
                variant: 0,
            };
            let kind = FloorCellKind::Room(RoomKind::Reading);
            let mut floor = FloorPlan {
                level: 0,
                cells: vec![FloorCell { point, kind }],
                props: vec![slot],
                edges: vec![],
            };
            assert!(covers_dressing(&site, &floor, &mark));
            assert!(!covers_dressing(
                &site,
                &floor,
                &RoomDressing {
                    mount: DressingMount::Wall,
                    ..mark
                },
            ));
            floor.cells[0].kind = FloorCellKind::Room(RoomKind::Staff);
            assert!(!covers_dressing(&site, &floor, &mark));
            assert_eq!(
                RecordsPiece::at(&site, RoomKind::Reading, point, role, 1),
                None
            );

            let mut mesh = Batch::default();
            assert!(view.fixture(&mut mesh, Some(kind), &slot, Vec3::ZERO));
            let local = Quat::from_rotation_y(FRAC_PI_2 * f32::from(slot.facing));
            let vertices: Vec<_> = mesh
                .positions
                .iter()
                .map(|&p| local * Vec3::from_array(p))
                .collect();
            let (top, size) = fixture.stock_surface();
            let (lo, hi) = vertices.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| {
                if (p.y - top.y).abs() > 0.000_01 {
                    return (lo, hi);
                }
                let horizontal = Vec2::new(p.x, p.z);
                (lo.min(horizontal), hi.max(horizontal))
            });
            let center = Vec2::new(top.x, top.z);
            let half = size * 0.5;
            assert!(lo.cmplt(center - half).all() && hi.cmpgt(center + half).all());

            // The model's raised components must clear the entire stock envelope.
            for triangle in mesh.indices.chunks_exact(3) {
                let corners: Vec<_> = triangle.iter().map(|&i| vertices[i as usize]).collect();
                if corners.iter().all(|p| p.y <= top.y + 0.000_01) {
                    continue;
                }
                assert!(
                    corners.iter().all(|p| p.z > (center + half).y)
                        || corners.iter().all(|p| p.z < (center - half).y)
                        || corners.iter().all(|p| p.x > (center + half).x)
                        || corners.iter().all(|p| p.x < (center - half).x),
                    "raised model geometry blocks the signed {fixture:?} display",
                );
            }
        }
    }

    #[test]
    fn only_the_signed_facade_line_gets_the_entrance_band() {
        let door = Point::new(-41, 126);
        for (side, (x, y)) in SIDES.into_iter().enumerate() {
            let forward = [-x, -y];
            assert_eq!(outward_side(forward), Some(side));
            assert!(same_front_line(
                Point::new(door.x + 3 * y, door.y - 3 * x),
                door,
                forward,
            ));
            assert!(!same_front_line(
                Point::new(door.x + x, door.y + y),
                door,
                forward,
            ));
        }
    }
}
