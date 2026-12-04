//! AVX2 Base64URL decode probe. Measurement only; not wired into the library.
//!
//! ```bash
//! cargo bench --bench avx2_probe
//! ```

#[cfg(target_arch = "x86_64")]
use std::hint::black_box;
#[cfg(target_arch = "x86_64")]
use std::time::Instant;

#[cfg(target_arch = "x86_64")]
use railid::v5::Id192;

#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

/// Decode 32 Base64URL characters into 24 bytes with AVX2.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn decode32_avx2(input: &[u8; 32]) -> [u8; 24] {
    let source = _mm256_loadu_si256(input.as_ptr().cast::<__m256i>());
    let minus = _mm256_set1_epi8(b'-' as i8);
    let underscore = _mm256_set1_epi8(b'_' as i8);
    let twenty_six = _mm256_set1_epi8(26);
    let fifty_two = _mm256_set1_epi8(52);
    let sixty_two = _mm256_set1_epi8(62);
    let sixty_three = _mm256_set1_epi8(63);

    let upper = _mm256_sub_epi8(source, _mm256_set1_epi8(b'A' as i8));
    let lower = _mm256_sub_epi8(source, _mm256_set1_epi8(b'a' as i8));
    let digit = _mm256_sub_epi8(source, _mm256_set1_epi8(b'0' as i8));

    // Signed comparisons are safe: all alphabet bytes are below 0x80.
    let upper_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(upper, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(twenty_six, upper),
    );
    let lower_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(lower, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(twenty_six, lower),
    );
    let digit_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(digit, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(_mm256_set1_epi8(10), digit),
    );
    let minus_ok = _mm256_cmpeq_epi8(source, minus);
    let underscore_ok = _mm256_cmpeq_epi8(source, underscore);

    let mut sextets = _mm256_blendv_epi8(upper, _mm256_add_epi8(lower, twenty_six), lower_ok);
    sextets = _mm256_blendv_epi8(sextets, _mm256_add_epi8(digit, fifty_two), digit_ok);
    sextets = _mm256_blendv_epi8(sextets, sixty_two, minus_ok);
    sextets = _mm256_blendv_epi8(sextets, sixty_three, underscore_ok);

    let valid = _mm256_or_si256(
        _mm256_or_si256(upper_ok, lower_ok),
        _mm256_or_si256(
            _mm256_or_si256(digit_ok, minus_ok),
            _mm256_or_si256(underscore_ok, _mm256_setzero_si256()),
        ),
    );
    debug_assert_eq!(
        _mm256_movemask_epi8(_mm256_andnot_si256(valid, _mm256_set1_epi8(-1))),
        0,
        "AVX2 probe expects canonical Base64URL input"
    );

    // Adjacent sextets: d0 + d1*64, d2 + d3*64 (16-bit values).
    let weights8 = _mm256_setr_epi8(
        64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1,
        64, 1, 64, 1, 64, 1,
    );

    let pairs = _mm256_maddubs_epi16(sextets, weights8);

    // Four sextets: v01 + v23*4096 = 24 bits in a 32-bit lane.
    let weights16 = _mm256_setr_epi16(
        4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1,
    );
    let packed = _mm256_madd_epi16(pairs, weights16);

    let mut lanes = [0u32; 8];
    _mm256_storeu_si256(lanes.as_mut_ptr().cast::<__m256i>(), packed);

    let mut output = [0u8; 24];
    for (index, value) in lanes.iter().enumerate() {
        output[index * 3] = (*value >> 16) as u8;
        output[index * 3 + 1] = (*value >> 8) as u8;
        output[index * 3 + 2] = *value as u8;
    }
    output
}

#[cfg(target_arch = "x86_64")]
fn inputs() -> Vec<[u8; 32]> {
    let mut list = Vec::with_capacity(1024);
    for index in 0..1024u32 {
        let mut bytes = [0xA5u8; 24];
        bytes[0] = index as u8;
        let text = Id192::from_parts(bytes).encode();
        let mut encoded = [0u8; 32];
        encoded.copy_from_slice(text.as_bytes());
        list.push(encoded);
    }
    list
}

#[cfg(target_arch = "x86_64")]
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

#[cfg(target_arch = "x86_64")]
fn main() {
    if !std::is_x86_feature_detected!("avx2") {
        println!("AVX2 unavailable; probe skipped.");
        return;
    }

    let list = inputs();

    // Differential check against the library decoder.
    for input in &list {
        let text = std::str::from_utf8(input).expect("ASCII");
        let expected = Id192::decode(text).expect("valid");
        let actual = unsafe { decode32_avx2(input) };
        assert_eq!(actual, expected.random());
    }
    println!("differential: 1024/1024 vectors match\n");

    let iterations = 500_000;
    let samples = 5;
    let mut avx2 = Vec::with_capacity(samples);
    let mut scalar = Vec::with_capacity(samples);

    let mut sink = 0u8;
    for _ in 0..2 {
        for input in &list {
            let decoded = unsafe { decode32_avx2(input) };
            sink = sink.wrapping_add(decoded.iter().fold(0u8, |a, b| a ^ b));
            let id = Id192::decode(std::str::from_utf8(input).unwrap()).unwrap();
            sink = sink.wrapping_add(id.random().iter().fold(0u8, |a, b| a ^ b));
        }
    }
    black_box(sink);

    for _ in 0..samples {
        let started = Instant::now();
        for index in 0..iterations {
            let decoded = unsafe { decode32_avx2(&list[index & 1023]) };
            sink = sink.wrapping_add(decoded.iter().fold(0u8, |a, b| a ^ b));
        }
        avx2.push(started.elapsed().as_nanos() as f64 / iterations as f64);

        let started = Instant::now();
        for index in 0..iterations {
            let id = Id192::decode(std::str::from_utf8(&list[index & 1023]).unwrap()).unwrap();
            sink = sink.wrapping_add(id.random().iter().fold(0u8, |a, b| a ^ b));
        }
        scalar.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    black_box(sink);

    let avx2_ns = median(&mut avx2);
    let scalar_ns = median(&mut scalar);
    println!("| Decoder | ns/ID | Mops/s |");
    println!("|---|---:|---:|");
    println!("| AVX2 probe | {:.2} | {:.2} |", avx2_ns, 1_000.0 / avx2_ns);
    println!(
        "| scalar (library) | {:.2} | {:.2} |",
        scalar_ns,
        1_000.0 / scalar_ns
    );
    println!("\nspeedup: {:.2}x", scalar_ns / avx2_ns);
}

#[cfg(not(target_arch = "x86_64"))]
fn main() {
    println!("AVX2 probe requires x86_64; skipped.");
}
