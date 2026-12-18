//! Decode the first BC7 level of a packed, row-major image. Shared by
//! the art baker and fitted portrait materials. All colours are returned
//! in the input transfer function, with no conversion between linear and sRGB.
//!
//! Block layout, interpolation weights and anchor indices follow the
//! [BPTC tables](https://registry.khronos.org/OpenGL/extensions/ARB/ARB_texture_compression_bptc.txt).

#![forbid(unsafe_code)]

struct BitReader(u128);

impl BitReader {
    fn read_bits(&mut self, count: usize) -> u32 {
        // All fields read here fit in one byte. Read little-endian fields
        // directly so the material cache never has to loop over bits.
        debug_assert!(count <= 8);
        let value = (self.0 as u32) & ((1 << count) - 1);
        self.0 >>= count;
        value
    }
}

const BC7_PARTITIONS_2: [[u8; 16]; 64] = [
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1],
    [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1],
    [0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1],
    [0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 1],
    [0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0],
    [0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0],
    [0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0],
    [0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0, 1],
    [0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0],
    [0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0],
    [0, 0, 1, 1, 0, 1, 1, 0, 0, 1, 1, 0, 1, 1, 0, 0],
    [0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 1, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 1, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1],
    [0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0],
    [0, 0, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0],
    [0, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 0],
    [0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1],
    [0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1],
    [0, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 0],
    [0, 0, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0, 0],
    [0, 0, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 0, 0],
    [0, 1, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 1, 0],
    [0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1],
    [0, 1, 1, 0, 0, 1, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1],
    [0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0],
    [0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0],
    [0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 1],
    [0, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 0],
    [0, 1, 1, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 1],
    [0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1],
    [0, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1],
    [0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0],
    [0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1],
];

const BC7_PARTITIONS_3: [[u8; 16]; 64] = [
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 1, 2, 2, 2, 2],
    [0, 0, 0, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 2, 0, 0, 1, 2, 2, 1, 1, 2, 2, 1, 1],
    [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2],
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 2, 2],
    [0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2],
    [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2],
    [0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2],
    [0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2],
    [0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2],
    [0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0, 2, 2, 2, 0],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2],
    [0, 1, 1, 1, 0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0],
    [0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2],
    [0, 0, 2, 2, 0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1],
    [0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2, 0, 2, 2, 2],
    [0, 0, 0, 1, 0, 0, 0, 1, 2, 2, 2, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2],
    [0, 0, 0, 0, 1, 1, 0, 0, 2, 2, 1, 0, 2, 2, 1, 0],
    [0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1, 0, 0, 0, 0],
    [0, 0, 1, 2, 0, 0, 1, 2, 1, 1, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1, 0, 1, 1, 0],
    [0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1],
    [0, 0, 2, 2, 1, 1, 0, 2, 1, 1, 0, 2, 0, 0, 2, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 2, 0, 0, 2, 2, 2, 2, 2],
    [0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1],
    [0, 0, 0, 0, 2, 0, 0, 0, 2, 2, 1, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 2, 2, 2],
    [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 2, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 2, 0, 0, 2, 2, 0, 2, 2, 2],
    [0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0],
    [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0],
    [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0],
    [0, 1, 2, 0, 2, 0, 1, 2, 1, 2, 0, 1, 0, 1, 2, 0],
    [0, 0, 1, 1, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0, 1, 1],
    [0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0, 1, 1],
    [0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1],
    [0, 0, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2, 1, 1, 2, 2],
    [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 1, 1],
    [0, 2, 2, 0, 1, 2, 2, 1, 0, 2, 2, 0, 1, 2, 2, 1],
    [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 0, 1, 0, 1],
    [0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1],
    [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2],
    [0, 2, 2, 2, 0, 1, 1, 1, 0, 2, 2, 2, 0, 1, 1, 1],
    [0, 0, 0, 2, 1, 1, 1, 2, 0, 0, 0, 2, 1, 1, 1, 2],
    [0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2],
    [0, 2, 2, 2, 0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2],
    [0, 0, 0, 2, 1, 1, 1, 2, 1, 1, 1, 2, 0, 0, 0, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2],
    [0, 0, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2],
    [0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1],
    [0, 2, 2, 2, 1, 2, 2, 2, 0, 2, 2, 2, 1, 2, 2, 2],
    [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 1, 2, 0, 1, 1, 2, 2, 0, 1, 2, 2, 2, 0],
];

const BC7_ANCHOR_2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];

const BC7_ANCHOR_3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5,
    10, 8, 13, 15, 12, 3, 3,
];

const BC7_ANCHOR_3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

