/// Spatial audio value given the west, east, north and south distances from a
/// listener tile to the near sides of the walls found on its storey. Adjacent
/// walls have a gap of zero. A missing directional hit is represented by None.
pub fn wall_distance(gaps: [Option<u8>; 4], outside: bool, exterior_only: bool) -> u16 {
    let [west, east, north, south] = gaps;
    let span =
        |a: Option<u8>, b: Option<u8>| a.zip(b).map(|(a, b)| u16::from(a) + 1 + u16::from(b));

    if !exterior_only {
        let across = [span(west, east), span(north, south)];
        if let Some(shorter) = across.into_iter().flatten().min() {
            return shorter;
        }
        if !outside {
            return 127;
        }
    }
    u16::from(gaps.into_iter().flatten().min().unwrap_or(127))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corridor_width_and_an_exterior_clearance_have_different_units_of_observation() {
        let gaps = [Some(0), Some(5), Some(2), Some(1)];
        assert_eq!(wall_distance(gaps, false, false), 4);
        assert_eq!(wall_distance(gaps, false, true), 0);
        assert_eq!(
            wall_distance([Some(3), None, None, None], false, false),
            127
        );
        assert_eq!(wall_distance([Some(3), None, None, None], true, false), 3);
    }
}
