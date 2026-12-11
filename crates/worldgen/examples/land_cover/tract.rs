//! Fixed-origin, exact 30 m frame for recipient tracts and retired houses.
//! Whole pixels belong to one mask group, including all 900 cells in both
//! projections. The regional total in this report is the union of these groups.
//! The two mask areas describe owned ground within each group. The surface
//! totals and class transitions also include each pixel's surrounding ground.

use std::collections::{BTreeMap, BTreeSet};

use worldgen::regional::{
    ESTATE_REGION_GENERATOR_VERSION, TRACT_REGION_GENERATOR_VERSION, TractTile,
    URBAN_DENSITY_REGION_GENERATOR_VERSION, URBAN_LINK_REGION_GENERATOR_VERSION,
};

use super::{
    Error, PIXEL_AREA, Pixel, Point, RegionalWorld, Write,
    estate::{Areas, CLASSES, origin},
    io, measure_pixel,
};

pub(super) fn write_header(out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "seed,before_version,after_version,scope,touched_pixels,receiver_mask_m2,\
         donor_mask_m2,frame_area_m2,metric,unit,before,after,delta,transition_pixels"
    )
}

pub(super) fn write_pair(
    out: &mut impl Write,
    seed: u64,
    comparison: &str,
) -> Result<(), Box<dyn Error>> {
    let (old, new) = match comparison {
        "--envelope-pairs" => {
            let version = worldgen::regional::FRINGE_ENVELOPE_REGION_GENERATOR_VERSION;
            (version - 1, version)
        }
        "--dense-pairs" => (
            URBAN_LINK_REGION_GENERATOR_VERSION,
            URBAN_DENSITY_REGION_GENERATOR_VERSION,
        ),
        "--urban-pairs" => (
            TRACT_REGION_GENERATOR_VERSION,
            URBAN_LINK_REGION_GENERATOR_VERSION,
        ),
        "--tract-pairs" => (
            ESTATE_REGION_GENERATOR_VERSION,
            TRACT_REGION_GENERATOR_VERSION,
        ),
        _ => return Err("Unknown paired urban land comparison".into()),
    };
    let previous = RegionalWorld::with_version(seed, old).ok_or("Missing baseline region")?;
    let current = RegionalWorld::with_version(seed, new).ok_or("Missing candidate region")?;
    let mut frame = BTreeMap::<Point, Coverage>::new();
    if new == TRACT_REGION_GENERATOR_VERSION || comparison == "--envelope-pairs" {
        for site in current.settlement_tracts() {
            if comparison == "--envelope-pairs"
                && previous
                    .settlement_tracts()
                    .iter()
                    .any(|prior| prior.id == site.id)
            {
                continue;
            }
            add_site(
                &mut frame,
                site.tiles(),
                site.parcels.iter().flat_map(|p| p.donor_tiles()),
            );
        }
    } else {
        let prior_donors: BTreeSet<_> = previous
            .urban_districts()
            .iter()
            .flat_map(|s| s.dwelling_relocations().map(|r| r.donor))
            .collect();
        for site in current.urban_districts() {
            if new == URBAN_DENSITY_REGION_GENERATOR_VERSION && site.dense_block().is_none() {
                continue;
            }
            let new_donors = site
                .dwelling_relocations()
                .filter(|r| !prior_donors.contains(&r.donor));
            add_site(
                &mut frame,
                site.tiles(),
                new_donors.flat_map(|r| r.donor_tiles()),
            );
        }
    }
    let [mut receiver, mut donor, mut shared, mut total] =
        std::array::from_fn(|_| Census::default());
    for (point, masks) in frame {
        let group = match (masks.receiver > 0, masks.donor > 0) {
            (true, false) => &mut receiver,
            (false, true) => &mut donor,
            (true, true) => &mut shared,
            _ => unreachable!("mask frame contains only touched pixels"),
        };
        let before = measure_pixel(&previous, point);
        let after = measure_pixel(&current, point);
        group.observe(before, after, masks);
        total.observe(before, after, masks);
    }
    for (scope, census) in [
        ("receiver_only", receiver),
        ("donor_only", donor),
        ("shared_pixels", shared),
        ("union_of_masks", total),
    ] {
        census.write(out, seed, (old, new), scope)?;
    }
    Ok(())
}

fn add_site(
    frame: &mut BTreeMap<Point, Coverage>,
    tiles: impl Iterator<Item = (Point, TractTile)>,
    donors: impl Iterator<Item = Point>,
) {
    for (point, _) in tiles {
        frame.entry(origin(point)).or_default().receiver += 1;
    }
    for point in donors {
        frame.entry(origin(point)).or_default().donor += 1;
    }
}

#[derive(Clone, Copy, Default)]
struct Coverage {
    receiver: usize,
    donor: usize,
}

#[derive(Default)]
struct Census {
    pixels: usize,
    masks: Coverage,
    before: Areas,
    after: Areas,
    transitions: [[usize; CLASSES.len()]; CLASSES.len()],
}

impl Census {
    fn observe(&mut self, before: Pixel, after: Pixel, masks: Coverage) {
        self.pixels += 1;
        self.masks.receiver += masks.receiver;
        self.masks.donor += masks.donor;
        self.before.observe(before);
        self.after.observe(after);
        self.transitions[before.intensity() as usize][after.intensity() as usize] += 1;
    }

    fn write(
        &self,
        out: &mut impl Write,
        seed: u64,
        (old, new): (u32, u32),
        scope: &str,
    ) -> io::Result<()> {
        let prefix = format!(
            "{seed},{old},{new},\
             {scope},{},{},{},{}",
            self.pixels,
            self.masks.receiver,
            self.masks.donor,
            self.pixels * PIXEL_AREA,
        );
        for ((metric, before), (_, after)) in self
            .before
            .metrics()
            .chain([("grass_tiles", self.before.grass())])
            .zip(
                self.after
                    .metrics()
                    .chain([("grass_tiles", self.after.grass())]),
            )
        {
            let delta = after as i64 - before as i64;
            writeln!(out, "{prefix},{metric},m2,{before},{after},{delta},")?;
        }
        for (before, transitions) in CLASSES.into_iter().zip(&self.transitions) {
            for (after, count) in CLASSES.into_iter().zip(transitions) {
                writeln!(out, "{prefix},{before}_to_{after},pixels,,,,{count}")?;
            }
        }
        Ok(())
    }
}
