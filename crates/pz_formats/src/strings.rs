//! The distinct GameWindow stream and ByteBuffer string paths.
//!
//! Inputs are Java UTF-16 code units, not Rust Unicode scalar strings. The
//! ByteBuffer encoder replaces unpaired surrogates with ASCII `?`; its decoder
//! uses Java UTF-8 malformed-subsequence grouping and U+FFFD replacement.

use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    BigEndian,
    LittleEndian,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub units: Vec<u16>,
    pub consumed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    Eof,
    Underflow,
    IllegalArgument,
    NegativeArraySize,
    OversizeStreamString,
}

impl CodecError {
    pub fn java_name(self) -> &'static str {
        match self {
            Self::Eof => "EOFException",
            Self::Underflow => "BufferUnderflowException",
            Self::IllegalArgument => "IllegalArgumentException",
            Self::NegativeArraySize => "NegativeArraySizeException",
            Self::OversizeStreamString => "RuntimeException",
        }
    }
}

pub fn encode_stream(units: Option<&[u16]>) -> Vec<u8> {
    let units = units.unwrap_or_default();
    let mut bytes = Vec::with_capacity(4 + units.len() * 2);
    bytes.extend_from_slice(&(units.len() as i32).to_be_bytes());
    for unit in units {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    bytes
}

pub fn decode_stream(bytes: &[u8]) -> Result<Decoded, CodecError> {
    let header: [u8; 4] = bytes
        .get(..4)
        .ok_or(CodecError::Eof)?
        .try_into()
        .expect("four bytes");
    let count = i32::from_be_bytes(header);
    if count == 0 {
        return Ok(Decoded {
            units: Vec::new(),
            consumed: 4,
        });
    }
    if count > 65_536 {
        return Err(CodecError::OversizeStreamString);
    }
    if count < 0 {
        return Err(CodecError::NegativeArraySize);
    }
    let consumed = 4 + count as usize * 2;
    let body = bytes.get(4..consumed).ok_or(CodecError::Eof)?;
    let units = body
        .chunks_exact(2)
        .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
        .collect();
    Ok(Decoded { units, consumed })
}

pub fn java_utf8_encode(units: &[u16]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        let scalar = if (0xd800..=0xdbff).contains(&unit) {
            if let Some(low) = units
                .get(index + 1)
                .filter(|&&low| (0xdc00..=0xdfff).contains(&low))
            {
                index += 1;
                0x10000 + ((u32::from(unit) - 0xd800) << 10) + (u32::from(*low) - 0xdc00)
            } else {
                bytes.push(b'?');
                index += 1;
                continue;
            }
        } else if (0xdc00..=0xdfff).contains(&unit) {
            bytes.push(b'?');
            index += 1;
            continue;
        } else {
            u32::from(unit)
        };
        let mut encoded = [0; 4];
        bytes.extend_from_slice(
            char::from_u32(scalar)
                .expect("validated scalar")
                .encode_utf8(&mut encoded)
                .as_bytes(),
        );
        index += 1;
    }
    bytes
}

/// Decode UTF-8 with Java's replacement grouping, which differs from Rust's
/// `from_utf8_lossy` for encoded surrogate code points (ED A0 80, for example).
pub fn java_utf8_decode(bytes: &[u8]) -> Vec<u16> {
    let mut units = Vec::new();
    let mut index = 0;
    let continuation = |value: u8| value & 0xc0 == 0x80;
    while index < bytes.len() {
        let first = bytes[index];
        if first < 0x80 {
            units.push(u16::from(first));
            index += 1;
            continue;
        }
        let width = match first {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        if width == 1 {
            units.push(0xfffd);
            index += 1;
            continue;
        }
        let mut malformed_size = 0;
        for offset in 1..width {
            let Some(&current) = bytes.get(index + offset) else {
                malformed_size = offset;
                break;
            };
            let valid_second = offset != 1
                || match first {
                    0xe0 => current >= 0xa0,
                    0xf0 => current >= 0x90,
                    0xf4 => current <= 0x8f,
                    _ => true,
                };
            if !continuation(current) || !valid_second {
                malformed_size = offset;
                break;
            }
        }
        if malformed_size != 0 {
            units.push(0xfffd);
            index += malformed_size;
            continue;
        }
        let mut scalar = u32::from(first & (0x7f >> width));
        for offset in 1..width {
            scalar = (scalar << 6) | u32::from(bytes[index + offset] & 0x3f);
        }
        if (0xd800..=0xdfff).contains(&scalar) {
            units.push(0xfffd);
        } else if scalar <= 0xffff {
            units.push(scalar as u16);
        } else {
            scalar -= 0x10000;
            units.push(0xd800 | (scalar >> 10) as u16);
            units.push(0xdc00 | (scalar & 0x3ff) as u16);
        }
        index += width;
    }
    units
}

pub fn encode_buffer(units: Option<&[u16]>, order: ByteOrder) -> Vec<u8> {
    let payload = java_utf8_encode(units.unwrap_or_default());
    let length = payload.len() as i16;
    let mut bytes = match order {
        ByteOrder::BigEndian => length.to_be_bytes(),
        ByteOrder::LittleEndian => length.to_le_bytes(),
    }
    .to_vec();
    bytes.extend(payload);
    bytes
}

pub fn decode_buffer(bytes: &[u8], order: ByteOrder) -> Result<Decoded, CodecError> {
    let header: [u8; 2] = bytes
        .get(..2)
        .ok_or(CodecError::Underflow)?
        .try_into()
        .expect("two bytes");
    let count = match order {
        ByteOrder::BigEndian => i16::from_be_bytes(header),
        ByteOrder::LittleEndian => i16::from_le_bytes(header),
    };
    if count <= 0 {
        return Ok(Decoded {
            units: Vec::new(),
            consumed: 2,
        });
    }
    let consumed = count as usize + 2;
    // The Java helper logs an error then attempts ByteBuffer.limit beyond its
    // capacity for this wrapped-array fixture: IllegalArgumentException.
    let payload = bytes.get(2..consumed).ok_or(CodecError::IllegalArgument)?;
    Ok(Decoded {
        units: java_utf8_decode(payload),
        consumed,
    })
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(input: &str) -> Result<Vec<u8>, String> {
    if !input.len().is_multiple_of(2) {
        return Err("hex must have even length".into());
    }
    input
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
            u8::from_str_radix(pair, 16).map_err(|e| e.to_string())
        })
        .collect()
}

