use alloc::boxed::Box;
use alloc::vec;
use core::mem::MaybeUninit;
use std::time::Instant;

use crate::lib::common::error_private::{ERR_isError, Error};
use crate::lib::common::mem::MEM_64bits;
use crate::lib::common::pool::{POOL_create, POOL_free};
use crate::lib::compress::zstd_compress_internal::ZSTD_hash64Ptr;
use crate::lib::dictBuilder::cover::{
    COVER_best_finish, COVER_best_start, COVER_best_t, COVER_best_wait, COVER_computeEpochs,
    COVER_dictSelectionError, COVER_segment_t, COVER_selectDict, COVER_warnOnSmallCorpus,
};
use crate::lib::dictBuilder::display::Display;
use crate::lib::dictBuilder::zdict::finalize_dictionary;
use crate::lib::zdict::experimental::{
    ZDICT_cover_params_t, ZDICT_fastCover_params_t, ZDICT_DICTSIZE_MIN,
};
use crate::ZDICT_params_t;

#[derive(Debug, Copy, Clone, Default)]
#[repr(C)]
struct FASTCOVER_accel_t {
    finalize: core::ffi::c_uint,
    skip: core::ffi::c_uint,
}

#[repr(C)]
#[derive(Debug, Default)]
struct FASTCOVER_ctx_t<'a> {
    samples: &'a [u8],
    offsets: Box<[usize]>,
    samplesSizes: &'a [usize],
    nbSamples: usize,
    nbTrainSamples: usize,
    nbTestSamples: usize,
    nbDmers: usize,
    freqs: Box<[u32]>,
    d: core::ffi::c_uint,
    f: core::ffi::c_uint,
    accelParams: FASTCOVER_accel_t,
    display: Display,
}

#[repr(C)]
struct FASTCOVER_tryParameters_data_t<'a, 'b> {
    ctx: &'b FASTCOVER_ctx_t<'a>,
    best: &'b COVER_best_t,
    dictBufferCapacity: usize,
    parameters: ZDICT_cover_params_t,
}

/// There are 32-bit indexes used to ref samples, so limit samples size to 4GB
/// on 64-bit builds.
/// For 32-bit builds we choose 1 GB: most 32-bit platforms have 2GB user-mode
/// addressable space and we allocate a large contiguous buffer, so 1GB is
/// already a high limit.
const FASTCOVER_MAX_SAMPLES_SIZE: usize = if MEM_64bits() { u32::MAX as _ } else { 1 << 30 };
const FASTCOVER_MAX_F: core::ffi::c_uint = 31;
const FASTCOVER_MAX_ACCEL: core::ffi::c_uint = 10;
const FASTCOVER_DEFAULT_SPLITPOINT: core::ffi::c_double = 0.75f64;
const DEFAULT_F: core::ffi::c_uint = 20;
const DEFAULT_ACCEL: core::ffi::c_uint = 1;

fn FASTCOVER_hashPtrToIndex(p: &[u8; 8], f: u32, d: core::ffi::c_uint) -> usize {
    match d {
        6 => ZSTD_hash64Ptr::<6>(p, f),
        _ => ZSTD_hash64Ptr::<8>(p, f),
    }
}

static FASTCOVER_defaultAccelParameters: [FASTCOVER_accel_t; 11] = {
    const fn accel(finalize: core::ffi::c_uint, skip: core::ffi::c_uint) -> FASTCOVER_accel_t {
        FASTCOVER_accel_t { finalize, skip }
    }

    [
        accel(100, 0),
        accel(100, 0),
        accel(50, 1),
        accel(34, 2),
        accel(25, 3),
        accel(20, 4),
        accel(17, 5),
        accel(14, 6),
        accel(13, 7),
        accel(11, 8),
        accel(10, 9),
    ]
};

