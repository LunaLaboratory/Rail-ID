# Fuzz targets

`cargo-fuzz` targets for the v1, v2, and v4 string decoders. `decode_v1` feeds
arbitrary bytes through `railid::decode`; `decode_v2` uses the first byte to
select one of the v2 presets and decodes the rest; `decode_v4` feeds arbitrary
bytes through `railid::v4::decode`.

```bash
cargo install cargo-fuzz
cargo +nightly fuzz run decode_v1
cargo +nightly fuzz run decode_v2
cargo +nightly fuzz run decode_v4
```

Seed inputs live in `seeds/`. CI copies them into `corpus/` and runs a short
smoke fuzz on every push.
