#![cfg(feature = "serde")]

use railid::v4::{EncodedId126, Id126};
use railid::{EncodedRailId, RailId};

#[test]
fn json_roundtrip_rail_id() {
    let id = RailId::from_parts(42, [7u8; 19]).expect("valid ID");
    let json = serde_json::to_string(&id).expect("serialize");
    assert_eq!(json, format!("\"{}\"", id.encode()));

    let decoded: RailId = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, id);
}

#[test]
fn json_roundtrip_encoded_rail_id() {
    let encoded: EncodedRailId = RailId::from_parts(7, [9u8; 19])
        .expect("valid ID")
        .encode_array();
    let json = serde_json::to_string(&encoded).expect("serialize");
    assert_eq!(json, format!("\"{}\"", encoded.as_str()));

    let decoded: EncodedRailId = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, encoded);
}

#[test]
fn invalid_strings_are_rejected() {
    for input in [
        "\"\"",
        "\"not-a-railid\"",
        "\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"",
        "\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"",
        "\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"",
    ] {
        assert!(
            serde_json::from_str::<RailId>(input).is_err(),
            "accepted {input}"
        );
    }
}

#[test]
fn json_roundtrip_id126() {
    let id = Id126::from_parts(42, [7u8; 13]).expect("valid ID");
    let json = serde_json::to_string(&id).expect("serialize");
    assert_eq!(json, format!("\"{}\"", id.encode()));

    let decoded: Id126 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, id);
}

#[test]
fn json_roundtrip_encoded_id126() {
    let encoded: EncodedId126 = Id126::from_parts(7, [9u8; 13])
        .expect("valid ID")
        .encode_array();
    let json = serde_json::to_string(&encoded).expect("serialize");
    assert_eq!(json, format!("\"{}\"", encoded.as_str()));

    let decoded: EncodedId126 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, encoded);
}

#[test]
fn invalid_v4_strings_are_rejected() {
    for input in [
        "\"\"",
        "\"AAAAAAAAAAAAAAAAAAAA\"",
        "\"AAAAAAAAAAAAAAAAAAAAAA\"",
        "\"AAAAAAAAAAAAAAAAAAAA=\"",
        "\"AAAAAAAAAAAAAAAAAAA+\"",
    ] {
        assert!(
            serde_json::from_str::<Id126>(input).is_err(),
            "accepted {input}"
        );
    }
}

#[test]
fn json_roundtrip_v5_ids() {
    use railid::v5::{EncodedId126 as EncodedV5_126, EncodedId192, Id126 as V5_126, Id192};

    let id192 = Id192::from_parts([0xA5u8; 24]);
    let json = serde_json::to_string(&id192).expect("serialize");
    assert_eq!(json, format!("\"{}\"", id192.encode()));
    let decoded: Id192 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, id192);

    let encoded: EncodedId192 = id192.encode_array();
    let json = serde_json::to_string(&encoded).expect("serialize");
    let decoded: EncodedId192 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, encoded);

    let id126 = V5_126::from_parts([0x5Au8; 16]);
    let json = serde_json::to_string(&id126).expect("serialize");
    assert_eq!(json, format!("\"{}\"", id126.encode()));
    let decoded: V5_126 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, id126);

    let encoded: EncodedV5_126 = id126.encode_array();
    let json = serde_json::to_string(&encoded).expect("serialize");
    let decoded: EncodedV5_126 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, encoded);
}