impl FASTCOVER_ctx_t<'_> {
    fn select_segment(
        &self,
        freqs: &mut [u32],
        begin: u32,
        end: u32,
        parameters: ZDICT_cover_params_t,
        segmentFreqs: &mut [u16],
    ) -> COVER_segment_t {
        let k = parameters.k;
        let d = parameters.d;
        let samples = self.samples;
        let f = self.f;
        let dmersInK = k.wrapping_sub(d).wrapping_add(1);
        let mut bestSegment = COVER_segment_t::default();
        let mut activeSegment = COVER_segment_t {
            begin,
            end: begin,
            score: 0,
        };
        for pos in begin..end {
            let idx = FASTCOVER_hashPtrToIndex(
                self.samples[pos as usize..][..8].try_into().unwrap(),
                f,
                d,
            );
            if segmentFreqs[idx] == 0 {
                activeSegment.score = activeSegment.score.wrapping_add(freqs[idx]);
            }
            activeSegment.end = pos.wrapping_add(1);
            segmentFreqs[idx] += 1;
            if activeSegment.end.wrapping_sub(activeSegment.begin) == dmersInK.wrapping_add(1) {
                let delIndex = FASTCOVER_hashPtrToIndex(
                    samples[activeSegment.begin as usize..][..8]
                        .try_into()
                        .unwrap(),
                    f,
                    d,
                );
                segmentFreqs[delIndex] -= 1;
                if segmentFreqs[delIndex] == 0 {
                    activeSegment.score = activeSegment.score.wrapping_sub(freqs[delIndex]);
                }
                activeSegment.begin = activeSegment.begin.wrapping_add(1);
            }
            if activeSegment.score > bestSegment.score {
                bestSegment = activeSegment;
            }
        }
        for pos in activeSegment.begin..end {
            let delIndex =
                FASTCOVER_hashPtrToIndex(samples[pos as usize..][..8].try_into().unwrap(), f, d);
            segmentFreqs[delIndex] -= 1;
        }
        for pos in bestSegment.begin..bestSegment.end {
            let i =
                FASTCOVER_hashPtrToIndex(samples[pos as usize..][..8].try_into().unwrap(), f, d);
            freqs[i] = 0;
        }
        bestSegment
    }
}

fn FASTCOVER_checkParameters(
    parameters: ZDICT_cover_params_t,
    maxDictSize: usize,
    f: core::ffi::c_uint,
    accel: core::ffi::c_uint,
) -> bool {
    if parameters.d == 0 || parameters.k == 0 {
        return false;
    }
    if parameters.d != 6 && parameters.d != 8 {
        return false;
    }
    if parameters.k as usize > maxDictSize {
        return false;
    }
    if parameters.d > parameters.k {
        return false;
    }
    if f > FASTCOVER_MAX_F || f == 0 {
        return false;
    }
    if parameters.splitPoint <= 0.0 || parameters.splitPoint > 1.0 {
        return false;
    }
    if accel > 10 || accel == 0 {
        return false;
    }

    true
}

impl<'a> FASTCOVER_ctx_t<'a> {
    fn compute_frequency(&mut self) {
        let f = self.f;
        let d = self.d;
        let skip = self.accelParams.skip;
        let readLength = if d > 8 { d } else { 8 };
        for i in 0..self.nbTrainSamples {
            let mut start = self.offsets[i];
            let currSampleEnd = self.offsets[i + 1];
            while start.wrapping_add(readLength as usize) <= currSampleEnd {
                let dmerIndex =
                    FASTCOVER_hashPtrToIndex(self.samples[start..][..8].try_into().unwrap(), f, d);
                self.freqs[dmerIndex] += 1;
                start = start.wrapping_add(skip as usize).wrapping_add(1);
            }
        }
    }

