use core::mem::MaybeUninit;

use crate::lib::common::error_private::Error;
pub const HIST_WKSP_SIZE_U32: usize = 1024;
pub const HIST_WKSP_SIZE: usize = HIST_WKSP_SIZE_U32.wrapping_mul(size_of::<core::ffi::c_uint>());
pub const HIST_FAST_THRESHOLD: usize = 1500;

#[derive(Debug, Clone, Copy, PartialEq)]
enum CheckInput {
    Trust,
    CheckMaxSymbolValue,
}

pub fn HIST_add(count: &mut [core::ffi::c_uint; 256], src: &[u8]) {
    for &byte in src {
        count[usize::from(byte)] += 1;
    }
}

pub fn HIST_count_simple<'a>(
    count: &'a mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    src: &[u8],
) -> (core::ffi::c_uint, &'a mut [core::ffi::c_uint]) {
    let mut maxSymbolValue = *maxSymbolValuePtr;
    let mut largestCount = 0;

    let len = usize::from(maxSymbolValue) + 1;
    let (count, rest) = count.split_at_mut(len);

    // FIXME: This is here just to match C, ideally we'd get rid of it eventually.
    rest.fill(MaybeUninit::new(0u32));

    let mut counts = [0; 256];
    for &byte in src {
        counts[usize::from(byte)] += 1;
    }

    let count = count.write_copy_of_slice(&counts[..len]);

    if src.is_empty() {
        *maxSymbolValuePtr = 0;
        return (0, &mut count[..1]);
    }

    // `src` is non-empty, so (assuming no symbol exceeds `maxSymbolValue`, which this
    // variant deliberately does not check) at least one symbol has a non-zero count
    while counts[usize::from(maxSymbolValue)] == 0 {
        maxSymbolValue -= 1;
    }
    *maxSymbolValuePtr = maxSymbolValue;

    for &c in &counts[..usize::from(maxSymbolValue) + 1] {
        largestCount = Ord::max(largestCount, c);
    }

    (largestCount, &mut count[..usize::from(maxSymbolValue) + 1])
}

/// Store histogram into 4 intermediate tables, recombined at the end.
/// this design makes better use of OoO cpus,
/// and is noticeably faster when some values are heavily repeated.
/// But it needs some additional workspace for intermediate tables,
/// which it zeroes before counting into them.
///
/// # Returns
///
/// largest histogram frequency and the initialized count table up to the new
/// `*maxSymbolValuePtr`, or an error code (notably when histogram's alphabet is larger
/// than *maxSymbolValuePtr)
fn HIST_count_parallel_wksp<'a>(
    count: &'a mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    source: &[u8],
    check: CheckInput,
    workSpace: &mut [MaybeUninit<u32>; HIST_WKSP_SIZE_U32],
) -> Result<(core::ffi::c_uint, &'a mut [core::ffi::c_uint]), Error> {
    let countSize = usize::from(*maxSymbolValuePtr) + 1;
    let mut max = 0;

    // safety checks
    if source.is_empty() {
        let count = count[..countSize].write_copy_of_slice(&[0; 256][..countSize]);
        *maxSymbolValuePtr = 0;
        return Ok((0, &mut count[..1]));
    }

    let workSpace = workSpace.write_copy_of_slice(&[0; HIST_WKSP_SIZE_U32]);
    let ([Counting1, Counting2, Counting3, Counting4], &mut []) = workSpace.as_chunks_mut::<256>()
    else {
        unreachable!()
    };

    // by stripes of 16 bytes
    let (stripes, rest) = source.as_chunks::<16>();
    for stripe in stripes {
        for &[c0, c1, c2, c3] in stripe.as_chunks::<4>().0 {
            Counting1[usize::from(c0)] += 1;
            Counting2[usize::from(c1)] += 1;
            Counting3[usize::from(c2)] += 1;
            Counting4[usize::from(c3)] += 1;
        }
    }

    // finish last symbols
    for &byte in rest {
        Counting1[usize::from(byte)] += 1;
    }

    for s in 0..256 {
        Counting1[s] += Counting2[s] + Counting3[s] + Counting4[s];
        max = Ord::max(max, Counting1[s]);
    }

    // `source` is non-empty, so at least one symbol has a non-zero count
    let mut maxSymbolValue = u8::MAX;
    let mut it = Counting1.iter().rev();
    while let Some(0) = it.next() {
        maxSymbolValue -= 1;
    }

    if check != CheckInput::Trust && maxSymbolValue > *maxSymbolValuePtr {
        return Err(Error::maxSymbolValue_tooSmall);
    }
    *maxSymbolValuePtr = maxSymbolValue;
    let count = count[..countSize].write_copy_of_slice(&Counting1[..countSize]);

    Ok((max, &mut count[..usize::from(maxSymbolValue) + 1]))
}

/// Same as [`HIST_countFast`], but using an externally provided scratch buffer.
pub fn HIST_countFast_wksp<'a>(
    count: &'a mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    source: &[u8],
    workSpace: &mut [MaybeUninit<u32>; HIST_WKSP_SIZE_U32],
) -> (core::ffi::c_uint, &'a mut [core::ffi::c_uint]) {
    if source.len() < HIST_FAST_THRESHOLD {
        // heuristic threshold
        return HIST_count_simple(count, maxSymbolValuePtr, source);
    }

    let Ok(result) = HIST_count_parallel_wksp(
        count,
        maxSymbolValuePtr,
        source,
        CheckInput::Trust,
        workSpace,
    ) else {
        unreachable!("only `CheckInput::CheckMaxSymbolValue` can fail")
    };
    result
}

/// Same as [`HIST_count`], but using an externally provided scratch buffer.
pub fn HIST_count_wksp<'a>(
    count: &'a mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    source: &[u8],
    workSpace: &mut [MaybeUninit<u32>; HIST_WKSP_SIZE_U32],
) -> Result<(core::ffi::c_uint, &'a mut [core::ffi::c_uint]), Error> {
    if *maxSymbolValuePtr < u8::MAX {
        return HIST_count_parallel_wksp(
            count,
            maxSymbolValuePtr,
            source,
            CheckInput::CheckMaxSymbolValue,
            workSpace,
        );
    }

    *maxSymbolValuePtr = u8::MAX;
    Ok(HIST_countFast_wksp(
        count,
        maxSymbolValuePtr,
        source,
        workSpace,
    ))
}

/// Fast variant: does not check that `source` only contains symbols up to
/// `*maxSymbolValuePtr`, and panics if it does not.
pub fn HIST_countFast(
    count: &mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    source: &[u8],
) -> core::ffi::c_uint {
    let mut tmpCounters = [MaybeUninit::uninit(); HIST_WKSP_SIZE_U32];
    HIST_countFast_wksp(count, maxSymbolValuePtr, source, &mut tmpCounters).0
}

pub fn HIST_count(
    count: &mut [MaybeUninit<core::ffi::c_uint>],
    maxSymbolValuePtr: &mut u8,
    src: &[u8],
) -> Result<core::ffi::c_uint, Error> {
    let mut tmpCounters = [MaybeUninit::uninit(); HIST_WKSP_SIZE_U32];
    HIST_count_wksp(count, maxSymbolValuePtr, src, &mut tmpCounters).map(|(largest, _)| largest)
}
