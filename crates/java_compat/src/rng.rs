//! java.util.Random's 48-bit stream and the observed PZ RandAbstract wrappers.
//!
//! This is not the secure-seeded cellular-automaton or ThreadLocalRandom family.

use crate::numeric::{bits32, bits64, parse_f32, parse_i64};
use serde_json::{Value, json};

const MULTIPLIER: u64 = 0x5deece66d;
const ADDEND: u64 = 11;
const MASK: u64 = (1 << 48) - 1;

#[derive(Debug, Clone)]
pub struct JavaRandom {
    state: u64,
}

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        Self {
            state: (seed as u64 ^ MULTIPLIER) & MASK,
        }
    }
    pub fn from_state(state: u64) -> Self {
        Self {
            state: state & MASK,
        }
    }
    pub fn state(&self) -> u64 {
        self.state
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.state = (seed as u64 ^ MULTIPLIER) & MASK;
    }

    pub fn next_bits(&mut self, bits: u32) -> u32 {
        assert!((1..=32).contains(&bits));
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.state >> (48 - bits)) as u32
    }

    pub fn next_int(&mut self) -> i32 {
        self.next_bits(32) as i32
    }

    pub fn next_int_bound(&mut self, bound: i32) -> Result<i32, &'static str> {
        if bound <= 0 {
            return Err("IllegalArgumentException");
        }
        if bound & bound.wrapping_neg() == bound {
            return Ok(((i64::from(bound) * i64::from(self.next_bits(31))) >> 31) as i32);
        }
        loop {
            let bits = self.next_bits(31) as i32;
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return Ok(value);
            }
        }
    }

    pub fn next_long(&mut self) -> i64 {
        let high = i64::from(self.next_int());
        let low = i64::from(self.next_int());
        (high << 32).wrapping_add(low)
    }

    pub fn next_boolean(&mut self) -> bool {
        self.next_bits(1) != 0
    }
    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 / 16_777_216.0_f32
    }
    pub fn next_double(&mut self) -> f64 {
        let high = u64::from(self.next_bits(26));
        let low = u64::from(self.next_bits(27));
        ((high << 27) + low) as f64 / 9_007_199_254_740_992.0_f64
    }

    pub fn next_bytes(&mut self, count: usize) -> Vec<u8> {
        let mut output = vec![0; count];
        for chunk in output.chunks_mut(4) {
            let mut value = self.next_int();
            for byte in chunk {
                *byte = value as u8;
                value >>= 8;
            }
        }
        output
    }
}

#[derive(Debug, Clone)]
pub struct PzRandom {
    pub random: JavaRandom,
    pub id: i32,
}

impl PzRandom {
    pub fn new(seed: i64) -> Self {
        Self {
            random: JavaRandom::new(seed),
            id: 0,
        }
    }
    fn bump(&mut self) {
        self.id = self.id.wrapping_add(1);
        if self.id >= 10_000 {
            self.id = 0;
        }
    }

    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        self.bump();
        self.random.next_int_bound(bound).expect("positive bound")
    }

    pub fn next_long(&mut self, bound: i64) -> i64 {
        i64::from(self.next_int(bound as i32))
    }

    pub fn range_int(&mut self, mut min: i32, mut max: i32) -> Result<i32, &'static str> {
        if min == max {
            return Ok(min);
        }
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        self.bump();
        self.random
            .next_int_bound(max.wrapping_sub(min))
            .map(|v| v.wrapping_add(min))
    }

    pub fn range_long(&mut self, mut min: i64, mut max: i64) -> Result<i64, &'static str> {
        if min == max {
            return Ok(min);
        }
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        self.bump();
        self.random
            .next_int_bound(max.wrapping_sub(min) as i32)
            .map(|v| i64::from(v).wrapping_add(min))
    }

    pub fn range_float(&mut self, mut min: f32, mut max: f32) -> f32 {
        if min == max {
            return min;
        }
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        self.bump();
        let draw = self.random.next_float();
        let span = max - min;
        let product = draw * span;
        min + product
    }
}

