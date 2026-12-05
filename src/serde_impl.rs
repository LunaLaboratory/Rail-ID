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

// The four v5 impls/visitors differ only in the type and expected string.
macro_rules! v5_serde {
    ($id:ty, $encoded:ty, $id_visitor:ident, $encoded_visitor:ident, $expect:literal) => {
        impl Serialize for $id {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(self.encode_array().as_str())
            }
        }

        impl<'de> Deserialize<'de> for $id {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                deserializer.deserialize_str($id_visitor)
            }
        }

        impl Serialize for $encoded {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $encoded {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                deserializer.deserialize_str($encoded_visitor)
            }
        }

        struct $id_visitor;

        impl Visitor<'_> for $id_visitor {
            type Value = $id;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str($expect)
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                <$id>::decode(value).map_err(E::custom)
            }
        }

        struct $encoded_visitor;

        impl Visitor<'_> for $encoded_visitor {
            type Value = $encoded;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str($expect)
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                <$id>::decode(value)
                    .map(|id| id.encode_array())
                    .map_err(E::custom)
            }
        }
    };
}

v5_serde!(
    Id192,
    EncodedId192,
    Id192Visitor,
    EncodedId192Visitor,
    "a 32-character unpadded Base64URL RailID v5 identifier"
);
v5_serde!(
    Id126V5,
    EncodedId126V5,
    Id126V5Visitor,
    EncodedId126V5Visitor,
    "a 21-character unpadded Base64URL RailID v5 identifier"
);
