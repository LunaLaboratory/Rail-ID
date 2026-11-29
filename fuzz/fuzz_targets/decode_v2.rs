#![no_main]

use libfuzzer_sys::fuzz_target;
use railid::v2::{decode, Format, Preset};

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    let preset = Preset::ALL[usize::from(selector) % Preset::ALL.len()];
    let input = String::from_utf8_lossy(rest);
    let format = Format::preset(preset);
    let _ = decode(&format, input.as_ref());
});
