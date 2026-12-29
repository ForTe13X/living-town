//! Map inputs are a bounded sample of the simulation. Empty means unobserved.
use sandbox_world::{
    agents::{AgentStore, FLAG_ALIVE, TrajectorySample, WARM_FLAG_INPUT_CONTROLLER, venue_tag},
    economy::{FacilityRole, SupplySkuFamily, WorldSupplySnapshot},
};
use worldgen::{
    LandmarkId, LandmarkKind, Point,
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
    Landmark(LandmarkId),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Site<'a> {
    pub key: SiteKey,
    pub label: &'a str,
    pub point: Point,
    pub kind: Option<LandmarkKind>,
}

impl Site<'_> {
    /// Resolve the portal and foundation only for a selected marker.
    pub fn pin(self, region: &RegionalWorld) -> Option<super::PinnedLandmark> {
        let height = match self.key {
            SiteKey::Landmark(id) => {
                return region
                    .landmark_destination(id)
                    .map(super::PinnedLandmark::from_regional);
            }
            SiteKey::ThirdPlace(_) => 12.0,
            SiteKey::Infrastructure(_) => 36.0,
        };
        Some(super::PinnedLandmark {
            id: None,
            kind: self.kind,
            title: self.label.to_owned(),
            anchor: self.point,
            arrival_portal: self.point,
            elevation_m: region.height_cm(self.point) as f32 * 0.01,
            silhouette_height_m: height,
        })
    }

    pub fn road_connected(self, region: &RegionalWorld) -> bool {
        match self.key {
            SiteKey::Landmark(id) => region
                .landmark_destination(id)
                .is_some_and(|l| l.road_connected),
            _ => true,
        }
    }
}

