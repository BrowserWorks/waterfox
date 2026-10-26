//! Allocation fault injection for the encoder.
//!
//! Every case compresses a fixed input through one public entry point with an allocator that
//! fails the Nth allocation, for every N the case performs. Each failure is injected three ways:
//! once, persistently from N onward, and as a buffer one element short. A run passes when it
//! reports an error (or succeeds with output that round-trips), returns every buffer it
//! allocated, frees nothing it did not allocate, and does not panic, including panics the FFI
//! or a worker thread catches.
//!
//! ```text
//! cargo run --release --features ffi-api --example alloc_sweep -- sweep [FILTER]
//! cargo run --release --features ffi-api --example alloc_sweep -- coverage
//! cargo run --release --features ffi-api --example alloc_sweep -- sites [FILTER]
//! cargo run --release --features ffi-api --example alloc_sweep -- equiv [FILTER]
//! ```
//!
//! `sweep` lists each problem with the source line of the failed allocation and exits nonzero if
//! there are any. `coverage` lists allocation calls in `src/` that no case reaches. `sites` lists
//! the allocation sites each case reaches. `equiv` prints each case's uncompressed-path output, to
//! compare against another revision. `THREADS` sets the sweep's parallelism.
//!
//! Source lines come from `std::backtrace`, so they need Rust 1.65 or later; older compilers
//! still run every mode but report each site as `unknown`. Build with line info. The release
//! profile's LTO drops it on some platforms, so also turn LTO off:
//!
//! ```text
//! CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_LTO=false cargo run ...
//! ```
extern crate alloc_stdlib;
extern crate brotli;
extern crate brotli_decompressor;
extern crate rustversion;

use std::any::type_name;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::panic::{self, catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::{env, fs, mem, process, ptr, thread};

use alloc_stdlib::heap_alloc::WrapBox;
use brotli::enc::backward_references::BrotliEncoderMode;
use brotli::enc::encode::{
    BrotliEncoderDestroyInstance, BrotliEncoderOperation, BrotliEncoderParameter,
    BrotliEncoderStateStruct,
};
use brotli::enc::interface::{PredictionModeContextMap, StaticCommand};
use brotli::enc::{
    compress_multi_no_threadpool, BrotliAlloc, BrotliEncoderMaxCompressedSizeMulti,
    BrotliEncoderParams, Owned, SendAlloc, UnionHasher,
};
use brotli::{Allocator, InputPair, InputReferenceMut, SliceWrapper};
use brotli_decompressor::ffi::interface::c_void;

// Allocation tracking ------------------------------------------------------------------------

thread_local! {
    // The job whose allocator last ran on this thread, to attribute panics.
    static JOB: Cell<u64> = Cell::new(0);
}
/// Panics seen by the hook, by job. `main` creates it, since a `static` Mutex needs Rust 1.63.
type PanicLog = Mutex<Vec<(u64, String)>>;

#[derive(Default)]
struct Tracker {
    job: u64,
    fail_at: u64,
    persistent: bool,
    short: bool,
    record_sites: bool,
    count: AtomicU64,
    injected: AtomicU64,
    bad_frees: AtomicU64,
    dropped: AtomicU64,
    live: Mutex<HashMap<usize, (usize, &'static str, u64)>>,
    sites: Mutex<Vec<String>>,
}

impl Tracker {
    fn new(job: u64, fail_at: u64, persistent: bool, short: bool, record_sites: bool) -> Arc<Self> {
        Arc::new(Tracker {
            job,
            fail_at,
            persistent,
            short,
            record_sites,
            ..Default::default()
        })
    }

    /// Counts a nonempty allocation and returns its index and whether to fail it.
    fn next(&self) -> (u64, bool) {
        JOB.with(|job| job.set(self.job));
        let index = self.count.fetch_add(1, SeqCst) + 1;
        if self.record_sites {
            self.sites.lock().unwrap().push(caller_site());
        }
        let fail = self.fail_at != 0
            && (index == self.fail_at || (self.persistent && index > self.fail_at));
        if fail {
            self.injected.fetch_add(1, SeqCst);
        }
        (index, fail)
    }

    fn track(&self, address: usize, len: usize, kind: &'static str, index: u64) {
        // Reusing a live address means a buffer was dropped without being freed.
        if self
            .live
            .lock()
            .unwrap()
            .insert(address, (len, kind, index))
            .is_some()
        {
            self.dropped.fetch_add(1, SeqCst);
        }
    }

    fn untrack(&self, address: usize, len: usize) {
        match self.live.lock().unwrap().remove(&address) {
            Some((live_len, _, _)) if live_len == len => {}
            _ => {
                self.bad_frees.fetch_add(1, SeqCst);
            }
        }
    }

    fn leaks(&self) -> Vec<String> {
        let mut leaks: Vec<_> = self
            .live
            .lock()
            .unwrap()
            .values()
            .map(|&(len, kind, index)| format!("#{} {}x{}", index, short_type(kind), len))
            .collect();
        leaks.sort();
        leaks
    }
}

fn short_type(name: &str) -> &str {
    let name = name.split('<').next().unwrap_or(name);
    name.rsplit("::").next().unwrap_or(name)
}

/// Converts a backtrace location to a path in this package's `src/`, without the column.
#[rustversion::since(1.65)]
fn source_location(location: &str) -> Option<String> {
    let manifest_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/");
    let path = location
        .strip_prefix(manifest_dir)
        .or_else(|| location.strip_prefix("./"))
        .unwrap_or(location);
    if !path.starts_with("src/") {
        return None;
    }
    let mut parts = path.rsplitn(3, ':');
    let (_column, line, file) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("{}:{}", file, line))
}

/// Returns the first encoder frame above the allocation helpers.
#[rustversion::since(1.65)]
fn caller_site() -> String {
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    for line in backtrace.lines() {
        let location = match line.trim_start().strip_prefix("at ") {
            Some(location) => location,
            None => continue,
        };
        if let Some(site) = source_location(location) {
            let helper = [
                "src/memory.rs:",
                "src/enc/combined_alloc.rs:",
                "src/ffi/alloc_util.rs:",
            ];
            if !helper.iter().any(|prefix| site.starts_with(prefix)) {
                return site;
            }
        }
    }
    "unknown".into()
}

/// `std::backtrace` is stable from Rust 1.65, so older compilers cannot name the site.
#[rustversion::before(1.65)]
fn caller_site() -> String {
    "unknown".into()
}

struct FailingAlloc(Arc<Tracker>);

impl<T: Clone + Default> Allocator<T> for FailingAlloc {
    type AllocatedMemory = WrapBox<T>;

    fn alloc_cell(&mut self, len: usize) -> WrapBox<T> {
        if len == 0 {
            return WrapBox::default();
        }
        let (index, fail) = self.0.next();
        let len = match (fail, self.0.short) {
            (false, _) => len,
            (true, true) => len - 1,
            (true, false) => 0,
        };
        if len == 0 {
            return WrapBox::default();
        }
        let memory = WrapBox::from(vec![T::default(); len]);
        if mem::size_of::<T>() != 0 {
            let address = memory.slice().as_ptr() as usize;
            self.0.track(address, len, type_name::<T>(), index);
        }
        memory
    }

    fn free_cell(&mut self, memory: WrapBox<T>) {
        if !memory.slice().is_empty() && mem::size_of::<T>() != 0 {
            let address = memory.slice().as_ptr() as usize;
            self.0.untrack(address, memory.slice().len());
        }
    }
}

impl BrotliAlloc for FailingAlloc {}

// The FFI driver's C allocator. The opaque pointer is the Tracker, and each block stores its
// size in a 16-byte header.
extern "C" fn c_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    let tracker = unsafe { &*(opaque as *const Tracker) };
    let (index, fail) = tracker.next();
    if fail {
        return ptr::null_mut();
    }
    unsafe {
        let layout = std::alloc::Layout::from_size_align(size + 16, 16).unwrap();
        let base = std::alloc::alloc_zeroed(layout);
        *(base as *mut usize) = size;
        let block = base.add(16);
        tracker.track(block as usize, size, "ffi", index);
        block as *mut c_void
    }
}

