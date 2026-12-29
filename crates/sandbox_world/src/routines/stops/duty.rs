//! Permanent shifts need enough room for everyone on the roster to be
//! present at once. Short visits to the same premises still see all the
//! original controls. This survey changes no fixture or advertised ID.
use super::{Post, Service};
use crate::{ai::positions, town_business::TownService};
use worldgen::{
    Point, furnishing::service::Circulation, regional::NonGridInteriorFixtures,
    storeys::StoreyPosition,
};

pub(super) fn stations(fx: &NonGridInteriorFixtures, posts: &mut Vec<Post>, duties: &[Service]) {
    posts.retain(|p| duties.contains(&p.kind));
    posts.sort_unstable_by_key(|p| {
        (
            p.at.level,
            duties.iter().position(|&d| d == p.kind),
            p.at.point,
        )
    });
    posts.dedup_by_key(|p| p.fixture);
    let mut fitted = Vec::new();
    for group in posts.chunk_by(|a, b| a.at.level == b.at.level) {
        let level = group[0].at.level;
        let Some(floor) = fx.floor(level) else {
            continue;
        };
        let mut cells = fx.reachable_tiles(level).collect::<Vec<_>>();
        cells.sort_unstable();
        let step = |a, b| fx.allows_step(level, a, b);
        let mut routes = Circulation::new(&cells, step);
        let allowed = |at: Point| {
            at != fx.landing(level)
                && at != fx.stair_tile
                && !floor
                    .openings
                    .iter()
                    .any(|o| o.inside == at || o.outside == at)
        };
        let mut free: Vec<_> = cells
            .iter()
            .copied()
            .filter(|&q| allowed(q) && floor.fitting_at(q).is_none() && routes.can_pause(q))
            .collect();
        free.sort_unstable_by_key(|&p| (routes.degree(p), p));

        let places = positions::assign(
            group.iter().map(|p| p.fixture.point),
            &free,
            |side, at| {
                step(side, at)
                    && TownService::at(fx, StoreyPosition { point: at, level })
                        .is_some_and(|service| !service.is_machine())
            },
            |p| allowed(p) && routes.reserve(p),
        );
        for (at, standing) in places {
            if let Some(&p) = group.iter().find(|p| p.fixture.point == at) {
                fitted.push(Post {
                    at: StoreyPosition {
                        point: standing,
                        level,
                    },
                    ..p
                });
            }
        }
    }
    *posts = fitted;
}

#[cfg(test)]
mod tests;
