//! Shared Google-Maps-style cartographic rasterizer used by both the offline multi-zoom
//! exporter (`examples/render_region_overview.rs`) and Bevy's live in-game `[M]` slippy atlas.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::{
    Point,
    region::{LandUse, RegionAtlas, RoadClass, SettlementKind, warped_settlement_radius_m},
    regional::{NonGridTownPlan, ParcelUse, RoadTier, UrbanPlanAtlas},
};

/// Toggleable cartographic overlays shared by offline plates and the interactive map UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapLayers {
    pub land_use: bool,
    pub rivers: bool,
    pub county_grid: bool,
    pub chords: bool,
    pub roads: bool,
    pub settlements: bool,
}

impl Default for MapLayers {
    fn default() -> Self {
        Self {
            land_use: true,
            rivers: true,
            county_grid: false,
            chords: true,
            roads: true,
            settlements: true,
        }
    }
}

/// Overlay pin marker in world metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapPin {
    pub world_pos: Point,
    pub color: [u8; 3],
    pub ring: [u8; 3],
    pub radius: i32,
}

/// Tightly packed RGB8 software framebuffer for deterministic off-thread tile rasterization.
pub struct MapCanvas {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl MapCanvas {
    pub fn new(w: usize, h: usize, bg: [u8; 3]) -> Self {
        let mut rgb = vec![0u8; w * h * 3];
        for px in rgb.chunks_exact_mut(3) {
            px.copy_from_slice(&bg);
        }
        Self { w, h, rgb }
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = ((y as usize) * self.w + (x as usize)) * 3;
            self.rgb[i] = c[0];
            self.rgb[i + 1] = c[1];
            self.rgb[i + 2] = c[2];
        }
    }

    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: [u8; 3], alpha: f32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = ((y as usize) * self.w + (x as usize)) * 3;
            let inv = 1.0 - alpha;
            self.rgb[i] = (f32::from(self.rgb[i]) * inv + f32::from(c[0]) * alpha) as u8;
            self.rgb[i + 1] = (f32::from(self.rgb[i + 1]) * inv + f32::from(c[1]) * alpha) as u8;
            self.rgb[i + 2] = (f32::from(self.rgb[i + 2]) * inv + f32::from(c[2]) * alpha) as u8;
        }
    }

    pub fn disc(&mut self, cx: i32, cy: i32, r: i32, c: [u8; 3], ring: Option<[u8; 3]>) {
        let r2 = r * r;
        let ro2 = (r + 2) * (r + 2);
        let lim = if ring.is_some() { r + 2 } else { r };
        for dy in -lim..=lim {
            for dx in -lim..=lim {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    self.set(cx + dx, cy + dy, c);
                } else if let Some(rc) = ring
                    && d2 <= ro2
                {
                    self.set(cx + dx, cy + dy, rc);
                }
            }
        }
    }

    pub fn ring_outline(&mut self, cx: i32, cy: i32, r: i32, thickness: i32, c: [u8; 3]) {
        let ri2 = (r - thickness).max(0).pow(2);
        let ro2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 >= ri2 && d2 <= ro2 {
                    self.set(cx + dx, cy + dy, c);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, width: i32, c: [u8; 3], alpha: f32) {
        let steps = (x1 - x0).hypot(y1 - y0).ceil().max(1.0) as i32;
        if steps > 4_096 {
            return;
        }
        let hw = width / 2;
        for s in 0..=steps {
            let t = f64::from(s) / f64::from(steps);
            let px = (x0 + (x1 - x0) * t).round() as i32;
            let py = (y0 + (y1 - y0) * t).round() as i32;
            for dy in -hw..=hw {
                for dx in -hw..=hw {
                    if alpha >= 0.99 {
                        self.set(px + dx, py + dy, c);
                    } else {
                        self.blend(px + dx, py + dy, c, alpha);
                    }
                }
            }
        }
    }

    /// Expand RGB8 pixels to RGBA8 (alpha = 255) for Bevy `TextureFormat::Rgba8UnormSrgb`.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for px in self.rgb.chunks_exact(3) {
            out.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        out
    }

    pub fn write_ppm(&self, path: &Path) -> io::Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        writeln!(out, "P6\n{} {}\n255", self.w, self.h)?;
        out.write_all(&self.rgb)
    }
}