    fn new(
        samples: &'a [u8],
        samplesSizes: &'a [usize],
        d: core::ffi::c_uint,
        splitPoint: core::ffi::c_double,
        f: core::ffi::c_uint,
        accelParams: FASTCOVER_accel_t,
        display: Display,
    ) -> Result<Self, Error> {
        let nbSamples = samplesSizes.len();
        let totalSamplesSize = samplesSizes.iter().sum::<usize>();
        let nbTrainSamples = if splitPoint < 1.0f64 {
            (nbSamples as core::ffi::c_double * splitPoint) as usize
        } else {
            nbSamples
        };
        let nbTestSamples = if splitPoint < 1.0f64 {
            nbSamples.wrapping_sub(nbTrainSamples)
        } else {
            nbSamples
        };
        let trainingSamplesSize = if splitPoint < 1.0f64 {
            samplesSizes[..nbTrainSamples].iter().sum()
        } else {
            totalSamplesSize
        };
        let testSamplesSize = if splitPoint < 1.0f64 {
            samplesSizes[nbTrainSamples..][..nbTestSamples].iter().sum()
        } else {
            totalSamplesSize
        };

        if totalSamplesSize < Ord::max(d as usize, size_of::<u64>())
            || totalSamplesSize >= FASTCOVER_MAX_SAMPLES_SIZE
        {
            display.error(format_args!(
                "Total samples size is too large ({} MB), maximum size is {} MB",
                totalSamplesSize >> 20,
                FASTCOVER_MAX_SAMPLES_SIZE >> 20,
            ));
            return Err(Error::srcSize_wrong);
        }
        if nbTrainSamples < 5 {
            display.error(format_args!(
                "Total number of training samples is {} and is invalid",
                nbTrainSamples,
            ));
            return Err(Error::srcSize_wrong);
        }
        if nbTestSamples < 1 {
            display.error(format_args!(
                "Total number of testing samples is {} and is invalid.",
                nbTestSamples,
            ));
            return Err(Error::srcSize_wrong);
        }
        display.progress(format_args!(
            "Training on {} samples of total size {}",
            nbTrainSamples, trainingSamplesSize,
        ));
        display.progress(format_args!(
            "Testing on {} samples of total size {}",
            nbTestSamples, testSamplesSize,
        ));
        let mut ctx = FASTCOVER_ctx_t {
            samples,
            offsets: Box::from(vec![0usize; nbSamples + 1]),
            samplesSizes,
            nbSamples,
            nbTrainSamples,
            nbTestSamples,
            nbDmers: trainingSamplesSize.wrapping_sub(Ord::max(d as usize, size_of::<u64>())) + 1,
            freqs: Box::from(vec![0u32; 1 << f]),
            d,
            f,
            accelParams,
            display,
        };

        for i in 1..nbSamples + 1 {
            ctx.offsets[i] = ctx.offsets[i - 1] + samplesSizes[i - 1];
        }

        display.progress(format_args!("Computing frequencies"));
        ctx.compute_frequency();
        Ok(ctx)
    }
}

fn FASTCOVER_buildDictionary<'a>(
    ctx: &FASTCOVER_ctx_t,
    freqs: &mut [u32],
    dict: &'a mut [MaybeUninit<u8>],
    parameters: ZDICT_cover_params_t,
    segmentFreqs: &mut [u16],
) -> &'a [u8] {
    let mut tail = dict.len();
    let epochs = COVER_computeEpochs(dict.len() as u32, ctx.nbDmers as u32, parameters.k, 1);
    let maxZeroScoreRun = 10;
    let display = ctx.display;
    let mut zeroScoreRun = 0usize;
    let mut last_update_time = Instant::now();
    display.progress(format_args!(
        "Breaking content into {} epochs of size {}",
        epochs.num, epochs.size,
    ));
    let mut epoch: usize = 0;
    while tail > 0 {
        let epochBegin = (epoch * epochs.size as usize) as u32;
        let epochEnd = epochBegin.wrapping_add(epochs.size);
        let segment = ctx.select_segment(freqs, epochBegin, epochEnd, parameters, segmentFreqs);
        if segment.score == 0 {
            zeroScoreRun = zeroScoreRun.wrapping_add(1);
            if zeroScoreRun >= maxZeroScoreRun {
                break;
            }
        } else {
            zeroScoreRun = 0;
            /* Trim the segment if necessary and if it is too small then we are done */
            let segmentSize = Ord::min(
                (segment.end - segment.begin + parameters.d - 1) as usize,
                tail,
            );
            if segmentSize < parameters.d as usize {
                break;
            }
            tail = tail.wrapping_sub(segmentSize);
            dict[tail..][..segmentSize]
                .write_copy_of_slice(&ctx.samples[segment.begin as usize..][..segmentSize]);
            display.periodic_progress(
                &mut last_update_time,
                format_args!(
                    "\r{}%       ",
                    dict.len().wrapping_sub(tail) * 100 / dict.len()
                ),
            );
        }
        epoch = epoch.wrapping_add(1) % epochs.num as usize;
    }
    display.clear_progress();

    // SAFETY: the `tail..` elements were copied from a `&[u8]` above.
    unsafe { dict[tail..].assume_init_ref() }
}

