//! Public-API conformance and property tests for RailID v5.

use proptest::prelude::*;
use proptest::test_runner::Config as ProptestConfig;

use railid::v5::{EncodedId126, EncodedId192, Error, Id126, Id192};
use railid::Profile;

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
    let cases_192 = [
        ([0u8; 24], "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        ([0xFFu8; 24], "________________________________"),
    ];
    for (random, expected) in cases_192 {
        let id = Id192::from_parts(random);
        assert_eq!(id.encode(), expected);
        assert_eq!(id.encode().len(), 32);
        assert_eq!(Id192::decode(expected).expect("decode"), id);
    }

    let cases_126 = [
        ([0u8; 16], "AAAAAAAAAAAAAAAAAAAAA"),
        ([0xFFu8; 16], "_____________________"),
    ];
    for (random, expected) in cases_126 {
        let id = Id126::from_parts(random);
        assert_eq!(id.encode(), expected);
        assert_eq!(id.encode().len(), 21);
        assert_eq!(Id126::decode(expected).expect("decode"), id);
        assert_eq!(id.as_bytes()[15] & 0x03, 0);
    }
}

#[test]
fn size_and_layout_guards() {
    assert_eq!(Id192::BITS, 192);
    assert_eq!(Id192::BINARY_LEN, 24);
    assert_eq!(Id192::ENCODED_LEN, 32);
    assert_eq!(Id126::BITS, 126);
    assert_eq!(Id126::BINARY_LEN, 16);
    assert_eq!(Id126::ENCODED_LEN, 21);
    assert_eq!(core::mem::size_of::<Id192>(), 24);
    assert_eq!(core::mem::size_of::<Id126>(), 16);
    assert_eq!(core::mem::size_of::<EncodedId192>(), 32);
    assert_eq!(core::mem::size_of::<EncodedId126>(), 21);
    assert_eq!(core::mem::align_of::<Id192>(), 1);
    assert_eq!(core::mem::align_of::<Id126>(), 1);
}

#[test]
fn encoded_length_is_enforced() {
    for input in ["", "A", &"A".repeat(31), &"A".repeat(33)] {
        assert_eq!(Id192::decode(input), Err(Error::InvalidLength));
    }
    for input in ["", "A", &"A".repeat(20), &"A".repeat(22)] {
        assert_eq!(Id126::decode(input), Err(Error::InvalidLength));
    }
}

#[test]
fn non_canonical_and_non_ascii_input_is_rejected() {
    for character in ['=', '+', '/'] {
        let mut input = "A".repeat(32);
        input.replace_range(0..1, &character.to_string());
        assert_eq!(Id192::decode(&input), Err(Error::InvalidEncoding));

        let mut input = "A".repeat(21);
        input.replace_range(0..1, &character.to_string());
        assert_eq!(Id126::decode(&input), Err(Error::InvalidEncoding));
    }

    // 30 ASCII bytes plus a two-byte character is exactly 32 bytes.
    assert_eq!(
        Id192::decode(&format!("{}é", "A".repeat(30))),
        Err(Error::InvalidEncoding)
    );
    assert_eq!(
        Id126::decode(&format!("{}é", "A".repeat(19))),
        Err(Error::InvalidEncoding)
    );
}

#[test]
fn v5_values_are_aliases_of_the_equivalent_v2_values() {
    let random = [0xA5u8; 16];
    let id = Id126::from_parts(random);
    let format = railid::v2::Format::build(126, railid::v2::TimeSelection::None, false)
        .expect("B126 preset");
    let v2 = railid::v2::Id::from_parts(&format, None, &random).expect("v2 parts");
    assert_eq!(id.as_bytes(), &v2.as_bytes()[..16]);
    assert_eq!(id.encode(), v2.encode());

    let random = [0x5Au8; 24];
    let id = Id192::from_parts(random);
    let format = railid::v2::Format::build(192, railid::v2::TimeSelection::None, true)
        .expect("custom 192 with no timestamp");
    let v2 = railid::v2::Id::from_parts(&format, None, &random).expect("v2 parts");
    assert_eq!(id.as_bytes(), &v2.as_bytes()[..24]);
    assert_eq!(id.encode(), v2.encode());
}

#[test]
fn generation_uses_the_selected_profile() {
    let os = Id192::generate(Profile::OsOnlyDegraded).expect("os-only generation");
    assert_eq!(os.encode().len(), 32);
    let os = Id126::generate_os_only().expect("os-only generation");
    assert_eq!(os.encode().len(), 21);
    // The default TPM profile is fail-closed off a TPM; it either succeeds or
    // reports an error, and never returns a value from OS-only alone.
    match Id192::generate(Profile::TpmHybrid) {
        Ok(id) => assert_eq!(id.encode().len(), 32),
        Err(error) => assert!(matches!(
            error,
            Error::TpmUnavailable | Error::TpmRandomFailure
        )),
    }
}

#[test]
fn batch_api_is_contiguous_and_well_formed() {
    use railid::v5::{generate_many_126_encoded, generate_many_192_encoded};
    use railid::Profile;

    let batch = generate_many_192_encoded(64, Profile::OsOnlyDegraded).expect("batch");
    assert_eq!(batch.len(), 64 * 32);
    for segment in batch.chunks_exact(32) {
        let text = std::str::from_utf8(segment).expect("ascii");
        assert_eq!(
            Id192::decode(text)
                .expect("valid")
                .encode_array()
                .as_bytes(),
            segment
        );
    }

    let batch = generate_many_126_encoded(64, Profile::OsOnlyDegraded).expect("batch");
    assert_eq!(batch.len(), 64 * 21);
    for segment in batch.chunks_exact(21) {
        let text = std::str::from_utf8(segment).expect("ascii");
        assert_eq!(
            Id126::decode(text)
                .expect("valid")
                .encode_array()
                .as_bytes(),
            segment
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn id192_bytes_round_trip(random in fixed_bytes::<24>()) {
        let id = Id192::from_parts(random);
        let decoded = Id192::decode(&id.encode()).expect("decode");
        prop_assert_eq!(decoded, id);
        prop_assert_eq!(decoded.random(), random);
    }

    #[test]
    fn id126_bytes_round_trip(random in fixed_bytes::<16>()) {
        let id = Id126::from_parts(random);
        let decoded = Id126::decode(&id.encode()).expect("decode");
        prop_assert_eq!(decoded, id);
        let mut expected = random;
        expected[15] &= 0xfc;
        prop_assert_eq!(decoded.random(), expected);
    }

    #[test]
    fn malformed_decodes_do_not_panic(input in arbitrary_text()) {
        let _ = Id192::decode(&input);
        let _ = Id126::decode(&input);
    }
}