fn land_palette(lu: LandUse, elev_m: u16, hill: f32, show_land_use: bool) -> [u8; 3] {
    if lu == LandUse::Water {
        return [154, 203, 240];
    }
    let base: [u8; 3] = if !show_land_use {
        match lu {
            LandUse::Urban => [216, 213, 210],
            LandUse::Suburban => [226, 224, 221],
            _ => [240, 239, 235],
        }
    } else {
        match lu {
            LandUse::Water => [154, 203, 240],
            LandUse::Wetland => [170, 216, 206],
            LandUse::Woodland => [191, 222, 180],
            LandUse::Pasture => [226, 236, 206],
            LandUse::Cropland => [242, 240, 228],
            LandUse::Village => [232, 228, 220],
            LandUse::Town => [224, 219, 212],
            LandUse::Suburban => [221, 218, 214],
            LandUse::Urban => [209, 205, 201],
        }
    };
    let elev_lift = ((f32::from(elev_m) - 165.0) / 320.0).clamp(-0.07, 0.11);
    let shade = (1.0 + hill * 0.13 + elev_lift).clamp(0.78, 1.09);
    [
        (f32::from(base[0]) * shade).clamp(0.0, 255.0) as u8,
        (f32::from(base[1]) * shade).clamp(0.0, 255.0) as u8,
        (f32::from(base[2]) * shade).clamp(0.0, 255.0) as u8,
    ]
}