fn FASTCOVER_tryParameters_wrapper(opaque: *mut core::ffi::c_void) {
    FASTCOVER_tryParameters(unsafe { Box::from_raw(opaque.cast()) })
}

#[expect(
    clippy::boxed_local,
    reason = "Box is needed because the main thread may drop `data.ctx` immediately after the completion signal from `COVER_best_finish`"
)]
fn FASTCOVER_tryParameters(data: Box<FASTCOVER_tryParameters_data_t>) {
    let ctx = data.ctx;
    let parameters = data.parameters;
    let dictBufferCapacity = data.dictBufferCapacity;
    let mut segmentFreqs: Box<[u16]> = Box::from(vec![0u16; 1 << ctx.f]);
    let mut dict: Box<[MaybeUninit<u8>]> = Box::new_uninit_slice(dictBufferCapacity);

    let display = ctx.display;
    let mut freqs = ctx.freqs.clone();

    let dict_tail =
        FASTCOVER_buildDictionary(ctx, &mut freqs, &mut dict, parameters, &mut segmentFreqs);
    let nbFinalizeSamples =
        (ctx.nbTrainSamples * ctx.accelParams.finalize as usize / 100) as core::ffi::c_uint;
    let selection = COVER_selectDict(
        dict_tail,
        dictBufferCapacity,
        ctx.samples,
        ctx.samplesSizes,
        nbFinalizeSamples,
        ctx.nbTrainSamples,
        ctx.nbSamples,
        parameters,
        &ctx.offsets,
    );
    if selection.is_err() {
        display.error(format_args!("Failed to select dictionary"));
    }

    drop(dict);
    let selection = selection.unwrap_or_else(COVER_dictSelectionError);
    COVER_best_finish(data.best, parameters, &selection);
}

impl From<ZDICT_fastCover_params_t> for ZDICT_cover_params_t {
    fn from(value: ZDICT_fastCover_params_t) -> Self {
        ZDICT_cover_params_t {
            k: value.k,
            d: value.d,
            steps: value.steps,
            nbThreads: value.nbThreads,
            splitPoint: value.splitPoint,
            shrinkDict: value.shrinkDict,
            shrinkDictMaxRegression: value.shrinkDictMaxRegression,
            zParams: value.zParams,
        }
    }
}

fn FASTCOVER_convertToFastCoverParams(
    coverParams: ZDICT_cover_params_t,
    fastCoverParams: &mut ZDICT_fastCover_params_t,
    f: core::ffi::c_uint,
    accel: core::ffi::c_uint,
) {
    fastCoverParams.k = coverParams.k;
    fastCoverParams.d = coverParams.d;
    fastCoverParams.steps = coverParams.steps;
    fastCoverParams.nbThreads = coverParams.nbThreads;
    fastCoverParams.splitPoint = coverParams.splitPoint;
    fastCoverParams.f = f;
    fastCoverParams.accel = accel;
    fastCoverParams.zParams = coverParams.zParams;
    fastCoverParams.shrinkDict = coverParams.shrinkDict;
}

