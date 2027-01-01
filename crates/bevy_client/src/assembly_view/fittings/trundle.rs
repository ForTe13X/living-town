//! A domestic bed shares the control cell with the extended foot.
//! The mattress rises only once it is clear of the stationary apron.
use super::*;
use models::PadKind;
use sandbox_world::{
    Sandbox,
    routines::{FixtureUse, atomic::AtomicKind},
};
use std::sync::Arc;
use worldgen::{Point, storeys::StoreyPosition};

fn smooth(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn slide(phase: f32) -> f32 {
    smooth((bedding::seated_phase(phase) - 0.42) / 0.25)
}

pub(super) fn extension(phase: f32) -> Vec3 {
    let (slide, lift) = travel().carriage(phase);
    Vec3::new(0., lift, slide)
}

pub(super) fn head(at: Point, approach: Point) -> Fitted {
    let dir = run::delta(at, approach);
    Fitted {
        frame: Frame {
            origin: Vec3::ZERO,
            rot: Quat::from_rotation_y(dir.x.atan2(dir.z)),
        },
        scale: Vec3::ONE,
        model: library().pieces[&Model::Daybed].clone(),
    }
}

/// The cabinet faces the original aisle. Its upper surface still has
/// to hold the decor at the height specified in the room plan.
pub(super) fn bridge(facing: u8) -> Fitted {
    use worldgen::furnishing::domestic::BedroomStorage;
    let kit = library();
    let model = kit.pieces[&Model::LinenBridge].clone();
    let support = *kit.overhead.get_or_init(|| {
        let crown = model.vertices.iter().map(|v| v.xyz.y).fold(0., f32::max);
        f32::from(BedroomStorage::CROWN_MM) * MM - crown
    });
    Fitted {
        frame: Frame {
            origin: Vec3::Y * support,
            rot: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * f32::from(facing)),
        },
        scale: Vec3::ONE,
        model,
    }
}

pub(in crate::assembly_view) fn bridge_decks() -> [models::Tray; 2] {
    let fit = bridge(0);
    std::array::from_fn(|i| {
        let deck = &fit.model.trays[i];
        models::Tray {
            y: fit.frame.origin.y + deck.y,
            ..*deck
        }
    })
}

#[derive(Clone, Copy)]
pub(super) struct Travel {
    parked: f32,
    extended: f32,
    folded: f32,
    raised: f32,
    pivot: f32,
}

impl Travel {
    fn measured(kit: &models::Library) -> Self {
        let pieces = &kit.pieces;
        let head = &pieces[&Model::Daybed];
        let base = &pieces[&Model::BedSled];
        let leaf = &pieces[&Model::BedLeaf];
        let moving = base.vertices.iter().chain(&leaf.vertices);
        let (rear, front) = moving.fold((0f32, 0f32), |(a, b), v| (a.min(v.xyz.z), b.max(v.xyz.z)));
        let apron = head.vertices.iter().map(|v| v.xyz.z).fold(0f32, f32::max);
        let pull = base.vertices.iter().map(|v| v.xyz.y).fold(0f32, f32::max);
        let top = |piece: &Template| f32::from(piece.contact.expect("bed sleep contact").2) * MM;
        Self {
            parked: 0.490 - front,
            extended: apron + 0.007 - rear,
            folded: pull + 0.004,
            raised: top(head) - top(leaf),
            pivot: base
                .pads
                .iter()
                .find(|p| p.0 == PadKind::Lift)
                .expect("bed lift")
                .center()
                .y,
        }
    }

    fn carriage(&self, t: f32) -> (f32, f32) {
        let slide = slide(t);
        let lift = smooth((bedding::seated_phase(t) - 0.68) / 0.25);
        (
            self.parked + (self.extended - self.parked) * slide,
            self.folded + (self.raised - self.folded) * lift,
        )
    }
}
fn travel() -> Travel {
    let kit = library();
    *kit.travel.get_or_init(|| Travel::measured(&kit))
}

pub(in crate::assembly_view) struct Trundle {
    frame: Frame,
    finishes: Arc<Finishes>,
}

impl Trundle {
    pub(super) fn new(frame: Frame, finishes: Arc<Finishes>) -> Self {
        Self { frame, finishes }
    }