extern "C" fn c_free(opaque: *mut c_void, block: *mut c_void) {
    if block.is_null() {
        return;
    }
    let tracker = unsafe { &*(opaque as *const Tracker) };
    unsafe {
        let base = (block as *mut u8).sub(16);
        let size = *(base as *const usize);
        tracker.untrack(block as usize, size);
        let layout = std::alloc::Layout::from_size_align(size + 16, 16).unwrap();
        std::alloc::dealloc(base, layout);
    }
}

fn ignore_metablock(
    _: &mut PredictionModeContextMap<InputReferenceMut>,
    _: &mut [StaticCommand],
    _: InputPair,
    _: &mut FailingAlloc,
) {
}

// Drivers ------------------------------------------------------------------------------------

#[derive(Clone)]
enum Driver {
    Stream {
        chunk: usize,
        flush: bool,
        out_buf: usize,
        metadata: bool,
    },
    Multi(usize),
    MultiSlice(usize),
    Ffi,
    Writer,
    Reader,
}

impl Driver {
    fn workers(&self) -> usize {
        match *self {
            Driver::Multi(workers) | Driver::MultiSlice(workers) => workers,
            _ => 1,
        }
    }
}

#[derive(Clone)]
struct Case {
    name: String,
    driver: Driver,
    params: BrotliEncoderParams,
    input: Arc<Vec<u8>>,
    dict: Arc<Vec<u8>>,
}

struct Outcome {
    result: Result<Vec<u8>, String>,
    notes: Vec<String>,
}

impl Outcome {
    fn new(result: Result<Vec<u8>, String>) -> Self {
        Outcome {
            result,
            notes: Vec::new(),
        }
    }
}

const PROCESS: BrotliEncoderOperation = BrotliEncoderOperation::BROTLI_OPERATION_PROCESS;
const FLUSH: BrotliEncoderOperation = BrotliEncoderOperation::BROTLI_OPERATION_FLUSH;
const FINISH: BrotliEncoderOperation = BrotliEncoderOperation::BROTLI_OPERATION_FINISH;
const METADATA: BrotliEncoderOperation = BrotliEncoderOperation::BROTLI_OPERATION_EMIT_METADATA;

struct Stream<'a> {
    state: BrotliEncoderStateStruct<FailingAlloc>,
    buffer: Vec<u8>,
    output: &'a mut Vec<u8>,
    steps: u64,
}

