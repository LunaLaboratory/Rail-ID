//! Public-API conformance tests for RailID v2.

use railid::v2::{
    decode, generate_many_encoded, generate_many_strings, Format, Id, Preset, Tick, TimeSelection,
    TimeSpec, WarningCode,
};
use railid::Profile;

fn random_for(format: &Format, fill: u8) -> Vec<u8> {
    vec![fill; usize::from(format.random_bits()).div_ceil(8)]
}

#[test]
fn specification_vectors_round_trip() {
    let cases = [
        (Preset::B32, None, "AAAAAA"),
        (Preset::B64, None, "AAAAAAAAAAA"),
        (Preset::B126, None, "AAAAAAAAAAAAAAAAAAAAA"),
        (Preset::B192, Some(0), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        (Preset::B192, Some(1), "AAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAA"),
        (
            Preset::B256,
            Some(0),
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        ),
    ];

    for (preset, ticks, expected) in cases {
        let format = Format::preset(preset);
        let id = Id::from_parts(&format, ticks, &random_for(&format, 0)).unwrap();
        assert_eq!(id.encode(), expected);
        assert_eq!(decode(&format, expected).unwrap(), id);
    }
}

#[test]
fn random_reduction_matches_the_specification() {
    let format = Format::preset(Preset::B192);

    let mut random = random_for(&format, 0);
    random[18] = 0x0F;
    let id = Id::from_parts(&format, Some(0), &random).unwrap();
    assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");

    let mut random = random_for(&format, 0);
    random[0] = 0xF0;
    let id = Id::from_parts(&format, Some(0), &random).unwrap();
    assert_eq!(id.encode(), "AAAAAAAPAAAAAAAAAAAAAAAAAAAAAAAA");
}

#[test]
fn force_defaults_and_warnings() {
    let format = Format::force(1024, TimeSelection::Default).unwrap();
    assert_eq!(format.timestamp_bits(), 64);
    assert_eq!(format.random_bits(), 960);
    assert_eq!(format.encoded_len(), 171);
    assert!(format
        .warnings()
        .iter()
        .any(|warning| warning.code() == WarningCode::CustomLength));

    let format = Format::force(192, TimeSelection::None).unwrap();
    assert_eq!(format.random_bits(), 192);
    assert_eq!(format.warnings()[0].code(), WarningCode::NoTimeOnLong);
}

#[test]
fn decoupled_time_profiles_are_supported() {
    let format = Format::force(
        192,
        TimeSelection::Specified(TimeSpec::new(Tick::Millis1, 42)),
    )
    .unwrap();
    assert_eq!(format.timestamp_bits(), 42);
    assert_eq!(format.random_bits(), 150);
    assert!(format
        .warnings()
        .iter()
        .any(|warning| warning.code() == WarningCode::DecoupledTime));

    let id = Id::from_parts(&format, Some(1), &random_for(&format, 0)).unwrap();
    assert_eq!(id.timestamp_ticks(), Some(1));
    assert_eq!(id.timestamp_us(), Some(1_577_836_800_001_000));
}

#[test]
fn invalid_formats_are_rejected() {
    assert!(Format::force(15, TimeSelection::Default).is_err());
    assert!(Format::force(1025, TimeSelection::Default).is_err());
    assert!(Format::force(
        192,
        TimeSelection::Specified(TimeSpec::new(Tick::Second, 5))
    )
    .is_err());
    assert!(Format::force(
        64,
        TimeSelection::Specified(TimeSpec::new(Tick::Second, 64))
    )
    .is_err());
    assert!(Format::build(192, TimeSelection::None, false).is_err());
    assert!(Format::build(128, TimeSelection::Default, false).is_err());
}

#[test]
fn canonicality_is_enforced() {
    let format = Format::preset(Preset::B256);
    let mut input = "A".repeat(42);
    input.push('D');
    assert!(decode(&format, &input).is_err());

    let format = Format::preset(Preset::B192);
    assert!(decode(&format, &"A".repeat(31)).is_err());
    assert!(decode(&format, &format!("{}=", "A".repeat(31))).is_err());
}

#[test]
fn batches_share_one_stride_and_round_trip() {
    let format = Format::preset(Preset::B192);
    let batch = generate_many_encoded(&format, 64, Profile::OsOnlyDegraded).unwrap();
    assert_eq!(batch.len(), 64);
    assert_eq!(batch.encoded_len(), 32);
    assert_eq!(batch.as_bytes().len(), 64 * 32);

    for index in [0, 1, 31, 63] {
        let value = batch.get(index).unwrap();
        assert!(decode(&format, value).unwrap().timestamp_ticks().is_some());
    }

    let strings = generate_many_strings(&format, 8, Profile::OsOnlyDegraded).unwrap();
    assert_eq!(strings.len(), 8);
    assert!(strings.iter().all(|value| value.len() == 32));
}

#[test]
fn random_accessors_work_with_non_byte_aligned_timestamps() {
    // 4 timestamp bits and 128 random bits: the u128 fast path would need a
    // 17-byte window, so it must fall back to the bit-by-bit extraction.
    let format = Format::build(
        132,
        TimeSelection::Specified(TimeSpec {
            tick: Tick::Millis1,
            bits: 4,
        }),
        true,
    )
    .expect("custom format");
    let random = [0xA5u8; 16];
    let id = Id::from_parts(&format, Some(1), &random).expect("from_parts");
    assert_eq!(id.random_bytes(), random);
    assert_eq!(id.random_field(), random);
}
