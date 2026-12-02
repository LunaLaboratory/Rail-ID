//! Optional `serde` support: canonical unpadded Base64URL strings.

use core::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::id::{EncodedRailId, RailId};
use crate::v4::{EncodedId126, Id126};
use crate::v5::{EncodedId126 as EncodedId126V5, EncodedId192, Id126 as Id126V5, Id192};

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

impl Serialize for Id126 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.encode_array().as_str())
    }
}

impl<'de> Deserialize<'de> for Id126 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(Id126Visitor)
    }
}

impl Serialize for EncodedId126 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EncodedId126 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(EncodedId126Visitor)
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

struct Id126Visitor;

impl Visitor<'_> for Id126Visitor {
    type Value = Id126;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 21-character unpadded Base64URL RailID v4 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id126::decode(value).map_err(E::custom)
    }
}

struct EncodedId126Visitor;

impl Visitor<'_> for EncodedId126Visitor {
    type Value = EncodedId126;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 21-character unpadded Base64URL RailID v4 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id126::decode(value)
            .map(|id| id.encode_array())
            .map_err(E::custom)
    }
}

impl Serialize for Id192 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.encode_array().as_str())
    }
}

impl<'de> Deserialize<'de> for Id192 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(Id192Visitor)
    }
}

impl Serialize for EncodedId192 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EncodedId192 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(EncodedId192Visitor)
    }
}

impl Serialize for Id126V5 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.encode_array().as_str())
    }
}

impl<'de> Deserialize<'de> for Id126V5 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(Id126V5Visitor)
    }
}

impl Serialize for EncodedId126V5 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EncodedId126V5 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_str(EncodedId126V5Visitor)
    }
}

struct Id192Visitor;

impl Visitor<'_> for Id192Visitor {
    type Value = Id192;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 32-character unpadded Base64URL RailID v5 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id192::decode(value).map_err(E::custom)
    }
}

struct EncodedId192Visitor;

impl Visitor<'_> for EncodedId192Visitor {
    type Value = EncodedId192;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 32-character unpadded Base64URL RailID v5 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id192::decode(value)
            .map(|id| id.encode_array())
            .map_err(E::custom)
    }
}

struct Id126V5Visitor;

impl Visitor<'_> for Id126V5Visitor {
    type Value = Id126V5;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 21-character unpadded Base64URL RailID v5 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id126V5::decode(value).map_err(E::custom)
    }
}

struct EncodedId126V5Visitor;

impl Visitor<'_> for EncodedId126V5Visitor {
    type Value = EncodedId126V5;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a 21-character unpadded Base64URL RailID v5 identifier")
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Id126V5::decode(value)
            .map(|id| id.encode_array())
            .map_err(E::custom)
    }
}