pub fn evaluate(family: &str, input: &Value) -> Result<Value, String> {
    if !matches!(family, "string_stream" | "string_buffer") {
        return Err(format!("pz_formats does not implement family {family}"));
    }
    let order = match input.get("order").and_then(Value::as_str).unwrap_or("big") {
        "big" | "BE" => ByteOrder::BigEndian,
        "little" | "LE" => ByteOrder::LittleEndian,
        order => return Err(format!("unknown byte order {order}")),
    };
    let decode = |bytes: &[u8]| {
        if family == "string_stream" {
            decode_stream(bytes)
        } else {
            decode_buffer(bytes, order)
        }
    };
    if input.get("mode").and_then(Value::as_str) == Some("decode") {
        let bytes = unhex(input["hex"].as_str().ok_or("decode needs hex")?)?;
        return Ok(match decode(&bytes) {
            Ok(value) => json!({"decoded_units":value.units,"consumed":value.consumed}),
            Err(error) => json!({"exception":error.java_name()}),
        });
    }
    let units = if input["units"].is_null() {
        None
    } else {
        Some(
            input["units"]
                .as_array()
                .ok_or("expected units array or null")?
                .iter()
                .map(|unit| {
                    unit.as_u64()
                        .filter(|n| *n <= 65535)
                        .map(|n| n as u16)
                        .ok_or_else(|| "invalid UTF16 unit".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
    };
    let bytes = if family == "string_stream" {
        encode_stream(units.as_deref())
    } else {
        encode_buffer(units.as_deref(), order)
    };
    Ok(match decode(&bytes) {
        Ok(decoded) => json!({"hex":hex(&bytes),"decoded_units":decoded.units}),
        Err(error) => json!({"hex":hex(&bytes),"exception":error.java_name()}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overloads_do_not_share_a_string_encoding() {
        let units = [0x41, 0, 0xd83d, 0xde00, 0xd800];
        assert_eq!(
            hex(&encode_stream(Some(&units))),
            "0000000500410000d83dde00d800"
        );
        assert_eq!(
            hex(&encode_buffer(Some(&units), ByteOrder::BigEndian)),
            "00074100f09f98803f"
        );
        assert_eq!(
            decode_stream(&encode_stream(Some(&units))).unwrap().units,
            units
        );
        assert_eq!(
            decode_buffer(
                &encode_buffer(Some(&units), ByteOrder::BigEndian),
                ByteOrder::BigEndian
            )
            .unwrap()
            .units,
            [0x41, 0, 0xd83d, 0xde00, 0x3f]
        );
    }

    #[test]
    fn decoder_replacement_consumes_java_malformed_subsequences() {
        assert_eq!(java_utf8_decode(&[0xed, 0xa0, 0x80]), [0xfffd]);
        assert_eq!(java_utf8_decode(&[0xe0, 0x80, 0x80]), [0xfffd; 3]);
        assert_eq!(java_utf8_decode(&[0xf0, 0x90, 0x80]), [0xfffd]);
        assert_eq!(java_utf8_decode(&[0xe1, 0x80, 0x41]), [0xfffd, 0x41]);
    }

    #[test]
    fn signed_short_and_stream_limits_are_observable() {
        let buffer = encode_buffer(Some(&vec![b'x' as u16; 32768]), ByteOrder::BigEndian);
        let decoded = decode_buffer(&buffer, ByteOrder::BigEndian).unwrap();
        assert_eq!(decoded.consumed, 2);
        assert!(decoded.units.is_empty());
        assert_eq!(
            decode_stream(&[0, 1, 0, 1]),
            Err(CodecError::OversizeStreamString)
        );
        assert_eq!(
            decode_stream(&[255, 255, 255, 255]),
            Err(CodecError::NegativeArraySize)
        );
        assert_eq!(
            decode_buffer(&[0, 2, 65], ByteOrder::BigEndian),
            Err(CodecError::IllegalArgument)
        );
    }
}