/// Train a dictionary from an array of samples using a modified version of COVER algorithm.
///
/// Samples must be stored concatenated in a single flat buffer `samplesBuffer`,  supplied with an
/// array of sizes `samplesSizes`, providing the size of each sample, in order.
///
/// Only parameters `d` and `k` are required. All other parameters will use default values if not
/// provided.
///
/// The resulting dictionary will be saved into `dictBuffer`.
///
/// In general, a reasonable dictionary has a size of ~100 KB. It's possible to select smaller or
/// larger size, just by specifying `dictBufferCapacity`. In general, it's recommended to provide a
/// few thousands samples, though this can vary a lot. It's recommended that total size of all
/// samples be about ~x100 times the target size of dictionary.
///
/// # Returns
///
/// - the size of the dictionary stored into `dictBuffer` (<= `dictBufferCapacity`)
/// - an error code, which can be tested with [`crate::ZDICT_isError`]
///
/// Dictionary training will fail if there are not enough samples to construct a dictionary, or if
/// most of the samples are too small (< 8 bytes being the lower limit). If dictionary training
/// fails, you should use zstd without a dictionary, as the dictionary would've been ineffective
/// anyways. If you believe your samples would benefit from a dictionary please open an issue with
/// details, and we can look into it.
///
/// # Safety
///
/// Behavior is undefined if any of the following conditions are violated:
///
/// - `dictBufferCapacity` is 0 or `dictBuffer` and `dictBufferCapacity` satisfy the requirements
///   of [`core::slice::from_raw_parts_mut`].
/// - `nbSamples` is 0 or `samplesSizes` and `nbSamples` satisfy the requirements
///   of [`core::slice::from_raw_parts`].
/// - `sum(samplesSizes)` is 0 or `samplesBuffer` and `sum(samplesSizes)` satisfy the requirements
///   of [`core::slice::from_raw_parts`].
#[cfg_attr(feature = "export-symbols", export_name = crate::prefix!(ZDICT_trainFromBuffer_fastCover))]
pub unsafe extern "C" fn ZDICT_trainFromBuffer_fastCover(
    dictBuffer: *mut core::ffi::c_void,
    dictBufferCapacity: usize,
    samplesBuffer: *const core::ffi::c_void,
    samplesSizes: *const usize,
    nbSamples: core::ffi::c_uint,
    parameters: ZDICT_fastCover_params_t,
) -> usize {
    let dict = unsafe { core::slice::from_raw_parts_mut(dictBuffer.cast(), dictBufferCapacity) };

    let samplesSizes = if samplesSizes.is_null() || nbSamples == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(samplesSizes, nbSamples as usize)
    };
    let totalSamplesSize = samplesSizes.iter().sum::<usize>();
    let samples = if samplesBuffer.is_null() || totalSamplesSize == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(samplesBuffer.cast::<u8>(), totalSamplesSize)
    };

    train_from_buffer_fastcover(dict, samples, samplesSizes, parameters)
        .unwrap_or_else(|err| err.to_error_code())
}

