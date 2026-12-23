use core::ptr;
use std::ffi::CStr;
use std::io::{self, Write};

use libc::{
    abort, calloc, exit, fclose, fflush, fopen, fread, free, malloc, memcpy, setpriority, strlen,
    strrchr, PRIO_PROCESS,
};
use libzstd_rs_sys::internal::ZSTD_XXH64_slice;
use libzstd_rs_sys::lib::common::zstd_common::{ZSTD_getErrorName, ZSTD_isError};
use libzstd_rs_sys::lib::compress::zstd_compress::{
    ZSTD_CCtx, ZSTD_CCtx_loadDictionary, ZSTD_CCtx_reset, ZSTD_CCtx_setParameter, ZSTD_compress2,
    ZSTD_compressBound, ZSTD_createCCtx, ZSTD_freeCCtx, ZSTD_maxCLevel, ZSTD_sizeof_CCtx,
};
use libzstd_rs_sys::lib::decompress::zstd_decompress::{
    ZSTD_DCtx_loadDictionary, ZSTD_DCtx_reset, ZSTD_createDCtx, ZSTD_decompressStream,
    ZSTD_findDecompressedSize, ZSTD_freeDCtx,
};
use libzstd_rs_sys::lib::decompress::ZSTD_DCtx;
use libzstd_rs_sys::lib::zstd::{
    ParamSwitch, ZSTD_ResetDirective, ZSTD_cParameter, ZSTD_compressionParameters,
    ZSTD_error_dstSize_tooSmall, ZSTD_inBuffer, ZSTD_outBuffer, ZSTD_CONTENTSIZE_ERROR,
    ZSTD_CONTENTSIZE_UNKNOWN,
};