impl<'a> Stream<'a> {
    /// Runs `op` over `input[start..end]` until it is consumed and, for FINISH, the stream ends.
    fn run(
        &mut self,
        op: BrotliEncoderOperation,
        input: &[u8],
        start: usize,
        end: usize,
    ) -> Result<(), String> {
        let (mut available_in, mut in_offset) = (end - start, start);
        loop {
            self.steps += 1;
            if self.steps > 20_000_000 {
                return Err("HANG".into());
            }
            let (mut available_out, mut out_offset, mut total_out) = (self.buffer.len(), 0, None);
            let ok = self.state.compress_stream(
                op,
                &mut available_in,
                input,
                &mut in_offset,
                &mut available_out,
                &mut self.buffer,
                &mut out_offset,
                &mut total_out,
                &mut ignore_metablock,
            );
            self.output.extend_from_slice(&self.buffer[..out_offset]);
            if !ok {
                return Err("compress_stream returned false".into());
            }
            let done = match op {
                BrotliEncoderOperation::BROTLI_OPERATION_FINISH => self.state.is_finished(),
                _ => available_in == 0 && !self.state.has_more_output(),
            };
            if done {
                return Ok(());
            }
        }
    }
}

fn drive_stream(alloc: FailingAlloc, case: &Case) -> Outcome {
    let (chunk, flush, out_buf, metadata) = match case.driver {
        Driver::Stream {
            chunk,
            flush,
            out_buf,
            metadata,
        } => (chunk, flush, out_buf, metadata),
        _ => unreachable!(),
    };
    let input = &case.input[..];
    let mut output = Vec::new();
    let mut stream = Stream {
        state: BrotliEncoderStateStruct::new(alloc),
        buffer: vec![0; out_buf],
        output: &mut output,
        steps: 0,
    };
    stream.state.params = case.params.clone();
    if !case.dict.is_empty() {
        stream
            .state
            .set_custom_dictionary(case.dict.len(), &case.dict);
    }
    let result = (|| {
        if metadata {
            let meta = b"some metadata bytes";
            stream.run(METADATA, meta, 0, meta.len())?;
        }
        let mut start = 0usize;
        loop {
            let end = input.len().min(start.saturating_add(chunk));
            if end == input.len() {
                return stream.run(FINISH, input, start, end);
            }
            stream.run(if flush { FLUSH } else { PROCESS }, input, start, end)?;
            start = end;
        }
    })();
    let mut notes = Vec::new();
    if result.is_err() && stream.run(FINISH, &[], 0, 0).is_ok() {
        notes.push("a later FINISH succeeded after the failure".into());
    }
    BrotliEncoderDestroyInstance(&mut stream.state);
    drop(stream);
    Outcome {
        result: result.map(|()| output),
        notes,
    }
}

/// Returns each worker's allocator and frees the hasher it kept.
fn reclaim_workers<J>(
    allocators: Vec<
        SendAlloc<
            brotli::enc::CompressionThreadResult<FailingAlloc>,
            UnionHasher<FailingAlloc>,
            FailingAlloc,
            J,
        >,
    >,
    notes: &mut Vec<String>,
) where
    J: brotli::enc::threading::Joinable<
        brotli::enc::CompressionThreadResult<FailingAlloc>,
        brotli::enc::BrotliEncoderThreadError,
    >,
{
    for (worker, allocator) in allocators.into_iter().enumerate() {
        let placeholder = Tracker::new(0, 0, false, false, false);
        let (mut alloc, mut hasher) =
            allocator.unwrap_or(FailingAlloc(placeholder.clone()), UnionHasher::Uninit);
        if Arc::ptr_eq(&alloc.0, &placeholder) {
            notes.push(format!("worker {} allocator was not returned", worker));
        }
        hasher.free(&mut alloc);
    }
}

fn drive_multi(trackers: &[Arc<Tracker>], case: &Case) -> Outcome {
    let input = &case.input[..];
    let mut owned_input = Owned::new(WrapBox::from(input.to_vec()));
    let mut allocators: Vec<_> = trackers
        .iter()
        .map(|tracker| SendAlloc::new(FailingAlloc(tracker.clone()), UnionHasher::Uninit))
        .collect();
    let mut output = vec![0; BrotliEncoderMaxCompressedSizeMulti(input.len(), trackers.len())];
    let result = compress_multi_no_threadpool(
        &case.params,
        &mut owned_input,
        &mut output,
        &mut allocators[..],
    );
    let mut notes = Vec::new();
    match catch_unwind(AssertUnwindSafe(|| owned_input.view().slice() == input)) {
        Ok(true) => {}
        Ok(false) => notes.push("the owned input changed".into()),
        Err(_) => notes.push("the owned input was not returned".into()),
    }
    reclaim_workers(allocators, &mut notes);
    Outcome {
        result: result
            .map(|written| output[..written].to_vec())
            .map_err(|error| format!("{:?}", error)),
        notes,
    }
}