fn train_from_buffer_fastcover(
    dict: &mut [MaybeUninit<u8>],
    samples: &[u8],
    samplesSizes: &[usize],
    mut parameters: ZDICT_fastCover_params_t,
) -> Result<usize, Error> {
    let dictBufferCapacity = dict.len();

    let display = Display::new(parameters.zParams.notificationLevel.into());
    parameters.splitPoint = 1.0f64;
    parameters.f = if parameters.f == 0 {
        DEFAULT_F
    } else {
        parameters.f
    };
    parameters.accel = if parameters.accel == 0 {
        DEFAULT_ACCEL
    } else {
        parameters.accel
    };
    let coverParams = ZDICT_cover_params_t::from(parameters);
    if !FASTCOVER_checkParameters(
        coverParams,
        dictBufferCapacity,
        parameters.f,
        parameters.accel,
    ) {
        display.error(format_args!("FASTCOVER parameters incorrect"));
        return Err(Error::parameter_outOfBound);
    }
    if samplesSizes.is_empty() {
        display.error(format_args!("FASTCOVER must have at least one input file"));
        return Err(Error::srcSize_wrong);
    }
    if dictBufferCapacity < ZDICT_DICTSIZE_MIN {
        display.error(format_args!("dictBufferCapacity must be at least {}", 256));
        return Err(Error::dstSize_tooSmall);
    }
    let accelParams = FASTCOVER_defaultAccelParameters[parameters.accel as usize];

    let mut ctx = FASTCOVER_ctx_t::new(
        samples,
        samplesSizes,
        coverParams.d,
        parameters.splitPoint,
        parameters.f,
        accelParams,
        display,
    )
    .inspect_err(|_| {
        display.error(format_args!("Failed to initialize context"));
    })?;
    COVER_warnOnSmallCorpus(dictBufferCapacity, ctx.nbDmers, display);
    display.progress(format_args!("Building dictionary"));
    let mut segmentFreqs: Box<[u16]> = Box::from(vec![0u16; 1 << parameters.f]);

    let mut freqs = core::mem::take(&mut ctx.freqs);
    let dict_tail =
        FASTCOVER_buildDictionary(&ctx, &mut freqs, dict, coverParams, &mut segmentFreqs);
    ctx.freqs = freqs;

    let nbFinalizeSamples =
        (ctx.nbTrainSamples * ctx.accelParams.finalize as usize / 100) as core::ffi::c_uint;
    let samplesSizes = &samplesSizes[..nbFinalizeSamples as usize];
    let samples = &samples[..samplesSizes.iter().sum()];
    let customDictContentSize = dict_tail.len();
    let dictBuffer = dict.as_mut_ptr() as *mut core::ffi::c_void;
    let customDictContent = dictBuffer.wrapping_add(dictBufferCapacity - customDictContentSize);
    let dictionarySize = unsafe {
        finalize_dictionary(
            dictBuffer,
            dictBufferCapacity,
            customDictContent,
            customDictContentSize,
            samples,
            samplesSizes,
            coverParams.zParams,
        )
    }
    .inspect(|size| {
        display.progress(format_args!("Constructed dictionary of size {}", size));
    });
    drop(segmentFreqs);
    dictionarySize
}