/// Markers borrow their names. Iterating them never generates arrival routes or grades terrain.
pub(super) fn destinations(region: &RegionalWorld) -> impl Iterator<Item = Site<'_>> + '_ {
    // Settlement centers already have a dedicated atlas layer.
    let landmarks = region
        .landmark_sites()
        .iter()
        .filter(|lm| lm.kind != LandmarkKind::SettlementCenter && lm.anchor.in_bounds())
        .map(|lm| Site {
            key: SiteKey::Landmark(lm.id),
            label: &lm.title,
            point: lm.anchor,
            kind: Some(lm.kind),
        });
    let venues = region
        .third_places()
        .iter()
        .filter(|p| p.spawn_point.in_bounds())
        .map(|p| Site {
            key: SiteKey::ThirdPlace(p.id),
            label: p.kind.title(),
            point: p.spawn_point,
            kind: None,
        });
    let existing = landmarks.clone();
    let infrastructure = region
        .megaprojects()
        .iter()
        .filter(|p| matches!(p.state, MegaProjectState::Operational))
        .filter_map(move |project| {
            let point = project.portals[0].point;
            if !point.in_bounds()
                || existing.clone().any(|site| {
                    site.point
                        .x
                        .abs_diff(point.x)
                        .max(site.point.y.abs_diff(point.y))
                        <= 128
                })
            {
                return None;
            }
            Some(Site {
                key: SiteKey::Infrastructure(project.id),
                label: project.kind.label(),
                point,
                kind: None,
            })
        });
    landmarks.chain(venues).chain(infrastructure)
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

/// RGB color for a `venue_tag` marker/segment along an inspected NPC's 24h trajectory.
pub(crate) const fn trajectory_venue_rgb(tag: u8) -> [u8; 3] {
    match tag {
        venue_tag::HOME => [250, 198, 72],           // warm gold
        venue_tag::WORKPLACE => [68, 158, 248],      // cobalt blue
        venue_tag::SHOP => [44, 212, 132],           // emerald green
        venue_tag::DINER => [248, 134, 68],          // warm coral
        venue_tag::ENTERTAINMENT => [206, 108, 248], // vibrant violet
        venue_tag::RESTROOM => [54, 224, 236],       // crisp cyan
        venue_tag::TRANSIT => [244, 228, 118],       // transit cream
        venue_tag::CIVIC_PARK => [138, 222, 92],     // park lime
        venue_tag::CLINIC => [242, 88, 102],         // medical crimson
        _ => [96, 206, 242],                         // outdoor sky
    }
}

const fn supply_sku_rgb(sku: SupplySkuFamily) -> [u8; 3] {
    match sku {
        SupplySkuFamily::SoyMeal
        | SupplySkuFamily::Feed
        | SupplySkuFamily::PlantOil
        | SupplySkuFamily::Flour
        | SupplySkuFamily::Bread
        | SupplySkuFamily::Milk
        | SupplySkuFamily::FreshProduce
        | SupplySkuFamily::CookedMeal
        | SupplySkuFamily::Beverage
        | SupplySkuFamily::BakeryPastry
        | SupplySkuFamily::DryPantry => [248, 178, 48],
        SupplySkuFamily::ButcherSeafood => [234, 108, 86],
        SupplySkuFamily::Soap
        | SupplySkuFamily::ToiletPaper
        | SupplySkuFamily::PersonalCare
        | SupplySkuFamily::CleaningSupplies => [52, 214, 228],
        SupplySkuFamily::Medicine => [244, 92, 118],
        SupplySkuFamily::ApparelFootwear
        | SupplySkuFamily::HomewareLinens
        | SupplySkuFamily::Bedding => [186, 126, 246],
        SupplySkuFamily::MachineParts
        | SupplySkuFamily::Steel
        | SupplySkuFamily::HardwareElectrical => [236, 152, 64],
        SupplySkuFamily::MediaLeisure => [98, 168, 248],
        SupplySkuFamily::FloristGarden => [118, 218, 96],
        SupplySkuFamily::Fibre | SupplySkuFamily::GeneralGoods => [146, 132, 248],
    }
}

fn valid_rgba_canvas(rgba: &[u8], width: usize, height: usize, bbox: (f64, f64, f64, f64)) -> bool {
    let (x0, y0, x1, y1) = bbox;
    let (span_x, span_y) = (x1 - x0, y1 - y0);
    span_x.is_finite()
        && span_y.is_finite()
        && span_x > 0.0
        && span_y > 0.0
        && (1..=16384).contains(&width)
        && (1..=16384).contains(&height)
        && width.checked_mul(height).and_then(|n| n.checked_mul(4)) == Some(rgba.len())
}

#[inline]
fn blend_px(
    rgba: &mut [u8],
    width: usize,
    x: i32,
    y: i32,
    height: usize,
    rgb: [u8; 3],
    alpha: f32,
) -> bool {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return false;
    }
    let idx = ((y as usize) * width + (x as usize)) * 4;
    if idx + 3 >= rgba.len() {
        return false;
    }
    rgba[idx] = (f32::from(rgba[idx]) * (1.0 - alpha) + f32::from(rgb[0]) * alpha)
        .round()
        .clamp(0.0, 255.0) as u8;
    rgba[idx + 1] = (f32::from(rgba[idx + 1]) * (1.0 - alpha) + f32::from(rgb[1]) * alpha)
        .round()
        .clamp(0.0, 255.0) as u8;
    rgba[idx + 2] = (f32::from(rgba[idx + 2]) * (1.0 - alpha) + f32::from(rgb[2]) * alpha)
        .round()
        .clamp(0.0, 255.0) as u8;
    true
}

#[allow(clippy::too_many_arguments)]
fn draw_disc_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    rgb: [u8; 3],
    alpha: f32,
) -> usize {
    let mut painted = 0usize;
    let r2 = radius * radius;
    for dy in -radius..=radius {
        let py = cy + dy;
        if py < 0 || py >= height as i32 {
            continue;
        }
        for dx in -radius..=radius {
            if dx * dx + dy * dy > r2 {
                continue;
            }
            if blend_px(rgba, width, cx + dx, py, height, rgb, alpha) {
                painted += 1;
            }
        }
    }
    painted
}

#[allow(clippy::too_many_arguments)]
fn draw_ringed_disc_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    fill: [u8; 3],
    ring: [u8; 3],
) -> usize {
    let mut painted = draw_disc_rgba(rgba, width, height, cx, cy, radius + 2, ring, 0.94);
    painted += draw_disc_rgba(rgba, width, height, cx, cy, radius, fill, 0.98);
    painted
}

#[allow(clippy::too_many_arguments)]
fn draw_ringed_square_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    cx: i32,
    cy: i32,
    half: i32,
    fill: [u8; 3],
    ring: [u8; 3],
) -> usize {
    let mut painted = 0usize;
    let outer = half + 1;
    for dy in -outer..=outer {
        for dx in -outer..=outer {
            let is_ring = dx.abs() == outer || dy.abs() == outer;
            let rgb = if is_ring { ring } else { fill };
            if blend_px(rgba, width, cx + dx, cy + dy, height, rgb, 0.96) {
                painted += 1;
            }
        }
    }
    painted
}

