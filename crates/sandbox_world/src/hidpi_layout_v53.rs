//! `v53` `T7`: Multi-Aspect HiDPI Layout Spec.
//!
//! Deterministic logical-pixel layout contract for the `[F12]` gameplay panel and HUD across
//! `16:9`, `16:10`, `21:9`, `32:9`, and `4:3` windows at OS DPI scale factors `1.0..=2.5`:
//! ultrawide HUDs pillarbox into a centered `16:9` safe column, fonts never drop below `12` logical
//! px, panels never overflow the viewport, and the hardware cursor hotspot scales with DPI.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

/// Minimum legible HUD font size in logical pixels.
pub const HIDPI_MIN_FONT_LOGICAL_PX: f32 = 12.0;

/// Resolved layout for one `(physical_w, physical_h, scale)` window configuration.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HiDpiPanelLayout {
    pub physical_px: [u32; 2],
    pub scale_factor: f32,
    pub aspect_ratio: f32,
    pub logical_px: [f32; 2],
    /// Centered HUD safe column `[x, y, w, h]` in logical px (pillarboxed to `<= 16:9`).
    pub safe_column: [f32; 4],
    pub hud_scale: f32,
    /// Gameplay panel rect `[x, y, w, h]` in logical px.
    pub panel_rect: [f32; 4],
    pub body_font_logical_px: f32,
    pub cursor_hotspot_physical_px: [f32; 2],
    pub fits_viewport: bool,
    pub legible: bool,
}

/// Evaluate the deterministic HUD/panel layout for a window.
pub fn evaluate_multi_aspect_hidpi_layout(
    physical_w: u32,
    physical_h: u32,
    scale_factor: f32,
) -> HiDpiPanelLayout {
    let scale = if scale_factor.is_finite() {
        scale_factor.clamp(0.75, 3.0)
    } else {
        1.0
    };
    let pw = physical_w.max(640) as f32;
    let ph = physical_h.max(480) as f32;
    let lw = pw / scale;
    let lh = ph / scale;
    let safe_w = lw.min(lh * 16.0 / 9.0);
    let safe_x = 0.5 * (lw - safe_w);
    let hud_scale = (lh / 1_080.0).clamp(0.62, 1.6);
    let margin = 24.0 * hud_scale;
    let panel_w = (safe_w * 0.36).clamp(320.0_f32.min(safe_w - 2.0 * margin), 720.0);
    let panel_h = (lh * 0.72).min(lh - 2.0 * margin);
    let panel_x = safe_x + safe_w - panel_w - margin;
    let panel_y = 0.5 * (lh - panel_h);
    let body_font = (15.0 * hud_scale).max(HIDPI_MIN_FONT_LOGICAL_PX);
    let fits = panel_x >= safe_x - 0.01
        && panel_y >= 0.0
        && panel_x + panel_w <= lw + 0.01
        && panel_y + panel_h <= lh + 0.01
        && panel_w > 0.0
        && panel_h > 0.0;
    HiDpiPanelLayout {
        physical_px: [physical_w, physical_h],
        scale_factor: scale,
        aspect_ratio: pw / ph,
        logical_px: [lw, lh],
        safe_column: [safe_x, 0.0, safe_w, lh],
        hud_scale,
        panel_rect: [panel_x, panel_y, panel_w, panel_h],
        body_font_logical_px: body_font,
        cursor_hotspot_physical_px: [scale, scale],
        fits_viewport: fits,
        legible: body_font >= HIDPI_MIN_FONT_LOGICAL_PX,
    }
}

/// Canonical multi-aspect HiDPI regression matrix (`8` windows x `5` DPI scales = `40` cases).
pub fn multi_aspect_hidpi_layout_matrix() -> Vec<HiDpiPanelLayout> {
    let windows: [(u32, u32); 8] = [
        (1_920, 1_080),
        (2_560, 1_440),
        (3_840, 2_160),
        (2_560, 1_600),
        (3_440, 1_440),
        (5_120, 1_440),
        (1_600, 1_200),
        (2_880, 1_800),
    ];
    let scales = [1.0_f32, 1.25, 1.5, 2.0, 2.5];
    let mut out = Vec::with_capacity(windows.len() * scales.len());
    for (w, h) in windows {
        for s in scales {
            out.push(evaluate_multi_aspect_hidpi_layout(w, h, s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v53_multi_aspect_hidpi_matrix_fits_legible_and_pillarboxes_ultrawide() {
        let m = multi_aspect_hidpi_layout_matrix();
        assert_eq!(m.len(), 40);
        for l in &m {
            assert!(l.fits_viewport && l.legible, "{l:?}");
            assert!(l.safe_column[2] <= l.logical_px[1] * 16.0 / 9.0 + 0.01);
        }
        let uw = evaluate_multi_aspect_hidpi_layout(5_120, 1_440, 1.0);
        assert!(uw.safe_column[0] > 0.0);
    }
}
