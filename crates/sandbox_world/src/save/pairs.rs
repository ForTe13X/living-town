//! Deterministic maps with coordinates or tuple keys in both save formats.
//! JSON object keys can only be strings. Ordered pairs preserve the actual
//! key type, and readers reject duplicates instead of silently replacing rows.

use rustc_hash::FxHashMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::collections::BTreeMap;
use std::hash::Hash;

pub(crate) mod ordered {
    use super::*;

    pub(crate) fn serialize<K: Serialize, V: Serialize, S: Serializer>(
        map: &BTreeMap<K, V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(map)
    }

    pub(crate) fn deserialize<
        'de,
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    >(
        deserializer: D,
    ) -> Result<BTreeMap<K, V>, D::Error> {
        let rows = Vec::<(K, V)>::deserialize(deserializer)?;
        let count = rows.len();
        let map = BTreeMap::from_iter(rows);
        if map.len() != count {
            return Err(D::Error::custom("duplicate map key"));
        }
        Ok(map)
    }
}

pub(crate) mod hashed {
    use super::*;

    pub(crate) fn serialize<K: Serialize + Ord, V: Serialize, S: Serializer>(
        map: &FxHashMap<K, V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut rows: Vec<_> = map.iter().collect();
        rows.sort_unstable_by_key(|&(k, _)| k);
        serializer.collect_seq(rows)
    }

    pub(crate) fn deserialize<
        'de,
        K: Deserialize<'de> + Hash + Eq,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    >(
        deserializer: D,
    ) -> Result<FxHashMap<K, V>, D::Error> {
        let rows = Vec::<(K, V)>::deserialize(deserializer)?;
        let count = rows.len();
        let map = FxHashMap::from_iter(rows);
        if map.len() != count {
            return Err(D::Error::custom("duplicate map key"));
        }
        Ok(map)
    }
}