pub fn evaluate(input: &Value) -> Result<Value, String> {
    let mut generator = PzRandom::new(parse_i64(&input["seed"])?);
    if let Some(value) = input.get("state") {
        let state = value
            .as_str()
            .ok_or("state must be decimal string")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?;
        generator.random = JavaRandom::from_state(state);
    }
    if let Some(value) = input.get("pzId").or_else(|| input.get("pz_id")) {
        generator.id = parse_i64(value)? as i32;
    }
    let mut results = Vec::new();
    let mut uses_pz = false;
    for operation in input["ops"].as_array().ok_or("expected ops array")? {
        let op = operation["op"].as_str().ok_or("missing random op")?;
        let bound = || parse_i64(&operation["bound"]);
        let range_min = || parse_i64(&operation["min"]);
        let range_max = || parse_i64(&operation["max"]);
        let value: Result<Value, &str> = match op {
            "nextInt" => {
                if operation.get("bound").is_some() {
                    generator
                        .random
                        .next_int_bound(bound()? as i32)
                        .map(|v| json!(v.to_string()))
                } else {
                    Ok(json!(generator.random.next_int().to_string()))
                }
            }
            "nextLong" => Ok(json!(generator.random.next_long().to_string())),
            "nextFloat" => Ok(json!(bits32(generator.random.next_float()))),
            "nextDouble" => Ok(json!(bits64(generator.random.next_double()))),
            "nextBoolean" => Ok(json!(generator.random.next_boolean())),
            "nextBytes" => {
                let count = operation["count"]
                    .as_u64()
                    .ok_or("nextBytes requires count")? as usize;
                if count > 1_000_000 {
                    return Err("nextBytes count exceeds harness safety limit".into());
                }
                Ok(json!(
                    generator
                        .random
                        .next_bytes(count)
                        .iter()
                        .map(|v| format!("{v:02x}"))
                        .collect::<String>()
                ))
            }
            "pzNextInt" => {
                uses_pz = true;
                Ok(json!(generator.next_int(bound()? as i32).to_string()))
            }
            "pzNextLong" => {
                uses_pz = true;
                Ok(json!(generator.next_long(bound()?).to_string()))
            }
            "pzRangeInt" => {
                uses_pz = true;
                generator
                    .range_int(range_min()? as i32, range_max()? as i32)
                    .map(|v| json!(v.to_string()))
            }
            "pzRangeLong" => {
                uses_pz = true;
                generator
                    .range_long(range_min()?, range_max()?)
                    .map(|v| json!(v.to_string()))
            }
            "pzRangeFloat" => {
                uses_pz = true;
                Ok(json!(bits32(generator.range_float(
                    parse_f32(&operation["min"])?,
                    parse_f32(&operation["max"])?
                ))))
            }
            _ => return Err(format!("unknown random op {op}")),
        };
        results.push(match value {
            Ok(value) => json!({"op":op,"value":value}),
            Err(exception) => json!({"op":op,"exception":exception}),
        });
    }
    let mut output = json!({"results":results,"state":generator.random.state().to_string()});
    if uses_pz || input.get("pzId").is_some() || input.get("pz_id").is_some() {
        output["pzId"] = json!(generator.id);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_random_known_seed_zero() {
        let mut rng = JavaRandom::new(0);
        assert_eq!(rng.next_int(), -1_155_484_576);
        assert_eq!(JavaRandom::new(0).next_long(), -4_962_768_465_676_381_896);
        assert_eq!(JavaRandom::new(0).next_int_bound(100), Ok(60));
    }

    #[test]
    fn pz_no_draw_and_failure_id_semantics() {
        let mut rng = PzRandom::new(17);
        let initial = rng.random.state();
        assert_eq!(rng.next_int(0), 0);
        assert_eq!(rng.range_int(2, 2), Ok(2));
        assert_eq!(rng.id, 0);
        assert_eq!(rng.random.state(), initial);
        assert_eq!(
            rng.range_int(i32::MIN, i32::MAX),
            Err("IllegalArgumentException")
        );
        assert_eq!(rng.id, 1);
        assert_eq!(rng.random.state(), initial);
        rng.id = 9999;
        rng.next_int(1);
        assert_eq!(rng.id, 0);
    }

    #[test]
    fn long_bound_really_truncates_to_signed_int() {
        let mut rng = PzRandom::new(2);
        let initial = rng.random.state();
        assert_eq!(rng.next_long(1_i64 << 32), 0);
        assert_eq!(rng.next_long(i64::from(i32::MAX) + 1), 0);
        assert_eq!(rng.random.state(), initial);
    }
}