fn drive_multi_slice(trackers: &[Arc<Tracker>], case: &Case) -> Outcome {
    use brotli::enc::singlethreading::SingleThreadedSpawner;
    use brotli::enc::threading::CompressMultiSlice;
    let input = &case.input[..];
    let mut allocators: Vec<_> = trackers
        .iter()
        .map(|tracker| SendAlloc::new(FailingAlloc(tracker.clone()), UnionHasher::Uninit))
        .collect();
    let mut output = vec![0; BrotliEncoderMaxCompressedSizeMulti(input.len(), trackers.len())];
    let result = CompressMultiSlice(
        &case.params,
        input,
        &mut output,
        &mut allocators[..],
        &mut SingleThreadedSpawner::default(),
    );
    let mut notes = Vec::new();
    reclaim_workers(allocators, &mut notes);
    Outcome {
        result: result
            .map(|written| output[..written].to_vec())
            .map_err(|error| format!("{:?}", error)),
        notes,
    }
}

fn drive_ffi(tracker: &Arc<Tracker>, case: &Case) -> Outcome {
    use brotli::ffi::compressor as ffi;
    let input = &case.input[..];
    let params = &case.params;
    let opaque = Arc::as_ptr(tracker) as *mut c_void;
    let mut notes = Vec::new();
    let result = unsafe {
        let state = ffi::BrotliEncoderCreateInstance(Some(c_alloc), Some(c_free), opaque);
        if state.is_null() {
            return Outcome::new(Err("BrotliEncoderCreateInstance returned null".into()));
        }
        for &(param, value) in &[
            (
                BrotliEncoderParameter::BROTLI_PARAM_QUALITY,
                params.quality as u32,
            ),
            (
                BrotliEncoderParameter::BROTLI_PARAM_LGWIN,
                params.lgwin as u32,
            ),
            (
                BrotliEncoderParameter::BROTLI_PARAM_Q9_5,
                params.q9_5 as u32,
            ),
            (
                BrotliEncoderParameter::BROTLI_METABLOCK_CALLBACK,
                params.log_meta_block as u32,
            ),
            (
                BrotliEncoderParameter::BROTLI_PARAM_STRIDE_DETECTION_QUALITY,
                u32::from(params.stride_detection_quality),
            ),
            (
                BrotliEncoderParameter::BROTLI_PARAM_CDF_ADAPTATION_DETECTION,
                u32::from(params.cdf_adaptation_detection),
            ),
            (
                BrotliEncoderParameter::BROTLI_PARAM_PRIOR_BITMASK_DETECTION,
                u32::from(params.prior_bitmask_detection),
            ),
        ] {
            ffi::BrotliEncoderSetParameter(state, param, value);
        }
        let mut output = Vec::new();
        let mut buffer = vec![0u8; 4096];
        let mut next_in = input.as_ptr();
        let mut available_in = input.len();
        let mut result = Ok(());
        for step in 0.. {
            if step == 20_000_000 {
                result = Err("HANG".to_string());
                break;
            }
            let mut next_out = buffer.as_mut_ptr();
            let mut available_out = buffer.len();
            let mut total_out = 0;
            let ok = ffi::BrotliEncoderCompressStream(
                state,
                ffi::BrotliEncoderOperation::BROTLI_OPERATION_FINISH,
                &mut available_in,
                &mut next_in,
                &mut available_out,
                &mut next_out,
                &mut total_out,
            );
            output.extend_from_slice(&buffer[..buffer.len() - available_out]);
            if ok == 0 {
                result = Err("BrotliEncoderCompressStream returned 0".into());
                break;
            }
            if ffi::BrotliEncoderIsFinished(state) != 0 {
                break;
            }
        }
        if result.is_err() {
            let mut next_out = buffer.as_mut_ptr();
            let mut available_out = buffer.len();
            let (mut available_in, mut next_in, mut total_out) = (0, input.as_ptr(), 0);
            let ok = ffi::BrotliEncoderCompressStream(
                state,
                ffi::BrotliEncoderOperation::BROTLI_OPERATION_FINISH,
                &mut available_in,
                &mut next_in,
                &mut available_out,
                &mut next_out,
                &mut total_out,
            );
            if ok != 0 {
                notes.push("a later FINISH succeeded after the failure".into());
            }
        }
        ffi::BrotliEncoderDestroyInstance(state);
        result.map(|()| output)
    };
    Outcome { result, notes }
}

fn drive_writer(alloc: FailingAlloc, case: &Case) -> Outcome {
    use brotli::enc::writer::CompressorWriterCustomAlloc;
    let mut writer = CompressorWriterCustomAlloc::new(
        Vec::new(),
        WrapBox::from(vec![0u8; 4096]),
        alloc,
        case.params.quality as u32,
        case.params.lgwin as u32,
    );
    for piece in case.input.chunks(3000) {
        if let Err(error) = writer.write_all(piece) {
            return Outcome::new(Err(format!("write: {:?}", error.kind())));
        }
    }
    Outcome::new(
        writer
            .finish()
            .map_err(|error| format!("finish: {:?}", error.kind())),
    )
}

fn drive_reader(alloc: FailingAlloc, case: &Case) -> Outcome {
    use brotli::enc::reader::CompressorReaderCustomAlloc;
    let mut reader = CompressorReaderCustomAlloc::new(
        &case.input[..],
        WrapBox::from(vec![0u8; 4096]),
        alloc,
        case.params.quality as u32,
        case.params.lgwin as u32,
    );
    let mut output = Vec::new();
    Outcome::new(
        reader
            .read_to_end(&mut output)
            .map(|_| output)
            .map_err(|error| format!("read: {:?}", error.kind())),
    )
}