/// Rasterize an arbitrary world-metre bounding box `[x0, x1] × [y0, y1]` in Google Maps Terrain style.
#[allow(clippy::too_many_arguments)]
pub fn render_region_bbox(
    atlas: &RegionAtlas,
    plan: Option<&UrbanPlanAtlas>,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    w: usize,
    h: usize,
    layers: MapLayers,
    pins: &[MapPin],
) -> MapCanvas {
    let mut c = MapCanvas::new(w, h, [218, 226, 234]);
    let dx_m = (x1 - x0) / w.max(1) as f64;
    let dy_m = (y1 - y0) / h.max(1) as f64;
    let to_px =
        |p: Point| -> (f64, f64) { ((f64::from(p.x) - x0) / dx_m, (f64::from(p.y) - y0) / dy_m) };

    let mut elev = vec![0i32; w * h];
    let mut lu_grid = vec![LandUse::Water; w * h];
    let mut inside = vec![false; w * h];
    for py in 0..h {
        let wy = (y0 + (py as f64 + 0.5) * dy_m).round() as i32;
        for px in 0..w {
            let wx = (x0 + (px as f64 + 0.5) * dx_m).round() as i32;
            let p = Point::new(wx, wy);
            let idx = py * w + px;
            if let Some(s) = atlas.sample(p) {
                inside[idx] = true;
                elev[idx] = atlas.base_height_cm(p);
                lu_grid[idx] = if s.water || atlas.is_inland_water(p) || atlas.is_lake(p) {
                    LandUse::Water
                } else {
                    s.land_use
                };
            }
        }
    }
    let hill_gain = if atlas.is_macro_v2() { 24.0 } else { 18.0 };
    for py in 0..h {
        for px in 0..w {
            let idx = py * w + px;
            if !inside[idx] {
                continue;
            }
            let e_l = elev[py * w + px.saturating_sub(1)];
            let e_r = elev[py * w + (px + 1).min(w - 1)];
            let e_u = elev[py.saturating_sub(1) * w + px];
            let e_d = elev[(py + 1).min(h - 1) * w + px];
            let gx = (e_r - e_l) as f32 / (dx_m as f32 * 200.0).max(1.0);
            let gy = (e_d - e_u) as f32 / (dy_m as f32 * 200.0).max(1.0);
            let hill = ((-gx - gy) * hill_gain).clamp(-1.0, 1.0);
            let em = (elev[idx].max(0) / 100) as u16;
            let mut col = land_palette(lu_grid[idx], em, hill, layers.land_use);
            // Crisp Google-Maps coastal rim stroke along water/land borders.
            if lu_grid[idx] == LandUse::Water {
                let touches_land =
                    (px > 0 && inside[idx - 1] && lu_grid[idx - 1] != LandUse::Water)
                        || (px + 1 < w && inside[idx + 1] && lu_grid[idx + 1] != LandUse::Water)
                        || (py > 0 && inside[idx - w] && lu_grid[idx - w] != LandUse::Water)
                        || (py + 1 < h && inside[idx + w] && lu_grid[idx + w] != LandUse::Water);
                if touches_land {
                    col = [108, 166, 214];
                }
            } else {
                let touches_border = (px > 0 && !inside[idx - 1])
                    || (px + 1 < w && !inside[idx + 1])
                    || (py > 0 && !inside[idx - w])
                    || (py + 1 < h && !inside[idx + w]);
                if touches_border {
                    col = [132, 144, 158];
                }
            }
            c.set(px as i32, py as i32, col);
        }
    }

    if layers.county_grid && dx_m <= 65.0 {
        for py in (0..h).step_by(2) {
            let wy = (y0 + (py as f64 + 0.5) * dy_m).round() as i32;
            for px in (0..w).step_by(2) {
                let wx = (x0 + (px as f64 + 0.5) * dx_m).round() as i32;
                if atlas.county_road(Point::new(wx, wy)) {
                    c.blend(px as i32, py as i32, [196, 198, 202], 0.45);
                }
            }
        }
    }

    if layers.rivers {
        for seg in atlas.rivers() {
            let (ax, ay) = to_px(seg.from);
            let (bx, by) = to_px(seg.to);
            if ax.max(bx) < -10.0
                || ax.min(bx) > w as f64 + 10.0
                || ay.max(by) < -10.0
                || ay.min(by) > h as f64 + 10.0
            {
                continue;
            }
            let pw = ((f64::from(seg.width_m) / dx_m).ceil() as i32).clamp(1, 7);
            c.line(ax, ay, bx, by, pw, [120, 184, 236], 0.96);
        }
        for reach in atlas.river_reaches_v2() {
            if reach.strahler_order < 2 {
                continue;
            }
            let (ax, ay) = to_px(reach.segment.from);
            let (bx, by) = to_px(reach.segment.to);
            if ax.max(bx) < -10.0
                || ax.min(bx) > w as f64 + 10.0
                || ay.max(by) < -10.0
                || ay.min(by) > h as f64 + 10.0
            {
                continue;
            }
            let pw = i32::from(reach.strahler_order.saturating_sub(1)).clamp(1, 5);
            c.line(ax, ay, bx, by, pw, [78, 154, 222], 0.85);
        }
    }

    if layers.chords
        && let Some(up) = plan
    {
        for chord in up.gravity_links() {
            let (col, pw) = match chord.class {
                RoadClass::Highway => ([36, 128, 168], 2),
                RoadClass::Collector => ([56, 152, 186], 1),
                RoadClass::Local => ([88, 170, 198], 1),
            };
            let pts = chord.polyline();
            for seg in pts.windows(2) {
                let (ax, ay) = to_px(seg[0]);
                let (bx, by) = to_px(seg[1]);
                if ax.max(bx) < -10.0
                    || ax.min(bx) > w as f64 + 10.0
                    || ay.max(by) < -10.0
                    || ay.min(by) > h as f64 + 10.0
                {
                    continue;
                }
                c.line(ax, ay, bx, by, pw, col, 0.72);
            }
        }
    }

    if layers.roads {
        let wide_state = dx_m >= 500.0;
        for tier in [RoadClass::Local, RoadClass::Collector, RoadClass::Highway] {
            let (casing, fill, pw, alpha) = match (tier, wide_state) {
                (RoadClass::Local, true) => ([186, 190, 196], [244, 244, 242], 1, 0.58_f32),
                (RoadClass::Collector, true) => ([214, 180, 92], [254, 236, 152], 1, 0.92),
                (RoadClass::Highway, true) => ([212, 128, 38], [252, 186, 86], 2, 0.98),
                (RoadClass::Local, false) => ([182, 186, 192], [250, 250, 248], 1, 0.96),
                (RoadClass::Collector, false) => ([214, 180, 92], [254, 236, 152], 2, 0.98),
                (RoadClass::Highway, false) => ([218, 134, 42], [252, 186, 86], 4, 0.98),
            };
            for link in atlas.roads().iter().filter(|r| r.class == tier) {
                for seg in link.points.windows(2) {
                    let (ax, ay) = to_px(seg[0]);
                    let (bx, by) = to_px(seg[1]);
                    if ax.max(bx) < -10.0
                        || ax.min(bx) > w as f64 + 10.0
                        || ay.max(by) < -10.0
                        || ay.min(by) > h as f64 + 10.0
                    {
                        continue;
                    }
                    if pw >= 2 || (wide_state && tier == RoadClass::Collector) {
                        c.line(ax, ay, bx, by, pw + 2, casing, (alpha * 0.92).min(0.95));
                    }
                    c.line(ax, ay, bx, by, pw, fill, alpha);
                }
            }
        }
    }

    if layers.settlements {
        for tier in [
            SettlementKind::Village,
            SettlementKind::Town,
            SettlementKind::Regional,
            SettlementKind::Metro,
        ] {
            let (r_min, col, ring) = match (tier, dx_m >= 500.0) {
                (SettlementKind::Village, true) => (1, [112, 118, 126], None),
                (SettlementKind::Town, true) => (2, [68, 76, 88], Some([255, 255, 255])),
                (SettlementKind::Regional, true) => (4, [212, 68, 52], Some([255, 255, 255])),
                (SettlementKind::Metro, true) => (6, [168, 28, 38], Some([255, 244, 184])),
                (SettlementKind::Village, false) => (2, [112, 118, 126], None),
                (SettlementKind::Town, false) => (3, [68, 76, 88], Some([255, 255, 255])),
                (SettlementKind::Regional, false) => (6, [212, 68, 52], Some([255, 255, 255])),
                (SettlementKind::Metro, false) => (9, [168, 28, 38], Some([255, 244, 184])),
            };
            for s in atlas.settlements().iter().filter(|s| s.kind == tier) {
                let (sx, sy) = to_px(s.center);
                if sx < -24.0 || sx > w as f64 + 24.0 || sy < -24.0 || sy > h as f64 + 24.0 {
                    continue;
                }
                let r_foot = (f64::from(s.radius) / dx_m).round() as i32;
                if r_foot > r_min + 2 && r_foot < 220 {
                    let macro_v2 = atlas.is_macro_v2();
                    let seed = atlas.seed();
                    for dy in -r_foot..=r_foot {
                        for dx in -r_foot..=r_foot {
                            let d2 = dx * dx + dy * dy;
                            if d2 > r_foot * r_foot {
                                continue;
                            }
                            let px = sx as i32 + dx;
                            let py = sy as i32 + dy;
                            if macro_v2 {
                                let wx = (x0 + (f64::from(px) + 0.5) * dx_m).round() as i32;
                                let wy = (y0 + (f64::from(py) + 0.5) * dy_m).round() as i32;
                                let wp = Point::new(wx, wy);
                                let eff = warped_settlement_radius_m(seed, *s, wp);
                                let ddx = i64::from(wx - s.center.x);
                                let ddy = i64::from(wy - s.center.y);
                                if ddx * ddx + ddy * ddy > i64::from(eff) * i64::from(eff) {
                                    continue;
                                }
                            }
                            c.blend(px, py, [196, 190, 182], 0.24);
                        }
                    }
                }
                c.disc(sx as i32, sy as i32, r_min, col, ring);
            }
        }
    }

    draw_pins(&mut c, x0, y0, dx_m, dy_m, pins);
    c
}

