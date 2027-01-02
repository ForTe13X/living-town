//! The seat turns toward the table, even when the aisle runs along its side.
//! Measure after subtracting the tile origin so the result survives a rebase.
use super::{run::delta, *};
use crate::assembly_view::ViewAssets;
use worldgen::{Point, furnishing::service::DiningPlace};

const TABLE_TOP: f32 = 0.750;
const PLATE_OFFSET: f32 = 0.295;

/// Both the hide and chenille assets in build_parlor_seating.py put
/// the cushion centre 54 mm forward, with its top at 373 + 70 mm.
/// Measure from the seat, independent of which side of a sofa is in use.
pub(super) struct Lounge {
    pub cushion: Vec3,
    pub facing: Vec3,
}
impl Lounge {
    pub fn at(seat: Point, aisle: Point) -> Self {
        let facing = delta(seat, aisle);
        Self {
            cushion: Vec3::Y * 0.443 + facing * 0.054,
            facing,
        }
    }
    pub(super) fn contact(
        &self,
        address: super::contact::Site,
        level: i8,
    ) -> Option<super::contact::BodyContact> {
        Some(super::contact::BodyContact {
            offset: self.cushion - self.facing,
            yaw: self.facing.x.atan2(self.facing.z),
            sleep: false,
            food: Some(self.tray().plate_on_tray()?.food_point()? - self.facing),
            backrest: None,
            picture: None,
            address,
            level,
        })
    }
    pub(super) fn tray(&self) -> Fitted {
        let out = -self.facing;
        Fitted {
            frame: Frame {
                origin: self.cushion + self.facing * 0.303 + Vec3::Y * 0.180,
                rot: Quat::from_rotation_y(out.x.atan2(out.z)),
            },
            scale: Vec3::ONE,
            model: library().pieces[&Model::LapTray].clone(),
        }
    }
}

struct Place {
    /// Relative to the chair tile.
    seat: Fitted,
    /// Relative to an adjacent table. A single fitted place includes its plate.
    dish: Option<Fitted>,
}

impl Place {
    fn new(seat: Point, aisle: Point, table: Point) -> Self {
        let single = seat == table;
        let out = if single {
            delta(seat, aisle)
        } else {
            delta(table, seat)
        };
        let rot = Quat::from_rotation_y(out.x.atan2(out.z));
        let piece = |model, origin, scale| Fitted {
            frame: Frame { origin, rot },
            scale,
            model: library().pieces[&model].clone(),
        };
        if single {
            Self {
                seat: piece(Model::BreakfastTable, Vec3::ZERO, Vec3::new(1., 1., 0.87)),
                dish: None,
            }
        } else {
            // Keep all four legs inside the chair tile. The near edge of
            // either table leaf supports the linen and the entire cutlery.
            Self {
                seat: piece(Model::SideChair, out * -0.217, Vec3::ONE),
                dish: Some(piece(
                    Model::PlaceSetting,
                    Vec3::Y * TABLE_TOP + out * PLATE_OFFSET,
                    Vec3::ONE,
                )),
            }
        }
    }
}

impl Run {
    pub(in crate::assembly_view) fn install_place(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        chair: Entity,
        table: Entity,
        place: DiningPlace,
    ) {
        let side = place.side;
        let at = side.at;
        let Some(surface) = place.table() else {
            self.install_lap_tray(
                commands,
                chair,
                at,
                Lounge::at(at.point, side.approach).tray(),
            );
            return;
        };
        let place = Place::new(at.point, side.approach, surface);
        self.install_at(commands, meshes, assets, chair, at, [place.seat]);
        if let Some(plate) = place.dish {
            // Hide the plate with its supporting table. Resolve its live
            // contents using only the lease of this particular chair.
            self.install_at(commands, meshes, assets, table, at, [plate]);
        }
    }
}

