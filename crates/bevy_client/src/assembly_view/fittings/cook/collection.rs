//! Render the closed panel as part of the same persistent fitting that
//! opens on collection. Pickup and wrist contacts share the shelf frame.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Retrieval {
    pub hands: [Vec3; 2],
    offset: Vec3,
    center: Vec3,
    radius: f32,
    fraction: f32,
}

fn ease(t: f32, a: f32, b: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0., 1.);
    k * k * (3. - 2. * k)
}

impl Retrieval {
    // Reserve enough of the same action clock to plant, crouch and
    // withdraw. The grip, panel motion, packet and contact sounds
    // share the start of the pull and its reflected closing stroke.
    pub(in crate::assembly_view) const START: f32 = 0.225;
    const OPEN: f32 = 0.365;
    const LIFT: f32 = 0.49;
    pub(in crate::assembly_view) const GRIP: f32 = 0.47;

    pub(super) fn contact(t: f32) -> Option<MealContact> {
        if (Self::START..Self::OPEN).contains(&t) {
            Some(MealContact::Opening)
        } else if (Self::LIFT..1. - Self::OPEN).contains(&t) {
            Some(MealContact::Take)
        } else if (1. - Self::OPEN..1. - Self::START).contains(&t) {
            Some(MealContact::Closing)
        } else {
            None
        }
    }

    pub fn at(fit: &Fitted, t: f32) -> Option<Self> {
        let panel = fit.model.slide?;
        let slot = fit.trays().first()?;
        let open = ease(t.min(1. - t), Self::START, Self::OPEN);
        let travel =
            Vec3::new(0., f32::from(panel.rise), f32::from(panel.extension)) * MM * fit.scale;
        let offset = travel * open;
        let handle = Vec3::from_array(panel.grip.map(f32::from)) * MM * fit.scale + offset;
        let radius = (slot.depth * fit.scale.z * 0.39).min(0.026);
        let shelf = Vec3::new(
            slot.width * fit.scale.x * 0.26,
            slot.y * fit.scale.y + 1.25 * radius,
            (slot.front - slot.depth * 0.5) * fit.scale.z,
        );
        let pocket = ease(t, 1. - Self::OPEN, 1. - Self::START);
        // Wait outside the swept volume. The food stays on its support
        // up to pickup, then clears the aperture before the return stroke.
        let (center, waiting) = if panel.extension > 0 {
            let exposed = shelf + travel;
            let lifted = Vec3::new(exposed.x, (handle.y + 0.155).max(exposed.y), exposed.z);
            let waiting = lifted + Vec3::Y * 0.041;
            // Keep the package in front of the bent elbow until the
            // grasp releases. The carrier is still crouching here.
            let center = (shelf + travel * ease(t, Self::START, Self::OPEN))
                .lerp(lifted, ease(t, Self::LIFT, 1. - Self::OPEN))
                .lerp(lifted + Vec3::new(0.095, 0.015, 0.105), pocket);
            (center, waiting)
        } else {
            let out = handle.z + 0.095;
            let center = Vec3::new(
                shelf.x + 0.088 * pocket,
                shelf.y + 0.056 * ease(t, Self::LIFT, 0.55) - 0.125 * pocket,
                shelf.z + (out - shelf.z) * ease(t, 0.54, 1. - Self::OPEN) + 0.037 * pocket,
            );
            (center, Vec3::new(shelf.x, shelf.y + 0.025, out + radius))
        };
        let right = waiting.lerp(center + Vec3::Z * radius, ease(t, Self::OPEN, Self::GRIP));
        Some(Self {
            hands: [fit.frame.point(handle), fit.frame.point(right)],
            center: fit.frame.point(center),
            radius,
            offset,
            fraction: t,
        })
    }

    pub(super) fn draw(
        self,
        batch: &mut Batch,
        fit: &Fitted,
        finishes: &Finishes,
        item: Option<ItemKind>,
    ) {
        let split = fit.model.slide.expect("sliding assembly").split;
        let mut panel = fit.clone();
        panel.frame.origin = fit.frame.point(self.offset);
        panel.emit_section(
            batch,
            finishes,
            split.vertex..panel.model.vertices.len(),
            split.triangle * 3..panel.model.indices.len(),
        );
        if let Some(item) = item
            && self.fraction < 1. - Self::START
        {
            let package = Frame {
                origin: self.center,
                rot: fit.frame.rot,
            };
            draw_ingredient(batch, package, item, self.radius);
        }
    }
}

