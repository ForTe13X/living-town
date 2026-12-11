//! Apparent storey height on stair treads and sloped squares in build 42.22.2.

#[derive(Clone, Copy, Debug, Default)]
pub struct Slope {
    pub direction: u8,
    pub low: i8,
    pub high: i8,
}

fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn lerp(start: f32, end: f32, along: f32) -> f32 {
    start + (end - start) * along
}

fn rise(segment: u8, along: f32, chunk_render: bool) -> f32 {
    let bias = if chunk_render { 0.1 } else { 0.0 };
    let mid = 0.3333 + bias;
    let high = 0.6666 + bias;
    match segment {
        0 => lerp(0.01, mid, along),
        1 => lerp(mid, high, along),
        _ => lerp(high, 1.0, along),
    }
}

/// Travel across three consecutive treads from the low end to the upper landing.
pub fn flight_rise(travel: f32, chunk_render: bool) -> f32 {
    let scaled = unit(travel) * 3.0;
    let segment = (scaled as u8).min(2);
    rise(segment, scaled - f32::from(segment), chunk_render)
}

/// A cached square retains its previous support result until the cache is invalidated.
pub fn floor_support(cached: Option<bool>, solid_floor: bool, treads: u8, slope: bool) -> bool {
    cached.unwrap_or(solid_floor || (treads & 63) != 0 || slope)
}

/// Tread bits in priority order are top north/west, middle north/west, bottom north/west.
/// Slope direction codes are 0 absent, 1 north, 2 south, 3 west, 4 east, 5 other.
pub fn apparent_z(level: i32, treads: u8, x: f32, y: f32, chunk_render: bool, slope: Slope) -> f32 {
    let x = unit(x);
    let y = unit(y);
    let flags = treads & 63;
    let relative = if flags != 0 {
        let index = flags.trailing_zeros() as u8;
        let along = 1.0 - if index & 1 == 0 { y } else { x };
        rise(2 - index / 2, along, chunk_render)
    } else {
        let along = match slope.direction {
            1 => 1.0 - y,
            2 => y,
            3 => 1.0 - x,
            4 => x,
            _ => return level as f32,
        };
        let height = lerp(slope.low.into(), slope.high.into(), along);
        if height < 0.0 { 0.0 } else { height / 100.0 }
    };
    level as f32 + relative
}
