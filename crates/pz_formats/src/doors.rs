//! Compact door updates and the door-specific suffix following the base object in a world save.
use crate::strings::{ByteOrder, CodecError, hex};
use serde::Deserialize;
use serde_json::{Value, json};

fn integer(value: i32, order: ByteOrder) -> [u8; 4] {
    match order {
        ByteOrder::BigEndian => value.to_be_bytes(),
        ByteOrder::LittleEndian => value.to_le_bytes(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct DoorState {
    pub open: bool,
    pub locked: bool,
    pub keyed: bool,
    pub key_id: i32,
}

impl DoorState {
    pub fn read(bytes: &[u8], order: ByteOrder) -> Result<(Self, &[u8]), CodecError> {
        let (record, rest) = bytes.split_at_checked(7).ok_or(CodecError::Underflow)?;
        let id = [record[3], record[4], record[5], record[6]];
        let key_id = match order {
            ByteOrder::BigEndian => i32::from_be_bytes(id),
            ByteOrder::LittleEndian => i32::from_le_bytes(id),
        };
        Ok((
            Self {
                open: record[0] != 0,
                locked: record[1] != 0,
                keyed: record[2] != 0,
                key_id,
            },
            rest,
        ))
    }

    pub fn encode(&self, order: ByteOrder) -> [u8; 7] {
        let mut out = [0; 7];
        out[..3].copy_from_slice(&[self.open.into(), self.locked.into(), self.keyed.into()]);
        out[3..].copy_from_slice(&integer(self.key_id, order));
        out
    }
}

#[derive(Deserialize)]
pub struct WorldDoorFields {
    pub open: bool,
    pub locked: bool,
    pub north: bool,
    pub health: i32,
    pub max_health: i32,
    pub closed_sprite: i32,
    pub open_sprite: i32,
    pub key_id: i32,
    pub keyed: bool,
    pub curtain: bool,
    pub inside: bool,
    pub pulled: bool,
}

impl WorldDoorFields {
    /// The inherited base object has already been written to the output.
    pub fn encode_tail(&self, order: ByteOrder) -> [u8; 25] {
        let mut out = [0; 25];
        out[..3].copy_from_slice(&[self.open.into(), self.locked.into(), self.north.into()]);
        let fields = [
            self.health,
            self.max_health,
            self.closed_sprite,
            self.open_sprite,
            self.key_id,
        ];
        for (field, dst) in fields.into_iter().zip(out[3..23].chunks_exact_mut(4)) {
            dst.copy_from_slice(&integer(field, order));
        }
        out[23] = self.keyed.into();
        if self.curtain {
            out[24] = 1 | (u8::from(self.pulled) << 1) | (u8::from(self.inside) << 2);
        }
        out
    }
}

/// Base fields of a serializable ordinary door in build 42.22.2 when outline
/// and an optional key ID are the only nondefault header flags.
#[derive(Deserialize)]
pub struct PlainDoorBase {
    pub current_sprite: i32,
    pub outline_on_mouseover: bool,
    pub key_id: i32,
}

impl PlainDoorBase {
    pub fn encode(&self, order: ByteOrder) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(13);
        bytes.extend([1, 17]); // serializable, then the ordinary door factory ID
        bytes.extend(integer(self.current_sprite, order));
        let has_key = self.key_id != -1;
        let flags = (u8::from(self.outline_on_mouseover) << 5) | (u8::from(has_key) << 6);
        bytes.push(flags);
        if has_key {
            let key_field = 16_u16;
            bytes.extend(match order {
                ByteOrder::BigEndian => key_field.to_be_bytes(),
                ByteOrder::LittleEndian => key_field.to_le_bytes(),
            });
            bytes.extend(integer(self.key_id, order));
        }
        bytes
    }
}

pub(crate) fn evaluate(family: &str, input: &Value) -> Result<Value, String> {
    let order = if input["little"]
        .as_bool()
        .ok_or("expected byte order flag")?
    {
        ByteOrder::LittleEndian
    } else {
        ByteOrder::BigEndian
    };
    if family == "plain_door_prefix" {
        let record: PlainDoorBase =
            serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        return Ok(json!({"base_hex": hex(&record.encode(order))}));
    }
    if family == "door_object_tail" {
        let record: WorldDoorFields =
            serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        return Ok(json!({"tail_hex": hex(&record.encode_tail(order))}));
    }
    #[derive(Deserialize)]
    struct RawState {
        open_byte: u8,
        lock_byte: u8,
        keyed_byte: u8,
        key_id: i32,
    }
    let v: RawState = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let mut storage = vec![v.open_byte, v.lock_byte, v.keyed_byte];
    storage.extend(integer(v.key_id, order));
    let (state, remainder) = DoorState::read(&storage, order).map_err(|e| e.java_name())?;
    let output = state.encode(order);
    Ok(json!({"state_hex":hex(&output),"read":storage.len()-remainder.len(),"wrote":output.len()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_records_normalize_flags_and_leave_the_following_object_untouched() {
        let bytes = [255, 0, 128, 0xfe, 0xff, 0xff, 0xff, 19];
        for n in 0..7 {
            assert_eq!(
                DoorState::read(&bytes[..n], ByteOrder::LittleEndian),
                Err(CodecError::Underflow)
            );
        }
        let (state, tail) = DoorState::read(&bytes, ByteOrder::LittleEndian).unwrap();
        assert_eq!(tail, [19]);
        assert_eq!(state.key_id, -2);
        assert_eq!(
            state.encode(ByteOrder::BigEndian),
            [1, 0, 1, 255, 255, 255, 254]
        );
    }
}
