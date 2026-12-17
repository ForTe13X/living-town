//! Map inputs are a bounded sample of the simulation. Empty means unobserved.
use sandbox_world::agents::{AgentStore, FLAG_ALIVE, WARM_FLAG_INPUT_CONTROLLER};
use worldgen::{
    Point,
    regional::{MegaProjectState, RegionalWorld},
};

pub(super) const PIN_LIMIT: usize = 64;
const MAX_AGENT_SLOTS: usize = 4096;

/// Preserve occupied-site positions over lower-frequency regional observations.
pub(super) fn sample_residents(
    store: &AgentStore,
    local: impl Iterator<Item = (u64, Point)>,
    (x0, y0, x1, y1): (f64, f64, f64, f64),
) -> Vec<Point> {
    let mut seen = std::collections::HashSet::with_capacity(PIN_LIMIT);
    let mut points = Vec::with_capacity(PIN_LIMIT);
    let visible =
        |p: Point| (x0..x1).contains(&f64::from(p.x)) && (y0..y1).contains(&f64::from(p.y));
    for (id, p) in local.take(PIN_LIMIT) {
        if id != 0 && seen.insert(id) && visible(p) {
            points.push(p);
        }
    }
    for (kin, person) in store
        .kinematics()
        .iter()
        .zip(store.warm())
        .take(MAX_AGENT_SLOTS)
    {
        if points.len() >= PIN_LIMIT {
            break;
        }
        if kin.flags & FLAG_ALIVE == 0
            || person.flags & WARM_FLAG_INPUT_CONTROLLER != 0
            || person.stable_id == 0
        {
            continue;
        }
        let p = Point::new(kin.pos_x, kin.pos_y);
        if visible(p) && seen.insert(person.stable_id) {
            points.push(p);
        }
    }
    points
}

/// Keep the generator identity in the selection. Resolve again on travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SiteKey {
    ThirdPlace(Point),
    Infrastructure(u64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Site {
    pub key: SiteKey,
    pub label: &'static str,
    pub point: Point,
}

pub(super) fn destinations(region: &RegionalWorld) -> impl Iterator<Item = Site> + '_ {
    let interiors = region.third_places().iter().map(|place| Site {
        key: SiteKey::ThirdPlace(place.id),
        label: place.kind.title(),
        point: place.spawn_point,
    });
    let crossings = region
        .megaprojects()
        .iter()
        .filter(|project| matches!(project.state, MegaProjectState::Operational))
        .map(|project| Site {
            key: SiteKey::Infrastructure(project.id),
            label: project.kind.label(),
            point: project.portals[0].point,
        });
    interiors
        .chain(crossings)
        .filter(|site| site.point.in_bounds())
}

pub(super) fn blend_observed_density(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    bbox: (f64, f64, f64, f64),
    points: &[Point],
    radius_px: i32,
) -> usize {
    let (x0, y0, x1, y1) = bbox;
    let (span_x, span_y) = (x1 - x0, y1 - y0);
    if !span_x.is_finite()
        || !span_y.is_finite()
        || span_x <= 0.0
        || span_y <= 0.0
        || width == 0
        || height == 0
        || width > 16384
        || height > 16384
        || width.checked_mul(height).and_then(|px| px.checked_mul(4)) != Some(rgba.len())
    {
        return 0;
    }
    let r = radius_px.clamp(6, 42);
    let r2 = (r * r) as f32;
    let mut painted = 0usize;
    for &pt in points {
        let px = ((f64::from(pt.x) - x0) / span_x * width as f64).round() as i32;
        let py = ((f64::from(pt.y) - y0) / span_y * height as f64).round() as i32;
        if px < -r || py < -r || px >= width as i32 + r || py >= height as i32 + r {
            continue;
        }
        painted += 1;
        let min_y = (py - r).max(0);
        let max_y = (py + r).min(height as i32 - 1);
        let min_x = (px - r).max(0);
        let max_x = (px + r).min(width as i32 - 1);
        for y in min_y..=max_y {
            let dy = (y - py) as f32;
            for x in min_x..=max_x {
                let dx = (x - px) as f32;
                let d2 = dx * dx + dy * dy;
                if d2 > r2 {
                    continue;
                }
                let falloff = (1.0 - d2 / r2).powi(2);
                let alpha = (falloff * 0.24).clamp(0.0, 0.38);
                let idx = ((y as usize) * width + (x as usize)) * 4;
                if idx + 3 < rgba.len() {
                    let hr = 248.0_f32;
                    let hg = 132.0_f32 + 78.0_f32 * (1.0 - falloff);
                    let hb = 44.0_f32;
                    rgba[idx] = (f32::from(rgba[idx]) * (1.0 - alpha) + hr * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = (f32::from(rgba[idx + 1]) * (1.0 - alpha) + hg * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = (f32::from(rgba[idx + 2]) * (1.0 - alpha) + hb * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    painted
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::agents::{AgentKinematic, AgentWarm};
    const VIEW: (f64, f64, f64, f64) = (-50.0, -50.0, 50.0, 50.0);

    #[test]
    fn player_alone_has_no_dots_or_heat() {
        let mut store = AgentStore::new();
        store.ensure_player_slot_zero(0, 0, 0);
        let sample = sample_residents(&store, std::iter::empty(), VIEW);
        assert!(sample.is_empty());
        let mut pixels = vec![40; 64 * 64 * 4];
        assert_eq!(
            blend_observed_density(&mut pixels, 64, 64, VIEW, &sample, 12),
            0
        );
        assert!(pixels.iter().all(|&p| p == 40));
    }

    #[test]
    fn current_address_wins_and_stale_or_out_of_view_people_do_not_show() {
        let mut store = AgentStore::new();
        store.ensure_player_slot_zero(0, 0, 0);
        for (id, x) in [(1, 3), (2, 4), (3, 5), (4, 51), (5, 10)] {
            let slot = store
                .spawn(
                    AgentKinematic {
                        pos_x: x,
                        pos_y: 0,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: id,
                        ..Default::default()
                    },
                )
                .expect("valid sample");
            if id == 5 {
                assert!(store.despawn(slot));
            }
        }
        let observed = [
            (1, Point::new(0, 0)),
            (2, Point::new(-70, 0)),
            (1, Point::new(1, 0)),
        ];
        let sample = sample_residents(&store, observed.into_iter(), VIEW);
        assert_eq!(sample, [Point::new(0, 0), Point::new(5, 0)]);
        let mut pixels = vec![40; 64 * 64 * 4];
        assert_eq!(
            blend_observed_density(&mut pixels, 64, 64, VIEW, &sample, 12),
            2
        );
        assert!(pixels[(32 * 64 + 32) * 4] > 40);
        assert_eq!(
            blend_observed_density(&mut pixels[..5], 64, 64, VIEW, &sample, 12),
            0
        );
    }

    #[test]
    fn crowded_views_never_expand_the_sample_budget() {
        let many = (1..=500).map(|id| (id, Point::new(1, 2)));
        assert_eq!(
            sample_residents(&AgentStore::new(), many, VIEW).len(),
            PIN_LIMIT
        );
    }
}
