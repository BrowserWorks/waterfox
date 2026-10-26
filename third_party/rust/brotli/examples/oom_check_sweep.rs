extern crate alloc_stdlib;
extern crate brotli;

use std::cell::Cell;
use std::error::Error;
use std::ffi::OsStr;
use std::io::Write;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::{env, fs, io, mem, process};

use alloc_stdlib::heap_alloc::WrapBox;
use brotli::enc::backward_references::UnionHasher;
use brotli::enc::{
    compress_multi_no_threadpool, BrotliAlloc, BrotliEncoderMaxCompressedSizeMulti,
    BrotliEncoderParams, BrotliEncoderThreadError, Owned, SendAlloc, StandardAlloc,
};
use brotli::{Allocator, CheckedAllocator};

const WORKERS: usize = 2;
// What each worker prints when its countdown wins the race.
const WORKER_NAMES: [&str; WORKERS] = ["even thread", "odd thread"];
const QUALITY_ERROR: &str = "quality must be an integer from 0 to 11 or 9.5";
const USAGE: &str = "oom_check_sweep [--count-only] [-q LEVEL | --quality LEVEL] <file> <even-countdown> <odd-countdown>\n\
    LEVEL is an integer from 0 to 11 or 9.5. The default is 11. Example: -q9.5.\n\
    Prints the winner to stderr and fails its allocation. A zero countdown is disabled.\n\
    Use --count-only to keep the allocation and write compressed data to stdout.";

thread_local! {
    static ALLOCATIONS_LEFT: Cell<Option<u64>> = Cell::new(None);
}

struct Race {
    start: Barrier,
    countdowns: [AtomicU64; WORKERS],
    announced: Mutex<bool>,
    fail_on_winner: bool,
}

impl Race {
    fn tick(&self, worker: usize, previous: u64) -> bool {
        if previous > 1 {
            self.countdowns[worker].fetch_sub(1, Ordering::Relaxed);
            return false;
        }

        // Decide the winner in the same critical section as the decrement to zero.
        let mut announced = self.announced.lock().unwrap();
        self.countdowns[worker].fetch_sub(1, Ordering::Relaxed);
        if !*announced {
            *announced = true;
            drop(announced);
            eprintln!("{}", WORKER_NAMES[worker]);
            return true;
        }
        false
    }
}

struct ShortAllocation;

struct RaceAllocator {
    worker: usize,
    race: Arc<Race>,
    inner: CheckedAllocator<StandardAlloc>,
}

impl<T: Clone + Default> Allocator<T> for RaceAllocator {
    type AllocatedMemory = WrapBox<T>;

    fn alloc_cell(&mut self, len: usize) -> Self::AllocatedMemory {
        let memory = if len == 0 || mem::size_of::<T>() == 0 {
            self.inner.try_alloc_cell(len).unwrap_or_default()
        } else {
            ALLOCATIONS_LEFT.with(|left| {
                // Each worker owns one countdown. Start both at their first allocation.
                let previous = left.get().unwrap_or_else(|| {
                    self.race.start.wait();
                    self.race.countdowns[self.worker].load(Ordering::Relaxed)
                });
                let memory = self.inner.try_alloc_cell(len).unwrap_or_default();
                left.set(Some(previous.saturating_sub(1)));
                if previous != 0
                    && self.race.tick(self.worker, previous)
                    && self.race.fail_on_winner
                {
                    WrapBox::default()
                } else {
                    memory
                }
            })
        };
        memory
    }

    fn free_cell(&mut self, memory: Self::AllocatedMemory) {
        self.inner.free_cell::<T>(memory);
    }
}

impl BrotliAlloc for RaceAllocator {}

fn countdown(arg: &OsStr) -> Result<u64, Box<dyn Error>> {
    Ok(arg.to_str().ok_or("expected a u64 countdown")?.parse()?)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (fail_on_winner, args) = match args.as_slice() {
        [flag, rest @ ..] if flag == "--count-only" => (false, rest),
        args => (true, args),
    };
    let (quality, args) = match args {
        [flag, value, rest @ ..] if flag == "-q" || flag == "--quality" => {
            (Some(value.to_str().ok_or(QUALITY_ERROR)?), rest)
        }
        [flag, rest @ ..] => {
            let quality = flag.to_str().and_then(|flag| {
                flag.strip_prefix("--quality=")
                    .or_else(|| flag.strip_prefix("-q"))
            });
            match quality {
                Some(value) => (Some(value), rest),
                None => (None, args),
            }
        }
        [] => (None, args),
    };
    let args = match args {
        [separator, rest @ ..] if separator == "--" => rest,
        args => args,
    };
    let (file, even, odd) = match args {
        [help] if help == "--help" || help == "-h" => {
            println!("{USAGE}");
            return Ok(());
        }
        [file, even, odd] => (file, countdown(even)?, countdown(odd)?),
        _ => return Err(USAGE.into()),
    };

    let mut params = BrotliEncoderParams::default();
    match quality {
        Some("9.5") => {
            params.quality = 10;
            params.q9_5 = true;
        }
        Some(level) => {
            params.quality = level
                .parse::<i32>()
                .ok()
                .filter(|level| (0..=11).contains(level))
                .ok_or(QUALITY_ERROR)?;
        }
        None => {}
    }

    let input = fs::read(file)?;
    let mut output = vec![0; BrotliEncoderMaxCompressedSizeMulti(input.len(), WORKERS)];
    let mut input = Owned::new(WrapBox::from(input));
    let race = Arc::new(Race {
        start: Barrier::new(WORKERS),
        countdowns: [AtomicU64::new(even), AtomicU64::new(odd)],
        announced: Mutex::new(false),
        fail_on_winner,
    });
    let allocator = |worker| {
        SendAlloc::new(
            RaceAllocator {
                worker,
                race: Arc::clone(&race),
                inner: CheckedAllocator(StandardAlloc::default()),
            },
            UnionHasher::Uninit,
        )
    };
    // The last worker runs on this thread. A spawned worker's unwind instead
    // arrives in ThreadExecError after the compressor joins the workers.
    let result = catch_unwind(AssertUnwindSafe(|| {
        compress_multi_no_threadpool(
            &params,
            &mut input,
            &mut output,
            &mut [allocator(0), allocator(1)],
        )
    }));
    let written = match result {
        Err(payload) | Ok(Err(BrotliEncoderThreadError::ThreadExecError(payload)))
            if payload.is::<ShortAllocation>() =>
        {
            return Err("compression stopped after an allocation returned too few elements".into());
        }
        Ok(result) => result.map_err(|error| format!("compression failed ({error:?})"))?,
        Err(payload) => resume_unwind(payload),
    };
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    writer.write_all(&output[..written])?;
    writer.flush()?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        process::exit(1);
    }
}