fn draw_ingredient(batch: &mut Batch, frame: Frame, item: ItemKind, r: f32) {
    use ItemKind::*;
    let tint = match item {
        Egg => [0.97, 0.77, 0.54],
        Orange => [1., 0.46, 0.08],
        Apple => [0.91, 0.18, 0.08],
        Milk | FishFillet => [0.44, 0.78, 0.93],
        Bacon | Meat | Ham => [0.78, 0.26, 0.24],
        SaladGreens | Beans => [0.29, 0.59, 0.17],
        _ => [0.73, 0.48, 0.21],
    };
    let tint = color(tint, 1.);
    if matches!(item, Egg | Apple | Orange) {
        const N: usize = 12;
        let ring = |height: f32, span: f32| -> [Vec3; N] {
            std::array::from_fn(|i| {
                let (z, x) = (-std::f32::consts::TAU * i as f32 / N as f32).sin_cos();
                frame.point(Vec3::new(span * x, height, span * z) * r)
            })
        };
        let mut bottom = ring(-1.25, 0.30);
        let mut lower = bottom;
        bottom.reverse();
        batch.triangle_fan_colors(&bottom.map(|p| (p, mul_tint(tint, 0.61))), Vec3::NEG_Y);
        for (y, span, shade) in [
            (-0.89, 0.76, 0.75),
            (-0.47, 0.95, 0.86),
            (0., 1., 0.94),
            (0.58, 0.83, 1.),
            (1., 0.56, 1.),
            (1.22, 0.24, 1.),
        ] {
            let upper = ring(y, span);
            for i in 0..N {
                let j = (i + 1) % N;
                batch.face(
                    [lower[i], lower[j], upper[j], upper[i]],
                    mul_tint(tint, shade),
                );
            }
            lower = upper;
        }
        batch.triangle_fan_colors(&lower.map(|p| (p, tint)), Vec3::Y);
    } else {
        let h = if matches!(item, Milk | Beans | PastaPack) {
            3.85
        } else {
            2.0
        };
        let mid = frame.origin + Vec3::Y * ((0.5 * h - 1.25) * r);
        batch.oriented_box(mid, Vec3::new(3., h, 2.) * r, frame.rot, tint);
        batch.oriented_box(
            mid + frame.rot * Vec3::Z * (1.02 * r),
            Vec3::new(2.1, 0.72, 0.08) * r,
            frame.rot,
            color([0.87, 0.83, 0.69], 1.),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meal_leaves_its_support_before_the_return_stroke_in_every_heading() {
        for name in [Model::Icebox, Model::ColdDrawer] {
            let model = &library().pieces[&name];
            let slide = model.slide.unwrap();
            let slot = &model.trays[0];
            let grip = Vec3::from_array(slide.grip.map(f32::from)) * MM;
            let travel = Vec3::new(0., f32::from(slide.rise), f32::from(slide.extension)) * MM;
            for step in 0..8 {
                let frame = Frame {
                    origin: Vec3::new(9.5, -3., -7.5),
                    rot: Quat::from_rotation_y(step as f32 * std::f32::consts::FRAC_PI_4),
                };
                let fit = Fitted {
                    model: model.clone(),
                    frame,
                    scale: Vec3::ONE,
                };
                let to_local = |point| frame.rot.inverse() * (point - frame.origin);
                for tick in 0..=120 {
                    let t = tick as f32 / 120.;
                    let pickup = Retrieval::at(&fit, t).unwrap();
                    let hand = to_local(pickup.hands[0]);
                    let center = to_local(pickup.center);
                    let base = center.y - 1.25 * pickup.radius;
                    assert!(hand.distance(grip + pickup.offset) < 2e-6);
                    if t <= Retrieval::START || t >= 1. - Retrieval::START {
                        assert!(hand.distance(grip) < 2e-6);
                    } else if (Retrieval::OPEN..=1. - Retrieval::OPEN).contains(&t) {
                        assert!(hand.distance(grip + travel) < 2e-6);
                    }
                    if t <= Retrieval::LIFT {
                        assert!((base - slot.y).abs() < 2e-6);
                        let expected = slot.front - 0.5 * slot.depth + pickup.offset.z;
                        assert!((center.z - expected).abs() < 2e-6);
                    }
                    if (Retrieval::GRIP..=1. - Retrieval::START).contains(&t) {
                        let contact = to_local(pickup.hands[1]);
                        assert!(contact.distance(center + Vec3::Z * pickup.radius) < 2e-6);
                    }
                    if t >= 1. - Retrieval::OPEN {
                        let free = if slide.extension > 0 {
                            base > grip.y + 0.08
                        } else {
                            center.z - pickup.radius > grip.z
                        };
                        assert!(free, "{name:?} at {tick}");
                    }
                }
            }
        }
    }
}
