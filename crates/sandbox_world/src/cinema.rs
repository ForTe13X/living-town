//! Independently scheduled screenings run on the saved simulation clock.
use crate::{Sandbox, hotel_sound::floor_enclosure, stock::ItemKind};
use worldgen::{
    Point, RoomKind,
    regional::TWIN_CINEMA_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CinemaShow {
    pub projector: StoreyPosition,
    pub playing: bool,
    pub elapsed_ticks: u64,
    pub program: u8,
}

pub(super) const FEATURE_TICKS: u64 = 180;
pub(super) fn phase(tick: u64, program: u8) -> u64 {
    (tick % 224 + u64::from(program) * 28) % 224
}

impl Sandbox {
    fn cinema_sound_floor(&self) -> Option<(&FloorPlan, &'static str)> {
        if self.generation_version() < TWIN_CINEMA_REGION_GENERATOR_VERSION {
            return None;
        }
        self.cinema_auditoriums()?;
        let floor = self.active_interior()?.floor(self.player_level())?;
        let surface = match (floor.level, floor.cell(self.player())?) {
            (0, FloorCellKind::Room(RoomKind::Meeting)) => "Carpet",
            (
                1,
                FloorCellKind::Room(RoomKind::Staff | RoomKind::Storage | RoomKind::Circulation)
                | FloorCellKind::Door,
            ) => "Ceramic",
            _ => return None,
        };
        Some((floor, surface))
    }

    /// A footfall uses the fitted finish even when the destination carries an auditorium chair.
    pub fn cinema_step_surface(&self) -> Option<&'static str> {
        self.cinema_sound_floor().map(|(_, surface)| surface)
    }

    pub fn cinema_inside_fraction(&self) -> Option<f32> {
        let (floor, _) = self.cinema_sound_floor()?;
        // The air over the auditorium is inside the roof on the booth storey.
        Some(floor_enclosure(self, floor, |p| floor.cell(p).is_some()))
    }

    pub(super) fn chair_facing(&self, point: Point) -> Option<[i32; 2]> {
        self.cinema_auditoriums()?
            .iter()
            .find(|h| h.seats.binary_search(&point).is_ok())
            .map(|h| h.facing)
    }

    /// Native hall probes distinguish a chair's solid square from its
    /// directional boundary. A player may move along the row past chair backs.
    pub(super) fn chair_passage(&self, from: Point, to: Point) -> Option<bool> {
        let a = self.chair_facing(from);
        let b = self.chair_facing(to);
        if a.is_none() && b.is_none() {
            return None;
        }
        let [dx, dy] = [to.x - from.x, to.y - from.y];
        Some(a != Some([dx, dy]) && b != Some([-dx, -dy]) && (b.is_some() || self.is_walkable(to)))
    }

    /// Read the upstairs print from either storey. Emptying one projector
    /// extinguishes its own image while the other programme keeps time.
    pub fn cinema_show(&self, screen: Point) -> Option<CinemaShow> {
        let hall = self
            .cinema_auditoriums()?
            .iter()
            .find(|h| h.screen.point == screen)?;
        let program = hall.number - 1;
        let elapsed_ticks = phase(self.inhabitant_tick(), program);
        Some(CinemaShow {
            projector: hall.projector,
            elapsed_ticks,
            program,
            playing: elapsed_ticks < FEATURE_TICKS
                && self.fixture_has_item(hall.projector, ItemKind::FilmCan),
        })
    }
}