pub(super) fn contact(
    at: Point,
    standing: Point,
    table: Point,
    address: super::contact::Site,
    level: i8,
) -> Option<super::contact::BodyContact> {
    let mut place = Place::new(at, standing, table);
    place.seat.frame.origin += delta(standing, at);
    let mut seat = place.seat.contact(address, level)?;
    if let Some(plate) = place.dish {
        seat.food = Some(delta(standing, table) + plate.food_point()?);
    }
    Some(seat)
}

/// Progress from the aisle to a loaded seat. The return uses the same
/// samples backwards, including after a load or a change of protagonist.
pub(crate) struct SeatTransfer;

impl SeatTransfer {
    pub(super) fn meal_edge(duration: f32) -> f32 {
        (duration * 0.375).min(1.95)
    }

    pub(crate) fn phase(user: sandbox_world::routines::FixtureUse) -> f32 {
        let timing = user.timing;
        if eating::serving(user.activity).is_some() {
            // Bite and chair travel share the meal's authored clock.
            let seconds =
                f32::from(user.total_ticks.max(1)) * sandbox_world::WORLD_TICK.as_secs_f32();
            let u = timing.fraction();
            return (u.min(1. - u) * seconds / Self::meal_edge(seconds)).clamp(0., 1.);
        }
        // A short visit can start part-way through a simulation tick.
        // Keep both transfers on the actual interval, with time at rest.
        let edge = (0.44 * (timing.elapsed + timing.remaining).as_secs_f32()).min(1.25);
        (timing.elapsed.min(timing.remaining).as_secs_f32() / edge.max(f32::EPSILON)).clamp(0., 1.)
    }

    // The backrest moves only under the hand or under the seated hips.
    pub(crate) const GRASP: f32 = 0.32;
    pub(crate) const RELEASE: f32 = 0.44;
    pub(crate) const SLIDE: f32 = 0.83;

