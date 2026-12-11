//! Java's arithmetic boundaries, including behavior which differs from Rust operators.

use serde_json::{Value, json};

pub fn idiv(a: i32, b: i32) -> Result<i32, &'static str> {
    if b == 0 {
        Err("ArithmeticException")
    } else {
        Ok(a.wrapping_div(b))
    }
}

pub fn irem(a: i32, b: i32) -> Result<i32, &'static str> {
    if b == 0 {
        Err("ArithmeticException")
    } else {
        Ok(a.wrapping_rem(b))
    }
}

pub fn ldiv(a: i64, b: i64) -> Result<i64, &'static str> {
    if b == 0 {
        Err("ArithmeticException")
    } else {
        Ok(a.wrapping_div(b))
    }
}

pub fn lrem(a: i64, b: i64) -> Result<i64, &'static str> {
    if b == 0 {
        Err("ArithmeticException")
    } else {
        Ok(a.wrapping_rem(b))
    }
}

pub fn fmin(a: f32, b: f32) -> f32 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && b.is_sign_negative() {
        return b;
    }
    if a <= b { a } else { b }
}

pub fn fmax(a: f32, b: f32) -> f32 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && a.is_sign_negative() {
        return b;
    }
    if a >= b { a } else { b }
}

pub fn dmin(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && b.is_sign_negative() {
        return b;
    }
    if a <= b { a } else { b }
}

pub fn dmax(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && a.is_sign_negative() {
        return b;
    }
    if a >= b { a } else { b }
}

// Rust's saturating float-to-integer casts have Java's truncation, infinity,
// out-of-range and NaN behavior. Do not replace these with unchecked casts.
pub fn f2i(a: f32) -> i32 {
    a as i32
}
pub fn f2l(a: f32) -> i64 {
    a as i64
}
pub fn d2i(a: f64) -> i32 {
    a as i32
}
pub fn d2l(a: f64) -> i64 {
    a as i64
}

pub fn string_hash(units: &[u16]) -> i32 {
    units.iter().fold(0_i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(i32::from(*unit))
    })
}

pub fn parse_i64(value: &Value) -> Result<i64, String> {
    value.as_i64().map(Ok).unwrap_or_else(|| {
        value
            .as_str()
            .ok_or_else(|| "expected decimal integer string".into())
            .and_then(|v| v.parse().map_err(|e| format!("integer: {e}")))
    })
}

pub fn parse_f32(value: &Value) -> Result<f32, String> {
    let value = value.as_str().ok_or("expected f32 raw hex")?;
    u32::from_str_radix(value.strip_prefix("0x").unwrap_or(value), 16)
        .map(f32::from_bits)
        .map_err(|e| format!("f32 bits: {e}"))
}

pub fn parse_f64(value: &Value) -> Result<f64, String> {
    let value = value.as_str().ok_or("expected f64 raw hex")?;
    u64::from_str_radix(value.strip_prefix("0x").unwrap_or(value), 16)
        .map(f64::from_bits)
        .map_err(|e| format!("f64 bits: {e}"))
}

