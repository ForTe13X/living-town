//! Original block lettering on a folded enamel business or goods-entry plate.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn sign(
    b: &mut Batch,
    face: &FacadeFace,
    word: &str,
    y: f32,
    back: [f32; 3],
    ink: [f32; 3],
    height: f32,
    lod: Lod,
) {
    let unit = height / 7.;
    let pitch = unit * 5.75;
    let width = word.len() as f32 * pitch + unit * 4.;
    let rail = color(back, 0.53);
    envelope::block(
        b,
        face,
        [0., y, -0.56],
        [width, height + unit * 3.8, 0.11],
        rail,
    );
    face.panel(
        b,
        Vec3::new(0., y, -0.618),
        Vec2::new(width - 0.042, height + unit * 3.2),
        color(back, 1.),
    );
    if lod == Lod::Far {
        return;
    }
    letters(b, face, word, Vec3::new(0., y, -0.620), height, ink);
}

pub(in crate::assembly_view) fn letters(
    b: &mut Batch,
    face: &FacadeFace,
    word: &str,
    center: Vec3,
    height: f32,
    ink: [f32; 3],
) {
    let unit = height / 7.;
    let pitch = unit * 5.75;
    let ink = color(ink, 1.05);
    let start = word.len() as f32 * pitch * 0.5;
    for (index, c) in word.bytes().enumerate() {
        let left = start - index as f32 * pitch;
        for (row, bits) in glyph(c).into_iter().enumerate() {
            let mut x = 0;
            while x < 5 {
                if bits & (16 >> x) == 0 {
                    x += 1;
                    continue;
                }
                let from = x;
                x += 1;
                while x < 5 && bits & (16 >> x) != 0 {
                    x += 1;
                }
                let span = (x - from) as f32;
                let xy = center
                    + Vec3::new(
                        left - (from as f32 + 0.5 * span) * unit,
                        (3. - row as f32) * unit,
                        0.,
                    );
                face.panel(b, xy, Vec2::new(span * unit, unit), ink);
            }
        }
    }
}

fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'C' => [14, 17, 16, 16, 16, 17, 14],
        b'D' => [30, 17, 17, 17, 17, 17, 30],
        b'E' => [31, 16, 16, 30, 16, 16, 31],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'G' => [14, 17, 16, 23, 17, 17, 15],
        b'H' => [17, 17, 17, 31, 17, 17, 17],
        b'I' => [14, 4, 4, 4, 4, 4, 14],
        b'K' => [17, 18, 20, 24, 20, 18, 17],
        b'L' => [16, 16, 16, 16, 16, 16, 31],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'N' => [17, 25, 25, 21, 19, 19, 17],
        b'O' => [14, 17, 17, 17, 17, 17, 14],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'R' => [30, 17, 17, 30, 20, 18, 17],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'V' => [17, 17, 17, 17, 17, 10, 4],
        b'W' => [17, 17, 17, 21, 21, 27, 17],
        b'X' => [17, 17, 10, 4, 10, 17, 17],
        b'Y' => [17, 17, 10, 4, 4, 4, 4],
        _ => [0; 7],
    }
}
