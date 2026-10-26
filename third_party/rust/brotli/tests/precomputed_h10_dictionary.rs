extern crate brotli;

use std::io::Read;

use brotli::enc::{
    compress_multi_no_threadpool, BrotliEncoderMaxCompressedSizeMulti, BrotliEncoderParams, Owned,
    SendAlloc, StandardAlloc, UnionHasher,
};
use brotli::{Decompressor, SliceWrapper};

struct Input(Vec<u8>);

impl SliceWrapper<u8> for Input {
    fn slice(&self) -> &[u8] {
        &self.0
    }
}

fn compress(input: &[u8], quality: i32, workers: usize, reuse_hasher: bool) -> Vec<u8> {
    let mut owned_input = Owned::new(Input(input.to_vec()));
    let params = BrotliEncoderParams {
        quality,
        lgwin: 10,
        favor_cpu_efficiency: reuse_hasher,
        ..Default::default()
    };
    let mut allocators: Vec<_> = (0..workers)
        .map(|_| SendAlloc::new(StandardAlloc::default(), UnionHasher::Uninit))
        .collect();
    let mut compressed = vec![0; BrotliEncoderMaxCompressedSizeMulti(input.len(), workers)];

    let written =
        compress_multi_no_threadpool(&params, &mut owned_input, &mut compressed, &mut allocators)
            .unwrap();
    compressed.truncate(written);
    let mut decoded = Vec::new();
    Decompressor::new(&compressed[..], 4096)
        .read_to_end(&mut decoded)
        .unwrap();
    assert_eq!(decoded, input);
    compressed
}

#[test]
fn precomputed_h10_uses_the_worker_dictionary_boundary() {
    for &(input, quality, workers) in &[(&b"xxxx"[..], 10, 2), (&[b'a'; 1440][..], 11, 3)] {
        compress(input, quality, workers, true);
    }
}

#[test]
fn precomputed_h10_matches_a_fresh_hasher_on_repeated_input() {
    let mut state = 2u64.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut next_byte = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u8
    };
    let motif: Vec<_> = (0..29).map(|_| b'a' + next_byte() % 6).collect();
    let input: Vec<_> = (0..513)
        .map(|i| {
            if next_byte() < 4 {
                b'x'
            } else {
                motif[i % motif.len()]
            }
        })
        .collect();
    let fresh = compress(&input, 10, 2, false);
    let shared = compress(&input, 10, 2, true);
    assert_eq!(shared, fresh);
}