const WEIGHTS2: [u16; 4] = [0, 21, 43, 64];
const WEIGHTS3: [u16; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHTS4: [u16; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn unquantize_bc7(val: u32, bits: usize) -> u8 {
    let shifted = val << (8 - bits);
    (shifted | (shifted >> bits)) as u8
}

fn interp_bc7(e0: u8, e1: u8, weight: u16) -> u8 {
    (((64 - weight) * e0 as u16 + weight * e1 as u16 + 32) >> 6) as u8
}

fn decode_bc7_block(block: &[u8; 16]) -> [[u8; 4]; 16] {
    let mut br = BitReader(u128::from_le_bytes(*block));
    let mut mode = 0usize;
    while mode < 8 && br.read_bits(1) == 0 {
        mode += 1;
    }
    if mode >= 8 {
        return [[0; 4]; 16];
    }

    // (ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2)
    let (ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2): (
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ) = match mode {
        0 => (3, 4, 0, 0, 4, 0, 1, 0, 3, 0),
        1 => (2, 6, 0, 0, 6, 0, 0, 1, 3, 0),
        2 => (3, 6, 0, 0, 5, 0, 0, 0, 2, 0),
        3 => (2, 6, 0, 0, 7, 0, 1, 0, 2, 0),
        4 => (1, 0, 2, 1, 5, 6, 0, 0, 2, 3),
        5 => (1, 0, 2, 0, 7, 8, 0, 0, 2, 2),
        6 => (1, 0, 0, 0, 7, 7, 1, 0, 4, 0),
        _ => (2, 6, 0, 0, 5, 5, 1, 0, 2, 0),
    };

    let part = if pb > 0 { br.read_bits(pb) as usize } else { 0 };
    let rotation = if rb > 0 { br.read_bits(rb) as usize } else { 0 };
    let idx_mode = if isb > 0 {
        br.read_bits(isb) as usize
    } else {
        0
    };

    let num_ep = ns * 2;
    let mut ep = [[0u32; 4]; 6];
    for c in 0..3 {
        for slot in ep.iter_mut().take(num_ep) {
            slot[c] = br.read_bits(cb);
        }
    }
    if ab > 0 {
        for slot in ep.iter_mut().take(num_ep) {
            slot[3] = br.read_bits(ab);
        }
    }
    let mut pbits = [0u32; 6];
    if epb > 0 {
        for slot in pbits.iter_mut().take(num_ep) {
            *slot = br.read_bits(1);
        }
    } else if spb > 0 {
        let p0 = br.read_bits(1);
        let p1 = br.read_bits(1);
        pbits[0] = p0;
        pbits[1] = p0;
        pbits[2] = p1;
        pbits[3] = p1;
    }

    let c_total = cb + epb + spb;
    let a_total = if ab > 0 { ab + epb + spb } else { 0 };
    let mut ep_u8 = [[255u8; 4]; 6];
    for e in 0..num_ep {
        for c in 0..3 {
            let v = if epb + spb > 0 {
                (ep[e][c] << 1) | pbits[e]
            } else {
                ep[e][c]
            };
            ep_u8[e][c] = unquantize_bc7(v, c_total);
        }
        if ab > 0 {
            let v = if epb + spb > 0 {
                (ep[e][3] << 1) | pbits[e]
            } else {
                ep[e][3]
            };
            ep_u8[e][3] = unquantize_bc7(v, a_total);
        }
    }

    let mut subset_of = [0usize; 16];
    let mut is_anchor = [false; 16];
    is_anchor[0] = true;
    if ns == 2 {
        for i in 0..16 {
            subset_of[i] = BC7_PARTITIONS_2[part][i] as usize;
        }
        is_anchor[BC7_ANCHOR_2[part] as usize] = true;
    } else if ns == 3 {
        for i in 0..16 {
            subset_of[i] = BC7_PARTITIONS_3[part][i] as usize;
        }
        is_anchor[BC7_ANCHOR_3A[part] as usize] = true;
        is_anchor[BC7_ANCHOR_3B[part] as usize] = true;
    }

    let mut color_idx = [0usize; 16];
    for i in 0..16 {
        let bits = if is_anchor[i] { ib - 1 } else { ib };
        color_idx[i] = br.read_bits(bits) as usize;
    }
    let mut alpha_idx = [0usize; 16];
    if ib2 > 0 {
        for (i, slot) in alpha_idx.iter_mut().enumerate() {
            let bits = if i == 0 { ib2 - 1 } else { ib2 };
            *slot = br.read_bits(bits) as usize;
        }
    }

    let w_for = |bits: usize, idx: usize| -> u16 {
        match bits {
            2 => WEIGHTS2[idx & 3],
            3 => WEIGHTS3[idx & 7],
            _ => WEIGHTS4[idx & 15],
        }
    };

    let mut out = [[0u8; 4]; 16];
    for i in 0..16 {
        let s = subset_of[i];
        let e0 = &ep_u8[s * 2];
        let e1 = &ep_u8[s * 2 + 1];
        let (cw, aw) = if ib2 > 0 {
            if idx_mode == 1 {
                (w_for(ib2, alpha_idx[i]), w_for(ib, color_idx[i]))
            } else {
                (w_for(ib, color_idx[i]), w_for(ib2, alpha_idx[i]))
            }
        } else {
            let w = w_for(ib, color_idx[i]);
            (w, w)
        };
        let mut px = [
            interp_bc7(e0[0], e1[0], cw),
            interp_bc7(e0[1], e1[1], cw),
            interp_bc7(e0[2], e1[2], cw),
            if ab > 0 {
                interp_bc7(e0[3], e1[3], aw)
            } else {
                255
            },
        ];
        match rotation {
            1 => px.swap(0, 3),
            2 => px.swap(1, 3),
            3 => px.swap(2, 3),
            _ => {}
        }
        out[i] = px;
    }
    out
}

/// Decode one level to RGBA8, ignoring smaller levels after its last block.
/// Partial blocks on the right or bottom contribute only in-range texels.
pub fn decode_bc7_image(blocks: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("BC7 requires nonzero dimensions".into());
    }
    let (w, h) = (width as usize, height as usize);
    let columns = w.div_ceil(4);
    let encoded = columns
        .checked_mul(h.div_ceil(4))
        .and_then(|v| v.checked_mul(16));
    let Some(level) = encoded.and_then(|n| blocks.get(..n)) else {
        return Err(format!(
            "BC7 level is truncated or oversized ({w}x{h}, {} bytes)",
            blocks.len()
        ));
    };
    let size = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or("BC7 size overflow")?;
    let mut out = Vec::new();
    out.try_reserve_exact(size)
        .map_err(|_| "BC7 output too large")?;
    out.resize(size, 0);
    for (y, row) in level.chunks_exact(columns * 16).enumerate() {
        for (x, block) in row.as_chunks::<16>().0.iter().enumerate() {
            let pixels = decode_bc7_block(block);
            let span = (w - 4 * x).min(4);
            for dy in 0..(h - 4 * y).min(4) {
                let dst = ((4 * y + dy) * w + x * 4) * 4;
                let slice = &pixels[dy * 4..dy * 4 + span];
                out[dst..dst + span * 4].copy_from_slice(slice.as_flattened());
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_subset_owns_one_short_index() {
        for i in 0..64 {
            let (two, three) = (BC7_PARTITIONS_2[i], BC7_PARTITIONS_3[i]);
            assert_eq!(two[0], 0);
            assert_eq!(two[BC7_ANCHOR_2[i] as usize], 1);
            assert_eq!(three[0], 0);
            assert_eq!(three[BC7_ANCHOR_3A[i] as usize], 1, "partition {i}");
            assert_eq!(three[BC7_ANCHOR_3B[i] as usize], 2, "partition {i}");
        }
    }

    #[test]
    fn constant_endpoints_all_modes_and_reserved_block() {
        for mode in 0..8 {
            let mut block = [255; 16];
            block[0] <<= mode;
            assert_eq!(decode_bc7_block(&block), [[255; 4]; 16]);
            let mut block = [0; 16];
            block[0] = 1 << mode;
            let alpha = if mode < 4 { 255 } else { 0 };
            assert_eq!(decode_bc7_block(&block), [[0, 0, 0, alpha]; 16]);
        }
        assert_eq!(decode_bc7_block(&[0; 16]), [[0; 4]; 16]);
    }

    #[test]
    fn three_subset_partition_33_keeps_the_short_index_at_the_last_texel() {
        // Mode 2, red endpoints 0 and 31 in each subset. The last
        // three control values are 2, 3 and 1. Texel 13 needs both bits.
        let bits = 4u128
            | (33 << 3)
            | (31 << 14)
            | (31 << 24)
            | (31 << 34)
            | (2 << 123)
            | (3 << 125)
            | (1 << 127);
        let pixels = decode_bc7_block(&bits.to_le_bytes());
        assert_eq!(
            pixels[13..],
            [[171, 0, 0, 255], [255, 0, 0, 255], [84, 0, 0, 255]]
        );
    }

    #[test]
    fn mode_six_gradient_uses_shared_p_bits_and_the_short_first_index() {
        // Endpoint zero is black, endpoint one is white. The first index
        // takes three bits, the remaining indices four.
        let mut bits = 1u128 << 6;
        for c in 0..4 {
            bits |= 127 << (14 + c * 14);
        }
        bits |= 1 << 64;
        for i in 1..16 {
            bits |= (i as u128) << (64 + 4 * i);
        }
        let decoded = decode_bc7_block(&bits.to_le_bytes());
        assert_eq!(decoded[0], [0; 4]);
        assert_eq!(decoded[1], [16; 4]);
        assert_eq!(decoded[8], [135; 4]);
        assert_eq!(decoded[15], [255; 4]);
    }

    #[test]
    fn partial_blocks_and_mip_tail_are_bounded() {
        let mut blocks = [0; 48];
        blocks[..16].fill(255);
        blocks[16] = 1;
        blocks[32..].fill(255);
        let rgba = decode_bc7_image(&blocks, 5, 3).unwrap();
        assert_eq!(rgba.len(), 60);
        for row in rgba.chunks_exact(20) {
            assert_eq!(row[..16], [255; 16]);
            assert_eq!(row[16..], [0, 0, 0, 255]);
        }
        assert!(decode_bc7_image(&blocks[..31], 5, 3).is_err());
        assert!(decode_bc7_image(&blocks, u32::MAX, u32::MAX).is_err());
        assert!(decode_bc7_image(&blocks, 0, 4).is_err());
    }
}