    fn display(&self, batch: &mut Batch, t: f32) {
        let travel = travel();
        let (z, y) = travel.carriage(t);
        let rot = self.frame.rot;
        for (part, dy) in [(Model::BedSled, 0.), (Model::BedLeaf, y)] {
            Fitted {
                frame: Frame {
                    origin: self.frame.point(Vec3::new(0., dy, z)),
                    rot,
                },
                scale: Vec3::ONE,
                model: library().pieces[&part].clone(),
            }
            .emit(batch, &self.finishes);
        }
        // Each scissor is a pair of rigid half-metre links on separate
        // tracks. Their ends slide equally about the central pivot.
        let mid = 0.5 * (travel.pivot + y);
        let pitch = ((y - travel.pivot - 0.014) / 0.50).asin();
        let iron = color([0.18, 0.20, 0.21], 1.);
        for side in [-1., 1.] {
            for (offset, angle) in [(0.305, pitch), (0.355, -pitch)] {
                batch.oriented_box(
                    self.frame.point(Vec3::new(side * offset, mid, z)),
                    Vec3::new(0.023, 0.014, 0.50),
                    rot * Quat::from_rotation_x(angle),
                    iron,
                );
            }
            batch.oriented_box(
                self.frame.point(Vec3::new(side * 0.33, mid, z)),
                Vec3::new(0.086, 0.013, 0.014),
                rot,
                color([0.49, 0.39, 0.19], 1.),
            );
        }
    }
}

impl live::Effect for Trundle {
    fn accepts(&self, activity: AtomicKind) -> bool {
        activity == AtomicKind::Sleep
    }
    fn sample(&self, user: FixtureUse) -> f32 {
        bedding::daybed_phase(user.total_ticks, user.timing.fraction())
    }
    fn draw(&self, batch: &mut Batch, _user: FixtureUse, t: f32) {
        self.display(batch, t);
    }
    fn held(&self, world: &Sandbox, at: StoreyPosition) -> bool {
        world.bed_occupied(at)
    }
    fn idle(&self, batch: &mut Batch, held: bool) {
        self.display(batch, if held { 1. } else { 0. });
    }
}

#[cfg(test)]
mod tests {
    use super::super::contact::Site;
    use super::*;

    #[test]
    fn a_carriage_holds_the_quilt_level_and_clears_the_frame_before_lifting() {
        let t = travel();
        let pieces = &library().pieces;
        let mut prev = t.carriage(0.);
        let h = &pieces[&Model::Daybed];
        let mattress = &pieces[&Model::BedLeaf];
        let sled = &pieces[&Model::BedSled];
        let top = |m: &Template| f32::from(m.contact.unwrap().2) * MM;
        assert!((top(h) - top(mattress) - t.raised).abs() < 1e-5);
        let front = h.vertices.iter().map(|v| v.xyz.z).fold(0f32, f32::max);
        let rear = mattress
            .vertices
            .iter()
            .map(|v| v.xyz.z)
            .fold(0f32, f32::min);
        let bay = h
            .vertices
            .iter()
            .filter(|v| v.xyz.x.abs() < 0.410)
            .map(|v| v.xyz.y)
            .fold(f32::INFINITY, f32::min);
        assert!((0.20..0.40).contains(&(t.raised - t.pivot)));
        for tick in 0..=120 {
            let (z, y) = t.carriage(tick as f32 / 120.);
            assert!(z >= prev.0 && y >= prev.1);
            if z < t.extended - 1e-5 {
                assert_eq!(y, t.folded);
            }
            if y > t.folded + 1e-5 {
                assert!(z + rear > front + 0.005);
            }
            for v in &sled.vertices {
                assert!(v.xyz.y < y && (-0.5..1.5).contains(&(v.xyz.z + z)));
            }
            for v in &mattress.vertices {
                let depth = v.xyz.z + z;
                assert!((-0.50..1.50).contains(&depth) && v.xyz.x.abs() < 0.410);
                if depth <= front {
                    assert!(v.xyz.y + y < bay);
                }
            }
            prev = (z, y);
        }
        assert!((prev.1 - t.raised).abs() < 1e-5);
    }

    #[test]
    fn the_hip_contact_follows_the_head_in_all_four_orientations() {
        for p in [Point::new(-64177, 308161), Point::new(0, 0)] {
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let q = Point::new(p.x + dx, p.y + dy);
                let mut fit = head(p, q);
                fit.frame.origin = run::delta(q, p);
                let body = fit.contact(Site::Grid(p), 2).unwrap();
                let axis = run::delta(p, q);
                assert!(body.sleep);
                assert!((Quat::from_rotation_y(body.yaw) * Vec3::Z - axis).length() < 1e-5);
                assert!((body.horizontal() + axis * 0.595).length() < 0.001);
                assert!((0.70..0.74).contains(&body.hips_y()));
            }
        }
    }
}
