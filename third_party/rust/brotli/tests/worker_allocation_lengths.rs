extern crate brotli;

use std::io::Read;

use brotli::enc::singlethreading::SingleThreadedSpawner;
use brotli::enc::threading::CompressMultiSlice;
use brotli::enc::{BrotliAlloc, BrotliEncoderParams, SendAlloc, StandardAlloc, UnionHasher};
use brotli::{Allocator, Decompressor};

struct NonzeroAlloc;

impl<T: Clone + Default> Allocator<T> for NonzeroAlloc {
    type AllocatedMemory = <StandardAlloc as Allocator<T>>::AllocatedMemory;

    // Forward the raw allocator trait contract after checking the request.
    #[allow(clippy::disallowed_methods)]
    fn alloc_cell(&mut self, len: usize) -> Self::AllocatedMemory {
        assert_ne!(len, 0, "the allocator received an empty request");
        <StandardAlloc as Allocator<T>>::alloc_cell(&mut StandardAlloc::default(), len)
    }

    fn free_cell(&mut self, memory: Self::AllocatedMemory) {
        <StandardAlloc as Allocator<T>>::free_cell(&mut StandardAlloc::default(), memory);
    }
}

impl BrotliAlloc for NonzeroAlloc {}

#[test]
fn empty_worker_input_uses_no_zero_length_allocations() {
    for quality in [1, 10, 11] {
        let params = BrotliEncoderParams {
            quality,
            ..Default::default()
        };
        let mut allocators = [SendAlloc::new(NonzeroAlloc, UnionHasher::Uninit)];
        let mut output = [0; 128];
        let written = CompressMultiSlice(
            &params,
            b"",
            &mut output,
            &mut allocators,
            &mut SingleThreadedSpawner::default(),
        )
        .unwrap();
        let mut decoded = Vec::new();
        Decompressor::new(&output[..written], 128)
            .read_to_end(&mut decoded)
            .unwrap();
        assert!(decoded.is_empty());
    }
}
