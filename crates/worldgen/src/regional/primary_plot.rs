//! Working field and woodland parcels attached to existing county-road farms.
use super::{FarmsteadSite, RegionalWorld, block_cache::LruCache};
use crate::{Point, Terrain, sample};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const MAX_PLOT_OFFSET: i32 = 1024;
const MAX_CACHED_PRIMARY_PLOTS: usize = 2_048;

pub(super) struct PrimaryPlotCache(Mutex<LruCache<(Point, PrimaryCrop), Option<PrimaryPlot>>>);

impl Default for PrimaryPlotCache {
    fn default() -> Self {
        Self(Mutex::new(LruCache::new(MAX_CACHED_PRIMARY_PLOTS)))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimaryCrop {
    Orchard,
    FiberField,
    Woodlot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PrimaryPlot {
    pub farm: Point,
    pub anchor: Point,
    pub crop: PrimaryCrop,
    pub capacity: u16,
}

impl PrimaryCrop {
    pub const ALL: [Self; 3] = [Self::Orchard, Self::FiberField, Self::Woodlot];
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Orchard => "orchard",
            Self::FiberField => "fiber-field",
            Self::Woodlot => "woodlot",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Orchard => "Apple orchard",
            Self::FiberField => "Fiber field",
            Self::Woodlot => "Managed woodlot",
        }
    }
}

impl PrimaryPlot {
    pub fn cells(self) -> impl Iterator<Item = Point> {
        (0..3).flat_map(move |y| {
            (0..4).map(move |x| Point::new(self.anchor.x + x, self.anchor.y + y))
        })
    }
}

impl RegionalWorld {
    pub fn primary_plot(&self, farm: FarmsteadSite, crop: PrimaryCrop) -> Option<PrimaryPlot> {
        let key = (farm.id, crop);
        if let Some(found) = self.primary_plots.0.lock().get(&key) {
            return *found;
        }
        let parcel = self
            .farmsteads
            .as_ref()?
            .sites_in_rect(
                Point::new(farm.shed.x, farm.shed.y),
                Point::new(farm.shed.x + 1, farm.shed.y + 1),
            )
            .into_iter()
            .find(|f| f.id == farm.id)?;
        let plot = self.resolve_primary_plot(parcel, crop);
        self.primary_plots.0.lock().insert(key, plot);
        plot
    }
    fn resolve_primary_plot(&self, farm: FarmsteadSite, crop: PrimaryCrop) -> Option<PrimaryPlot> {
        if self.version() < super::ROOM_FITOUT_REGION_GENERATOR_VERSION {
            return None;
        }
        let rank = sample(self.seed(), 0x58f0_c997_7212_38ec, farm.shed.x, farm.shed.y);
        if crop != PrimaryCrop::Woodlot && (crop == PrimaryCrop::Orchard) != (rank & 1 == 0) {
            return None;
        }
        let terrain = if crop == PrimaryCrop::Woodlot {
            Terrain::Forest
        } else {
            Terrain::Field
        };
        let mut offsets = Vec::with_capacity(80);
        for r in [24, 48, 80, 128, 192, 288, 416, 576, 768, MAX_PLOT_OFFSET] {
            for (x, y) in [
                (0, -1),
                (1, 0),
                (0, 1),
                (-1, 0),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ] {
                offsets.push((x * r, y * r));
            }
        }
        let farms_atlas = self.farmsteads.as_ref()?;
        for (dx, dy) in offsets {
            let anchor = Point::new(farm.shed.x + dx, farm.shed.y + dy);
            let plot = PrimaryPlot {
                farm: farm.id,
                anchor,
                crop,
                capacity: 16 + (rank % 13) as u16,
            };
            if plot.cells().all(|p| {
                p.in_bounds() && {
                    let tile = self.tile(p);
                    tile.terrain == terrain && tile.feature.is_none()
                }
            }) {
                let d = (farm.shed.x.abs_diff(anchor.x) + farm.shed.y.abs_diff(anchor.y)) as i32;
                let nearby = farms_atlas.sites_in_rect(
                    Point::new(anchor.x.saturating_sub(d), anchor.y.saturating_sub(d)),
                    Point::new(
                        anchor.x.saturating_add(d).saturating_add(1),
                        anchor.y.saturating_add(d).saturating_add(1),
                    ),
                );
                let nearest = nearby.iter().min_by_key(|f| {
                    (
                        f.shed.x.abs_diff(anchor.x) + f.shed.y.abs_diff(anchor.y),
                        f.id,
                    )
                });
                if nearest.is_some_and(|f| f.id == farm.id) {
                    return Some(plot);
                }
            }
        }
        None
    }
    /// Working plots that must keep their original ground when a neighboring
    /// business finishes its yard. A plot extends three cells beyond its anchor.
    pub(super) fn working_plots_in(&self, min: Point, max: Point) -> Vec<PrimaryPlot> {
        let Some(farms) = self.farmsteads.as_ref() else {
            return Vec::new();
        };
        let reach = MAX_PLOT_OFFSET + 3;
        farms
            .sites_in_rect(
                Point::new(min.x.saturating_sub(reach), min.y.saturating_sub(reach)),
                Point::new(max.x.saturating_add(reach), max.y.saturating_add(reach)),
            )
            .into_iter()
            .flat_map(|farm| {
                PrimaryCrop::ALL
                    .into_iter()
                    .filter_map(move |crop| self.primary_plot(farm, crop))
            })
            .filter(|plot| {
                plot.cells()
                    .any(|q| (min.x..max.x).contains(&q.x) && (min.y..max.y).contains(&q.y))
            })
            .collect()
    }
    pub fn nearest_primary_plot(&self, near: Point, crop: PrimaryCrop) -> Option<PrimaryPlot> {
        let mut sites = self.farmsteads().to_vec();
        sites.sort_unstable_by_key(|f| {
            (f.shed.x.abs_diff(near.x) + f.shed.y.abs_diff(near.y), f.id)
        });
        sites.into_iter().find_map(|f| self.primary_plot(f, crop))
    }
}