/// Blend a subtle `NonGridTownPlan` arterial & collector street skeleton onto a `Z3` city canvas.
pub fn overlay_town_arterials(
    c: &mut MapCanvas,
    plan: &NonGridTownPlan,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) {
    let dx_m = (x1 - x0) / c.w.max(1) as f64;
    let dy_m = (y1 - y0) / c.h.max(1) as f64;
    for tier in [RoadTier::Collector, RoadTier::Arterial] {
        let (casing, col, pw, alpha) = match tier {
            RoadTier::Collector => (None, [252, 238, 174], 1, 0.65_f32),
            RoadTier::Arterial => (Some([202, 128, 46]), [254, 196, 104], 1, 0.88),
            _ => continue,
        };
        for e in plan.edges.iter().filter(|e| e.tier == tier) {
            for seg in e.points.windows(2) {
                let ax = (seg[0][0] - x0) / dx_m;
                let ay = (seg[0][1] - y0) / dy_m;
                let bx = (seg[1][0] - x0) / dx_m;
                let by = (seg[1][1] - y0) / dy_m;
                if ax.max(bx) < -6.0
                    || ax.min(bx) > c.w as f64 + 6.0
                    || ay.max(by) < -6.0
                    || ay.min(by) > c.h as f64 + 6.0
                {
                    continue;
                }
                if let Some(cc) = casing {
                    c.line(ax, ay, bx, by, pw + 2, cc, alpha * 0.65);
                }
                c.line(ax, ay, bx, by, pw, col, alpha);
            }
        }
    }
}