    pub(crate) fn extension(phase: f32) -> f32 {
        let t = ((phase - Self::GRASP) / (Self::RELEASE - Self::GRASP))
            .min((1. - phase) / (1. - Self::SLIDE))
            .clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}

impl models::Chair {
    pub(super) fn fitted_grips(self, fit: &Fitted) -> [Vec3; 2] {
        self.grips.map(|g| {
            fit.frame
                .point(fit.scale * Vec3::from_array(g.map(f32::from)) * MM)
        })
    }
}

#[derive(Component)]
pub(crate) struct ChairPart {
    site: Point,
    at: worldgen::storeys::StoreyPosition,
    travel: Vec3,
    grips: [Vec3; 2],
}

impl ChairPart {
    /// Socket in the actual movable mesh, including the fitting's rotation
    /// and scale. The near hand uses the opposite socket when turned in.
    pub(crate) fn grip(
        &self,
        user: sandbox_world::routines::FixtureUse,
        hand: usize,
    ) -> Option<Vec3> {
        (self.site == user.site && self.at == user.at).then(|| self.grips[1 - hand])
    }
}

impl Fitted {
    pub(in crate::assembly_view) fn install_chair(
        &self,
        commands: &mut Commands,
        (meshes, assets): (&mut Assets<Mesh>, &ViewAssets),
        parent: Entity,
        site: Point,
        at: worldgen::storeys::StoreyPosition,
        finishes: &Finishes,
    ) {
        let Some(guide) = self.model.chair else {
            return;
        };
        let mut batch = Batch::default();
        self.emit_section(
            &mut batch,
            finishes,
            guide.split.vertex..self.model.vertices.len(),
            guide.split.triangle * 3..self.model.indices.len(),
        );
        let part = batch
            .spawn(commands, meshes, assets, parent)
            .expect("loose chair mesh");
        commands.entity(part).insert(ChairPart {
            site,
            at,
            grips: guide.fitted_grips(self),
            travel: self.frame.rot * Vec3::Z * (f32::from(guide.pull) * MM),
        });
    }
}

/// Keep the table and its place setting in the fixed batch. Each loose
/// chair gets one mesh for its lifetime, even in a room with many diners.
pub(in crate::assembly_view) fn move_chairs(
    expedition: Res<crate::Expedition>,
    mut chairs: Query<(&ChairPart, &mut Transform)>,
) {
    for (chair, mut pose) in &mut chairs {
        let shift = expedition
            .world
            .fixture_users(chair.site, chair.at)
            .find(|u| u.service == sandbox_world::ai::affordances::AffordanceKind::DiningChair)
            .map_or(Vec3::ZERO, |u| {
                chair.travel * SeatTransfer::extension(SeatTransfer::phase(u))
            });
        if pose.translation != shift {
            pose.translation = shift;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::fittings::contact::Site;
    use models::PadKind;

    #[test]
    fn place_mat_follows_the_removable_tray_in_every_orientation() {
        let at = Point::new(241776, -130421);
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let aisle = Point::new(at.x + dx, at.y + dy);
            let lounge = Lounge::at(at, aisle);
            let front = lounge.facing;
            let board = lounge.tray();
            let china = board.on_pad(board.support(PadKind::PlaceSetting).unwrap());
            let dish = Fitted {
                frame: china,
                scale: board.scale,
                model: library().pieces[&Model::PlaceSetting].clone(),
            };
            let food = dish.on_pad(dish.support(PadKind::Food).unwrap()).origin;
            let reach = food - lounge.cushion;
            assert!((reach.dot(front) - 0.303).abs() < 0.001);
            assert!(reach.dot(Vec3::Y.cross(front)).abs() < 0.001);
            assert!((0.24..0.28).contains(&reach.y));
            for shape in [board, dish] {
                for v in &shape.model.vertices {
                    let p = shape.frame.point(v.xyz);
                    assert!(p.dot(Vec3::Y.cross(front)).abs() < 0.241);
                    assert!((0.18..0.53).contains(&p.dot(front)));
                    assert!((0.620..0.740).contains(&p.y));
                }
            }
        }
    }

    #[test]
    fn seating_and_servings_fit_the_same_table_from_every_aisle() {
        let seat = Point::new(-432101, 430141);
        let sides =
            [(0, 1), (1, 0), (0, -1), (-1, 0)].map(|(x, z)| Point::new(seat.x + x, seat.y + z));
        for table in sides.into_iter().chain([seat]) {
            for aisle in sides.into_iter().filter(|&q| q != table) {
                let place = Place::new(seat, aisle, table);
                let chair = place.seat;
                let contact = chair.contact(Site::Grid(seat), 7).expect("fitted chair");
                assert!(!contact.sleep && (0.48..0.53).contains(&contact.offset.y));
                for v in &chair.model.vertices {
                    let p = chair.frame.point(chair.scale * v.xyz);
                    assert!(
                        p.x.abs() < 0.5 && p.z.abs() < 0.5,
                        "chair crossed a cell at {p}"
                    );
                }
                // The trestle has 443 mm from the last cell centre to
                // the short end. Four settings must also fit a round top.
                if let Some(dish) = &place.dish {
                    let out = delta(table, seat);
                    for v in &dish.model.vertices {
                        let p = dish.frame.point(dish.scale * v.xyz);
                        assert!(p.x.abs().max(p.z.abs()) < 0.443 && p.xz().length() < 0.487);
                        assert!(p.dot(out) > p.dot(out.cross(Vec3::Y)).abs());
                    }
                }
                let fitted = place.dish.unwrap_or(chair);
                let pad = fitted.support(PadKind::Food).expect("installed plate");
                let plate = delta(seat, table) + fitted.on_pad(pad).origin;
                let reach = Quat::from_rotation_y(-contact.yaw) * (plate - contact.offset);
                assert!(
                    reach.x.abs() < 0.04 && (0.31..0.50).contains(&reach.z),
                    "{reach}"
                );
            }
        }
    }
}
