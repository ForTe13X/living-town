//! Paired impact on the generator's fixed, region-origin-aligned 30 m grid.
//! Include each pixel intersecting at least one emitted estate tile and read
//! all 900 projected cells from each version, including unchanged background.
//! An estate can touch several pixels and a pixel can touch several estates.
//! Assign each pixel to the band with the most estate cells in it, with ties
//! assigned to the nearer band. Report cross-band pixels and count each once.
//! Bands describe the junction distance beyond the nearest settlement edge.
//! Surface square metres count 1 m tiles. Developed square metres count whole
//! 30 m pixels, using the statewide proxy and identical thresholds by version.
//! These are exact effects on this frame, with no region-wide extrapolation.

use std::collections::BTreeMap;

use worldgen::regional::{
    ESTATE_REGION_GENERATOR_VERSION, EstateBand, SHOP_ACCESS_REGION_GENERATOR_VERSION,
};

use super::{
    Error, Intensity, METRICS, PIXEL, PIXEL_AREA, Pixel, Point, REGION_MIN_X, REGION_MIN_Y,
    RegionalWorld, Write, io, measure_pixel,
};

const BANDS: [EstateBand; 3] = EstateBand::ALL;
pub(super) const CLASSES: [&str; 5] = ["unclassified", "open", "low", "medium", "high"];

pub(super) fn write_header(out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "seed,before_version,after_version,scope,band_min_m,band_max_m,sites,touched_pixels,\
         cross_band_pixels,estate_tile_area_m2,frame_area_m2,metric,unit,before,after,delta,\
         transition_pixels"
    )
}

pub(super) fn write_pair(out: &mut impl Write, seed: u64) -> Result<(), Box<dyn Error>> {
    let previous = RegionalWorld::with_version(seed, SHOP_ACCESS_REGION_GENERATOR_VERSION)
        .ok_or("Missing pre-estate region")?;
    let current = RegionalWorld::with_version(seed, ESTATE_REGION_GENERATOR_VERSION)
        .ok_or("Missing estate region")?;
    let mut frame = BTreeMap::<Point, [usize; BANDS.len()]>::new();
    let mut bands = BANDS.map(|_| Census::default());
    for site in current.employment_estates() {
        let band = BANDS
            .iter()
            .position(|&band| band == site.band)
            .expect("known estate band");
        bands[band].sites += 1;
        for (point, _) in site.tiles() {
            frame.entry(origin(point)).or_default()[band] += 1;
        }
    }
    let mut all = Census {
        sites: current.employment_estates().len(),
        ..Census::default()
    };
    for (point, coverage) in frame {
        let owner = pixel_band(coverage);
        let before = measure_pixel(&previous, point);
        let after = measure_pixel(&current, point);
        let estate_area = coverage.into_iter().sum();
        let cross_band = coverage.iter().filter(|&&count| count != 0).count() > 1;
        bands[owner].observe(before, after, estate_area, cross_band);
        all.observe(before, after, estate_area, cross_band);
    }
    for (band, census) in BANDS.into_iter().zip(bands) {
        census.write(out, seed, Some(band))?;
    }
    all.write(out, seed, None)?;
    Ok(())
}

pub(super) fn origin(point: Point) -> Point {
    Point::new(
        REGION_MIN_X + (point.x - REGION_MIN_X).div_euclid(PIXEL) * PIXEL,
        REGION_MIN_Y + (point.y - REGION_MIN_Y).div_euclid(PIXEL) * PIXEL,
    )
}

fn pixel_band(coverage: [usize; BANDS.len()]) -> usize {
    coverage
        .into_iter()
        .enumerate()
        .max_by_key(|&(index, count)| (count, std::cmp::Reverse(index)))
        .expect("estate bands are nonempty")
        .0
}

#[derive(Default)]
pub(super) struct Areas {
    standard: [usize; METRICS.len()],
    pavement: usize,
    road_and_bridge: usize,
    unclassified: usize,
    grass: usize,
}