#[allow(clippy::too_many_arguments)]
fn draw_segment_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    a: (f64, f64),
    b: (f64, f64),
    radius: i32,
    rgb: [u8; 3],
    alpha: f32,
) -> usize {
    let (ax, ay) = a;
    let (bx, by) = b;
    if (ax < -12.0 && bx < -12.0)
        || (ax > width as f64 + 12.0 && bx > width as f64 + 12.0)
        || (ay < -12.0 && by < -12.0)
        || (ay > height as f64 + 12.0 && by > height as f64 + 12.0)
    {
        return 0;
    }
    let dist_px = (bx - ax).hypot(by - ay);
    let steps = (dist_px.ceil() as usize).clamp(1, 2048);
    let mut painted = 0usize;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let px = (ax + (bx - ax) * t).round() as i32;
        let py = (ay + (by - ay) * t).round() as i32;
        if (-6..width as i32 + 6).contains(&px) && (-6..height as i32 + 6).contains(&py) {
            painted += draw_disc_rgba(rgba, width, height, px, py, radius, rgb, alpha);
        }
    }
    painted
}

#[allow(clippy::too_many_arguments)]
fn draw_arrowhead_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    from: (f64, f64),
    to: (f64, f64),
    head_len: f64,
    rgb: [u8; 3],
) -> usize {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 4.0 {
        return 0;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let base_x = to.0 - ux * head_len;
    let base_y = to.1 - uy * head_len;
    let wing = head_len * 0.55;
    let left = (base_x + px * wing, base_y + py * wing);
    let right = (base_x - px * wing, base_y - py * wing);
    let mut painted = 0usize;
    painted += draw_segment_rgba(rgba, width, height, to, left, 2, [14, 22, 34], 0.90);
    painted += draw_segment_rgba(rgba, width, height, to, right, 2, [14, 22, 34], 0.90);
    painted += draw_segment_rgba(rgba, width, height, to, left, 1, rgb, 0.98);
    painted += draw_segment_rgba(rgba, width, height, to, right, 1, rgb, 0.98);
    painted
}

/// Rasterize an inspected NPC's real 24h trajectory polyline and color-coded venue markers
/// (`Home`, `Workplace`, `Shop`, `Diner`, `Entertainment`, `Restroom`) into the `[M]` Atlas RGBA
/// buffer. Returns total painted pixel updates.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_npc_trajectory_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    bbox: (f64, f64, f64, f64),
    samples: &[TrajectorySample],
    home: Option<Point>,
    workplace: Option<Point>,
    third_place: Option<Point>,
) -> usize {
    if !valid_rgba_canvas(rgba, width, height, bbox) {
        return 0;
    }
    let (x0, y0, x1, y1) = bbox;
    let (span_x, span_y) = (x1 - x0, y1 - y0);
    let to_px = |x: i32, y: i32| -> (f64, f64) {
        (
            (f64::from(x) - x0) / span_x * width as f64,
            (f64::from(y) - y0) / span_y * height as f64,
        )
    };
    let mut painted = 0usize;

    // 1. Dark contrast halo underneath all trajectory segments.
    for seg in samples.windows(2) {
        let a = to_px(seg[0].x, seg[0].y);
        let b = to_px(seg[1].x, seg[1].y);
        painted += draw_segment_rgba(rgba, width, height, a, b, 3, [12, 20, 32], 0.85);
    }

    // 2. Venue-tag color-coded trajectory core polyline.
    for seg in samples.windows(2) {
        let a = to_px(seg[0].x, seg[0].y);
        let b = to_px(seg[1].x, seg[1].y);
        let col = trajectory_venue_rgb(seg[1].venue_tag);
        painted += draw_segment_rgba(rgba, width, height, a, b, 1, col, 0.96);
    }

    // 3. Directional arrow on the latest movement segment.
    if let Some([prev, last]) = samples.last_chunk::<2>() {
        let a = to_px(prev.x, prev.y);
        let b = to_px(last.x, last.y);
        painted += draw_arrowhead_rgba(
            rgba,
            width,
            height,
            a,
            b,
            9.0,
            trajectory_venue_rgb(last.venue_tag),
        );
    }

    // 4. Color-coded transition markers along the 24h path.
    let mut last_tag: Option<u8> = None;
    for (idx, sample) in samples.iter().enumerate() {
        let is_endpoint = idx == 0 || idx + 1 == samples.len();
        let changed = last_tag != Some(sample.venue_tag);
        last_tag = Some(sample.venue_tag);
        if !is_endpoint && (!changed || sample.venue_tag == venue_tag::OUTDOOR) {
            continue;
        }
        let (px, py) = to_px(sample.x, sample.y);
        if !(-8.0..=width as f64 + 8.0).contains(&px) || !(-8.0..=height as f64 + 8.0).contains(&py)
        {
            continue;
        }
        let radius = if idx + 1 == samples.len() { 5 } else { 4 };
        let ring = if idx + 1 == samples.len() {
            [255, 255, 255]
        } else {
            [14, 22, 34]
        };
        painted += draw_ringed_disc_rgba(
            rgba,
            width,
            height,
            px.round() as i32,
            py.round() as i32,
            radius,
            trajectory_venue_rgb(sample.venue_tag),
            ring,
        );
    }

    // 5. Explicit anchor badges for Home, Workplace, and Third-Place venues.
    for (anchor, tag) in [
        (home, venue_tag::HOME),
        (workplace, venue_tag::WORKPLACE),
        (third_place, venue_tag::ENTERTAINMENT),
    ] {
        let Some(pt) = anchor else {
            continue;
        };
        let (px, py) = to_px(pt.x, pt.y);
        if !(-10.0..=width as f64 + 10.0).contains(&px)
            || !(-10.0..=height as f64 + 10.0).contains(&py)
        {
            continue;
        }
        painted += draw_ringed_square_rgba(
            rgba,
            width,
            height,
            px.round() as i32,
            py.round() as i32,
            4,
            trajectory_venue_rgb(tag),
            [255, 255, 255],
        );
    }
    painted
}

