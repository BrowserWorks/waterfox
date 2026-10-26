#![cfg(feature = "std")]

extern crate alloc_stdlib;
extern crate brotli;

use std::io::Read;

use alloc_stdlib::heap_alloc::WrapBox;
use brotli::enc::{
    compress_multi_no_threadpool, BrotliCompressCustomIoCustomDict,
    BrotliEncoderMaxCompressedSizeMulti, BrotliEncoderParams, IoReaderWrapper, IoWriterWrapper,
    Owned, SendAlloc, StandardAlloc, UnionHasher,
};
use brotli::Decompressor;

fn compress_and_roundtrip(input: &[u8], workers: usize, params: &BrotliEncoderParams) -> Vec<u8> {
    let mut owned_input = Owned::new(WrapBox::from(input.to_vec()));
    let mut allocators: Vec<_> = (0..workers)
        .map(|_| SendAlloc::new(StandardAlloc::default(), UnionHasher::Uninit))
        .collect();
    let mut compressed = vec![0; BrotliEncoderMaxCompressedSizeMulti(input.len(), workers)];
    let written =
        compress_multi_no_threadpool(params, &mut owned_input, &mut compressed, &mut allocators)
            .unwrap();
    compressed.truncate(written);

    let mut decoded = Vec::new();
    Decompressor::new(&compressed[..], 4096)
        .read_to_end(&mut decoded)
        .unwrap();
    assert!(decoded == input, "round-trip changed the input");
    compressed
}

#[test]
fn precomputed_hasher_matches_a_fresh_hasher_after_dictionary_truncation() {
    let input = b"bread and butter and bread\n".repeat(160);
    let mut params = BrotliEncoderParams {
        quality: 9,
        lgwin: 10,
        ..Default::default()
    };
    // Each worker after the first has a prefix longer than the 1008-byte dictionary.
    let fresh = compress_and_roundtrip(&input, 3, &params);
    params.favor_cpu_efficiency = true;
    let shared = compress_and_roundtrip(&input, 3, &params);
    assert_eq!(shared, fresh);
}

#[test]
fn compress_multi_roundtrips_when_a_shared_dictionary_is_truncated() {
    let mut seed = (4096u64 * 0x9e37_79b9) | 1;
    let input: Vec<_> = (0..4096)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            b'a' + ((seed >> 32) % 5) as u8
        })
        .collect();
    let params = BrotliEncoderParams {
        quality: 9,
        lgwin: 10,
        favor_cpu_efficiency: true,
        size_hint: input.len(),
        ..Default::default()
    };
    compress_and_roundtrip(&input, 2, &params);
}

#[test]
fn dictionary_truncation_uses_the_sanitized_window() {
    let mut state = 12u32;
    let dictionary: Vec<_> = (0..800)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect();
    let input = &dictionary[..160];
    let compress = |lgwin| {
        let params = BrotliEncoderParams {
            quality: 9,
            lgwin,
            ..Default::default()
        };
        let mut remaining = input;
        let mut output = Vec::new();
        BrotliCompressCustomIoCustomDict(
            &mut IoReaderWrapper(&mut remaining),
            &mut IoWriterWrapper(&mut output),
            &mut [0; 4096],
            &mut [0; 4096],
            &params,
            StandardAlloc::default(),
            &mut |_, _, _, _| (),
            &dictionary,
            std::io::ErrorKind::UnexpectedEof.into(),
        )
        .unwrap();
        let mut decoded = Vec::new();
        Decompressor::new_with_custom_dict(&output[..], 4096, WrapBox::from(dictionary.clone()))
            .read_to_end(&mut decoded)
            .unwrap();
        assert_eq!(decoded, input);
        output
    };
    assert_eq!(compress(9), compress(10));
}