impl Areas {
    pub(super) fn observe(&mut self, pixel: Pixel) {
        for (total, area) in self.standard.iter_mut().zip(pixel.areas()) {
            *total += area;
        }
        self.pavement += pixel.pavement;
        self.road_and_bridge += pixel.hard - pixel.floor - pixel.pavement;
        self.grass += pixel.grass;
        if pixel.intensity() == Intensity::Unclassified {
            self.unclassified += PIXEL_AREA;
        }
    }

    pub(super) fn metrics(&self) -> impl Iterator<Item = (&'static str, usize)> {
        METRICS.into_iter().zip(self.standard).chain([
            ("pavement", self.pavement),
            ("road_and_bridge", self.road_and_bridge),
            ("unclassified", self.unclassified),
        ])
    }

    pub(super) fn grass(&self) -> usize {
        self.grass
    }
}

#[derive(Default)]
struct Census {
    sites: usize,
    pixels: usize,
    cross_band_pixels: usize,
    estate_area: usize,
    before: Areas,
    after: Areas,
    transitions: [[usize; CLASSES.len()]; CLASSES.len()],
}

impl Census {
    fn observe(&mut self, before: Pixel, after: Pixel, estate_area: usize, cross_band: bool) {
        self.pixels += 1;
        self.cross_band_pixels += usize::from(cross_band);
        self.estate_area += estate_area;
        self.before.observe(before);
        self.after.observe(after);
        self.transitions[before.intensity() as usize][after.intensity() as usize] += 1;
    }

    fn write(&self, out: &mut impl Write, seed: u64, band: Option<EstateBand>) -> io::Result<()> {
        let scope = match band {
            Some(band) => {
                let [min, max] = band.limits_metres();
                format!("band,{min},{max}")
            }
            None => "all_estates,,".to_owned(),
        };
        let header = format!(
            "{seed},{SHOP_ACCESS_REGION_GENERATOR_VERSION},{ESTATE_REGION_GENERATOR_VERSION},\
             {scope},{},{},{},{},{}",
            self.sites,
            self.pixels,
            self.cross_band_pixels,
            self.estate_area,
            self.pixels * PIXEL_AREA
        );
        for ((metric, before), (_, after)) in self.before.metrics().zip(self.after.metrics()) {
            let delta = after as i64 - before as i64;
            writeln!(out, "{header},{metric},m2,{before},{after},{delta},")?;
        }
        // The transition matrix reports counts rather than separate marginals.
        for (before, transitions) in CLASSES.into_iter().zip(&self.transitions) {
            for (after, count) in CLASSES.into_iter().zip(transitions) {
                writeln!(out, "{header},{before}_to_{after},pixels,,,,{count}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_pixel_follows_largest_estate_overlap_with_nearer_band_tie() {
        assert_eq!(
            origin(Point::new(REGION_MIN_X + 29, REGION_MIN_Y + 30)),
            Point::new(REGION_MIN_X, REGION_MIN_Y + 30)
        );
        assert_eq!(pixel_band([0, 80, 81]), 2);
        assert_eq!(pixel_band([0, 80, 80]), 1);
        assert_eq!(pixel_band([80, 80, 80]), 0);
    }

    #[test]
    fn managed_lawn_can_add_developed_cover_without_adding_hard_surface() {
        let bare = Pixel {
            dry_grass: PIXEL_AREA,
            ..Pixel::default()
        };
        let lawn = Pixel { lawn: 45, ..bare };
        let mut tally = Census::default();
        tally.observe(bare, lawn, 45, false);
        assert_eq!(tally.before.standard[0], tally.after.standard[0]);
        assert_eq!(tally.before.unclassified, PIXEL_AREA);
        assert_eq!(tally.after.unclassified, 0);
        assert_eq!(
            tally.transitions[Intensity::Unclassified as usize][Intensity::Open as usize],
            1
        );
    }
}
