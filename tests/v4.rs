//! Public-API conformance and property tests for RailID v4.

use proptest::prelude::*;
use proptest::test_runner::Config as ProptestConfig;

use railid::v4::{
    decode, Id126, BINARY_LEN, BITS, ENCODED_LEN, EPOCH_UNIX_SECONDS, RANDOM_BYTES, TIMESTAMP_MAX,
};

fn fixed_bytes<const N: usize>() -> impl Strategy<Value = [u8; N]> {
    prop::collection::vec(any::<u8>(), N..=N).prop_map(|bytes| {
        let mut output = [0u8; N];
        output.copy_from_slice(&bytes);
        output
    })
}

fn arbitrary_text() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<char>(), 0..64)
        .prop_map(|characters| characters.into_iter().collect())
}

#[test]
fn specification_vectors_round_trip() {
    let cases = [
        (0u32, [0u8; RANDOM_BYTES], "AAAAAAAAAAAAAAAAAAAAA"),
        (1, [0u8; RANDOM_BYTES], "AAABAAAAAAAAAAAAAAAAA"),
        (
            TIMESTAMP_MAX,
            [0xFFu8; RANDOM_BYTES],
            "_____________________",
        ),
        (0, [0xFFu8; RANDOM_BYTES], "AAAA_________________"),
    ];

    for (days, random, expected) in cases {
        let id = Id126::from_parts(days, random).expect("from_parts");
        assert_eq!(id.encode(), expected);
        assert_eq!(id.encode().len(), ENCODED_LEN);
        assert_eq!(Id126::decode(expected).expect("decode"), id);
        assert_eq!(decode(expected).expect("decode"), id);
    }
}

#[test]
fn size_and_layout_guards() {
    assert_eq!(BITS, 126);
    assert_eq!(BINARY_LEN, 16);
    assert_eq!(ENCODED_LEN, 21);
    assert_eq!(core::mem::size_of::<Id126>(), BINARY_LEN);
    assert_eq!(core::mem::align_of::<Id126>(), 1);
    assert_eq!(
        core::mem::size_of::<railid::v4::EncodedId126>(),
        ENCODED_LEN
    );
}

#[test]
fn timestamp_is_the_utc_day_start() {
    let id = Id126::from_parts(0, [0u8; RANDOM_BYTES]).expect("from_parts");
    assert_eq!(id.timestamp_days(), 0);
    assert_eq!(id.timestamp_unix_seconds(), 1_577_836_800);
    assert_eq!(id.timestamp_unix_millis(), 1_577_836_800_000);

    let id = Id126::from_parts(1, [0u8; RANDOM_BYTES]).expect("from_parts");
    assert_eq!(id.timestamp_unix_seconds(), EPOCH_UNIX_SECONDS + 86_400);
    assert_eq!(id.timestamp_unix_millis(), 1_577_923_200_000);
}

#[test]
fn range_and_encoding_errors_are_reported() {
    assert!(Id126::from_parts(TIMESTAMP_MAX + 1, [0u8; RANDOM_BYTES]).is_err());
    assert!(Id126::decode("").is_err());
    assert!(Id126::decode(&"A".repeat(20)).is_err());
    assert!(Id126::decode(&"A".repeat(22)).is_err());
    assert!(Id126::decode(&format!("{}=", "A".repeat(20))).is_err());
    assert!(Id126::decode(&format!("{}!", "A".repeat(20))).is_err());
}

#[test]
fn generated_os_only_ids_are_well_formed() {
    for _ in 0..16 {
        let id = Id126::generate_os_only().expect("generate");
        assert!(id.timestamp_days() <= TIMESTAMP_MAX);
        assert_eq!(id.random()[0] & 0xC0, 0);
        assert_eq!(id.encode().len(), ENCODED_LEN);
        assert_eq!(Id126::decode(&id.encode()).expect("decode"), id);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn arbitrary_parts_round_trip(
        days in 0u32..=TIMESTAMP_MAX,
        random in fixed_bytes::<RANDOM_BYTES>(),
    ) {
        let mut random = random;
        random[0] &= 0x3f;
        let id = Id126::from_parts(days, random).expect("from_parts");
        prop_assert_eq!(id.timestamp_days(), days);
        prop_assert_eq!(id.random(), random);
        prop_assert_eq!(id.as_bytes().len(), BINARY_LEN);

        let encoded = id.encode();
        prop_assert_eq!(encoded.len(), ENCODED_LEN);
        prop_assert_eq!(Id126::decode(&encoded).expect("decode"), id);
    }

    #[test]
    fn high_random_bits_are_masked(days in 0u32..=TIMESTAMP_MAX, random in fixed_bytes::<RANDOM_BYTES>()) {
        let id = Id126::from_parts(days, random).expect("from_parts");
        let mut expected = random;
        expected[0] &= 0x3f;
        prop_assert_eq!(id.random(), expected);
        prop_assert_eq!(id.random()[0] & 0xc0, 0);
    }

    #[test]
    fn decode_never_panics(input in arbitrary_text()) {
        let _ = Id126::decode(&input);
    }
}
