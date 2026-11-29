//! Optional `serde` support: canonical 32-character strings.

use core::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::id::{EncodedRailId, RailId};

impl Serialize for RailId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.encode_array().as_str())
    }
}

impl<'de> Deserialize<'de> for RailId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(RailIdVisitor)
    }
}

impl Serialize for EncodedRailId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EncodedRailId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(EncodedRailIdVisitor)
    }
}

struct RailIdVisitor;

impl Visitor<'_> for RailIdVisitor {
    type Value = RailId;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 32-character unpadded Base64URL RailID")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        RailId::decode(value).map_err(E::custom)
    }
}

struct EncodedRailIdVisitor;

impl Visitor<'_> for EncodedRailIdVisitor {
    type Value = EncodedRailId;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 32-character unpadded Base64URL RailID")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        RailId::decode(value)
            .map(|id| id.encode_array())
            .map_err(E::custom)
    }
}
