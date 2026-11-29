use proptest::prelude::*;
use proptest::test_runner::Config as ProptestConfig;

use railid::v2::{decode as decode_v2, generate_with_profile, Format, Preset};
use railid::{Profile, RailId, BINARY_LEN, ENCODED_LEN, RANDOM_ACQUIRE_BYTES, TIMESTAMP_MAX};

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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn v1_bytes_roundtrip(bytes in fixed_bytes::<BINARY_LEN>()) {
        let id = RailId::from_bytes(bytes);
        let encoded = id.encode();
        prop_assert_eq!(encoded.len(), ENCODED_LEN);
        prop_assert_eq!(RailId::decode(&encoded).expect("decode"), id);
    }

    #[test]
    fn v1_parts_roundtrip(
        ticks in 0u64..=TIMESTAMP_MAX,
        random in fixed_bytes::<RANDOM_ACQUIRE_BYTES>(),
    ) {
        let mut random = random;
        random[0] &= 0x3f;
        let id = RailId::from_parts(ticks, random).expect("from_parts");
        prop_assert_eq!(id.timestamp(), ticks);
        prop_assert_eq!(id.random(), random);
        prop_assert_eq!(RailId::decode(&id.encode()).expect("decode"), id);
    }

    #[test]
    fn v1_decode_never_panics(input in arbitrary_text()) {
        let _ = RailId::decode(&input);
    }

    #[test]
    fn v2_presets_roundtrip(_ in 0u8..1) {
        for preset in Preset::ALL {
            let format = Format::preset(preset);
            let id = generate_with_profile(&format, Profile::OsOnlyDegraded)
                .expect("generate");
            let encoded = id.encode();
            let decoded = decode_v2(&format, &encoded).expect("decode");
            prop_assert_eq!(decoded, id);
        }
    }

    #[test]
    fn v2_decode_never_panics(input in arbitrary_text()) {
        let format = Format::preset(Preset::B192);
        let _ = decode_v2(&format, &input);
    }
}