/// Runs `case`, failing allocation `fail_at` (0 for none) of worker `target`.
fn run_case(
    case: &Case,
    job: u64,
    fail_at: u64,
    persistent: bool,
    short: bool,
    record_sites: bool,
    target: usize,
) -> (Outcome, Vec<Arc<Tracker>>) {
    JOB.with(|current| current.set(job));
    let trackers: Vec<_> = (0..case.driver.workers())
        .map(|worker| {
            if worker == target {
                Tracker::new(job, fail_at, persistent, short, record_sites)
            } else {
                Tracker::new(job, 0, false, false, false)
            }
        })
        .collect();
    let outcome = catch_unwind(AssertUnwindSafe(|| match case.driver {
        Driver::Stream { .. } => drive_stream(FailingAlloc(trackers[0].clone()), case),
        Driver::Multi(_) => drive_multi(&trackers, case),
        Driver::MultiSlice(_) => drive_multi_slice(&trackers, case),
        Driver::Ffi => drive_ffi(&trackers[0], case),
        Driver::Writer => drive_writer(FailingAlloc(trackers[0].clone()), case),
        Driver::Reader => drive_reader(FailingAlloc(trackers[0].clone()), case),
    }))
    .unwrap_or_else(|_| Outcome::new(Err("PANIC".into())));
    (outcome, trackers)
}

fn round_trips(case: &Case, compressed: &[u8]) -> Result<(), String> {
    let mut decoded = Vec::new();
    if case.dict.is_empty() {
        brotli_decompressor::BrotliDecompress(&mut &compressed[..], &mut decoded)
    } else {
        brotli_decompressor::BrotliDecompressCustomDict(
            &mut &compressed[..],
            &mut decoded,
            &mut [0u8; 4096],
            &mut [0u8; 4096],
            case.dict.to_vec(),
        )
    }
    .map_err(|error| format!("decode error: {:?}", error.kind()))?;
    if decoded != *case.input {
        return Err("decoded data differs".into());
    }
    Ok(())
}

// Cases --------------------------------------------------------------------------------------

fn noise(len: usize, mut seed: u32) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect()
}

fn testdata(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {}", path.display(), error))
}

fn params(quality: i32, q9_5: bool, lgwin: i32) -> BrotliEncoderParams {
    BrotliEncoderParams {
        quality,
        q9_5,
        lgwin,
        ..Default::default()
    }
}