/// Rasterize live `WorldSupplySnapshot` freight delivery arrows (industry -> warehouse ->
/// shop/diner/restroom) and venue stock/occupancy status indicators into the `[M]` Atlas RGBA
/// buffer. Returns total painted pixel updates.
pub(crate) fn draw_supply_demand_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    bbox: (f64, f64, f64, f64),
    snapshot: &WorldSupplySnapshot,
) -> usize {
    if !valid_rgba_canvas(rgba, width, height, bbox) {
        return 0;
    }
    let (x0, y0, x1, y1) = bbox;
    let (span_x, span_y) = (x1 - x0, y1 - y0);
    let to_px = |pt: Point| -> (f64, f64) {
        (
            (f64::from(pt.x) - x0) / span_x * width as f64,
            (f64::from(pt.y) - y0) / span_y * height as f64,
        )
    };
    let mut painted = 0usize;

    // 1. Active freight delivery arrows (origin -> dest + in-transit progress beacon).
    for order in &snapshot.active_deliveries {
        let a = to_px(order.origin);
        let b = to_px(order.dest);
        let rgb = supply_sku_rgb(order.sku_family);
        painted += draw_segment_rgba(rgba, width, height, a, b, 2, [14, 22, 34], 0.80);
        painted += draw_segment_rgba(rgba, width, height, a, b, 1, rgb, 0.94);
        painted += draw_arrowhead_rgba(rgba, width, height, a, b, 8.0, rgb);
        if order.in_transit {
            let t = f64::from(order.progress_01.clamp(0.0, 1.0));
            let vx = (a.0 + (b.0 - a.0) * t).round() as i32;
            let vy = (a.1 + (b.1 - a.1) * t).round() as i32;
            if (-6..width as i32 + 6).contains(&vx) && (-6..height as i32 + 6).contains(&vy) {
                painted += draw_ringed_disc_rgba(
                    rgba,
                    width,
                    height,
                    vx,
                    vy,
                    3,
                    [255, 255, 255],
                    [14, 22, 34],
                );
            }
        }
    }

    // 2. Venue stock/occupancy status indicators.
    for venue in &snapshot.venues {
        let (px, py) = to_px(venue.site);
        if !(-10.0..=width as f64 + 10.0).contains(&px)
            || !(-10.0..=height as f64 + 10.0).contains(&py)
        {
            continue;
        }
        let cx = px.round() as i32;
        let cy = py.round() as i32;
        let fill = if !venue.open_now {
            [116, 128, 146] // closed
        } else if venue.stock_ratio_01 < 0.25 || venue.stockout_count_7d > 0 {
            [238, 68, 76] // low / stockout alert
        } else if venue.stock_ratio_01 < 0.55 {
            [246, 182, 52] // moderate stock
        } else {
            [42, 210, 126] // open & well-stocked
        };
        let high_load = venue.utilization_01 >= 0.70 || venue.restroom_load_01 >= 0.75;
        let ring = if high_load {
            [255, 232, 102]
        } else {
            match venue.role {
                FacilityRole::PublicRestroom | FacilityRole::SanitationDepot => [56, 224, 236],
                FacilityRole::UtilityPlant => [252, 206, 64],
                FacilityRole::School | FacilityRole::Library | FacilityRole::CivicBankPost => {
                    [96, 178, 250]
                }
                FacilityRole::Entertainment
                | FacilityRole::Diner
                | FacilityRole::Cafe
                | FacilityRole::Hotel => [216, 124, 248],
                FacilityRole::Farm
                | FacilityRole::Mill
                | FacilityRole::Bakery
                | FacilityRole::Dairy
                | FacilityRole::SoapPaperWorks
                | FacilityRole::Factory
                | FacilityRole::TextileApparelWorks
                | FacilityRole::Warehouse => [244, 248, 252],
                FacilityRole::Grocery
                | FacilityRole::ClothingShop
                | FacilityRole::Bookshop
                | FacilityRole::HardwareStore
                | FacilityRole::Laundromat
                | FacilityRole::Clinic => [18, 28, 42],
            }
        };
        let is_industrial = matches!(
            venue.role,
            FacilityRole::Farm
                | FacilityRole::Mill
                | FacilityRole::Bakery
                | FacilityRole::Dairy
                | FacilityRole::SoapPaperWorks
                | FacilityRole::Factory
                | FacilityRole::TextileApparelWorks
                | FacilityRole::Warehouse
                | FacilityRole::UtilityPlant
                | FacilityRole::SanitationDepot
        );
        if is_industrial {
            painted += draw_ringed_square_rgba(rgba, width, height, cx, cy, 4, fill, ring);
        } else {
            painted += draw_ringed_disc_rgba(rgba, width, height, cx, cy, 4, fill, ring);
        }
        // Compact 10 px horizontal stock-fill micro-bar right below each open venue badge.
        if venue.open_now {
            let fill_px = (venue.stock_ratio_01.clamp(0.0, 1.0) * 10.0).round() as i32;
            let bar_y = cy + 7;
            for dx in -5..5 {
                let col = if dx + 5 < fill_px { fill } else { [20, 28, 38] };
                if blend_px(rgba, width, cx + dx, bar_y, height, col, 0.90) {
                    painted += 1;
                }
                if blend_px(rgba, width, cx + dx, bar_y + 1, height, col, 0.90) {
                    painted += 1;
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

    #[test]
    fn destinations_include_major_regional_landmarks() {
        let region = RegionalWorld::new_v2(573_114).expect("v300 regional world");
        let list: Vec<_> = destinations(&region).collect();
        let skyline = list
            .iter()
            .find(|s| matches!(s.kind, Some(LandmarkKind::DowntownSkyline)))
            .expect("downtown skyline");
        let SiteKey::Landmark(id) = skyline.key else {
            panic!("skyline marker lost its identity")
        };
        let pinned = skyline.pin(&region).expect("marker resolves");
        let destination = region.landmark_destination(id).expect("landmark available");
        assert_eq!(pinned.title, skyline.label);
        assert_eq!(pinned.anchor, skyline.point);
        assert_eq!(pinned.arrival_portal, destination.arrival_portal);
        assert_eq!(pinned.elevation_m, destination.elevation_m);
        assert_eq!(skyline.road_connected(&region), destination.road_connected);
        assert!(
            list.iter().any(|s| matches!(
                s.kind,
                Some(
                    LandmarkKind::CableStayedCrossing
                        | LandmarkKind::FerryPier
                        | LandmarkKind::SurfaceRailStation
                        | LandmarkKind::AirTerminal
                )
            )),
            "destinations must expose regional crossings, ferry piers, surface rail, or airfields"
        );
    }

    #[test]
    fn trajectory_and_supply_demand_overlays_rasterize_markers_and_arrows_safely() {
        use sandbox_world::economy::{FreightReplenishmentOrder, VenueDemandSnapshot};
        let samples = [
            TrajectorySample {
                tick: 360,
                x: -30,
                y: -20,
                level: 0,
                atomic: 2,
                desire: 3,
                venue_tag: venue_tag::HOME,
            },
            TrajectorySample {
                tick: 540,
                x: 20,
                y: -15,
                level: 0,
                atomic: 12,
                desire: 5,
                venue_tag: venue_tag::WORKPLACE,
            },
            TrajectorySample {
                tick: 1080,
                x: 25,
                y: 20,
                level: 0,
                atomic: 30,
                desire: 6,
                venue_tag: venue_tag::SHOP,
            },
            TrajectorySample {
                tick: 1140,
                x: -10,
                y: 25,
                level: 0,
                atomic: 34,
                desire: 9,
                venue_tag: venue_tag::ENTERTAINMENT,
            },
        ];
        let mut traj_px = vec![200u8; 64 * 64 * 4];
        let drawn_traj = draw_npc_trajectory_rgba(
            &mut traj_px,
            64,
            64,
            VIEW,
            &samples,
            Some(Point::new(-30, -20)),
            Some(Point::new(20, -15)),
            Some(Point::new(-10, 25)),
        );
        assert!(drawn_traj > 100, "trajectory must paint visible pixels");
        assert!(traj_px.iter().any(|&b| b != 200));
        assert_eq!(
            draw_npc_trajectory_rgba(&mut traj_px[..8], 64, 64, VIEW, &samples, None, None, None),
            0
        );

        let supply = WorldSupplySnapshot {
            tick: 600,
            minute_of_day: 600,
            active_deliveries: vec![
                FreightReplenishmentOrder {
                    id: 1,
                    origin: Point::new(-35, 0),
                    dest: Point::new(25, 0),
                    sku_family: SupplySkuFamily::Bread,
                    qty: 20,
                    progress_01: 0.5,
                    in_transit: true,
                },
                FreightReplenishmentOrder {
                    id: 2,
                    origin: Point::new(-20, -30),
                    dest: Point::new(15, 25),
                    sku_family: SupplySkuFamily::ToiletPaper,
                    qty: 12,
                    progress_01: 0.75,
                    in_transit: true,
                },
            ],
            venues: vec![
                VenueDemandSnapshot {
                    site: Point::new(-35, 0),
                    role: FacilityRole::Bakery,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.85,
                    stockout_count_7d: 0,
                    visits_7d: 14,
                    utilization_01: 0.65,
                    restroom_load_01: 0.2,
                    avg_price_bps: 10_000,
                    restock_batch_size: 16,
                    hiring_demand: 0,
                    net_margin_cents_7d: 4_200,
                },
                VenueDemandSnapshot {
                    site: Point::new(25, 0),
                    role: FacilityRole::Grocery,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.15,
                    stockout_count_7d: 2,
                    visits_7d: 42,
                    utilization_01: 0.85,
                    restroom_load_01: 0.4,
                    avg_price_bps: 12_500,
                    restock_batch_size: 24,
                    hiring_demand: 1,
                    net_margin_cents_7d: 8_900,
                },
                VenueDemandSnapshot {
                    site: Point::new(-10, 22),
                    role: FacilityRole::SanitationDepot,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.72,
                    stockout_count_7d: 0,
                    visits_7d: 18,
                    utilization_01: 0.50,
                    restroom_load_01: 0.3,
                    avg_price_bps: 10_500,
                    restock_batch_size: 10,
                    hiring_demand: 1,
                    net_margin_cents_7d: 1_200,
                },
                VenueDemandSnapshot {
                    site: Point::new(10, -25),
                    role: FacilityRole::UtilityPlant,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.90,
                    stockout_count_7d: 0,
                    visits_7d: 8,
                    utilization_01: 0.60,
                    restroom_load_01: 0.1,
                    avg_price_bps: 11_000,
                    restock_batch_size: 8,
                    hiring_demand: 0,
                    net_margin_cents_7d: 2_400,
                },
            ],
            ..Default::default()
        };
        let mut sup_px = vec![200u8; 64 * 64 * 4];
        let drawn_sup = draw_supply_demand_rgba(&mut sup_px, 64, 64, VIEW, &supply);
        assert!(drawn_sup > 100, "supply overlay must paint arrows & badges");
        assert!(sup_px.iter().any(|&b| b != 200));
        assert_eq!(
            draw_supply_demand_rgba(&mut sup_px[..8], 64, 64, VIEW, &supply),
            0
        );
    }
}