/// Rasterize a `Z4` neighborhood street & parcel plan inside `[x0, x1] × [y0, y1]`.
#[allow(clippy::too_many_arguments)]
pub fn render_town_z4(
    plan: &NonGridTownPlan,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    w: usize,
    h: usize,
    layers: MapLayers,
    pins: &[MapPin],
) -> MapCanvas {
    let dx_m = (x1 - x0) / w.max(1) as f64;
    let dy_m = (y1 - y0) / h.max(1) as f64;
    let mut c = MapCanvas::new(w, h, [235, 237, 232]);

    if layers.land_use {
        for p in &plan.parcels {
            let col = match p.use_kind {
                ParcelUse::Commercial => [249, 224, 184],
                ParcelUse::Civic => [206, 222, 244],
                ParcelUse::PocketPark => [172, 222, 160],
                ParcelUse::Residential => [226, 223, 217],
                ParcelUse::Industrial => [212, 198, 222],
            };
            let cx = ((p.obb.center[0] - x0) / dx_m).round() as i32;
            let cy = ((p.obb.center[1] - y0) / dy_m).round() as i32;
            let rx = ((p.obb.half_extents[0] / dx_m).ceil() as i32).clamp(2, 20);
            let ry = ((p.obb.half_extents[1] / dy_m).ceil() as i32).clamp(2, 20);
            if cx + rx < 0 || cx - rx >= w as i32 || cy + ry < 0 || cy - ry >= h as i32 {
                continue;
            }
            for dy in -ry..=ry {
                for dx in -rx..=rx {
                    c.blend(cx + dx, cy + dy, col, 0.72);
                }
            }
        }
        // Rasterize true rotated `OrientedBox` footprints tinted by use kind & height tier (`v11a`).
        for b in &plan.buildings {
            let base: [u8; 3] = match b.use_kind {
                ParcelUse::Commercial => [226, 168, 92],
                ParcelUse::Civic => [124, 158, 212],
                ParcelUse::PocketPark => [156, 214, 144],
                ParcelUse::Residential => [178, 170, 158],
                ParcelUse::Industrial => [154, 134, 168],
            };
            let shade = if b.storeys >= 7 {
                0.56_f32
            } else if b.storeys >= 4 {
                0.78
            } else {
                1.0
            };
            let col = [
                (f32::from(base[0]) * shade) as u8,
                (f32::from(base[1]) * shade) as u8,
                (f32::from(base[2]) * shade) as u8,
            ];
            let rad = b.obb.half_extents[0].hypot(b.obb.half_extents[1]);
            let px0 = (((b.obb.center[0] - rad) - x0) / dx_m).floor() as i32;
            let px1 = (((b.obb.center[0] + rad) - x0) / dx_m).ceil() as i32;
            let py0 = (((b.obb.center[1] - rad) - y0) / dy_m).floor() as i32;
            let py1 = (((b.obb.center[1] + rad) - y0) / dy_m).ceil() as i32;
            if px1 < 0 || px0 >= w as i32 || py1 < 0 || py0 >= h as i32 {
                continue;
            }
            let ca = b.obb.angle_rad.cos();
            let sa = b.obb.angle_rad.sin();
            let hw = b.obb.half_extents[0];
            let hd = b.obb.half_extents[1];
            for py in py0.max(0)..=py1.min(h as i32 - 1) {
                let wy = y0 + (f64::from(py) + 0.5) * dy_m;
                let dz = wy - b.obb.center[1];
                for px in px0.max(0)..=px1.min(w as i32 - 1) {
                    let wx = x0 + (f64::from(px) + 0.5) * dx_m;
                    let dx = wx - b.obb.center[0];
                    let lx = dx * ca + dz * sa;
                    let lz = -dx * sa + dz * ca;
                    if lx.abs() <= hw && lz.abs() <= hd {
                        c.set(px, py, col);
                    }
                }
            }
        }
        for p in plan
            .parcels
            .iter()
            .filter(|p| p.use_kind == ParcelUse::PocketPark)
        {
            let cx = ((p.obb.center[0] - x0) / dx_m).round() as i32;
            let cy = ((p.obb.center[1] - y0) / dy_m).round() as i32;
            let r = ((p.obb.half_extents[0].max(p.obb.half_extents[1]) / dx_m).round() as i32)
                .clamp(3, 16);
            c.disc(cx, cy, r, [160, 216, 148], Some([118, 178, 108]));
        }
    }

    if layers.roads {
        for tier in [
            RoadTier::Alley,
            RoadTier::Local,
            RoadTier::Collector,
            RoadTier::Arterial,
        ] {
            let (casing, col, pw) = match tier {
                RoadTier::Alley => (None, [178, 166, 148], 1),
                RoadTier::Local => (Some([198, 200, 198]), [255, 255, 255], 1),
                RoadTier::Collector => (Some([216, 184, 96]), [253, 232, 142], 2),
                RoadTier::Arterial => (Some([214, 130, 40]), [248, 174, 72], 3),
            };
            for e in plan.edges.iter().filter(|e| e.tier == tier) {
                for seg in e.points.windows(2) {
                    let ax = (seg[0][0] - x0) / dx_m;
                    let ay = (seg[0][1] - y0) / dy_m;
                    let bx = (seg[1][0] - x0) / dx_m;
                    let by = (seg[1][1] - y0) / dy_m;
                    if ax.max(bx) < -10.0
                        || ax.min(bx) > w as f64 + 10.0
                        || ay.max(by) < -10.0
                        || ay.min(by) > h as f64 + 10.0
                    {
                        continue;
                    }
                    if let Some(cc) = casing {
                        c.line(ax, ay, bx, by, pw + 2, cc, 0.90);
                    }
                    c.line(ax, ay, bx, by, pw, col, 0.98);
                }
            }
        }
    }

    if layers.settlements {
        let mpx = ((f64::from(plan.center.x) - x0) / dx_m).round() as i32;
        let mpy = ((f64::from(plan.center.y) - y0) / dy_m).round() as i32;
        c.disc(mpx, mpy, 7, [186, 30, 42], Some([255, 248, 210]));
        for pc in &plan.polycentric_centers {
            let px = ((f64::from(pc.x) - x0) / dx_m).round() as i32;
            let py = ((f64::from(pc.y) - y0) / dy_m).round() as i32;
            c.disc(px, py, 5, [34, 110, 198], Some([255, 255, 255]));
        }
    }

    draw_pins(&mut c, x0, y0, dx_m, dy_m, pins);
    c
}

fn draw_pins(c: &mut MapCanvas, x0: f64, y0: f64, dx_m: f64, dy_m: f64, pins: &[MapPin]) {
    for pin in pins {
        let px = ((f64::from(pin.world_pos.x) - x0) / dx_m).round() as i32;
        let py = ((f64::from(pin.world_pos.y) - y0) / dy_m).round() as i32;
        if px < -20 || px > c.w as i32 + 20 || py < -20 || py > c.h as i32 + 20 {
            continue;
        }
        c.disc(px, py, pin.radius, pin.color, Some(pin.ring));
    }
}