fn cases() -> Vec<Case> {
    let alice = Arc::new(testdata("alice29.txt"));
    let unicode = Arc::new(testdata("random_then_unicode"));
    let mut mixed = alice[..4000].to_vec();
    mixed.extend(noise(2000, 7));
    mixed.extend(vec![b'a'; 2000]);
    for i in 0u32..600 {
        mixed.extend_from_slice(&i.to_le_bytes());
    }
    mixed.extend_from_slice(&unicode[unicode.len() - 3000..]);
    let mixed = Arc::new(mixed);
    let mut stride = Vec::new();
    for i in 0u32..2500 {
        stride.extend_from_slice(&(i * 3 + (i % 7)).to_le_bytes());
    }
    let stride = Arc::new(stride);
    let alice16k = Arc::new(alice[..16384].to_vec());
    let inputs = vec![
        ("empty", Arc::new(Vec::new())),
        ("one", Arc::new(b"x".to_vec())),
        ("run", Arc::new(vec![b'a'; 3000])),
        ("alice16k", alice16k.clone()),
        ("noise", Arc::new(noise(6000, 1))),
        ("mixed", mixed.clone()),
        ("stride", stride.clone()),
    ];
    let no_dict = Arc::new(Vec::new());
    let dict = Arc::new(alice[20000..28000].to_vec());
    let one_chunk = Driver::Stream {
        chunk: usize::MAX,
        flush: false,
        out_buf: 1 << 16,
        metadata: false,
    };

    let mut cases = Vec::new();
    {
        let mut add = |name: String,
                       driver: &Driver,
                       params: BrotliEncoderParams,
                       input: &Arc<Vec<u8>>,
                       dict: &Arc<Vec<u8>>| {
            cases.push(Case {
                name,
                driver: driver.clone(),
                params,
                input: input.clone(),
                dict: dict.clone(),
            });
        };
        let qualities: Vec<(String, i32, bool)> = (0..12)
            .map(|q| (format!("q{}", q), q, false))
            .chain(Some(("q9.5".to_string(), 10, true)))
            .collect();
        for &(ref q, quality, q9_5) in &qualities {
            for &(ref name, ref input) in &inputs {
                let p = params(quality, q9_5, 22);
                add(
                    format!("stream/{}/{}", q, name),
                    &one_chunk,
                    p,
                    input,
                    &no_dict,
                );
            }
            // Small window, chunked with flushes, tiny output buffer, leading metadata.
            let driver = Driver::Stream {
                chunk: 1000,
                flush: true,
                out_buf: 31,
                metadata: true,
            };
            let p = params(quality, q9_5, 10);
            add(
                format!("stream-flush/{}/mixed/lgwin10", q),
                &driver,
                p,
                &mixed,
                &no_dict,
            );
            // Input larger than the window: the ring buffer wraps across many meta-blocks.
            let driver = Driver::Stream {
                chunk: 7000,
                flush: false,
                out_buf: 4096,
                metadata: false,
            };
            let p = params(quality, q9_5, 16);
            add(
                format!("stream/{}/alice/lgwin16", q),
                &driver,
                p,
                &alice,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(
                format!("dict/{}/alice16k", q),
                &one_chunk,
                p,
                &alice16k,
                &dict,
            );
            let p = params(quality, q9_5, 10);
            add(
                format!("dict/{}/alice16k/lgwin10", q),
                &one_chunk,
                p,
                &alice16k,
                &dict,
            );
            let mut p = params(quality, q9_5, 22);
            p.mode = BrotliEncoderMode::BROTLI_MODE_TEXT;
            add(
                format!("stream/{}/mixed/text", q),
                &one_chunk,
                p,
                &mixed,
                &no_dict,
            );
            let mut p = params(quality, q9_5, 26);
            p.large_window = true;
            p.mode = BrotliEncoderMode::BROTLI_MODE_FONT;
            add(
                format!("stream/{}/mixed/font-large-window", q),
                &one_chunk,
                p,
                &mixed,
                &no_dict,
            );
            let mut p = params(quality, q9_5, 22);
            p.catable = true;
            p.appendable = true;
            p.magic_number = true;
            p.byte_align = true;
            add(
                format!("stream/{}/mixed/catable", q),
                &one_chunk,
                p,
                &mixed,
                &no_dict,
            );
            // Meta-block logging with the stride, entropy, and prior analyses enabled.
            for &stride_quality in &[1u8, 3] {
                let mut p = params(quality, q9_5, 22);
                p.log_meta_block = true;
                p.stride_detection_quality = stride_quality;
                p.high_entropy_detection_quality = 1;
                p.cdf_adaptation_detection = 1;
                p.prior_bitmask_detection = 1;
                let name = format!("stream/{}/stride/log-stride{}", q, stride_quality);
                add(name, &one_chunk, p, &stride, &no_dict);
            }
            for &workers in &[2, 3] {
                for &reuse in &[false, true] {
                    let mut p = params(quality, q9_5, 16);
                    p.favor_cpu_efficiency = reuse;
                    let name = format!("multi{}/{}/mixed/reuse-{}", workers, q, reuse);
                    add(name, &Driver::Multi(workers), p, &mixed, &no_dict);
                }
            }
            let p = params(quality, q9_5, 16);
            add(
                format!("multi-slice2/{}/mixed", q),
                &Driver::MultiSlice(2),
                p,
                &mixed,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(
                format!("ffi/{}/mixed", q),
                &Driver::Ffi,
                p,
                &mixed,
                &no_dict,
            );
            let mut p = params(quality, q9_5, 22);
            p.log_meta_block = true;
            p.stride_detection_quality = 3;
            p.cdf_adaptation_detection = 1;
            p.prior_bitmask_detection = 1;
            add(
                format!("ffi/{}/stride/log", q),
                &Driver::Ffi,
                p,
                &stride,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(
                format!("writer/{}/mixed", q),
                &Driver::Writer,
                p,
                &mixed,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(
                format!("reader/{}/mixed", q),
                &Driver::Reader,
                p,
                &mixed,
                &no_dict,
            );
        }

        // Inputs that reach rarely taken growth branches.
        let mut p = params(4, false, 22);
        p.size_hint = 2 << 20; // Selects the H54 hasher.
        add("big/q4/h54/mixed".into(), &one_chunk, p, &mixed, &no_dict);
        // Random two-letter text: about log2(distance) matches per position, more than Zopfli's
        // initial four per byte.
        let binary: Vec<u8> = noise(48 * 1024, 3)
            .iter()
            .map(|byte| if byte & 1 == 0 { b'a' } else { b'b' })
            .collect();
        let binary = Arc::new(binary);
        // Blocks drawn from 128 disjoint two-symbol alphabets: more distinct block histograms
        // than the clustering buffers start with.
        let bits = noise(400 * 1024, 5);
        let mut alphabets = Vec::new();
        for round in 0..3u32 {
            for block in 0..128u32 {
                let alphabet = (block * 37 + round * 11) % 128;
                for &bit in &bits[alphabets.len()..alphabets.len() + 900] {
                    alphabets.push((2 * alphabet) as u8 + (bit & 1));
                }
            }
        }
        let alphabets = Arc::new(alphabets);
        for &(q, quality, q9_5) in &[
            ("q5", 5, false),
            ("q9", 9, false),
            ("q9.5", 10, true),
            ("q10", 10, false),
            ("q11", 11, false),
        ] {
            let p = params(quality, q9_5, 22);
            add(
                format!("big/{}/binary", q),
                &one_chunk,
                p,
                &binary,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(
                format!("big/{}/alphabets", q),
                &one_chunk,
                p,
                &alphabets,
                &no_dict,
            );
        }
        for &(q, quality, q9_5) in &[("q9.5", 10, true), ("q10", 10, false), ("q11", 11, false)] {
            let p = params(quality, q9_5, 22);
            add(
                format!("big/{}/unicode", q),
                &one_chunk,
                p,
                &unicode,
                &no_dict,
            );
            let p = params(quality, q9_5, 22);
            add(format!("big/{}/alice", q), &one_chunk, p, &alice, &no_dict);
        }
    }
    cases
}

// Modes --------------------------------------------------------------------------------------

fn selected(filter: &str) -> Vec<Case> {
    cases()
        .into_iter()
        .filter(|case| case.name.contains(filter))
        .collect()
}

fn equiv(filter: &str) -> i32 {
    let mut status = 0;
    for case in selected(filter) {
        let (outcome, trackers) = run_case(&case, 1, 0, false, false, false, 0);
        let leaks: usize = trackers.iter().map(|tracker| tracker.leaks().len()).sum();
        let (verdict, compressed) = match outcome.result {
            Ok(compressed) => match round_trips(&case, &compressed) {
                Ok(()) if leaks == 0 => ("ok".to_string(), compressed),
                Ok(()) => (format!("{} leaked buffers", leaks), compressed),
                Err(error) => (error, compressed),
            },
            Err(error) => (error, Vec::new()),
        };
        if verdict != "ok" {
            status = 1;
        }
        let hex: String = compressed
            .iter()
            .map(|byte| format!("{:02x}", byte))
            .collect();
        println!("{}\t{}\t{}", case.name, verdict, hex);
    }
    status
}

/// Returns, per case and worker, the call site of each allocation in order.
fn record_sites(cases: &[Case]) -> HashMap<(usize, usize), Vec<String>> {
    let mut sites = HashMap::new();
    for (index, case) in cases.iter().enumerate() {
        for worker in 0..case.driver.workers() {
            let (_, trackers) = run_case(case, 1, 0, false, false, true, worker);
            let recorded = trackers[worker].sites.lock().unwrap().clone();
            sites.insert((index, worker), recorded);
        }
    }
    sites
}

fn sites(filter: &str) -> i32 {
    let cases = selected(filter);
    let mut by_site: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for ((index, _), recorded) in record_sites(&cases) {
        for site in recorded {
            by_site.entry(site).or_default().insert(&cases[index].name);
        }
    }
    for (site, names) in by_site {
        let examples: Vec<_> = names.iter().take(3).cloned().collect();
        println!("{}\t{} cases\t{}", site, names.len(), examples.join(","));
    }
    0
}

/// Lists the allocation calls in the encoder sources, as `path:line`.
fn allocation_calls() -> BTreeSet<String> {
    fn visit(dir: &Path, root: &Path, calls: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if relative != "src/bin" {
                    visit(&path, root, calls);
                }
                continue;
            }
            // Test code, benchmarks, and the helpers themselves are not encoder call sites.
            let skip = ["test.rs", "benchmark.rs"].contains(&file_name.as_str())
                || relative == "src/memory.rs"
                || !file_name.ends_with(".rs");
            if skip {
                continue;
            }
            for (number, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
                let code = line.trim_start();
                let is_call = code.contains("try_alloc_cell(")
                    || code.contains("try_alloc_cell::<")
                    || code.contains("try_copy_slice(");
                if is_call && !code.starts_with("//") && !code.contains("fn try_") {
                    calls.insert(format!("{}:{}", relative, number + 1));
                }
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut calls = BTreeSet::new();
    visit(&root.join("src"), root, &mut calls);
    calls
}

fn coverage() -> i32 {
    let cases = cases();
    let reached: BTreeSet<String> = record_sites(&cases)
        .into_iter()
        .flat_map(|(_, s)| s)
        .collect();
    if reached.iter().all(|site| site == "unknown") {
        eprintln!(
            "no source lines in backtraces; use Rust 1.65 or later, with line info and without LTO"
        );
        return 2;
    }
    let calls = allocation_calls();
    let unreached: Vec<_> = calls.difference(&reached).collect();
    for site in &unreached {
        println!("unreached\t{}", site);
    }
    for site in reached.difference(&calls) {
        println!("reached, not a try_alloc_cell call\t{}", site);
    }
    eprintln!(
        "{} of {} allocation calls reached by {} cases",
        calls.len() - unreached.len(),
        calls.len(),
        cases.len()
    );
    0
}

struct Job {
    case: usize,
    worker: usize,
    fail_at: u64,
    persistent: bool,
    short: bool,
}

impl Job {
    fn mode(&self) -> &'static str {
        match (self.persistent, self.short) {
            (true, _) => "persistent",
            (_, true) => "short",
            _ => "once",
        }
    }
}

/// Returns the problems with one injected failure, as (kind, detail) pairs.
fn check(case: &Case, job_id: u64, job: &Job, panics: &PanicLog) -> Vec<(&'static str, String)> {
    let (outcome, trackers) = run_case(
        case,
        job_id,
        job.fail_at,
        job.persistent,
        job.short,
        false,
        job.worker,
    );
    let mut problems = Vec::new();
    for (id, message) in panics.lock().unwrap().iter() {
        if *id == job_id {
            problems.push(("PANIC", message.clone()));
        }
    }
    match outcome.result {
        Ok(ref compressed) => match round_trips(case, compressed) {
            Err(error) => problems.push(("CORRUPT", format!("reported success; {}", error))),
            Ok(()) if trackers[job.worker].injected.load(SeqCst) > 0 => {
                problems.push(("SWALLOWED", "reported success after a failure".into()))
            }
            Ok(()) => {}
        },
        Err(ref error) if error == "PANIC" && problems.is_empty() => {
            problems.push(("PANIC", "no panic message recorded".into()))
        }
        Err(ref error) if error.starts_with("HANG") => problems.push(("HANG", error.clone())),
        Err(_) => {}
    }
    for note in outcome.notes {
        problems.push(("STATE", note));
    }
    for tracker in &trackers {
        let leaks = tracker.leaks();
        if !leaks.is_empty() {
            problems.push(("LEAK", leaks.join(" ")));
        }
        let bad_frees = tracker.bad_frees.load(SeqCst);
        if bad_frees > 0 {
            problems.push((
                "BAD-FREE",
                format!("{} frees of unknown buffers", bad_frees),
            ));
        }
        let dropped = tracker.dropped.load(SeqCst);
        if dropped > 0 {
            problems.push((
                "DROPPED",
                format!("{} buffers dropped without free_cell", dropped),
            ));
        }
    }
    problems
}

fn sweep(filter: &str, panics: &'static PanicLog) -> i32 {
    let cases = selected(filter);
    let sites = record_sites(&cases);
    let mut problems = Vec::new();
    let mut jobs = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        for worker in 0..case.driver.workers() {
            let (outcome, trackers) = run_case(case, 1, 0, false, false, false, worker);
            let baseline = outcome
                .result
                .and_then(|compressed| round_trips(case, &compressed));
            if let Err(error) = baseline {
                problems.push(format!("BASELINE\t{}\tw{}\t{}", case.name, worker, error));
            }
            for tracker in &trackers {
                let leaks = tracker.leaks();
                if !leaks.is_empty() {
                    problems.push(format!("BASELINE-LEAK\t{}\t{}", case.name, leaks.join(" ")));
                }
            }
            for fail_at in 1..=trackers[worker].count.load(SeqCst) {
                for &(persistent, short) in &[(false, false), (true, false), (false, true)] {
                    jobs.push(Job {
                        case: index,
                        worker,
                        fail_at,
                        persistent,
                        short,
                    });
                }
            }
        }
    }
    let threads = env::var("THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .or_else(|| thread::available_parallelism().ok().map(|n| n.get()))
        .unwrap_or(4);
    eprintln!(
        "{} cases, {} injected failures, {} threads",
        cases.len(),
        jobs.len(),
        threads
    );
    // Owned threads sharing through Arc, since thread::scope needs Rust 1.63.
    let shared = Arc::new((cases, sites, jobs));
    let next = Arc::new(AtomicUsize::new(0));
    let found = Arc::new(Mutex::new(Vec::new()));
    let workers: Vec<_> = (0..threads)
        .map(|_| {
            let (shared, next, found) = (shared.clone(), next.clone(), found.clone());
            thread::spawn(move || {
                let (cases, sites, jobs) = &*shared;
                loop {
                    let index = next.fetch_add(1, SeqCst);
                    let job = match jobs.get(index) {
                        Some(job) => job,
                        None => break,
                    };
                    // Job ids start at 2: 0 is unattributed and 1 is the baseline runs.
                    let job_problems = check(&cases[job.case], index as u64 + 2, job, panics);
                    let site = sites
                        .get(&(job.case, job.worker))
                        .and_then(|sites| sites.get(job.fail_at as usize - 1))
                        .map_or("unknown", |site| site.as_str());
                    for (kind, detail) in job_problems {
                        found.lock().unwrap().push(format!(
                            "{}\t{}\tw{}\t#{}\t{}\t{}\t{}",
                            kind,
                            cases[job.case].name,
                            job.worker,
                            job.fail_at,
                            job.mode(),
                            site,
                            detail
                        ));
                    }
                }
            })
        })
        .collect();
    // Like thread::scope, join every thread before reporting a panicked one.
    let joined: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
    if joined.iter().any(|result| result.is_err()) {
        panic!("a sweep thread panicked");
    }
    problems.extend(found.lock().unwrap().drain(..));
    for (id, message) in panics.lock().unwrap().iter() {
        if *id < 2 {
            problems.push(format!("PANIC\toutside an injected run\t{}", message));
        }
    }
    for problem in &problems {
        println!("{}", problem);
    }
    eprintln!("{} problems", problems.len());
    if problems.is_empty() {
        0
    } else {
        1
    }
}

fn main() {
    // Lives for the whole run: the hook and every sweep thread hold it.
    let panics: &'static PanicLog = Box::leak(Box::new(Mutex::new(Vec::new())));
    panic::set_hook(Box::new(move |info| {
        let job = JOB.with(|job| job.get());
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_default();
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .map(|message| message.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        panics
            .lock()
            .unwrap()
            .push((job, format!("{} at {}", message, location)));
    }));
    let args: Vec<String> = env::args().skip(1).collect();
    let filter = args.get(1).map_or("", |filter| filter.as_str());
    let status = match args.first().map(|mode| mode.as_str()) {
        Some("sweep") => sweep(filter, panics),
        Some("coverage") => coverage(),
        Some("sites") => sites(filter),
        Some("equiv") => equiv(filter),
        _ => {
            eprintln!("usage: alloc_sweep sweep|coverage|sites|equiv [FILTER]");
            2
        }
    };
    std::io::stdout().flush().unwrap();
    process::exit(status);
}
