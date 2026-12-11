//! Window opacity for one camera, with sight and cutaway inputs supplied by the caller.

/// `opposite_seen_darkness` is present for a distinct, previously seen opposite tile.
/// The center-to-player delta is in map tiles. A missing player uses minimum cutaway opacity.
pub fn window_target_alpha(
    previous_alpha: f32,
    opposite_seen_darkness: Option<f32>,
    matching_cutaway: bool,
    player_delta: Option<[f32; 2]>,
) -> f32 {
    let mut alpha = 1.0;
    if previous_alpha < 0.0001
        && let Some(darkness) = opposite_seen_darkness
    {
        alpha = 2.0 * darkness;
    }
    if alpha > 0.75 && matching_cutaway {
        let Some([dx, dy]) = player_delta else {
            return 0.1;
        };
        let (x, y) = (f64::from(dx), f64::from(dy));
        let squared = (x * x + y * y) as f32;
        let proximity = 1.0 - squared.min(25.0) / 25.0;
        return (0.1 + (0.75 - 0.1) * proximity).max(0.1);
    }
    alpha
}