/// This function tries many parameter combinations (specifically, `k` and `d` combinations) and
/// picks the best parameters.
///
/// `*parameters` is filled with the best parameters found, and the dictionary constructed with
/// those parameters is stored in `dictBuffer`.
///
/// The parameters `d`, `k`, `steps`, and `accel` are optional:
/// - If `d` is zero, we check `d` in 6..8.
/// - If `k` is zero, we check `d` in 50..2000.
/// - If `steps` is zero it defaults to its default value (40).
/// - If `accel` is zero, the default value of 1 is used.
///
/// # Returns
///
/// - the size of the dictionary stored into `dictBuffer` (<= `dictBufferCapacity`)
/// - an error code, which can be tested with [`crate::ZDICT_isError`]
///
/// Dictionary training will fail if there are not enough samples to construct a dictionary, or if
/// most of the samples are too small (< 8 bytes being the lower limit). If dictionary training
/// fails, you should use zstd without a dictionary, as the dictionary would've been ineffective
/// anyways. If you believe your samples would benefit from a dictionary please open an issue with
/// details, and we can look into it.
///
/// On success `*parameters` contains the parameters selected.
///
/// # Safety
///
/// Behavior is undefined if any of the following conditions are violated:
///
/// - `dictBufferCapacity` is 0 or `dictBuffer` and `dictBufferCapacity` satisfy the requirements
///   of [`core::slice::from_raw_parts_mut`].
/// - `nbSamples` is 0 or `samplesSizes` and `nbSamples` satisfy the requirements
///   of [`core::slice::from_raw_parts`].
/// - `sum(samplesSizes)` is 0 or `samplesBuffer` and `sum(samplesSizes)` satisfy the requirements
///   of [`core::slice::from_raw_parts`].
/// - `parameters` satisfies the requirements of [`pointer::as_mut`]
///
/// [`pointer::as_mut`]: https://doc.rust-lang.org/stable/core/primitive.pointer.html#method.as_mut
#[cfg_attr(feature = "export-symbols", export_name = crate::prefix!(ZDICT_optimizeTrainFromBuffer_fastCover))]
pub unsafe extern "C" fn ZDICT_optimizeTrainFromBuffer_fastCover(
    dictBuffer: *mut core::ffi::c_void,
    dictBufferCapacity: usize,
    samplesBuffer: *const core::ffi::c_void,
    samplesSizes: *const usize,
    nbSamples: core::ffi::c_uint,
    parameters: *mut ZDICT_fastCover_params_t,
) -> usize {
    let dict = unsafe { core::slice::from_raw_parts_mut(dictBuffer.cast(), dictBufferCapacity) };

    let samplesSizes = if samplesSizes.is_null() || nbSamples == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(samplesSizes, nbSamples as usize)
    };
    let totalSamplesSize = samplesSizes.iter().sum::<usize>();
    let samples = if samplesBuffer.is_null() || totalSamplesSize == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(samplesBuffer.cast::<u8>(), totalSamplesSize)
    };

    let parameters = unsafe { parameters.as_mut().unwrap() };

    optimize_train_from_buffer_fastcover(dict, samples, samplesSizes, parameters)
}