use crate::benchfn::{
    BMK_benchParams_t, BMK_benchTimedFn, BMK_createTimedFnState, BMK_extract_runTime,
    BMK_freeTimedFnState, BMK_isCompleted_TimedFn, BMK_isSuccessful_runOutcome, BMK_timedFnState_t,
};
use crate::datagen::RDG_genBuffer;
use crate::lorem::LOREM_genBuffer;
use crate::timefn::UTIL_support_MT_measurements;
use crate::util::{UTIL_getFileSize, UTIL_getTotalFileSize, UTIL_isDirectory};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BMK_benchResult_t {
    pub cSize: usize,
    pub cSpeed: core::ffi::c_ulonglong,
    pub dSpeed: core::ffi::c_ulonglong,
    pub cMem: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct BMK_benchOutcome_t {
    pub internal_never_use_directly: BMK_benchResult_t,
    pub tag: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct BMK_advancedParams_t {
    pub mode: BMK_mode_t,
    pub nbSeconds: core::ffi::c_uint,
    pub chunkSizeMax: usize,
    pub targetCBlockSize: usize,
    pub nbWorkers: core::ffi::c_int,
    pub realTime: core::ffi::c_uint,
    pub additionalParam: core::ffi::c_int,
    pub ldmFlag: core::ffi::c_int,
    pub ldmMinMatch: core::ffi::c_int,
    pub ldmHashLog: core::ffi::c_int,
    pub ldmBucketSizeLog: core::ffi::c_int,
    pub ldmHashRateLog: core::ffi::c_int,
    pub literalCompressionMode: ParamSwitch,
    pub useRowMatchFinder: core::ffi::c_int,
}
pub type BMK_mode_t = core::ffi::c_uint;
pub const BMK_compressOnly: BMK_mode_t = 2;
pub const BMK_decodeOnly: BMK_mode_t = 1;
pub const BMK_both: BMK_mode_t = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct BMK_initDCtxArgs {
    pub dctx: *mut ZSTD_DCtx,
    pub dictBuffer: *const core::ffi::c_void,
    pub dictBufferSize: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct BMK_initCCtxArgs {
    pub cctx: *mut ZSTD_CCtx,
    pub dictBuffer: *const core::ffi::c_void,
    pub dictBufferSize: usize,
    pub cLevel: core::ffi::c_int,
    pub comprParams: *const ZSTD_compressionParameters,
    pub adv: *const BMK_advancedParams_t,
}
pub const BMK_TIMETEST_DEFAULT_S: core::ffi::c_int = 3;
pub const UTIL_FILESIZE_UNKNOWN: core::ffi::c_int = -(1);
pub const MB_UNIT: core::ffi::c_int = 1000000;
pub const TIMELOOP_NANOSEC: core::ffi::c_ulonglong =
    (1 as core::ffi::c_ulonglong).wrapping_mul(1000000000);
pub const BMK_RUNTEST_DEFAULT_MS: core::ffi::c_int = 1000;
static maxMemory: usize = if size_of::<usize>() == 4 {
    2 * (1 << 30) - 64 * (1 << 20)
} else {
    1usize << (usize::BITS - 31)
};
pub const DEBUG: core::ffi::c_int = 0;
unsafe fn uintSize(mut value: core::ffi::c_uint) -> usize {
    let mut size = 1usize;
    while value >= 10 {
        size = size.wrapping_add(1);
        value = value.wrapping_div(10);
    }
    size
}
unsafe fn writeUint_varLen(
    buffer: *mut core::ffi::c_char,
    capacity: usize,
    mut value: core::ffi::c_uint,
) {
    let mut endPos = uintSize(value) as core::ffi::c_int - 1;
    assert!(uintSize(value) >= 1);
    assert!(uintSize(value) < capacity);
    while endPos >= 0 {
        let c = ('0' as i32 + value.wrapping_rem(10) as core::ffi::c_char as core::ffi::c_int)
            as core::ffi::c_char;
        let fresh1 = endPos;
        endPos -= 1;
        *buffer.offset(fresh1 as isize) = c;
        value = value.wrapping_div(10);
    }
}
unsafe fn formatString_u(
    buffer: *mut core::ffi::c_char,
    buffer_size: usize,
    formatString: *const core::ffi::c_char,
    value: core::ffi::c_uint,
) -> core::ffi::c_int {
    let valueSize = uintSize(value);
    let mut written = 0;
    let mut i: core::ffi::c_int = 0;
    i = 0;
    while *formatString.offset(i as isize) as core::ffi::c_int != '\0' as i32
        && written < buffer_size.wrapping_sub(1)
    {
        if *formatString.offset(i as isize) as core::ffi::c_int != '%' as i32 {
            let fresh2 = written;
            written = written.wrapping_add(1);
            *buffer.add(fresh2) = *formatString.offset(i as isize);
        } else {
            i += 1;
            if *formatString.offset(i as isize) as core::ffi::c_int == 'u' as i32 {
                if written.wrapping_add(valueSize) >= buffer_size {
                    abort();
                }
                writeUint_varLen(
                    buffer.add(written),
                    buffer_size.wrapping_sub(written),
                    value,
                );
                written = written.wrapping_add(valueSize);
            } else if *formatString.offset(i as isize) as core::ffi::c_int == '%' as i32 {
                let fresh3 = written;
                written = written.wrapping_add(1);
                *buffer.add(fresh3) = '%' as i32 as core::ffi::c_char;
            } else {
                abort();
            }
        }
        i += 1;
    }
    if written < buffer_size {
        *buffer.add(written) = '\0' as i32 as core::ffi::c_char;
    } else {
        abort();
    }
    written as core::ffi::c_int
}
pub unsafe fn BMK_initAdvancedParams() -> BMK_advancedParams_t {
    {
        BMK_advancedParams_t {
            mode: BMK_both,
            nbSeconds: BMK_TIMETEST_DEFAULT_S as core::ffi::c_uint,
            chunkSizeMax: 0,
            targetCBlockSize: 0,
            nbWorkers: 0,
            realTime: 0,
            additionalParam: 0,
            ldmFlag: 0,
            ldmMinMatch: 0,
            ldmHashLog: 0,
            ldmBucketSizeLog: 0,
            ldmHashRateLog: 0,
            literalCompressionMode: ParamSwitch::Auto,
            useRowMatchFinder: 0,
        }
    }
}
unsafe fn BMK_initCCtx(
    ctx: *mut ZSTD_CCtx,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
    cLevel: core::ffi::c_int,
    comprParams: *const ZSTD_compressionParameters,
    adv: *const BMK_advancedParams_t,
) {
    ZSTD_CCtx_reset(ctx, ZSTD_ResetDirective::ZSTD_reset_session_and_parameters);
    if (*adv).nbWorkers == 1 {
        let zerr = ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_nbWorkers, 0);
        if ZSTD_isError(zerr) != 0 {
            eprint!("Error : ");
            fflush(core::ptr::null_mut());
            eprint!(
                "ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_nbWorkers, 0) failed : {}",
                CStr::from_ptr(ZSTD_getErrorName(zerr)).to_string_lossy()
            );
            fflush(core::ptr::null_mut());
            eprintln!(" ");
            fflush(core::ptr::null_mut());
            exit(1);
        }
    } else {
        let zerr_0 =
            ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_nbWorkers, (*adv).nbWorkers);
        if ZSTD_isError(zerr_0) != 0 {
            eprint!("Error : ");
            fflush(core::ptr::null_mut());
            eprint!("ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_nbWorkers, adv->nbWorkers) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_0)).to_string_lossy());
            fflush(core::ptr::null_mut());
            eprintln!(" ");
            fflush(core::ptr::null_mut());
            exit(1);
        }
    }
    let zerr_1 = ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_compressionLevel, cLevel);
    if ZSTD_isError(zerr_1) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_compressionLevel, cLevel) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_1)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_2 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_experimentalParam14,
        (*adv).useRowMatchFinder,
    );
    if ZSTD_isError(zerr_2) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_useRowMatchFinder, adv->useRowMatchFinder) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_2)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_3 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_enableLongDistanceMatching,
        (*adv).ldmFlag,
    );
    if ZSTD_isError(zerr_3) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_enableLongDistanceMatching, adv->ldmFlag) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_3)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_4 =
        ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_ldmMinMatch, (*adv).ldmMinMatch);
    if ZSTD_isError(zerr_4) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_ldmMinMatch, adv->ldmMinMatch) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_4)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_5 = ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_ldmHashLog, (*adv).ldmHashLog);
    if ZSTD_isError(zerr_5) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter(ctx, ZSTD_cParameter::ZSTD_c_ldmHashLog, adv->ldmHashLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_5)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_6 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_ldmBucketSizeLog,
        (*adv).ldmBucketSizeLog,
    );
    if ZSTD_isError(zerr_6) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_ldmBucketSizeLog, adv->ldmBucketSizeLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_6)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_7 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_ldmHashRateLog,
        (*adv).ldmHashRateLog,
    );
    if ZSTD_isError(zerr_7) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_ldmHashRateLog, adv->ldmHashRateLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_7)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_8 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_windowLog,
        (*comprParams).windowLog as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_8) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_windowLog, (int)comprParams->windowLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_8)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_9 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_hashLog,
        (*comprParams).hashLog as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_9) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_hashLog, (int)comprParams->hashLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_9)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_10 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_chainLog,
        (*comprParams).chainLog as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_10) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_chainLog, (int)comprParams->chainLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_10)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_11 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_searchLog,
        (*comprParams).searchLog as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_11) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_searchLog, (int)comprParams->searchLog) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_11)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_12 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_minMatch,
        (*comprParams).minMatch as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_12) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_minMatch, (int)comprParams->minMatch) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_12)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_13 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_targetLength,
        (*comprParams).targetLength as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_13) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_targetLength, (int)comprParams->targetLength) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_13)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_14 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_experimentalParam5,
        (*adv).literalCompressionMode.to_i32(),
    );
    if ZSTD_isError(zerr_14) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_literalCompressionMode, (int)adv->literalCompressionMode) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_14)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_15 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_strategy,
        (*comprParams).strategy as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_15) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_strategy, (int)comprParams->strategy) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_15)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_16 = ZSTD_CCtx_setParameter(
        ctx,
        ZSTD_cParameter::ZSTD_c_targetCBlockSize,
        (*adv).targetCBlockSize as core::ffi::c_int,
    );
    if ZSTD_isError(zerr_16) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!("ZSTD_CCtx_setParameter( ctx, ZSTD_cParameter::ZSTD_c_targetCBlockSize, (int)adv->targetCBlockSize) failed : {}", CStr::from_ptr(ZSTD_getErrorName(zerr_16)).to_string_lossy());
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_17 = ZSTD_CCtx_loadDictionary(ctx, dictBuffer, dictBufferSize);
    if ZSTD_isError(zerr_17) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!(
            "ZSTD_CCtx_loadDictionary(ctx, dictBuffer, dictBufferSize) failed : {}",
            CStr::from_ptr(ZSTD_getErrorName(zerr_17)).to_string_lossy()
        );
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
}
unsafe fn BMK_initDCtx(
    dctx: *mut ZSTD_DCtx,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
) {
    let zerr = ZSTD_DCtx_reset(dctx, ZSTD_ResetDirective::ZSTD_reset_session_and_parameters);
    if ZSTD_isError(zerr) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!(
            "ZSTD_DCtx_reset(dctx, ZSTD_reset_session_and_parameters) failed : {}",
            CStr::from_ptr(ZSTD_getErrorName(zerr)).to_string_lossy()
        );
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
    let zerr_0 = ZSTD_DCtx_loadDictionary(dctx, dictBuffer, dictBufferSize);
    if ZSTD_isError(zerr_0) != 0 {
        eprint!("Error : ");
        fflush(core::ptr::null_mut());
        eprint!(
            "ZSTD_DCtx_loadDictionary(dctx, dictBuffer, dictBufferSize) failed : {}",
            CStr::from_ptr(ZSTD_getErrorName(zerr_0)).to_string_lossy()
        );
        fflush(core::ptr::null_mut());
        eprintln!(" ");
        fflush(core::ptr::null_mut());
        exit(1);
    }
}
unsafe fn local_initCCtx(payload: *mut core::ffi::c_void) -> usize {
    let ag = payload as *mut BMK_initCCtxArgs;
    BMK_initCCtx(
        (*ag).cctx,
        (*ag).dictBuffer,
        (*ag).dictBufferSize,
        (*ag).cLevel,
        (*ag).comprParams,
        (*ag).adv,
    );
    0
}
unsafe fn local_initDCtx(payload: *mut core::ffi::c_void) -> usize {
    let ag = payload as *mut BMK_initDCtxArgs;
    BMK_initDCtx((*ag).dctx, (*ag).dictBuffer, (*ag).dictBufferSize);
    0
}
unsafe fn local_defaultCompress(
    srcBuffer: *const core::ffi::c_void,
    srcSize: usize,
    dstBuffer: *mut core::ffi::c_void,
    dstSize: usize,
    addArgs: *mut core::ffi::c_void,
) -> usize {
    let cctx = addArgs as *mut ZSTD_CCtx;
    ZSTD_compress2(cctx, dstBuffer, dstSize, srcBuffer, srcSize)
}
unsafe fn local_defaultDecompress(
    srcBuffer: *const core::ffi::c_void,
    srcSize: usize,
    dstBuffer: *mut core::ffi::c_void,
    dstCapacity: usize,
    addArgs: *mut core::ffi::c_void,
) -> usize {
    let mut moreToFlush = 1;
    let dctx = addArgs as *mut ZSTD_DCtx;
    let mut in_0 = ZSTD_inBuffer {
        src: srcBuffer,
        size: srcSize,
        pos: 0,
    };
    let mut out = ZSTD_outBuffer {
        dst: dstBuffer,
        size: dstCapacity,
        pos: 0,
    };
    while moreToFlush != 0 {
        if out.pos == out.size {
            return -(ZSTD_error_dstSize_tooSmall as core::ffi::c_int) as usize;
        }
        moreToFlush = ZSTD_decompressStream(dctx, &mut out, &mut in_0);
        if ZSTD_isError(moreToFlush) != 0 {
            return moreToFlush;
        }
    }
    out.pos
}
pub unsafe fn BMK_isSuccessful_benchOutcome(outcome: BMK_benchOutcome_t) -> core::ffi::c_int {
    (outcome.tag == 0) as core::ffi::c_int
}
pub unsafe fn BMK_extract_benchResult(outcome: BMK_benchOutcome_t) -> BMK_benchResult_t {
    assert_eq!(outcome.tag, 0);
    outcome.internal_never_use_directly
}
unsafe fn BMK_benchOutcome_error() -> BMK_benchOutcome_t {
    let mut b = BMK_benchOutcome_t {
        internal_never_use_directly: BMK_benchResult_t {
            cSize: 0,
            cSpeed: 0,
            dSpeed: 0,
            cMem: 0,
        },
        tag: 0,
    };
    ptr::write_bytes(
        &mut b as *mut BMK_benchOutcome_t as *mut u8,
        0,
        size_of::<BMK_benchOutcome_t>(),
    );
    b.tag = 1;
    b
}
unsafe fn BMK_benchOutcome_setValidResult(result: BMK_benchResult_t) -> BMK_benchOutcome_t {
    let mut b = BMK_benchOutcome_t {
        internal_never_use_directly: BMK_benchResult_t {
            cSize: 0,
            cSpeed: 0,
            dSpeed: 0,
            cMem: 0,
        },
        tag: 0,
    };
    b.tag = 0;
    b.internal_never_use_directly = result;
    b
}
unsafe fn BMK_benchMemAdvancedNoAlloc(
    srcPtrs: *mut *const core::ffi::c_void,
    srcSizes: *mut usize,
    cPtrs: *mut *mut core::ffi::c_void,
    cCapacities: *mut usize,
    cSizes: *mut usize,
    resPtrs: *mut *mut core::ffi::c_void,
    resSizes: *mut usize,
    resultBufferPtr: *mut *mut core::ffi::c_void,
    compressedBuffer: *mut core::ffi::c_void,
    maxCompressedSize: usize,
    timeStateCompress: *mut BMK_timedFnState_t,
    timeStateDecompress: *mut BMK_timedFnState_t,
    srcBuffer: *const core::ffi::c_void,
    mut srcSize: usize,
    fileSizes: *const usize,
    nbFiles: core::ffi::c_uint,
    cLevel: core::ffi::c_int,
    comprParams: *const ZSTD_compressionParameters,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
    cctx: *mut ZSTD_CCtx,
    dctx: *mut ZSTD_DCtx,
    displayLevel: core::ffi::c_int,
    mut displayName: *const core::ffi::c_char,
    adv: *const BMK_advancedParams_t,
) -> BMK_benchOutcome_t {
    let chunkSizeMax = (if (*adv).chunkSizeMax >= 32 && (*adv).mode != BMK_decodeOnly {
        (*adv).chunkSizeMax
    } else {
        srcSize
    })
    .wrapping_add(usize::from(srcSize == 0));
    let mut benchResult = BMK_benchResult_t {
        cSize: 0,
        cSpeed: 0,
        dSpeed: 0,
        cMem: 0,
    };
    let loadedCompressedSize = srcSize;
    let mut cSize = 0;
    let mut ratio = 0.0f64;
    let mut nbChunks = 0;
    assert!(!cctx.is_null());
    assert!(!dctx.is_null());
    ptr::write_bytes(
        &mut benchResult as *mut BMK_benchResult_t as *mut u8,
        0,
        size_of::<BMK_benchResult_t>(),
    );
    if strlen(displayName) > 17 {
        displayName = displayName.add((strlen(displayName)).wrapping_sub(17));
    }
    if (*adv).mode == BMK_decodeOnly {
        let mut srcPtr = srcBuffer as *const core::ffi::c_char;
        let mut totalDSize64 = 0u64;
        let mut fileNb: u32 = 0;
        fileNb = 0;
        while fileNb < nbFiles {
            let fSize64 = ZSTD_findDecompressedSize(
                srcPtr as *const core::ffi::c_void,
                *fileSizes.offset(fileNb as isize),
            ) as u64;
            if fSize64 as core::ffi::c_ulonglong == ZSTD_CONTENTSIZE_UNKNOWN {
                let mut r = BMK_benchOutcome_t {
                    internal_never_use_directly: BMK_benchResult_t {
                        cSize: 0,
                        cSpeed: 0,
                        dSpeed: 0,
                        cMem: 0,
                    },
                    tag: 0,
                };
                ptr::write_bytes(
                    &mut r as *mut BMK_benchOutcome_t as *mut u8,
                    0,
                    size_of::<BMK_benchOutcome_t>(),
                );
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 32);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!("Decompressed size cannot be determined: cannot benchmark");
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                r.tag = 32;
                return r;
            }
            if fSize64 as core::ffi::c_ulonglong == ZSTD_CONTENTSIZE_ERROR {
                let mut r_0 = BMK_benchOutcome_t {
                    internal_never_use_directly: BMK_benchResult_t {
                        cSize: 0,
                        cSpeed: 0,
                        dSpeed: 0,
                        cMem: 0,
                    },
                    tag: 0,
                };
                ptr::write_bytes(
                    &mut r_0 as *mut BMK_benchOutcome_t as *mut u8,
                    0,
                    size_of::<BMK_benchOutcome_t>(),
                );
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 32);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!("Error while trying to assess decompressed size: data may be invalid");
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                r_0.tag = 32;
                return r_0;
            }
            totalDSize64 = totalDSize64.wrapping_add(fSize64);
            srcPtr = srcPtr.add(*fileSizes.offset(fileNb as isize));
            fileNb = fileNb.wrapping_add(1);
        }
        let decodedSize = totalDSize64 as usize;
        assert_eq!(decodedSize as u64, totalDSize64);
        free(*resultBufferPtr);
        if totalDSize64 > decodedSize as u64 {
            let mut r_1 = BMK_benchOutcome_t {
                internal_never_use_directly: BMK_benchResult_t {
                    cSize: 0,
                    cSpeed: 0,
                    dSpeed: 0,
                    cMem: 0,
                },
                tag: 0,
            };
            ptr::write_bytes(
                &mut r_1 as *mut BMK_benchOutcome_t as *mut u8,
                0,
                size_of::<BMK_benchOutcome_t>(),
            );
            if displayLevel >= 1 {
                eprint!("Error {} : ", 32);
                fflush(core::ptr::null_mut());
            }
            if displayLevel >= 1 {
                eprint!("decompressed size is too large for local system");
                fflush(core::ptr::null_mut());
            }
            if displayLevel >= 1 {
                eprintln!(" ");
                fflush(core::ptr::null_mut());
            }
            r_1.tag = 32;
            return r_1;
        }
        *resultBufferPtr = malloc(decodedSize);
        if (*resultBufferPtr).is_null() {
            let mut r_2 = BMK_benchOutcome_t {
                internal_never_use_directly: BMK_benchResult_t {
                    cSize: 0,
                    cSpeed: 0,
                    dSpeed: 0,
                    cMem: 0,
                },
                tag: 0,
            };
            ptr::write_bytes(
                &mut r_2 as *mut BMK_benchOutcome_t as *mut u8,
                0,
                size_of::<BMK_benchOutcome_t>(),
            );
            if displayLevel >= 1 {
                eprint!("Error {} : ", 33);
                fflush(core::ptr::null_mut());
            }
            if displayLevel >= 1 {
                eprint!("allocation error: not enough memory");
                fflush(core::ptr::null_mut());
            }
            if displayLevel >= 1 {
                eprintln!(" ");
                fflush(core::ptr::null_mut());
            }
            r_2.tag = 33;
            return r_2;
        }
        cSize = srcSize;
        srcSize = decodedSize;
        ratio = srcSize as core::ffi::c_double / cSize as core::ffi::c_double;
    }
    let mut srcPtr_0 = srcBuffer as *const core::ffi::c_char;
    let mut cPtr = compressedBuffer as *mut core::ffi::c_char;
    let mut resPtr = *resultBufferPtr as *mut core::ffi::c_char;
    let mut fileNb_0: u32 = 0;
    let mut chunkID: u32 = 0;
    chunkID = 0;
    fileNb_0 = 0;
    while fileNb_0 < nbFiles {
        let mut reing = *fileSizes.offset(fileNb_0 as isize);
        let nbChunksforThisFile = if (*adv).mode == BMK_decodeOnly {
            1
        } else {
            (reing.wrapping_add(chunkSizeMax.wrapping_sub(1)) / chunkSizeMax) as u32
        };
        let chunkIdEnd = chunkID.wrapping_add(nbChunksforThisFile);
        while chunkID < chunkIdEnd {
            let chunkSize = if reing < chunkSizeMax {
                reing
            } else {
                chunkSizeMax
            };
            let fresh4 = &mut (*srcPtrs.offset(chunkID as isize));
            *fresh4 = srcPtr_0 as *const core::ffi::c_void;
            *srcSizes.offset(chunkID as isize) = chunkSize;
            let fresh5 = &mut (*cPtrs.offset(chunkID as isize));
            *fresh5 = cPtr as *mut core::ffi::c_void;
            *cCapacities.offset(chunkID as isize) = if (*adv).mode == BMK_decodeOnly {
                chunkSize
            } else {
                ZSTD_compressBound(chunkSize)
            };
            let fresh6 = &mut (*resPtrs.offset(chunkID as isize));
            *fresh6 = resPtr as *mut core::ffi::c_void;
            *resSizes.offset(chunkID as isize) = if (*adv).mode == BMK_decodeOnly {
                ZSTD_findDecompressedSize(srcPtr_0 as *const core::ffi::c_void, chunkSize) as usize
            } else {
                chunkSize
            };
            srcPtr_0 = srcPtr_0.add(chunkSize);
            cPtr = cPtr.add(*cCapacities.offset(chunkID as isize));
            resPtr = resPtr.add(chunkSize);
            reing = reing.wrapping_sub(chunkSize);
            if (*adv).mode == BMK_decodeOnly {
                *cSizes.offset(chunkID as isize) = chunkSize;
                benchResult.cSize = chunkSize;
            }
            chunkID = chunkID.wrapping_add(1);
        }
        fileNb_0 = fileNb_0.wrapping_add(1);
    }
    nbChunks = chunkID;
    if (*adv).mode == BMK_decodeOnly {
        memcpy(compressedBuffer, srcBuffer, loadedCompressedSize);
    } else {
        RDG_genBuffer(compressedBuffer, maxCompressedSize, 0.10f64, 0.50f64, 1);
    }
    if UTIL_support_MT_measurements() == 0 && (*adv).nbWorkers > 1 && displayLevel >= 2 {
        println!("Warning : time measurements may be incorrect in multithreading mode... ");
        let _ = io::stdout().flush();
    }
    let crcOrig = if (*adv).mode == BMK_decodeOnly {
        0
    } else {
        let src = if srcBuffer.is_null() || srcSize == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(srcBuffer.cast::<u8>(), srcSize)
        };
        ZSTD_XXH64_slice(src, 0)
    };
    let marks = [" |", " /", " =", " \\"];
    let mut markNb = 0u32;
    let mut compressionCompleted = core::ffi::c_int::from((*adv).mode == BMK_decodeOnly);
    let mut decompressionCompleted = core::ffi::c_int::from((*adv).mode == BMK_compressOnly);
    let mut cctxprep = BMK_initCCtxArgs {
        cctx,
        dictBuffer,
        dictBufferSize,
        cLevel,
        comprParams,
        adv,
    };
    let cbp = BMK_benchParams_t {
        benchFn: local_defaultCompress,
        benchPayload: cctx as *mut core::ffi::c_void,
        initFn: Some(local_initCCtx),
        initPayload: &mut cctxprep as *mut BMK_initCCtxArgs as *mut core::ffi::c_void,
        errorFn: Some(ZSTD_isError),
        blockCount: nbChunks as usize,
        srcBuffers: srcPtrs,
        srcSizes,
        dstBuffers: cPtrs,
        dstCapacities: cCapacities,
        blockResults: cSizes,
    };
    let mut dctxprep = BMK_initDCtxArgs {
        dctx,
        dictBuffer,
        dictBufferSize,
    };
    let dbp = BMK_benchParams_t {
        benchFn: local_defaultDecompress,
        benchPayload: dctx as *mut core::ffi::c_void,
        initFn: Some(local_initDCtx),
        initPayload: &mut dctxprep as *mut BMK_initDCtxArgs as *mut core::ffi::c_void,
        errorFn: Some(ZSTD_isError),
        blockCount: nbChunks as usize,
        srcBuffers: cPtrs as *const *const core::ffi::c_void,
        srcSizes: cSizes,
        dstBuffers: resPtrs,
        dstCapacities: resSizes,
        blockResults: core::ptr::null_mut::<usize>(),
    };
    if displayLevel >= 2 {
        print!("\r{:70}\r", "");
        let _ = io::stdout().flush();
    }
    assert!(srcSize < core::ffi::c_uint::MAX as usize);
    if displayLevel >= 2 {
        print!(
            "{:>2}-{:<17.17} :{:10} -> \r",
            marks[markNb as usize],
            CStr::from_ptr(displayName).to_string_lossy(),
            srcSize as core::ffi::c_uint,
        );
        let _ = io::stdout().flush();
    }
    while !(compressionCompleted != 0 && decompressionCompleted != 0) {
        if compressionCompleted == 0 {
            let cOutcome = BMK_benchTimedFn(timeStateCompress, cbp);
            if BMK_isSuccessful_runOutcome(cOutcome) == 0 {
                let mut r_3 = BMK_benchOutcome_t {
                    internal_never_use_directly: BMK_benchResult_t {
                        cSize: 0,
                        cSpeed: 0,
                        dSpeed: 0,
                        cMem: 0,
                    },
                    tag: 0,
                };
                ptr::write_bytes(
                    &mut r_3 as *mut BMK_benchOutcome_t as *mut u8,
                    0,
                    size_of::<BMK_benchOutcome_t>(),
                );
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 30);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!("compression error");
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                r_3.tag = 30;
                return r_3;
            }
            let cResult = BMK_extract_runTime(cOutcome);
            cSize = cResult.sumOfReturn;
            ratio = srcSize as core::ffi::c_double / cSize as core::ffi::c_double;
            let mut newResult = BMK_benchResult_t {
                cSize: 0,
                cSpeed: 0,
                dSpeed: 0,
                cMem: 0,
            };
            newResult.cSpeed =
                (srcSize as core::ffi::c_double * TIMELOOP_NANOSEC as core::ffi::c_double
                    / cResult.nanoSecPerRun) as u64 as core::ffi::c_ulonglong;
            benchResult.cSize = cSize;
            benchResult.cSpeed = Ord::max(benchResult.cSpeed, newResult.cSpeed);
            let ratioDigits =
                1 + (ratio < 100.0f64) as core::ffi::c_int + (ratio < 10.0f64) as core::ffi::c_int;
            assert!(cSize < core::ffi::c_uint::MAX as usize);
            if displayLevel >= 2 {
                print!(
                    "{:>2}-{:<17.17} :{:10} ->{:10} (x{:5.*}), {:6.*} MB/s \r",
                    marks[markNb as usize],
                    CStr::from_ptr(displayName).to_string_lossy(),
                    srcSize as core::ffi::c_uint,
                    cSize as core::ffi::c_uint,
                    ratioDigits as usize,
                    ratio,
                    if benchResult.cSpeed < (10 * 1000000) as core::ffi::c_ulonglong {
                        2
                    } else {
                        1
                    },
                    benchResult.cSpeed as core::ffi::c_double / 1000000.0,
                );
                let _ = io::stdout().flush();
            }
            compressionCompleted = BMK_isCompleted_TimedFn(timeStateCompress);
        }
        if decompressionCompleted == 0 {
            let dOutcome = BMK_benchTimedFn(timeStateDecompress, dbp);
            if BMK_isSuccessful_runOutcome(dOutcome) == 0 {
                let mut r_4 = BMK_benchOutcome_t {
                    internal_never_use_directly: BMK_benchResult_t {
                        cSize: 0,
                        cSpeed: 0,
                        dSpeed: 0,
                        cMem: 0,
                    },
                    tag: 0,
                };
                ptr::write_bytes(
                    &mut r_4 as *mut BMK_benchOutcome_t as *mut u8,
                    0,
                    size_of::<BMK_benchOutcome_t>(),
                );
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 30);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!("decompression error");
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                r_4.tag = 30;
                return r_4;
            }
            let dResult = BMK_extract_runTime(dOutcome);
            let newDSpeed = (srcSize as core::ffi::c_double
                * TIMELOOP_NANOSEC as core::ffi::c_double
                / dResult.nanoSecPerRun) as u64;
            benchResult.dSpeed = Ord::max(benchResult.dSpeed, newDSpeed as core::ffi::c_ulonglong);
            let ratioDigits_0 =
                1 + (ratio < 100.0f64) as core::ffi::c_int + (ratio < 10.0f64) as core::ffi::c_int;
            if displayLevel >= 2 {
                print!(
                    "{:>2}-{:<17.17} :{:10} ->{:10} (x{:5.*}), {:6.*} MB/s, {:6.1} MB/s\r",
                    marks[markNb as usize],
                    CStr::from_ptr(displayName).to_string_lossy(),
                    srcSize as core::ffi::c_uint,
                    cSize as core::ffi::c_uint,
                    ratioDigits_0 as usize,
                    ratio,
                    if benchResult.cSpeed < (10 * 1000000) as core::ffi::c_ulonglong {
                        2
                    } else {
                        1
                    },
                    benchResult.cSpeed as core::ffi::c_double / 1000000.0,
                    benchResult.dSpeed as core::ffi::c_double / 1000000.0,
                );
                let _ = io::stdout().flush();
            }
            decompressionCompleted = BMK_isCompleted_TimedFn(timeStateDecompress);
        }
        markNb = markNb.wrapping_add(1) % NB_MARKS as u32;
    }
    let resultBuffer = *resultBufferPtr as *const u8;
    let result = if resultBuffer.is_null() || srcSize == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(resultBuffer, srcSize)
    };
    let crcCheck = ZSTD_XXH64_slice(result, 0);
    if (*adv).mode == BMK_both && crcOrig != crcCheck {
        let mut u: usize = 0;
        eprintln!(
            "!!! WARNING !!! {:>14} : Invalid Checksum : {:x} != {:x}   ",
            CStr::from_ptr(displayName).to_string_lossy(),
            crcOrig as core::ffi::c_uint,
            crcCheck as core::ffi::c_uint
        );
        fflush(core::ptr::null_mut());
        u = 0;
        while u < srcSize {
            if *(srcBuffer as *const u8).add(u) as core::ffi::c_int
                != *resultBuffer.add(u) as core::ffi::c_int
            {
                let mut segNb: core::ffi::c_uint = 0;
                let mut bNb: core::ffi::c_uint = 0;
                let mut pos: core::ffi::c_uint = 0;
                let mut bacc = 0usize;
                eprint!("Decoding error at pos {} ", u as core::ffi::c_uint);
                fflush(core::ptr::null_mut());
                segNb = 0;
                while segNb < nbChunks {
                    if bacc.wrapping_add(*srcSizes.offset(segNb as isize)) > u {
                        break;
                    }
                    bacc = bacc.wrapping_add(*srcSizes.offset(segNb as isize));
                    segNb = segNb.wrapping_add(1);
                }
                pos = u.wrapping_sub(bacc) as u32;
                bNb = pos.wrapping_div((128 * (1 << 10)) as core::ffi::c_uint);
                eprintln!("(sample {}, chunk {}, pos {}) ", segNb, bNb, pos);
                fflush(core::ptr::null_mut());
                let lowest = if u > 5 { 5 } else { u };
                let mut n: usize = 0;
                eprint!("origin: ");
                fflush(core::ptr::null_mut());
                n = lowest;
                while n > 0 {
                    eprint!(
                        "{:02X} ",
                        *(srcBuffer as *const u8).add(u.wrapping_sub(n)) as core::ffi::c_int
                    );
                    fflush(core::ptr::null_mut());
                    n = n.wrapping_sub(1);
                }
                eprint!(
                    " :{:02X}:  ",
                    *(srcBuffer as *const u8).add(u) as core::ffi::c_int
                );
                fflush(core::ptr::null_mut());
                n = 1;
                while n < 3 {
                    eprint!(
                        "{:02X} ",
                        *(srcBuffer as *const u8).add(u.wrapping_add(n)) as core::ffi::c_int
                    );
                    fflush(core::ptr::null_mut());
                    n = n.wrapping_add(1);
                }
                eprintln!(" ");
                fflush(core::ptr::null_mut());
                eprint!("decode: ");
                fflush(core::ptr::null_mut());
                n = lowest;
                while n > 0 {
                    eprint!(
                        "{:02X} ",
                        *resultBuffer.add(u.wrapping_sub(n)) as core::ffi::c_int
                    );
                    fflush(core::ptr::null_mut());
                    n = n.wrapping_sub(1);
                }
                eprint!(" :{:02X}:  ", *resultBuffer.add(u) as core::ffi::c_int);
                fflush(core::ptr::null_mut());
                n = 1;
                while n < 3 {
                    eprint!(
                        "{:02X} ",
                        *resultBuffer.add(u.wrapping_add(n)) as core::ffi::c_int
                    );
                    fflush(core::ptr::null_mut());
                    n = n.wrapping_add(1);
                }
                eprintln!(" ");
                fflush(core::ptr::null_mut());
                break;
            } else {
                if u == srcSize.wrapping_sub(1) {
                    eprintln!("no difference detected");
                    fflush(core::ptr::null_mut());
                }
                u = u.wrapping_add(1);
            }
        }
    }
    if displayLevel == 1 {
        let cSpeed = benchResult.cSpeed as core::ffi::c_double / MB_UNIT as core::ffi::c_double;
        let dSpeed = benchResult.dSpeed as core::ffi::c_double / MB_UNIT as core::ffi::c_double;
        if (*adv).additionalParam != 0 {
            println!(
                "-{:<3}{:11} ({:5.3}) {:6.2} MB/s {:6.1} MB/s  {} (param={})",
                cLevel,
                cSize as core::ffi::c_int,
                ratio,
                cSpeed,
                dSpeed,
                CStr::from_ptr(displayName).to_string_lossy(),
                (*adv).additionalParam,
            );
            let _ = io::stdout().flush();
        } else {
            println!(
                "-{:<3}{:11} ({:5.3}) {:6.2} MB/s {:6.1} MB/s  {}",
                cLevel,
                cSize as core::ffi::c_int,
                ratio,
                cSpeed,
                dSpeed,
                CStr::from_ptr(displayName).to_string_lossy(),
            );
            let _ = io::stdout().flush();
        }
    }
    if displayLevel >= 2 {
        println!("{:2}#", cLevel);
        let _ = io::stdout().flush();
    }
    benchResult.cMem = ((1 as core::ffi::c_ulonglong) << (*comprParams).windowLog)
        .wrapping_add(ZSTD_sizeof_CCtx(cctx) as core::ffi::c_ulonglong)
        as usize;
    BMK_benchOutcome_setValidResult(benchResult)
}
pub const NB_MARKS: core::ffi::c_int = 4;
pub unsafe fn BMK_benchMemAdvanced(
    srcBuffer: *const core::ffi::c_void,
    srcSize: usize,
    dstBuffer: *mut core::ffi::c_void,
    dstCapacity: usize,
    fileSizes: *const usize,
    nbFiles: core::ffi::c_uint,
    cLevel: core::ffi::c_int,
    comprParams: *const ZSTD_compressionParameters,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
    displayLevel: core::ffi::c_int,
    displayName: *const core::ffi::c_char,
    adv: *const BMK_advancedParams_t,
) -> BMK_benchOutcome_t {
    let dstParamsError =
        dstBuffer.is_null() as core::ffi::c_int ^ (dstCapacity == 0) as core::ffi::c_int;
    let chunkSize = (if (*adv).chunkSizeMax >= 32 && (*adv).mode != BMK_decodeOnly {
        (*adv).chunkSizeMax
    } else {
        srcSize
    })
    .wrapping_add(usize::from(srcSize == 0));
    let nbChunksMax = (srcSize.wrapping_add(chunkSize.wrapping_sub(1)) / chunkSize)
        .wrapping_add(nbFiles as usize);
    let srcPtrs = malloc(nbChunksMax.wrapping_mul(size_of::<*mut core::ffi::c_void>()))
        as *mut *const core::ffi::c_void;
    let srcSizes = malloc(nbChunksMax.wrapping_mul(size_of::<usize>())) as *mut usize;
    let cPtrs = malloc(nbChunksMax.wrapping_mul(size_of::<*mut core::ffi::c_void>()))
        as *mut *mut core::ffi::c_void;
    let cSizes = malloc(nbChunksMax.wrapping_mul(size_of::<usize>())) as *mut usize;
    let cCapacities = malloc(nbChunksMax.wrapping_mul(size_of::<usize>())) as *mut usize;
    let resPtrs = malloc(nbChunksMax.wrapping_mul(size_of::<*mut core::ffi::c_void>()))
        as *mut *mut core::ffi::c_void;
    let resSizes = malloc(nbChunksMax.wrapping_mul(size_of::<usize>())) as *mut usize;
    let timeStateCompress = BMK_createTimedFnState(
        ((*adv).nbSeconds).wrapping_mul(1000),
        BMK_RUNTEST_DEFAULT_MS as core::ffi::c_uint,
    );
    let timeStateDecompress = BMK_createTimedFnState(
        ((*adv).nbSeconds).wrapping_mul(1000),
        BMK_RUNTEST_DEFAULT_MS as core::ffi::c_uint,
    );
    let cctx = ZSTD_createCCtx();
    let dctx = ZSTD_createDCtx();
    let maxCompressedSize = if dstCapacity != 0 {
        dstCapacity
    } else {
        ZSTD_compressBound(srcSize).wrapping_add(nbChunksMax * 1024)
    };
    let internalDstBuffer = if !dstBuffer.is_null() {
        core::ptr::null_mut()
    } else {
        malloc(maxCompressedSize)
    };
    let compressedBuffer = if !dstBuffer.is_null() {
        dstBuffer
    } else {
        internalDstBuffer
    };
    let mut outcome = BMK_benchOutcome_error();
    let mut resultBuffer = if srcSize != 0 {
        malloc(srcSize)
    } else {
        core::ptr::null_mut()
    };
    let allocationincomplete = (srcPtrs.is_null()
        || srcSizes.is_null()
        || cPtrs.is_null()
        || cSizes.is_null()
        || cCapacities.is_null()
        || resPtrs.is_null()
        || resSizes.is_null()
        || timeStateCompress.is_null()
        || timeStateDecompress.is_null()
        || cctx.is_null()
        || dctx.is_null()
        || compressedBuffer.is_null()
        || resultBuffer.is_null()) as core::ffi::c_int;
    if allocationincomplete == 0 && dstParamsError == 0 {
        outcome = BMK_benchMemAdvancedNoAlloc(
            srcPtrs,
            srcSizes,
            cPtrs,
            cCapacities,
            cSizes,
            resPtrs,
            resSizes,
            &mut resultBuffer,
            compressedBuffer,
            maxCompressedSize,
            timeStateCompress,
            timeStateDecompress,
            srcBuffer,
            srcSize,
            fileSizes,
            nbFiles,
            cLevel,
            comprParams,
            dictBuffer,
            dictBufferSize,
            cctx,
            dctx,
            displayLevel,
            displayName,
            adv,
        );
    }
    BMK_freeTimedFnState(timeStateCompress);
    BMK_freeTimedFnState(timeStateDecompress);
    ZSTD_freeCCtx(cctx);
    ZSTD_freeDCtx(dctx);
    free(internalDstBuffer);
    free(resultBuffer);
    free(srcPtrs as *mut core::ffi::c_void);
    free(srcSizes as *mut core::ffi::c_void);
    free(cPtrs as *mut core::ffi::c_void);
    free(cSizes as *mut core::ffi::c_void);
    free(cCapacities as *mut core::ffi::c_void);
    free(resPtrs as *mut core::ffi::c_void);
    free(resSizes as *mut core::ffi::c_void);
    if allocationincomplete != 0 {
        let mut r = BMK_benchOutcome_t {
            internal_never_use_directly: BMK_benchResult_t {
                cSize: 0,
                cSpeed: 0,
                dSpeed: 0,
                cMem: 0,
            },
            tag: 0,
        };
        ptr::write_bytes(
            &mut r as *mut BMK_benchOutcome_t as *mut u8,
            0,
            size_of::<BMK_benchOutcome_t>(),
        );
        if displayLevel >= 1 {
            eprint!("Error {} : ", 31);
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprint!("allocation error : not enough memory");
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprintln!(" ");
            fflush(core::ptr::null_mut());
        }
        r.tag = 31;
        return r;
    }
    if dstParamsError != 0 {
        let mut r_0 = BMK_benchOutcome_t {
            internal_never_use_directly: BMK_benchResult_t {
                cSize: 0,
                cSpeed: 0,
                dSpeed: 0,
                cMem: 0,
            },
            tag: 0,
        };
        ptr::write_bytes(
            &mut r_0 as *mut BMK_benchOutcome_t as *mut u8,
            0,
            size_of::<BMK_benchOutcome_t>(),
        );
        if displayLevel >= 1 {
            eprint!("Error {} : ", 32);
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprint!("Dst parameters not coherent");
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprintln!(" ");
            fflush(core::ptr::null_mut());
        }
        r_0.tag = 32;
        return r_0;
    }
    outcome
}
pub unsafe fn BMK_benchMem(
    srcBuffer: *const core::ffi::c_void,
    srcSize: usize,
    fileSizes: *const usize,
    nbFiles: core::ffi::c_uint,
    cLevel: core::ffi::c_int,
    comprParams: *const ZSTD_compressionParameters,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
    displayLevel: core::ffi::c_int,
    displayName: *const core::ffi::c_char,
) -> BMK_benchOutcome_t {
    let adv = BMK_initAdvancedParams();
    BMK_benchMemAdvanced(
        srcBuffer,
        srcSize,
        core::ptr::null_mut(),
        0,
        fileSizes,
        nbFiles,
        cLevel,
        comprParams,
        dictBuffer,
        dictBufferSize,
        displayLevel,
        displayName,
        &adv,
    )
}
unsafe fn BMK_benchCLevels(
    srcBuffer: *const core::ffi::c_void,
    benchedSize: usize,
    fileSizes: *const usize,
    nbFiles: core::ffi::c_uint,
    startCLevel: core::ffi::c_int,
    endCLevel: core::ffi::c_int,
    comprParams: *const ZSTD_compressionParameters,
    dictBuffer: *const core::ffi::c_void,
    dictBufferSize: usize,
    displayLevel: core::ffi::c_int,
    mut displayName: *const core::ffi::c_char,
    adv: *const BMK_advancedParams_t,
) -> core::ffi::c_int {
    let mut level: core::ffi::c_int = 0;
    let mut pch: *const core::ffi::c_char = strrchr(displayName, '\\' as i32);
    if pch.is_null() {
        pch = strrchr(displayName, '/' as i32);
    }
    if !pch.is_null() {
        displayName = pch.offset(1);
    }
    if endCLevel > ZSTD_maxCLevel() {
        if displayLevel >= 1 {
            eprintln!("Invalid Compression Level ");
            fflush(core::ptr::null_mut());
        }
        return 15;
    }
    if endCLevel < startCLevel {
        if displayLevel >= 1 {
            eprintln!("Invalid Compression Level Range ");
            fflush(core::ptr::null_mut());
        }
        return 15;
    }
    if (*adv).realTime != 0 {
        if displayLevel >= 2 {
            eprintln!("Note : switching to real-time priority ");
            fflush(core::ptr::null_mut());
        }
        setpriority(PRIO_PROCESS, 0, -20);
    }
    if displayLevel == 1 && (*adv).additionalParam == 0 {
        println!(
            "bench 1.5.8 : input {} bytes, {} seconds, {} KB chunks",
            benchedSize as core::ffi::c_uint,
            (*adv).nbSeconds,
            ((*adv).chunkSizeMax >> 10) as core::ffi::c_uint,
        );
        let _ = io::stdout().flush();
    }
    level = startCLevel;
    while level <= endCLevel {
        let res = BMK_benchMemAdvanced(
            srcBuffer,
            benchedSize,
            core::ptr::null_mut(),
            0,
            fileSizes,
            nbFiles,
            level,
            comprParams,
            dictBuffer,
            dictBufferSize,
            displayLevel,
            displayName,
            adv,
        );
        if BMK_isSuccessful_benchOutcome(res) == 0 {
            return 1;
        }
        level += 1;
    }
    0
}
pub unsafe fn BMK_syntheticTest(
    compressibility: core::ffi::c_double,
    startingCLevel: core::ffi::c_int,
    endCLevel: core::ffi::c_int,
    compressionParams: *const ZSTD_compressionParameters,
    displayLevel: core::ffi::c_int,
    adv: *const BMK_advancedParams_t,
) -> core::ffi::c_int {
    let mut nameBuff: [core::ffi::c_char; 20] = [0; 20];
    let mut name: *const core::ffi::c_char = nameBuff.as_mut_ptr();
    let benchedSize = if (*adv).chunkSizeMax != 0 {
        (*adv).chunkSizeMax
    } else {
        10000000
    };
    let srcBuffer = malloc(benchedSize);
    if srcBuffer.is_null() {
        if displayLevel >= 1 {
            eprintln!("allocation error : not enough memory ");
            fflush(core::ptr::null_mut());
        }
        return 16;
    }
    if compressibility < 0.0f64 {
        LOREM_genBuffer(srcBuffer, benchedSize, 0);
        name = c"Lorem ipsum".as_ptr();
    } else {
        RDG_genBuffer(srcBuffer, benchedSize, compressibility, 0.0f64, 0);
        formatString_u(
            nameBuff.as_mut_ptr(),
            size_of::<[core::ffi::c_char; 20]>(),
            c"Synthetic %u%%".as_ptr(),
            (compressibility * 100.0) as core::ffi::c_uint,
        );
    }
    let res = BMK_benchCLevels(
        srcBuffer,
        benchedSize,
        &benchedSize,
        1,
        startingCLevel,
        endCLevel,
        compressionParams,
        core::ptr::null(),
        0,
        displayLevel,
        name,
        adv,
    );
    free(srcBuffer);
    res
}
unsafe fn BMK_findMaxMem(mut requiredMem: u64) -> usize {
    let step = (64 * (1 << 20)) as usize;
    let mut testmem = core::ptr::null_mut();
    requiredMem = (requiredMem >> 26).wrapping_add(1) << 26;
    requiredMem = requiredMem.wrapping_add(step as u64);
    requiredMem = Ord::min(requiredMem, maxMemory as u64);
    loop {
        testmem = malloc(requiredMem as usize) as *mut u8;
        requiredMem = requiredMem.wrapping_sub(step as u64);
        if !(testmem.is_null() && requiredMem > 0) {
            break;
        }
    }
    free(testmem as *mut core::ffi::c_void);
    requiredMem as usize
}
unsafe fn BMK_loadFiles(
    buffer: *mut core::ffi::c_void,
    bufferSize: usize,
    fileSizes: *mut usize,
    fileNamesTable: *const *const core::ffi::c_char,
    mut nbFiles: core::ffi::c_uint,
    displayLevel: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut pos = 0;
    let mut totalSize = 0usize;
    let mut n: core::ffi::c_uint = 0;
    n = 0;
    while n < nbFiles {
        let filename = *fileNamesTable.offset(n as isize);
        let mut fileSize = UTIL_getFileSize(filename);
        if UTIL_isDirectory(filename) != 0 {
            if displayLevel >= 2 {
                eprintln!(
                    "Ignoring {} directory...       ",
                    CStr::from_ptr(filename).to_string_lossy()
                );
                fflush(core::ptr::null_mut());
            }
            *fileSizes.offset(n as isize) = 0;
        } else if fileSize == UTIL_FILESIZE_UNKNOWN as u64 {
            if displayLevel >= 2 {
                eprintln!(
                    "Cannot evaluate size of {}, ignoring ... ",
                    CStr::from_ptr(filename).to_string_lossy()
                );
                fflush(core::ptr::null_mut());
            }
            *fileSizes.offset(n as isize) = 0;
        } else {
            if fileSize > bufferSize.wrapping_sub(pos) as u64 {
                fileSize = bufferSize.wrapping_sub(pos) as u64;
                nbFiles = n;
            }
            let f = fopen(filename, c"rb".as_ptr());
            if f.is_null() {
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 10);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!(
                        "cannot open file {}",
                        CStr::from_ptr(filename).to_string_lossy()
                    );
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                return 10;
            }
            if displayLevel >= 2 {
                print!(
                    "Loading {}...       \r",
                    CStr::from_ptr(filename).to_string_lossy()
                );
                let _ = io::stdout().flush();
            }
            let readSize = fread(
                (buffer as *mut core::ffi::c_char).add(pos) as *mut core::ffi::c_void,
                1,
                fileSize as usize,
                f,
            );
            if readSize != fileSize as usize {
                fclose(f);
                if displayLevel >= 1 {
                    eprint!("Error {} : ", 11);
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprint!(
                        "invalid read {}",
                        CStr::from_ptr(filename).to_string_lossy()
                    );
                    fflush(core::ptr::null_mut());
                }
                if displayLevel >= 1 {
                    eprintln!(" ");
                    fflush(core::ptr::null_mut());
                }
                return 11;
            }
            pos = pos.wrapping_add(readSize);
            *fileSizes.offset(n as isize) = fileSize as usize;
            totalSize = totalSize.wrapping_add(fileSize as usize);
            fclose(f);
        }
        n = n.wrapping_add(1);
    }
    if totalSize == 0 {
        if displayLevel >= 1 {
            eprint!("Error {} : ", 12);
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprint!("no data to bench");
            fflush(core::ptr::null_mut());
        }
        if displayLevel >= 1 {
            eprintln!(" ");
            fflush(core::ptr::null_mut());
        }
        return 12;
    }
    0
}
pub unsafe fn BMK_benchFilesAdvanced(
    fileNamesTable: *const *const core::ffi::c_char,
    nbFiles: core::ffi::c_uint,
    dictFileName: *const core::ffi::c_char,
    startCLevel: core::ffi::c_int,
    endCLevel: core::ffi::c_int,
    compressionParams: *const ZSTD_compressionParameters,
    displayLevel: core::ffi::c_int,
    adv: *const BMK_advancedParams_t,
) -> core::ffi::c_int {
    let mut srcBuffer = core::ptr::null_mut();
    let mut benchedSize: usize = 0;
    let mut dictBuffer = core::ptr::null_mut();
    let mut dictBufferSize = 0;
    let mut fileSizes = core::ptr::null_mut();
    let mut res = 1;
    let totalSizeToLoad = UTIL_getTotalFileSize(fileNamesTable, nbFiles);

    if nbFiles == 0 {
        if displayLevel >= 1 {
            eprintln!("No Files to Benchmark");
        }
        return 13;
    }

    if endCLevel > ZSTD_maxCLevel() {
        if displayLevel >= 1 {
            eprintln!("Invalid Compression Level");
        }
        return 14;
    }

    if totalSizeToLoad == UTIL_FILESIZE_UNKNOWN as u64 {
        if displayLevel >= 1 {
            eprintln!("Error loading files");
        }
        return 15;
    }

    fileSizes = calloc(nbFiles as usize, size_of::<usize>()) as *mut usize;
    if fileSizes.is_null() {
        if displayLevel >= 1 {
            eprintln!("not enough memory for fileSizes");
        }
        return 16;
    }

    '_cleanUp: {
        // Load dictionary
        if !dictFileName.is_null() {
            let dictFileSize = UTIL_getFileSize(dictFileName);
            if dictFileSize == UTIL_FILESIZE_UNKNOWN as u64 {
                if displayLevel >= 1 {
                    eprintln!(
                        "error loading {} : {}",
                        CStr::from_ptr(dictFileName).to_string_lossy(),
                        io::Error::last_os_error(),
                    );
                }
                free(fileSizes as *mut core::ffi::c_void);
                if displayLevel >= 1 {
                    eprintln!("benchmark aborted");
                }
                return 17;
            }
            if dictFileSize > (64 * (1 << 20)) as u64 {
                free(fileSizes as *mut core::ffi::c_void);
                if displayLevel >= 1 {
                    eprintln!(
                        "dictionary file {} too large",
                        CStr::from_ptr(dictFileName).to_string_lossy(),
                    );
                }
                return 18;
            }
            dictBufferSize = dictFileSize as usize;
            dictBuffer = malloc(dictBufferSize);
            if dictBuffer.is_null() {
                free(fileSizes as *mut core::ffi::c_void);
                if displayLevel >= 1 {
                    eprintln!(
                        "not enough memory for dictionary ({} bytes)\0",
                        dictBufferSize,
                    );
                }
                return 19;
            }

            let errorCode = BMK_loadFiles(
                dictBuffer,
                dictBufferSize,
                fileSizes,
                &dictFileName,
                1,
                displayLevel,
            );
            if errorCode != 0 {
                break '_cleanUp;
            }
        }

        // Memory allocation & restrictions
        benchedSize = BMK_findMaxMem(totalSizeToLoad * 3) / 3;
        benchedSize = Ord::min(benchedSize, totalSizeToLoad as usize);
        if benchedSize < totalSizeToLoad as usize {
            eprintln!(
                "Not enough memory; testing {} MB only...",
                benchedSize >> 20,
            );
        }

        srcBuffer = if benchedSize != 0 {
            malloc(benchedSize)
        } else {
            core::ptr::null_mut()
        };
        if srcBuffer.is_null() {
            free(dictBuffer);
            free(fileSizes as *mut core::ffi::c_void);
            if displayLevel >= 1 {
                eprintln!("not enough memory for srcBuffer");
                fflush(core::ptr::null_mut());
            }
            return 20;
        }

        // Load input buffer
        let errorCode = BMK_loadFiles(
            srcBuffer,
            benchedSize,
            fileSizes,
            fileNamesTable,
            nbFiles,
            displayLevel,
        );
        if errorCode != 0 {
            break '_cleanUp;
        }

        // Bench
        let mut mfName: [core::ffi::c_char; 20] = [0; 20];
        formatString_u(
            mfName.as_mut_ptr(),
            size_of::<[core::ffi::c_char; 20]>(),
            c" %u files".as_ptr(),
            nbFiles,
        );
        let displayName = if nbFiles > 1 {
            mfName.as_mut_ptr() as *const core::ffi::c_char
        } else {
            *fileNamesTable.offset(0)
        };
        res = BMK_benchCLevels(
            srcBuffer,
            benchedSize,
            fileSizes,
            nbFiles,
            startCLevel,
            endCLevel,
            compressionParams,
            dictBuffer,
            dictBufferSize,
            displayLevel,
            displayName,
            adv,
        );
    }

    free(srcBuffer);
    free(dictBuffer);
    free(fileSizes as *mut core::ffi::c_void);
    res
}

pub unsafe fn BMK_benchFiles(
    fileNamesTable: *const *const core::ffi::c_char,
    nbFiles: core::ffi::c_uint,
    dictFileName: *const core::ffi::c_char,
    cLevel: core::ffi::c_int,
    compressionParams: *const ZSTD_compressionParameters,
    displayLevel: core::ffi::c_int,
) -> core::ffi::c_int {
    let adv = BMK_initAdvancedParams();
    BMK_benchFilesAdvanced(
        fileNamesTable,
        nbFiles,
        dictFileName,
        cLevel,
        cLevel,
        compressionParams,
        displayLevel,
        &adv,
    )
}