pub fn bits32(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}
pub fn bits64(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

pub fn evaluate(input: &Value) -> Result<Value, String> {
    let op = input["op"].as_str().ok_or("missing numeric op")?;
    let a = || parse_i64(&input["a"]);
    let b = || parse_i64(&input["b"]);
    let int_result = |r: Result<i32, &str>| match r {
        Ok(v) => json!({"bits": format!("{:08x}", v as u32)}),
        Err(e) => json!({"exception": e}),
    };
    let long_result = |r: Result<i64, &str>| match r {
        Ok(v) => json!({"bits": format!("{:016x}", v as u64)}),
        Err(e) => json!({"exception": e}),
    };
    Ok(match op {
        "iadd" => int_result(Ok((a()? as i32).wrapping_add(b()? as i32))),
        "isub" => int_result(Ok((a()? as i32).wrapping_sub(b()? as i32))),
        "imul" => int_result(Ok((a()? as i32).wrapping_mul(b()? as i32))),
        "idiv" => int_result(idiv(a()? as i32, b()? as i32)),
        "irem" => int_result(irem(a()? as i32, b()? as i32)),
        "ishl" => int_result(Ok((a()? as i32).wrapping_shl((b()? as u32) & 31))),
        "ishr" => int_result(Ok((a()? as i32).wrapping_shr((b()? as u32) & 31))),
        "iushr" => int_result(Ok(((a()? as u32) >> ((b()? as u32) & 31)) as i32)),
        "ladd" => long_result(Ok(a()?.wrapping_add(b()?))),
        "lsub" => long_result(Ok(a()?.wrapping_sub(b()?))),
        "lmul" => long_result(Ok(a()?.wrapping_mul(b()?))),
        "ldiv" => long_result(ldiv(a()?, b()?)),
        "lrem" => long_result(lrem(a()?, b()?)),
        "lshl" => long_result(Ok(a()?.wrapping_shl((b()? as u32) & 63))),
        "lshr" => long_result(Ok(a()?.wrapping_shr((b()? as u32) & 63))),
        "lushr" => long_result(Ok(((a()? as u64) >> ((b()? as u32) & 63)) as i64)),
        "fmin" => json!({"bits": bits32(fmin(parse_f32(&input["a"])?, parse_f32(&input["b"])?))}),
        "fmax" => json!({"bits": bits32(fmax(parse_f32(&input["a"])?, parse_f32(&input["b"])?))}),
        "dmin" => json!({"bits": bits64(dmin(parse_f64(&input["a"])?, parse_f64(&input["b"])?))}),
        "dmax" => json!({"bits": bits64(dmax(parse_f64(&input["a"])?, parse_f64(&input["b"])?))}),
        "f2i" => int_result(Ok(f2i(parse_f32(&input["a"])?))),
        "f2l" => long_result(Ok(f2l(parse_f32(&input["a"])?))),
        "d2i" => int_result(Ok(d2i(parse_f64(&input["a"])?))),
        "d2l" => long_result(Ok(d2l(parse_f64(&input["a"])?))),
        "string_hash" => {
            let units = input["units"]
                .as_array()
                .ok_or("expected units array")?
                .iter()
                .map(|v| {
                    v.as_u64()
                        .filter(|n| *n <= 65535)
                        .map(|n| n as u16)
                        .ok_or_else(|| "invalid UTF16 unit".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            int_result(Ok(string_hash(&units)))
        }
        _ => return Err(format!("unknown numeric op {op}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_overflow_and_shift_boundaries() {
        assert_eq!(idiv(i32::MIN, -1), Ok(i32::MIN));
        assert_eq!(irem(i32::MIN, -1), Ok(0));
        assert_eq!(ldiv(i64::MIN, -1), Ok(i64::MIN));
        assert_eq!(ldiv(1, 0), Err("ArithmeticException"));
        assert_eq!(
            evaluate(&json!({"op":"iushr","a":"-1","b":"32"})).unwrap(),
            json!({"bits":"ffffffff"})
        );
    }

    #[test]
    fn float_bits_are_not_rust_minimum_number_semantics() {
        assert_eq!(fmin(0.0, -0.0).to_bits(), 0x80000000);
        assert_eq!(fmax(-0.0, 0.0).to_bits(), 0);
        assert_eq!(fmin(f32::from_bits(0x7fc01234), 1.0).to_bits(), 0x7fc01234);
        assert_eq!(fmax(1.0, f32::from_bits(0x7fc05678)).to_bits(), 0x7fc05678);
        assert_eq!(f2i(f32::NAN), 0);
        assert_eq!(d2l(f64::INFINITY), i64::MAX);
    }

    #[test]
    fn hash_uses_utf16_units_even_for_unpaired_surrogates() {
        assert_eq!(string_hash(&[65, 0xd800, 66]), 1_776_707);
    }
}