fn optimize_train_from_buffer_fastcover(
    dict: &mut [MaybeUninit<u8>],
    samples: &[u8],
    samplesSizes: &[usize],
    parameters: &mut ZDICT_fastCover_params_t,
) -> usize {
    let dictBufferCapacity = dict.len();

    let nbThreads = parameters.nbThreads;
    let splitPoint = if parameters.splitPoint <= 0.0f64 {
        FASTCOVER_DEFAULT_SPLITPOINT
    } else {
        parameters.splitPoint
    };
    let kMinD = if parameters.d == 0 { 6 } else { parameters.d };
    let kMaxD = if parameters.d == 0 { 8 } else { parameters.d };
    let kMinK = if parameters.k == 0 { 50 } else { parameters.k };
    let kMaxK = if parameters.k == 0 {
        2000
    } else {
        parameters.k
    };
    let kSteps = if parameters.steps == 0 {
        40
    } else {
        parameters.steps
    };
    let kStepSize = if kMaxK.wrapping_sub(kMinK).wrapping_div(kSteps) > 1 {
        kMaxK.wrapping_sub(kMinK).wrapping_div(kSteps)
    } else {
        1
    };
    let kIterations = (1 as core::ffi::c_uint)
        .wrapping_add(kMaxD.wrapping_sub(kMinD).wrapping_div(2))
        .wrapping_mul(
            (1 as core::ffi::c_uint)
                .wrapping_add(kMaxK.wrapping_sub(kMinK).wrapping_div(kStepSize)),
        );
    let f = if parameters.f == 0 {
        DEFAULT_F
    } else {
        parameters.f
    };
    let accel = if parameters.accel == 0 {
        DEFAULT_ACCEL
    } else {
        parameters.accel
    };
    let shrinkDict = 0;
    let display = Display::new(parameters.zParams.notificationLevel.into());
    let mut iteration = 1 as core::ffi::c_uint;
    let mut warned = 0;
    let mut last_update_time = Instant::now();
    if splitPoint <= 0.0 || splitPoint > 1.0 {
        display.error(format_args!("Incorrect splitPoint"));
        return Error::parameter_outOfBound.to_error_code();
    }
    if accel == 0 || accel > FASTCOVER_MAX_ACCEL {
        display.error(format_args!("Incorrect accel"));
        return Error::parameter_outOfBound.to_error_code();
    }
    if kMinK < kMaxD || kMaxK < kMinK {
        display.error(format_args!("Incorrect k"));
        return Error::parameter_outOfBound.to_error_code();
    }
    if samplesSizes.is_empty() {
        display.error(format_args!("FASTCOVER must have at least one input file"));
        return Error::srcSize_wrong.to_error_code();
    }
    if dict.len() < ZDICT_DICTSIZE_MIN {
        display.error(format_args!("dictBufferCapacity must be at least {}", 256));
        return Error::dstSize_tooSmall.to_error_code();
    }

    let mut pool = core::ptr::null_mut();
    if nbThreads > 1 {
        pool = unsafe { POOL_create(nbThreads as usize, 1) };
        if pool.is_null() {
            return Error::memory_allocation.to_error_code();
        }
    }

    let best = COVER_best_t::new();
    let coverParams = ZDICT_cover_params_t::from(*parameters);
    let accelParams = FASTCOVER_defaultAccelParameters[accel as usize];
    display.progress(format_args!(
        "Trying {} different sets of parameters",
        kIterations
    ));

    for d in (kMinD..=kMaxD).step_by(2) {
        display.details(format_args!("d={}", d));
        let child_display = display.lower();

        let ctx = match FASTCOVER_ctx_t::new(
            samples,
            samplesSizes,
            d,
            splitPoint,
            f,
            accelParams,
            child_display,
        ) {
            Ok(ctx) => ctx,
            Err(err) => {
                display.error(format_args!("Failed to initialize context"));
                drop(COVER_best_wait(&best));
                unsafe { POOL_free(pool) };
                return err.to_error_code();
            }
        };
        if warned == 0 {
            COVER_warnOnSmallCorpus(dictBufferCapacity, ctx.nbDmers, display);
            warned = 1;
        }

        for k in (kMinK..=kMaxK).step_by(kStepSize as usize) {
            display.details(format_args!("k={}", k));

            let parameters = ZDICT_cover_params_t {
                k,
                d,
                splitPoint,
                steps: kSteps,
                shrinkDict,
                zParams: ZDICT_params_t {
                    notificationLevel: ctx.display.notification_level(),
                    ..coverParams.zParams
                },
                ..coverParams
            };

            let data = Box::new(FASTCOVER_tryParameters_data_t {
                ctx: &ctx,
                best: &best,
                dictBufferCapacity,
                parameters,
            });

            if !FASTCOVER_checkParameters(data.parameters, dictBufferCapacity, data.ctx.f, accel) {
                display.error(format_args!("FASTCOVER parameters incorrect"));
                drop(data);
            } else {
                COVER_best_start(&best);
                if !pool.is_null() {
                    unsafe {
                        (*pool).add(FASTCOVER_tryParameters_wrapper, Box::into_raw(data).cast())
                    }
                } else {
                    FASTCOVER_tryParameters(data);
                }
                display.periodic_progress(
                    &mut last_update_time,
                    format_args!(
                        "\r{}%       ",
                        iteration.wrapping_mul(100).wrapping_div(kIterations),
                    ),
                );
                iteration = iteration.wrapping_add(1);
            }
        }

        drop(COVER_best_wait(&best));
    }

    display.clear_progress();

    let best = COVER_best_wait(&best);

    let dictSize = best.dictSize;
    if ERR_isError(best.compressedSize) {
        let compressedSize = best.compressedSize;
        unsafe { POOL_free(pool) };
        return compressedSize;
    }
    FASTCOVER_convertToFastCoverParams(best.parameters, parameters, f, accel);
    dict[..dictSize].write_copy_of_slice(&best.dict[..dictSize]);
    unsafe { POOL_free(pool) };
    dictSize
}
