use core::ptr;
use std::ffi::CStr;

use libc::{exit, getchar, getenv, strcmp, strlen, strncmp, strrchr};
use libzstd_rs_sys::lib::common::zstd_common::{ZSTD_isDeterministicBuild, ZSTD_versionString};
use libzstd_rs_sys::lib::compress::zstd_compress::{
    ZSTD_cParam_getBounds, ZSTD_getCParams, ZSTD_maxCLevel, ZSTD_minCLevel,
};
use libzstd_rs_sys::lib::zdict::experimental::{
    ZDICT_cover_params_t, ZDICT_fastCover_params_t, ZDICT_legacy_params_t,
};
use libzstd_rs_sys::lib::zdict::ZDICT_params_t;
use libzstd_rs_sys::lib::zstd::{
    ParamSwitch, ZSTD_btultra2, ZSTD_cParameter, ZSTD_compressionParameters, ZSTD_strategy,
    ZSTD_BLOCKSIZELOG_MAX, ZSTD_CHAINLOG_MAX, ZSTD_HASHLOG_MAX, ZSTD_LDM_HASHLOG_MAX,
    ZSTD_SEARCHLOG_MAX, ZSTD_WINDOWLOG_MAX,
};

use crate::benchzstd::{BMK_benchFilesAdvanced, BMK_initAdvancedParams, BMK_syntheticTest};
use crate::dibio::DiB_trainFromFiles;
use crate::fileio::{
    FIO_addAbortHandler, FIO_compressFilename, FIO_compressMultipleFilenames, FIO_createContext,
    FIO_createPreferences, FIO_decompressFilename, FIO_decompressMultipleFilenames,
    FIO_determineHasStdinInput, FIO_displayCompressionParameters, FIO_freeContext,
    FIO_freePreferences, FIO_listMultipleFiles, FIO_lz4Version, FIO_lzmaVersion, FIO_overwriteMode,
    FIO_setAdaptMax, FIO_setAdaptMin, FIO_setAdaptiveMode, FIO_setAllowBlockDevices,
    FIO_setAsyncIOFlag, FIO_setChecksumFlag, FIO_setCompressionType, FIO_setContentSize,
    FIO_setDictIDFlag, FIO_setExcludeCompressedFile, FIO_setHasStdoutOutput, FIO_setJobSize,
    FIO_setLdmBucketSizeLog, FIO_setLdmFlag, FIO_setLdmHashLog, FIO_setLdmHashRateLog,
    FIO_setLdmMinMatch, FIO_setLiteralCompressionMode, FIO_setMMapDict, FIO_setMemLimit,
    FIO_setNbFilesTotal, FIO_setNbWorkers, FIO_setNotificationLevel, FIO_setOverlapLog,
    FIO_setPassThroughFlag, FIO_setPatchFromMode, FIO_setProgressSetting, FIO_setRemoveSrcFile,
    FIO_setRsyncable, FIO_setSparseWrite, FIO_setSrcSizeHint, FIO_setStreamSrcSize,
    FIO_setTargetCBlockSize, FIO_setTestMode, FIO_setUseRowMatchFinder, FIO_zlibVersion,
};
use crate::fileio_asyncio::AIO_supported;
use crate::util::{
    g_utilDisplayLevel, StdStream, UTIL_allocateFileNamesTable, UTIL_countLogicalCores,
    UTIL_countPhysicalCores, UTIL_createFileNamesTable_fromFileList, UTIL_expandFNT,
    UTIL_fakeStderrIsConsole, UTIL_fakeStdinIsConsole, UTIL_fakeStdoutIsConsole,
    UTIL_freeFileNamesTable, UTIL_getFileSize, UTIL_isConsole, UTIL_isFIFO, UTIL_isLink,
    UTIL_mergeFileNamesTable, UTIL_refFilename, UTIL_searchFileNamesTable, UTIL_traceFileStat,
};
use crate::zstdcli_trace::{TRACE_enable, TRACE_finish};
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FileNamesTable {
    pub fileNames: *mut *const core::ffi::c_char,
    pub buf: *mut core::ffi::c_char,
    pub tableSize: usize,
    pub tableCapacity: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ZSTD_bounds {
    pub error: usize,
    pub lowerBound: core::ffi::c_int,
    pub upperBound: core::ffi::c_int,
}
pub type FIO_progressSetting_e = core::ffi::c_uint;
pub const FIO_ps_always: FIO_progressSetting_e = 2;
pub const FIO_ps_never: FIO_progressSetting_e = 1;
pub const FIO_ps_auto: FIO_progressSetting_e = 0;
pub type FIO_compressionType_t = core::ffi::c_uint;
pub const FIO_lz4Compression: FIO_compressionType_t = 4;
pub const FIO_lzmaCompression: FIO_compressionType_t = 3;
pub const FIO_xzCompression: FIO_compressionType_t = 2;
pub const FIO_gzipCompression: FIO_compressionType_t = 1;
pub const FIO_zstdCompression: FIO_compressionType_t = 0;
pub type BMK_mode_t = core::ffi::c_uint;
pub const BMK_compressOnly: BMK_mode_t = 2;
pub const BMK_decodeOnly: BMK_mode_t = 1;
pub const BMK_both: BMK_mode_t = 0;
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
pub type dictType = core::ffi::c_uint;
pub const legacy: dictType = 2;
pub const fastCover: dictType = 1;
pub const cover: dictType = 0;
pub type zstd_operation_mode = core::ffi::c_uint;
pub const zom_list: zstd_operation_mode = 5;
pub const zom_train: zstd_operation_mode = 4;
pub const zom_bench: zstd_operation_mode = 3;
pub const zom_test: zstd_operation_mode = 2;
pub const zom_decompress: zstd_operation_mode = 1;
pub const zom_compress: zstd_operation_mode = 0;
pub const UTIL_FILESIZE_UNKNOWN: core::ffi::c_int = -(1);
pub const ZSTD_MINMATCH_MIN: core::ffi::c_int = 3;
pub const ZSTD_TARGETLENGTH_MAX: core::ffi::c_int = 1 << ZSTD_BLOCKSIZELOG_MAX;
pub const ZSTD_STRATEGY_MAX: core::ffi::c_int = ZSTD_btultra2 as core::ffi::c_int;
pub const ZSTD_OVERLAPLOG_MAX: core::ffi::c_int = 9;
pub const ZSTD_LDM_BUCKETSIZELOG_MAX: core::ffi::c_int = 8;
const stdinmark: &CStr = c"/*stdin*\\";
const stdoutmark: &CStr = c"/*stdout*\\";
const nulmark: &CStr = c"/dev/null";
const LZMA_EXTENSION: &CStr = c".lzma";
const XZ_EXTENSION: &CStr = c".xz";
const GZ_EXTENSION: &CStr = c".gz";
const ZSTD_EXTENSION: &CStr = c".zst";
const LZ4_EXTENSION: &CStr = c".lz4";
pub const ZSTDCLI_CLEVEL_DEFAULT: core::ffi::c_int = 3;
pub const ZSTDCLI_CLEVEL_MAX: core::ffi::c_int = 19;
const ZSTD_ZSTDMT: &CStr = c"zstdmt";
const ZSTD_UNZSTD: &CStr = c"unzstd";
const ZSTD_CAT: &CStr = c"zstdcat";
const ZSTD_ZCAT: &CStr = c"zcat";
const ZSTD_GZ: &CStr = c"gzip";
const ZSTD_GUNZIP: &CStr = c"gunzip";
const ZSTD_GZCAT: &CStr = c"gzcat";
const ZSTD_LZMA: &CStr = c"lzma";
const ZSTD_UNLZMA: &CStr = c"unlzma";
const ZSTD_XZ: &CStr = c"xz";
const ZSTD_UNXZ: &CStr = c"unxz";
const ZSTD_LZ4: &CStr = c"lz4";
const ZSTD_UNLZ4: &CStr = c"unlz4";
pub const DISPLAY_LEVEL_DEFAULT: core::ffi::c_int = 2;
static mut g_defaultDictName: *const core::ffi::c_char = c"dictionary".as_ptr();
static g_defaultMaxDictSize: core::ffi::c_uint = (110 * (1 << 10)) as core::ffi::c_uint;
static g_defaultDictCLevel: core::ffi::c_int = 3;
static g_defaultSelectivityLevel: core::ffi::c_uint = 9;
static g_defaultMaxWindowLog: core::ffi::c_uint = 27;
pub const OVERLAP_LOG_DEFAULT: core::ffi::c_int = 9999;
pub const LDM_PARAM_DEFAULT: core::ffi::c_int = 9999;
static mut g_overlapLog: u32 = OVERLAP_LOG_DEFAULT as u32;
static mut g_ldmHashLog: u32 = 0;
static mut g_ldmMinMatch: u32 = 0;
static mut g_ldmHashRateLog: u32 = LDM_PARAM_DEFAULT as u32;
static mut g_ldmBucketSizeLog: u32 = LDM_PARAM_DEFAULT as u32;
pub const DEFAULT_ACCEL: core::ffi::c_int = 1;
pub const NBWORKERS_AUTOCPU: core::ffi::c_int = 0;
static mut g_displayLevel: core::ffi::c_int = DISPLAY_LEVEL_DEFAULT;
unsafe fn checkLibVersion() {
    if strcmp(c"1.5.8".as_ptr(), ZSTD_versionString()) != 0 {
        if g_displayLevel >= 1 {
            eprintln!(
                "Error : incorrect library version (expecting : 1.5.8 ; actual : {} ) ",
                CStr::from_ptr(ZSTD_versionString()).to_string_lossy()
            );
        }
        if g_displayLevel >= 1 {
            eprintln!("Please update library to version 1.5.8, or use stand-alone zstd binary ");
        }
        exit(1);
    }
}
unsafe fn exeNameMatch(
    exeName: *const core::ffi::c_char,
    test: *const core::ffi::c_char,
) -> core::ffi::c_int {
    (strncmp(exeName, test, strlen(test)) == 0
        && (*exeName.add(strlen(test)) as core::ffi::c_int == '\0' as i32
            || *exeName.add(strlen(test)) as core::ffi::c_int == '.' as i32))
        as core::ffi::c_int
}
unsafe fn usage(programName: *const core::ffi::c_char) -> String {
    let mut out = String::new();
    out.push_str("Compress or decompress the INPUT file(s); reads from STDIN if INPUT is `-` or not provided.\n\n");
    out.push_str(&format!(
        "Usage: {} [OPTIONS...] [INPUT... | -] [-o OUTPUT]\n\n",
        CStr::from_ptr(programName).to_string_lossy(),
    ));
    out.push_str("Options:\n");
    out.push_str("  -o OUTPUT                     Write output to a single file, OUTPUT.\n");
    out.push_str("  -k, --keep                    Preserve INPUT file(s). [Default] \n");
    out.push_str("  --rm                          Remove INPUT file(s) after successful (de)compression to file.\n");
    if cfg!(feature = "gzip") && exeNameMatch(programName, ZSTD_GZ.as_ptr()) != 0 {
        out.push_str(
            "  -n, --no-name                 Do not store original filename when compressing.\n\n",
        );
    }
    out.push('\n');
    out.push_str(&format!(
        "  -#                            Desired compression level, where `#` is a number between 1 and {};\n",
        19,
    ));
    out.push_str("                                lower numbers provide faster compression, higher numbers yield\n");
    out.push_str(&format!(
        "                                better compression ratios. [Default: {}]\n\n",
        3,
    ));
    out.push_str("  -d, --decompress              Perform decompression.\n");
    out.push_str("  -D DICT                       Use DICT as the dictionary for compression or decompression.\n\n");
    out.push_str("  -f, --force                   Disable input and output checks. Allows overwriting existing files,\n");
    out.push_str("                                receiving input from the console, printing output to STDOUT, and\n");
    out.push_str("                                operating on links, block devices, etc. Unrecognized formats will be\n");
    out.push_str("                                passed-through through as-is.\n\n");
    out.push_str("  -h                            Display short usage and exit.\n");
    out.push_str("  -H, --help                    Display full help and exit.\n");
    out.push_str("  -V, --version                 Display the program version and exit.\n");
    out.push('\n');
    out
}
unsafe fn usageAdvanced(programName: *const core::ffi::c_char) {
    println!(
        "*** Zstandard CLI ({}-bit) v1.5.8, by Yann Collet ***",
        usize::BITS,
    );
    println!();
    print!("{}", usage(programName));
    println!("Advanced options:");
    println!("  -c, --stdout                  Write to STDOUT (even if it is a console) and keep the INPUT file(s).\n");
    println!("  -v, --verbose                 Enable verbose output; pass multiple times to increase verbosity.");
    println!("  -q, --quiet                   Suppress warnings; pass twice to suppress errors.");
    println!("  --trace LOG                   Log tracing information to LOG.");
    println!();
    println!("  --[no-]progress               Forcibly show/hide the progress counter. NOTE: Any (de)compressed");
    println!(
        "                                output to terminal will mix with progress counter text.\n"
    );
    println!("  -r                            Operate recursively on directories.");
    println!("  --filelist LIST               Read a list of files to operate on from LIST.");
    println!("  --output-dir-flat DIR         Store processed files in DIR.");
    println!("  --output-dir-mirror DIR       Store processed files in DIR, respecting original directory structure.");
    if AIO_supported() != 0 {
        println!("  --[no-]asyncio                Use asynchronous IO. [Default: Enabled]");
    }
    println!();
    println!("  --[no-]check                  Add XXH64 integrity checksums during compression. [Default: Add, Validate]");
    println!("                                If `-d` is present, ignore/validate checksums during decompression.");
    println!();
    println!("  --                            Treat remaining arguments after `--` as files.");
    println!();
    println!("Advanced compression options:");
    println!(
        "  --ultra                       Enable levels beyond {}, up to {}; requires more memory.",
        19,
        ZSTD_maxCLevel(),
    );
    println!(
        "  --fast[=#]                    Use to very fast compression levels. [Default: {}]",
        1,
    );
    if cfg!(feature = "gzip") && exeNameMatch(programName, ZSTD_GZ.as_ptr()) != 0 {
        println!("  --best                        Compatibility alias for `-9`.");
    }
    println!(
        "  --adapt                       Dynamically adapt compression level to I/O conditions."
    );
    println!(
        "  --long[=#]                    Enable long distance matching with window log #. [Default: {}]",
        g_defaultMaxWindowLog,
    );
    println!("  --patch-from=REF              Use REF as the reference point for Zstandard's diff engine. ");
    println!("  --patch-apply                 Equivalent for `-d --patch-from` \n");
    #[cfg(feature = "multithread")]
    {
        println!("  -T#                           Spawn # compression threads. [Default: 1; pass 0 for core count.]");
        println!("  --single-thread               Share a single thread for I/O and compression (slightly different than `-T1`).");
        println!("  --auto-threads={{physical|logical}}");
        println!("                                Use physical/logical cores when using `-T0`. [Default: Physical]\n");
        println!("  --jobsize=#                   Set job size to #. [Default: 0 (automatic)]");
        println!("  --rsyncable                   Compress using a rsync-friendly method (`--jobsize=#` sets unit size). ");
        println!();
    }
    println!(
        "  --exclude-compressed          Only compress files that are not already compressed.\n"
    );
    println!("  --stream-size=#               Specify size of streaming input from STDIN.");
    println!("  --size-hint=#                 Optimize compression parameters for streaming input of approximately size #.");
    println!("  --target-compressed-block-size=#");
    println!(
        "                                Generate compressed blocks of approximately # size.\n"
    );
    println!("  --no-dictID                   Don't write `dictID` into the header (dictionary compression only).");
    println!("  --[no-]compress-literals      Force (un)compressed literals.");
    println!("  --[no-]row-match-finder       Explicitly enable/disable the fast, row-based matchfinder for");
    println!("                                the 'greedy', 'lazy', and 'lazy2' strategies.");
    println!();
    println!("  --format=zstd                 Compress files to the `.zst` format. [Default]");
    println!("  --[no-]mmap-dict              Memory-map dictionary file rather than mallocing and loading all at once");
    if cfg!(feature = "gzip") {
        println!("  --format=gzip                 Compress files to the `.gz` format.");
    }
    if cfg!(feature = "lzma") {
        println!("  --format=xz                   Compress files to the `.xz` format.");
        println!("  --format=lzma                 Compress files to the `.lzma` format.");
    }
    println!();
    println!("Advanced decompression options:");
    println!("  -l                            Print information about Zstandard-compressed files.");
    println!("  --test                        Test compressed file integrity.");
    println!("  -M#                           Set the memory usage limit to # megabytes.");
    println!("  --[no-]sparse                 Enable sparse mode. [Default: Enabled for files, disabled for STDOUT.]");
    let mut passThroughDefault = "Disabled";
    if exeNameMatch(programName, ZSTD_CAT.as_ptr()) != 0
        || exeNameMatch(programName, ZSTD_ZCAT.as_ptr()) != 0
        || exeNameMatch(programName, ZSTD_GZCAT.as_ptr()) != 0
    {
        passThroughDefault = "Enabled";
    }
    println!(
        "  --[no-]pass-through           Pass through uncompressed files as-is. [Default: {}]",
        passThroughDefault,
    );
    println!();
    println!("Dictionary builder:");
    println!("  --train                       Create a dictionary from a training set of files.\n");
    println!("  --train-cover[=k=#,d=#,steps=#,split=#,shrink[=#]]");
    println!("                                Use the cover algorithm (with optional arguments).");
    println!("  --train-fastcover[=k=#,d=#,f=#,steps=#,split=#,accel=#,shrink[=#]]");
    println!(
        "                                Use the fast cover algorithm (with optional arguments).\n"
    );
    println!(
        "  --train-legacy[=s=#]          Use the legacy algorithm with selectivity #. [Default: {}]",
        g_defaultSelectivityLevel,
    );
    println!(
        "  -o NAME                       Use NAME as dictionary name. [Default: {}]",
        CStr::from_ptr(g_defaultDictName).to_string_lossy(),
    );
    println!(
        "  --maxdict=#                   Limit dictionary to specified size #. [Default: {}]",
        g_defaultMaxDictSize,
    );
    println!("  --dictID=#                    Force dictionary ID to #. [Default: Random]");
    println!();
    println!("Benchmark options:");
    println!(
        "  -b#                           Perform benchmarking with compression level #. [Default: {}]",
        3,
    );
    println!("  -e#                           Test all compression levels up to #; starting level is `-b#`. [Default: 1]");
    println!("  -i#                           Set the minimum evaluation to time # seconds. [Default: 3]");
    println!("  --split=#                     Split input into independent chunks of size #. [Default: No chunking]");
    println!("  -S                            Output one benchmark result per input file. [Default: Consolidated result]");
    println!("  -D dictionary                 Benchmark using dictionary ");
    println!("  --priority=rt                 Set process priority to real-time.");
}
unsafe fn badUsage(programName: *const core::ffi::c_char, parameter: *const core::ffi::c_char) {
    if g_displayLevel >= 1 {
        eprintln!(
            "Incorrect parameter: {} ",
            CStr::from_ptr(parameter).to_string_lossy()
        );
    }
    if g_displayLevel >= 2 {
        eprint!("{}", usage(programName));
    }
}
unsafe fn waitEnter() {
    eprintln!("Press enter to continue... ");
    getchar();
}
unsafe fn lastNameFromPath(path: *const core::ffi::c_char) -> *const core::ffi::c_char {
    let mut name = path;
    if !(strrchr(name, '/' as i32)).is_null() {
        name = (strrchr(name, '/' as i32)).offset(1);
    }
    if !(strrchr(name, '\\' as i32)).is_null() {
        name = (strrchr(name, '\\' as i32)).offset(1);
    }
    name
}
unsafe fn errorOut(msg: *const core::ffi::c_char) {
    if g_displayLevel >= 1 {
        eprintln!("{} ", CStr::from_ptr(msg).to_string_lossy());
    }
    exit(1);
}
unsafe fn readU32FromCharChecked(
    stringPtr: *mut *const core::ffi::c_char,
    value: *mut core::ffi::c_uint,
) -> core::ffi::c_int {
    let mut result = 0;
    while **stringPtr as core::ffi::c_int >= '0' as i32
        && **stringPtr as core::ffi::c_int <= '9' as i32
    {
        let max = (-(1 as core::ffi::c_int) as core::ffi::c_uint).wrapping_div(10);
        let last = result;
        if result > max {
            return 1;
        }
        result = result.wrapping_mul(10);
        result = result
            .wrapping_add((**stringPtr as core::ffi::c_int - '0' as i32) as core::ffi::c_uint);
        if result < last {
            return 1;
        }
        *stringPtr = (*stringPtr).offset(1);
    }
    if **stringPtr as core::ffi::c_int == 'K' as i32
        || **stringPtr as core::ffi::c_int == 'M' as i32
    {
        let maxK = -(1 as core::ffi::c_int) as core::ffi::c_uint >> 10;
        if result > maxK {
            return 1;
        }
        result <<= 10;
        if **stringPtr as core::ffi::c_int == 'M' as i32 {
            if result > maxK {
                return 1;
            }
            result <<= 10;
        }
        *stringPtr = (*stringPtr).offset(1);
        if **stringPtr as core::ffi::c_int == 'i' as i32 {
            *stringPtr = (*stringPtr).offset(1);
        }
        if **stringPtr as core::ffi::c_int == 'B' as i32 {
            *stringPtr = (*stringPtr).offset(1);
        }
    }
    *value = result;
    0
}
unsafe fn readU32FromChar(stringPtr: *mut *const core::ffi::c_char) -> core::ffi::c_uint {
    let mut result: core::ffi::c_uint = 0;
    if readU32FromCharChecked(stringPtr, &mut result) != 0 {
        errorOut(c"error: numeric value overflows 32-bit unsigned int".as_ptr());
    }
    result
}
unsafe fn readIntFromChar(stringPtr: *mut *const core::ffi::c_char) -> core::ffi::c_int {
    let mut sign = 1;
    let mut result: core::ffi::c_uint = 0;
    if **stringPtr as core::ffi::c_int == '-' as i32 {
        *stringPtr = (*stringPtr).offset(1);
        sign = -(1);
    }
    if readU32FromCharChecked(stringPtr, &mut result) != 0 {
        errorOut(c"error: numeric value overflows 32-bit int".as_ptr());
    }
    result as core::ffi::c_int * sign
}
unsafe fn readSizeTFromCharChecked(
    stringPtr: *mut *const core::ffi::c_char,
    value: *mut usize,
) -> core::ffi::c_int {
    let mut result = 0;
    while **stringPtr as core::ffi::c_int >= '0' as i32
        && **stringPtr as core::ffi::c_int <= '9' as i32
    {
        let max = -(1 as core::ffi::c_int) as usize / 10;
        let last = result;
        if result > max {
            return 1;
        }
        result *= 10;
        result = result.wrapping_add((**stringPtr as core::ffi::c_int - '0' as i32) as usize);
        if result < last {
            return 1;
        }
        *stringPtr = (*stringPtr).offset(1);
    }
    if **stringPtr as core::ffi::c_int == 'K' as i32
        || **stringPtr as core::ffi::c_int == 'M' as i32
    {
        let maxK = -(1 as core::ffi::c_int) as usize >> 10;
        if result > maxK {
            return 1;
        }
        result <<= 10;
        if **stringPtr as core::ffi::c_int == 'M' as i32 {
            if result > maxK {
                return 1;
            }
            result <<= 10;
        }
        *stringPtr = (*stringPtr).offset(1);
        if **stringPtr as core::ffi::c_int == 'i' as i32 {
            *stringPtr = (*stringPtr).offset(1);
        }
        if **stringPtr as core::ffi::c_int == 'B' as i32 {
            *stringPtr = (*stringPtr).offset(1);
        }
    }
    *value = result;
    0
}
unsafe fn readSizeTFromChar(stringPtr: *mut *const core::ffi::c_char) -> usize {
    let mut result: usize = 0;
    if readSizeTFromCharChecked(stringPtr, &mut result) != 0 {
        errorOut(c"error: numeric value overflows usize".as_ptr());
    }
    result
}
unsafe fn longCommandWArg(
    stringPtr: *mut *const core::ffi::c_char,
    longCommand: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let comSize = strlen(longCommand);
    let result = (strncmp(*stringPtr, longCommand, comSize) == 0) as core::ffi::c_int;
    if result != 0 {
        *stringPtr = (*stringPtr).add(comSize);
    }
    result
}
const kDefaultRegression: core::ffi::c_uint = 1;
unsafe fn parseCoverParameters(
    mut stringPtr: *const core::ffi::c_char,
    params: *mut ZDICT_cover_params_t,
) -> core::ffi::c_uint {
    ptr::write_bytes(params as *mut u8, 0, size_of::<ZDICT_cover_params_t>());
    loop {
        if longCommandWArg(&mut stringPtr, c"k=".as_ptr()) != 0 {
            (*params).k = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"d=".as_ptr()) != 0 {
            (*params).d = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"steps=".as_ptr()) != 0 {
            (*params).steps = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"split=".as_ptr()) != 0 {
            let splitPercentage = readU32FromChar(&mut stringPtr);
            (*params).splitPoint = splitPercentage as core::ffi::c_double / 100.0f64;
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"shrink".as_ptr()) != 0 {
            (*params).shrinkDictMaxRegression = kDefaultRegression;
            (*params).shrinkDict = 1;
            if *stringPtr.offset(0) as core::ffi::c_int == '=' as i32 {
                stringPtr = stringPtr.offset(1);
                (*params).shrinkDictMaxRegression = readU32FromChar(&mut stringPtr);
            }
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else {
            return 0;
        }
    }
    if *stringPtr.offset(0) as core::ffi::c_int != 0 {
        return 0;
    }
    if g_displayLevel >= 4 {
        eprintln!(
            "cover: k={}\nd={}\nsteps={}\nsplit={}\nshrink{}",
            (*params).k,
            (*params).d,
            (*params).steps,
            ((*params).splitPoint * 100.0) as core::ffi::c_uint,
            (*params).shrinkDictMaxRegression
        );
    }
    1
}
unsafe fn parseFastCoverParameters(
    mut stringPtr: *const core::ffi::c_char,
    params: *mut ZDICT_fastCover_params_t,
) -> core::ffi::c_uint {
    ptr::write_bytes(params as *mut u8, 0, size_of::<ZDICT_fastCover_params_t>());
    loop {
        if longCommandWArg(&mut stringPtr, c"k=".as_ptr()) != 0 {
            (*params).k = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"d=".as_ptr()) != 0 {
            (*params).d = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"f=".as_ptr()) != 0 {
            (*params).f = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"steps=".as_ptr()) != 0 {
            (*params).steps = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"accel=".as_ptr()) != 0 {
            (*params).accel = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"split=".as_ptr()) != 0 {
            let splitPercentage = readU32FromChar(&mut stringPtr);
            (*params).splitPoint = splitPercentage as core::ffi::c_double / 100.0f64;
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"shrink".as_ptr()) != 0 {
            (*params).shrinkDictMaxRegression = kDefaultRegression;
            (*params).shrinkDict = 1;
            if *stringPtr.offset(0) as core::ffi::c_int == '=' as i32 {
                stringPtr = stringPtr.offset(1);
                (*params).shrinkDictMaxRegression = readU32FromChar(&mut stringPtr);
            }
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else {
            return 0;
        }
    }
    if *stringPtr.offset(0) as core::ffi::c_int != 0 {
        return 0;
    }
    if g_displayLevel >= 4 {
        eprintln!(
            "cover: k={}\nd={}\nf={}\nsteps={}\nsplit={}\naccel={}\nshrink={}",
            (*params).k,
            (*params).d,
            (*params).f,
            (*params).steps,
            ((*params).splitPoint * 100.0) as core::ffi::c_uint,
            (*params).accel,
            (*params).shrinkDictMaxRegression
        );
    }
    1
}
unsafe fn parseLegacyParameters(
    mut stringPtr: *const core::ffi::c_char,
    selectivity: *mut core::ffi::c_uint,
) -> core::ffi::c_uint {
    if longCommandWArg(&mut stringPtr, c"s=".as_ptr()) == 0
        && longCommandWArg(&mut stringPtr, c"selectivity=".as_ptr()) == 0
    {
        return 0;
    }
    *selectivity = readU32FromChar(&mut stringPtr);
    if *stringPtr.offset(0) as core::ffi::c_int != 0 {
        return 0;
    }
    if g_displayLevel >= 4 {
        eprintln!("legacy: selectivity={}", *selectivity);
    }
    1
}

fn defaultCoverParams() -> ZDICT_cover_params_t {
    ZDICT_cover_params_t {
        d: 8,
        steps: 4,
        splitPoint: 1.0f64,
        shrinkDict: 0,
        shrinkDictMaxRegression: kDefaultRegression,
        ..Default::default()
    }
}

fn defaultFastCoverParams() -> ZDICT_fastCover_params_t {
    ZDICT_fastCover_params_t {
        d: 8,
        f: 20,
        steps: 4,
        splitPoint: 0.75f64,
        accel: DEFAULT_ACCEL as core::ffi::c_uint,
        shrinkDict: 0,
        shrinkDictMaxRegression: kDefaultRegression,
        ..Default::default()
    }
}

unsafe fn parseAdaptParameters(
    mut stringPtr: *const core::ffi::c_char,
    adaptMinPtr: *mut core::ffi::c_int,
    adaptMaxPtr: *mut core::ffi::c_int,
) -> core::ffi::c_uint {
    loop {
        if longCommandWArg(&mut stringPtr, c"min=".as_ptr()) != 0 {
            *adaptMinPtr = readIntFromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"max=".as_ptr()) != 0 {
            *adaptMaxPtr = readIntFromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else {
            if g_displayLevel >= 4 {
                eprintln!("invalid compression parameter ");
            }
            return 0;
        }
    }
    if *stringPtr.offset(0) as core::ffi::c_int != 0 {
        return 0;
    }
    if *adaptMinPtr > *adaptMaxPtr {
        if g_displayLevel >= 4 {
            eprintln!("incoherent adaptation limits ");
        }
        return 0;
    }
    1
}
unsafe fn parseCompressionParameters(
    mut stringPtr: *const core::ffi::c_char,
    params: *mut ZSTD_compressionParameters,
) -> core::ffi::c_uint {
    loop {
        if longCommandWArg(&mut stringPtr, c"windowLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"wlog=".as_ptr()) != 0
        {
            (*params).windowLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"chainLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"clog=".as_ptr()) != 0
        {
            (*params).chainLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"hashLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"hlog=".as_ptr()) != 0
        {
            (*params).hashLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"searchLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"slog=".as_ptr()) != 0
        {
            (*params).searchLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"minMatch=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"mml=".as_ptr()) != 0
        {
            (*params).minMatch = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"targetLength=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"tlen=".as_ptr()) != 0
        {
            (*params).targetLength = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"strategy=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"strat=".as_ptr()) != 0
        {
            (*params).strategy = readU32FromChar(&mut stringPtr) as ZSTD_strategy;
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"overlapLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"ovlog=".as_ptr()) != 0
        {
            g_overlapLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"ldmHashLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"lhlog=".as_ptr()) != 0
        {
            g_ldmHashLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"ldmMinMatch=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"lmml=".as_ptr()) != 0
        {
            g_ldmMinMatch = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"ldmBucketSizeLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"lblog=".as_ptr()) != 0
        {
            g_ldmBucketSizeLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else if longCommandWArg(&mut stringPtr, c"ldmHashRateLog=".as_ptr()) != 0
            || longCommandWArg(&mut stringPtr, c"lhrlog=".as_ptr()) != 0
        {
            g_ldmHashRateLog = readU32FromChar(&mut stringPtr);
            if *stringPtr.offset(0) as core::ffi::c_int != ',' as i32 {
                break;
            }
            stringPtr = stringPtr.offset(1);
        } else {
            if g_displayLevel >= 4 {
                eprintln!("invalid compression parameter ");
            }
            return 0;
        }
    }
    if *stringPtr.offset(0) as core::ffi::c_int != 0 {
        return 0;
    }
    1
}
unsafe fn setMaxCompression(params: *mut ZSTD_compressionParameters) {
    (*params).windowLog = ZSTD_WINDOWLOG_MAX as core::ffi::c_uint;
    (*params).chainLog = ZSTD_CHAINLOG_MAX as core::ffi::c_uint;
    (*params).hashLog = ZSTD_HASHLOG_MAX as core::ffi::c_uint;
    (*params).searchLog = ZSTD_SEARCHLOG_MAX as core::ffi::c_uint;
    (*params).minMatch = ZSTD_MINMATCH_MIN as core::ffi::c_uint;
    (*params).targetLength = ZSTD_TARGETLENGTH_MAX as core::ffi::c_uint;
    (*params).strategy = ZSTD_STRATEGY_MAX as ZSTD_strategy;
    g_overlapLog = ZSTD_OVERLAPLOG_MAX as u32;
    g_ldmHashLog = ZSTD_LDM_HASHLOG_MAX as u32;
    g_ldmHashRateLog = 0;
    g_ldmMinMatch = 16;
    g_ldmBucketSizeLog = ZSTD_LDM_BUCKETSIZELOG_MAX as u32;
}
unsafe fn printVersion() {
    if g_displayLevel < DISPLAY_LEVEL_DEFAULT {
        println!("1.5.8");
        return;
    }
    println!(
        "*** Zstandard CLI ({}-bit) v1.5.8, by Yann Collet ***",
        usize::BITS,
    );
    if g_displayLevel >= 3 {
        print!("*** supports: zstd");
        print!(", zstd legacy v0.{}+", 5);
        if cfg!(feature = "gzip") {
            print!(", gzip");
        }
        if cfg!(feature = "lzma") {
            print!(", lzma, xz ");
        }
        println!();
        if g_displayLevel >= 4 {
            println!(
                "zlib version {}",
                CStr::from_ptr(FIO_zlibVersion()).to_string_lossy()
            );
            println!(
                "lz4 version {}",
                CStr::from_ptr(FIO_lz4Version()).to_string_lossy()
            );
            println!(
                "lzma version {}",
                CStr::from_ptr(FIO_lzmaVersion()).to_string_lossy()
            );
            println!(
                "{}",
                cfg_select! {
                    feature = "multithread" => "supports Multithreading ",
                    _ => "single-thread operations only ",
                }
            );
            println!("_POSIX_C_SOURCE defined: {}L", 200809);
            println!("_POSIX_VERSION defined: {}L ", 200809);
            println!("PLATFORM_POSIX_VERSION defined: {}L", 200809);
            if ZSTD_isDeterministicBuild() == 0 {
                println!("non-deterministic build");
            }
        }
    }
}
const ZSTD_NB_STRATEGIES: usize = 9;
static ZSTD_strategyMap: [&CStr; ZSTD_NB_STRATEGIES + 1] = [
    c"",
    c"ZSTD_fast",
    c"ZSTD_dfast",
    c"ZSTD_greedy",
    c"ZSTD_lazy",
    c"ZSTD_lazy2",
    c"ZSTD_btlazy2",
    c"ZSTD_btopt",
    c"ZSTD_btultra",
    c"ZSTD_btultra2",
];
unsafe fn printDefaultCParams(
    filename: *const core::ffi::c_char,
    dictFileName: *const core::ffi::c_char,
    cLevel: core::ffi::c_int,
) {
    let fileSize = UTIL_getFileSize(filename) as core::ffi::c_ulonglong;
    let dictSize = if !dictFileName.is_null() {
        UTIL_getFileSize(dictFileName) as usize
    } else {
        0
    };
    let cParams = ZSTD_getCParams(cLevel, fileSize, dictSize);
    if fileSize != UTIL_FILESIZE_UNKNOWN as core::ffi::c_ulonglong {
        eprintln!(
            "{} ({} bytes)",
            CStr::from_ptr(filename).to_string_lossy(),
            fileSize
        );
    } else {
        eprintln!(
            "{} (src size unknown)",
            CStr::from_ptr(filename).to_string_lossy()
        );
    }
    eprintln!(" - windowLog     : {}", cParams.windowLog);
    eprintln!(" - chainLog      : {}", cParams.chainLog);
    eprintln!(" - hashLog       : {}", cParams.hashLog);
    eprintln!(" - searchLog     : {}", cParams.searchLog);
    eprintln!(" - minMatch      : {}", cParams.minMatch);
    eprintln!(" - targetLength  : {}", cParams.targetLength);
    assert!(
        (cParams.strategy as core::ffi::c_uint) < (ZSTD_NB_STRATEGIES + 1) as core::ffi::c_uint
    );
    eprintln!(
        " - strategy      : {} ({})",
        CStr::from_ptr(ZSTD_strategyMap[cParams.strategy as usize].as_ptr()).to_string_lossy(),
        cParams.strategy as core::ffi::c_uint
    );
}
unsafe fn printActualCParams(
    filename: *const core::ffi::c_char,
    dictFileName: *const core::ffi::c_char,
    cLevel: core::ffi::c_int,
    cParams: *const ZSTD_compressionParameters,
) {
    let fileSize = UTIL_getFileSize(filename) as core::ffi::c_ulonglong;
    let dictSize = if !dictFileName.is_null() {
        UTIL_getFileSize(dictFileName) as usize
    } else {
        0
    };
    let mut actualCParams = ZSTD_getCParams(cLevel, fileSize, dictSize);
    assert!(g_displayLevel >= 4);
    actualCParams.windowLog = if (*cParams).windowLog == 0 {
        actualCParams.windowLog
    } else {
        (*cParams).windowLog
    };
    actualCParams.chainLog = if (*cParams).chainLog == 0 {
        actualCParams.chainLog
    } else {
        (*cParams).chainLog
    };
    actualCParams.hashLog = if (*cParams).hashLog == 0 {
        actualCParams.hashLog
    } else {
        (*cParams).hashLog
    };
    actualCParams.searchLog = if (*cParams).searchLog == 0 {
        actualCParams.searchLog
    } else {
        (*cParams).searchLog
    };
    actualCParams.minMatch = if (*cParams).minMatch == 0 {
        actualCParams.minMatch
    } else {
        (*cParams).minMatch
    };
    actualCParams.targetLength = if (*cParams).targetLength == 0 {
        actualCParams.targetLength
    } else {
        (*cParams).targetLength
    };
    actualCParams.strategy = (if (*cParams).strategy as core::ffi::c_uint == 0 {
        actualCParams.strategy as core::ffi::c_uint
    } else {
        (*cParams).strategy as core::ffi::c_uint
    }) as ZSTD_strategy;
    eprintln!(
        "--zstd=wlog={},clog={},hlog={},slog={},mml={},tlen={},strat={}",
        actualCParams.windowLog,
        actualCParams.chainLog,
        actualCParams.hashLog,
        actualCParams.searchLog,
        actualCParams.minMatch,
        actualCParams.targetLength,
        actualCParams.strategy as core::ffi::c_uint
    );
}
const ENV_CLEVEL: &CStr = c"ZSTD_CLEVEL";
const ENV_NBWORKERS: &CStr = c"ZSTD_NBTHREADS";
unsafe fn init_cLevel() -> core::ffi::c_int {
    let env: *const core::ffi::c_char = getenv(ENV_CLEVEL.as_ptr());
    if !env.is_null() {
        let mut ptr = env;
        let mut sign = 1;
        if *ptr as core::ffi::c_int == '-' as i32 {
            sign = -(1);
            ptr = ptr.offset(1);
        } else if *ptr as core::ffi::c_int == '+' as i32 {
            ptr = ptr.offset(1);
        }
        if *ptr as core::ffi::c_int >= '0' as i32 && *ptr as core::ffi::c_int <= '9' as i32 {
            let mut absLevel: core::ffi::c_uint = 0;
            if readU32FromCharChecked(&mut ptr, &mut absLevel) != 0 {
                if g_displayLevel >= 2 {
                    eprintln!("Ignore environment variable setting ZSTD_CLEVEL={}: numeric value too large ", CStr::from_ptr(env).to_string_lossy());
                }
                return ZSTDCLI_CLEVEL_DEFAULT;
            } else if *ptr as core::ffi::c_int == 0 {
                return sign * absLevel as core::ffi::c_int;
            }
        }
        if g_displayLevel >= 2 {
            eprintln!(
                "Ignore environment variable setting ZSTD_CLEVEL={}: not a valid integer value ",
                CStr::from_ptr(env).to_string_lossy()
            );
        }
    }
    ZSTDCLI_CLEVEL_DEFAULT
}
fn default_nbWorkers() -> core::ffi::c_uint {
    (UTIL_countLogicalCores() / 4).clamp(1, 4) as core::ffi::c_uint
}
unsafe fn init_nbWorkers() -> core::ffi::c_uint {
    if !cfg!(feature = "multithread") {
        return 1;
    }
    let env: *const core::ffi::c_char = getenv(ENV_NBWORKERS.as_ptr());
    if !env.is_null() {
        let mut ptr = env;
        if *ptr as core::ffi::c_int >= '0' as i32 && *ptr as core::ffi::c_int <= '9' as i32 {
            let mut nbThreads: core::ffi::c_uint = 0;
            if readU32FromCharChecked(&mut ptr, &mut nbThreads) != 0 {
                if g_displayLevel >= 2 {
                    eprintln!("Ignore environment variable setting ZSTD_NBTHREADS={}: numeric value too large ", CStr::from_ptr(env).to_string_lossy());
                }
                return default_nbWorkers();
            } else if *ptr as core::ffi::c_int == 0 {
                return nbThreads;
            }
        }
        if g_displayLevel >= 2 {
            eprintln!("Ignore environment variable setting ZSTD_NBTHREADS={}: not a valid unsigned value ", CStr::from_ptr(env).to_string_lossy());
        }
    }
    default_nbWorkers()
}
pub const MINCLEVEL: core::ffi::c_int = ZSTD_minCLevel();
pub const MAXCLEVEL: core::ffi::c_int = ZSTD_maxCLevel();
unsafe fn main_0(
    argCount: core::ffi::c_int,
    argv: *mut *const core::ffi::c_char,
) -> core::ffi::c_int {
    let mut argNb: core::ffi::c_int = 0;
    let mut followLinks = 0;
    let mut allowBlockDevices = 0;
    let mut forceStdin = 0;
    let mut forceStdout = 0;
    let mut hasStdout = 0;
    let mut ldmFlag = 0;
    let mut main_pause = 0;
    let mut adapt = 0;
    let mut adaptMin = MINCLEVEL;
    let mut adaptMax = MAXCLEVEL;
    let mut rsyncable = 0;
    let mut nextArgumentsAreFiles = 0;
    let mut operationResult = 0;
    let mut separateFiles = 0;
    let mut setRealTimePrio = 0;
    let mut singleThread = 0;
    let mut defaultLogicalCores = 0;
    let mut showDefaultCParams = 0;
    let mut contentSize = 1;
    let mut removeSrcFile = 0;
    let mut cLevel = init_cLevel();
    let mut ultra = 0;
    let mut cLevelLast = MINCLEVEL - 1;
    let mut setThreads_non1 = 0;
    let mut nbWorkers = init_nbWorkers();
    let mut mmapDict = ParamSwitch::Auto;
    let mut useRowMatchFinder = ParamSwitch::Auto;
    let mut cType = FIO_zstdCompression;
    let mut compressibility = -1.0f64;
    let mut bench_nbSeconds = 3;
    let mut chunkSize = 0;
    let prefs = FIO_createPreferences();
    let fCtx = FIO_createContext();
    let mut progress = FIO_ps_auto;
    let mut operation = zom_compress;
    let mut compressionParams = ZSTD_compressionParameters {
        windowLog: 0,
        chainLog: 0,
        hashLog: 0,
        searchLog: 0,
        minMatch: 0,
        targetLength: 0,
        strategy: 0,
    };
    let mut recursive = 0;
    let mut memLimit = 0;
    let mut filenames = UTIL_allocateFileNamesTable(argCount as usize);
    let file_of_names = UTIL_allocateFileNamesTable(argCount as usize);
    let mut programName = *argv.offset(0);
    let mut outFileName = core::ptr::null();
    let mut outDirName = core::ptr::null();
    let mut outMirroredDirName = core::ptr::null();
    let mut dictFileName = core::ptr::null();
    let mut patchFromDictFileName = core::ptr::null();
    let mut suffix = ZSTD_EXTENSION.as_ptr();
    let mut maxDictSize = g_defaultMaxDictSize;
    let mut dictID = 0;
    let mut streamSrcSize = 0;
    let mut targetCBlockSize = 0;
    let mut srcSizeHint = 0;
    let mut nbInputFileNames = 0;
    let mut dictCLevel = g_defaultDictCLevel;
    let mut dictSelect = g_defaultSelectivityLevel;
    let mut coverParams = defaultCoverParams();
    let mut fastCoverParams = defaultFastCoverParams();
    let mut dict = fastCover;
    let mut benchParams = BMK_initAdvancedParams();
    let mut literalCompressionMode = ParamSwitch::Auto;
    checkLibVersion();
    assert!(argCount >= 1);
    if filenames.is_null() || file_of_names.is_null() {
        if g_displayLevel >= 1 {
            eprintln!("zstd: allocation error ");
        }
        exit(1);
    }
    programName = lastNameFromPath(programName);
    if exeNameMatch(programName, ZSTD_ZSTDMT.as_ptr()) != 0 {
        nbWorkers = NBWORKERS_AUTOCPU as core::ffi::c_uint;
        singleThread = 0;
    }
    if exeNameMatch(programName, ZSTD_UNZSTD.as_ptr()) != 0 {
        operation = zom_decompress;
    }
    if exeNameMatch(programName, ZSTD_CAT.as_ptr()) != 0 {
        operation = zom_decompress;
        FIO_overwriteMode(prefs);
        forceStdout = 1;
        followLinks = 1;
        FIO_setPassThroughFlag(prefs, 1);
        outFileName = stdoutmark.as_ptr();
        g_displayLevel = 1;
    }
    if exeNameMatch(programName, ZSTD_ZCAT.as_ptr()) != 0 {
        operation = zom_decompress;
        FIO_overwriteMode(prefs);
        forceStdout = 1;
        followLinks = 1;
        FIO_setPassThroughFlag(prefs, 1);
        outFileName = stdoutmark.as_ptr();
        g_displayLevel = 1;
    }
    if exeNameMatch(programName, ZSTD_GZ.as_ptr()) != 0 {
        suffix = GZ_EXTENSION.as_ptr();
        cType = FIO_gzipCompression;
        removeSrcFile = 1;
        cLevel = 6;
        dictCLevel = cLevel;
    }
    if exeNameMatch(programName, ZSTD_GUNZIP.as_ptr()) != 0 {
        operation = zom_decompress;
        removeSrcFile = 1;
    }
    if exeNameMatch(programName, ZSTD_GZCAT.as_ptr()) != 0 {
        operation = zom_decompress;
        FIO_overwriteMode(prefs);
        forceStdout = 1;
        followLinks = 1;
        FIO_setPassThroughFlag(prefs, 1);
        outFileName = stdoutmark.as_ptr();
        g_displayLevel = 1;
    }
    if exeNameMatch(programName, ZSTD_LZMA.as_ptr()) != 0 {
        suffix = LZMA_EXTENSION.as_ptr();
        cType = FIO_lzmaCompression;
        removeSrcFile = 1;
    }
    if exeNameMatch(programName, ZSTD_UNLZMA.as_ptr()) != 0 {
        operation = zom_decompress;
        cType = FIO_lzmaCompression;
        removeSrcFile = 1;
    }
    if exeNameMatch(programName, ZSTD_XZ.as_ptr()) != 0 {
        suffix = XZ_EXTENSION.as_ptr();
        cType = FIO_xzCompression;
        removeSrcFile = 1;
    }
    if exeNameMatch(programName, ZSTD_UNXZ.as_ptr()) != 0 {
        operation = zom_decompress;
        cType = FIO_xzCompression;
        removeSrcFile = 1;
    }
    if exeNameMatch(programName, ZSTD_LZ4.as_ptr()) != 0 {
        suffix = LZ4_EXTENSION.as_ptr();
        cType = FIO_lz4Compression;
    }
    if exeNameMatch(programName, ZSTD_UNLZ4.as_ptr()) != 0 {
        operation = zom_decompress;
        cType = FIO_lz4Compression;
    }
    ptr::write_bytes(
        &mut compressionParams as *mut ZSTD_compressionParameters as *mut u8,
        0,
        size_of::<ZSTD_compressionParameters>(),
    );
    FIO_addAbortHandler();
    argNb = 1;

    'end: {
        loop {
            if argNb >= argCount {
                break;
            }
            let mut argument = *argv.offset(argNb as isize);
            let originalArgument = argument;

            macro_rules! NEXT_FIELD {
                ($ptr:ident) => {
                    if *argument as u8 == b'=' {
                        argument = argument.offset(1);
                        $ptr = argument;
                        argument = argument.add(strlen($ptr));
                    } else {
                        argNb += 1;
                        if argNb >= argCount {
                            if g_displayLevel >= 1 {
                                eprintln!("error: missing command argument ");
                            }
                            operationResult = 1;
                            break 'end;
                        } else {
                            $ptr = *argv.offset(argNb as isize);
                            assert!(!$ptr.is_null());
                            if *$ptr.offset(0) as u8 == b'-' {
                                if g_displayLevel >= 1 {
                                    eprintln!("error: command cannot be separated from its argument by another command ");
                                }
                                operationResult = 1;
                                break 'end;
                            }
                        }
                    }
                }
            }

            macro_rules! NEXT_UINT32 {
                ($_varu32:ident) => {
                    let mut __nb;
                    NEXT_FIELD!(__nb);
                    $_varu32 = readU32FromChar(&mut __nb);
                    if *__nb != 0 {
                        errorOut(
                            c"error: only numeric values with optional suffixes K, KB, KiB, M, MB, MiB are allowed"
                                .as_ptr(),
                        );
                    }
                }
            }

            macro_rules! NEXT_TSIZE {
                ($_varTsize:ident) => {
                    let mut __nb;
                    NEXT_FIELD!(__nb);
                    $_varTsize = readSizeTFromChar(&mut __nb);
                    if *__nb != 0 {
                        errorOut(
                            c"error: only numeric values with optional suffixes K, KB, KiB, M, MB, MiB are allowed"
                                .as_ptr(),
                        );
                    }
                }
            }

            if !argument.is_null() {
                if nextArgumentsAreFiles != 0 {
                    UTIL_refFilename(filenames, argument);
                } else if strcmp(argument, c"-".as_ptr()) == 0 {
                    UTIL_refFilename(filenames, stdinmark.as_ptr());
                } else if *argument.offset(0) as core::ffi::c_int == '-' as i32 {
                    if *argument.offset(1) as core::ffi::c_int == '-' as i32 {
                        if strcmp(argument, c"--".as_ptr()) == 0 {
                            nextArgumentsAreFiles = 1;
                        } else if strcmp(argument, c"--list".as_ptr()) == 0 {
                            operation = zom_list;
                        } else if strcmp(argument, c"--compress".as_ptr()) == 0 {
                            operation = zom_compress;
                        } else if strcmp(argument, c"--decompress".as_ptr()) == 0
                            || strcmp(argument, c"--uncompress".as_ptr()) == 0
                        {
                            operation = zom_decompress;
                        } else if strcmp(argument, c"--force".as_ptr()) == 0 {
                            FIO_overwriteMode(prefs);
                            forceStdin = 1;
                            forceStdout = 1;
                            followLinks = 1;
                            allowBlockDevices = 1;
                        } else if strcmp(argument, c"--version".as_ptr()) == 0 {
                            printVersion();
                            operationResult = 0;
                            break 'end;
                        } else if strcmp(argument, c"--help".as_ptr()) == 0 {
                            usageAdvanced(programName);
                            operationResult = 0;
                            break 'end;
                        } else if strcmp(argument, c"--verbose".as_ptr()) == 0 {
                            g_displayLevel += 1;
                        } else if strcmp(argument, c"--quiet".as_ptr()) == 0 {
                            g_displayLevel -= 1;
                        } else if strcmp(argument, c"--stdout".as_ptr()) == 0 {
                            forceStdout = 1;
                            outFileName = stdoutmark.as_ptr();
                        } else if strcmp(argument, c"--ultra".as_ptr()) == 0 {
                            ultra = 1;
                        } else if strcmp(argument, c"--check".as_ptr()) == 0 {
                            FIO_setChecksumFlag(prefs, 2);
                        } else if strcmp(argument, c"--no-check".as_ptr()) == 0 {
                            FIO_setChecksumFlag(prefs, 0);
                        } else if strcmp(argument, c"--sparse".as_ptr()) == 0 {
                            FIO_setSparseWrite(prefs, 2);
                        } else if strcmp(argument, c"--no-sparse".as_ptr()) == 0 {
                            FIO_setSparseWrite(prefs, 0);
                        } else if strcmp(argument, c"--pass-through".as_ptr()) == 0 {
                            FIO_setPassThroughFlag(prefs, 1);
                        } else if strcmp(argument, c"--no-pass-through".as_ptr()) == 0 {
                            FIO_setPassThroughFlag(prefs, 0);
                        } else if strcmp(argument, c"--test".as_ptr()) == 0 {
                            operation = zom_test;
                        } else if strcmp(argument, c"--asyncio".as_ptr()) == 0 {
                            FIO_setAsyncIOFlag(prefs, 1);
                        } else if strcmp(argument, c"--no-asyncio".as_ptr()) == 0 {
                            FIO_setAsyncIOFlag(prefs, 0);
                        } else if strcmp(argument, c"--train".as_ptr()) == 0 {
                            operation = zom_train;
                            if outFileName.is_null() {
                                outFileName = g_defaultDictName;
                            }
                        } else if strcmp(argument, c"--no-dictID".as_ptr()) == 0 {
                            FIO_setDictIDFlag(prefs, 0);
                        } else if strcmp(argument, c"--keep".as_ptr()) == 0 {
                            removeSrcFile = 0;
                        } else if strcmp(argument, c"--rm".as_ptr()) == 0 {
                            removeSrcFile = 1;
                        } else if strcmp(argument, c"--priority=rt".as_ptr()) == 0 {
                            setRealTimePrio = 1;
                        } else if strcmp(argument, c"--show-default-cparams".as_ptr()) == 0 {
                            showDefaultCParams = 1;
                        } else if strcmp(argument, c"--content-size".as_ptr()) == 0 {
                            contentSize = 1;
                        } else if strcmp(argument, c"--no-content-size".as_ptr()) == 0 {
                            contentSize = 0;
                        } else if strcmp(argument, c"--adapt".as_ptr()) == 0 {
                            adapt = 1;
                        } else if strcmp(argument, c"--no-row-match-finder".as_ptr()) == 0 {
                            useRowMatchFinder = ParamSwitch::Disable;
                        } else if strcmp(argument, c"--row-match-finder".as_ptr()) == 0 {
                            useRowMatchFinder = ParamSwitch::Enable;
                        } else if longCommandWArg(&mut argument, c"--adapt=".as_ptr()) != 0 {
                            adapt = 1;
                            if parseAdaptParameters(argument, &mut adaptMin, &mut adaptMax) == 0 {
                                badUsage(programName, originalArgument);
                                operationResult = 1;
                                break 'end;
                            }
                        } else if strcmp(argument, c"--single-thread".as_ptr()) == 0 {
                            nbWorkers = 0;
                            singleThread = 1;
                        } else if strcmp(argument, c"--format=zstd".as_ptr()) == 0 {
                            suffix = ZSTD_EXTENSION.as_ptr();
                            cType = FIO_zstdCompression;
                        } else if strcmp(argument, c"--mmap-dict".as_ptr()) == 0 {
                            mmapDict = ParamSwitch::Enable;
                        } else if strcmp(argument, c"--no-mmap-dict".as_ptr()) == 0 {
                            mmapDict = ParamSwitch::Disable;
                        } else if cfg!(feature = "gzip")
                            && strcmp(argument, c"--format=gzip".as_ptr()) == 0
                        {
                            suffix = GZ_EXTENSION.as_ptr();
                            cType = FIO_gzipCompression;
                        } else {
                            if cfg!(feature = "gzip")
                                && exeNameMatch(programName, ZSTD_GZ.as_ptr()) != 0
                            {
                                if strcmp(argument, c"--best".as_ptr()) == 0 {
                                    cLevel = 9;
                                    dictCLevel = cLevel;
                                    continue;
                                } else if strcmp(argument, c"--no-name".as_ptr()) == 0 {
                                    continue;
                                }
                            }
                            if cfg!(feature = "lzma")
                                && strcmp(argument, c"--format=lzma".as_ptr()) == 0
                            {
                                suffix = LZMA_EXTENSION.as_ptr();
                                cType = FIO_lzmaCompression;
                            } else if cfg!(feature = "lzma")
                                && strcmp(argument, c"--format=xz".as_ptr()) == 0
                            {
                                suffix = XZ_EXTENSION.as_ptr();
                                cType = FIO_xzCompression;
                            } else if strcmp(argument, c"--rsyncable".as_ptr()) == 0 {
                                rsyncable = 1;
                            } else if strcmp(argument, c"--compress-literals".as_ptr()) == 0 {
                                literalCompressionMode = ParamSwitch::Enable;
                            } else if strcmp(argument, c"--no-compress-literals".as_ptr()) == 0 {
                                literalCompressionMode = ParamSwitch::Disable;
                            } else if strcmp(argument, c"--no-progress".as_ptr()) == 0 {
                                progress = FIO_ps_never;
                            } else if strcmp(argument, c"--progress".as_ptr()) == 0 {
                                progress = FIO_ps_always;
                            } else if strcmp(argument, c"--exclude-compressed".as_ptr()) == 0 {
                                FIO_setExcludeCompressedFile(prefs, 1);
                            } else if strcmp(argument, c"--fake-stdin-is-console".as_ptr()) == 0 {
                                UTIL_fakeStdinIsConsole();
                            } else if strcmp(argument, c"--fake-stdout-is-console".as_ptr()) == 0 {
                                UTIL_fakeStdoutIsConsole();
                            } else if strcmp(argument, c"--fake-stderr-is-console".as_ptr()) == 0 {
                                UTIL_fakeStderrIsConsole();
                            } else if strcmp(argument, c"--trace-file-stat".as_ptr()) == 0 {
                                UTIL_traceFileStat();
                            } else if strcmp(argument, c"--max".as_ptr()) == 0 {
                                if size_of::<*mut core::ffi::c_void>() as core::ffi::c_ulong == 4 {
                                    if g_displayLevel >= 2 {
                                        eprintln!("--max is incompatible with 32-bit mode ");
                                    }
                                    badUsage(programName, originalArgument);
                                    operationResult = 1;
                                    break 'end;
                                } else {
                                    ultra = 1;
                                    ldmFlag = 1;
                                    setMaxCompression(&mut compressionParams);
                                }
                            } else if longCommandWArg(&mut argument, c"--train-cover".as_ptr()) != 0
                            {
                                operation = zom_train;
                                if outFileName.is_null() {
                                    outFileName = g_defaultDictName;
                                }
                                dict = cover;
                                if *argument as core::ffi::c_int == 0 {
                                    ptr::write_bytes(
                                        &mut coverParams as *mut ZDICT_cover_params_t as *mut u8,
                                        0,
                                        size_of::<ZDICT_cover_params_t>(),
                                    );
                                } else {
                                    let fresh0 = argument;
                                    argument = argument.offset(1);
                                    if *fresh0 as core::ffi::c_int != '=' as i32
                                        || parseCoverParameters(argument, &mut coverParams) == 0
                                    {
                                        badUsage(programName, originalArgument);
                                        operationResult = 1;
                                        break 'end;
                                    }
                                }
                            } else if longCommandWArg(&mut argument, c"--train-fastcover".as_ptr())
                                != 0
                            {
                                operation = zom_train;
                                if outFileName.is_null() {
                                    outFileName = g_defaultDictName;
                                }
                                dict = fastCover;
                                if *argument as core::ffi::c_int == 0 {
                                    ptr::write_bytes(
                                        &mut fastCoverParams as *mut ZDICT_fastCover_params_t
                                            as *mut u8,
                                        0,
                                        size_of::<ZDICT_fastCover_params_t>(),
                                    );
                                } else {
                                    let fresh1 = argument;
                                    argument = argument.offset(1);
                                    if *fresh1 as core::ffi::c_int != '=' as i32
                                        || parseFastCoverParameters(argument, &mut fastCoverParams)
                                            == 0
                                    {
                                        badUsage(programName, originalArgument);
                                        operationResult = 1;
                                        break 'end;
                                    }
                                }
                            } else if longCommandWArg(&mut argument, c"--train-legacy".as_ptr())
                                != 0
                            {
                                operation = zom_train;
                                if outFileName.is_null() {
                                    outFileName = g_defaultDictName;
                                }
                                dict = legacy;
                                if *argument as core::ffi::c_int != 0 {
                                    let fresh2 = argument;
                                    argument = argument.offset(1);
                                    if *fresh2 as core::ffi::c_int != '=' as i32
                                        || parseLegacyParameters(argument, &mut dictSelect) == 0
                                    {
                                        badUsage(programName, originalArgument);
                                        operationResult = 1;
                                        break 'end;
                                    }
                                }
                            } else if longCommandWArg(&mut argument, c"--threads".as_ptr()) != 0 {
                                NEXT_UINT32!(nbWorkers);
                                setThreads_non1 = (nbWorkers != 1) as core::ffi::c_int;
                            } else if longCommandWArg(&mut argument, c"--memlimit".as_ptr()) != 0
                                || longCommandWArg(&mut argument, c"--memory".as_ptr()) != 0
                                || longCommandWArg(&mut argument, c"--memlimit-decompress".as_ptr())
                                    != 0
                            {
                                NEXT_UINT32!(memLimit);
                            } else if longCommandWArg(&mut argument, c"--block-size".as_ptr()) != 0
                                || longCommandWArg(&mut argument, c"--split".as_ptr()) != 0
                                || longCommandWArg(&mut argument, c"--jobsize".as_ptr()) != 0
                            {
                                NEXT_TSIZE!(chunkSize);
                            } else if longCommandWArg(&mut argument, c"--maxdict".as_ptr()) != 0 {
                                NEXT_UINT32!(maxDictSize);
                            } else if longCommandWArg(&mut argument, c"--dictID".as_ptr()) != 0 {
                                NEXT_UINT32!(dictID);
                            } else if longCommandWArg(&mut argument, c"--zstd=".as_ptr()) != 0 {
                                if parseCompressionParameters(argument, &mut compressionParams) == 0
                                {
                                    badUsage(programName, originalArgument);
                                    operationResult = 1;
                                    break 'end;
                                } else {
                                    cType = FIO_zstdCompression;
                                }
                            } else if longCommandWArg(&mut argument, c"--stream-size".as_ptr()) != 0
                            {
                                NEXT_TSIZE!(streamSrcSize);
                            } else if longCommandWArg(
                                &mut argument,
                                c"--target-compressed-block-size".as_ptr(),
                            ) != 0
                            {
                                NEXT_TSIZE!(targetCBlockSize);
                            } else if longCommandWArg(&mut argument, c"--size-hint".as_ptr()) != 0 {
                                NEXT_TSIZE!(srcSizeHint);
                            } else if longCommandWArg(&mut argument, c"--output-dir-flat".as_ptr())
                                != 0
                            {
                                NEXT_FIELD!(outDirName);
                                if strlen(outDirName) == 0 {
                                    if g_displayLevel >= 1 {
                                        eprintln!("error: output dir cannot be empty string (did you mean to pass '.' instead?)");
                                    }
                                    operationResult = 1;
                                    break 'end;
                                }
                            } else if longCommandWArg(&mut argument, c"--auto-threads".as_ptr())
                                != 0
                            {
                                let threadDefault;
                                NEXT_FIELD!(threadDefault);
                                if strcmp(threadDefault, c"logical".as_ptr()) == 0 {
                                    defaultLogicalCores = 1;
                                }
                            } else if longCommandWArg(
                                &mut argument,
                                c"--output-dir-mirror".as_ptr(),
                            ) != 0
                            {
                                NEXT_FIELD!(outMirroredDirName);
                                if strlen(outMirroredDirName) == 0 {
                                    if g_displayLevel >= 1 {
                                        eprintln!("error: output dir cannot be empty string (did you mean to pass '.' instead?)");
                                    }
                                    operationResult = 1;
                                    break 'end;
                                }
                            } else if longCommandWArg(&mut argument, c"--trace".as_ptr()) != 0 {
                                let traceFile;
                                NEXT_FIELD!(traceFile);
                                TRACE_enable(traceFile);
                            } else if longCommandWArg(&mut argument, c"--patch-from".as_ptr()) != 0
                            {
                                NEXT_FIELD!(patchFromDictFileName);
                                ultra = 1;
                            } else if longCommandWArg(&mut argument, c"--patch-apply".as_ptr()) != 0
                            {
                                operation = zom_decompress;
                                NEXT_FIELD!(patchFromDictFileName);
                                memLimit = 1 << ZSTD_WINDOWLOG_MAX;
                            } else if longCommandWArg(&mut argument, c"--long".as_ptr()) != 0 {
                                let mut ldmWindowLog = 0;
                                ldmFlag = 1;
                                ultra = 1;
                                if *argument as core::ffi::c_int == '=' as i32 {
                                    argument = argument.offset(1);
                                    ldmWindowLog = readU32FromChar(&mut argument);
                                } else if *argument as core::ffi::c_int != 0 {
                                    badUsage(programName, originalArgument);
                                    operationResult = 1;
                                    break 'end;
                                } else {
                                    ldmWindowLog = g_defaultMaxWindowLog;
                                }
                                if compressionParams.windowLog == 0 {
                                    compressionParams.windowLog = ldmWindowLog;
                                }
                            } else if longCommandWArg(&mut argument, c"--fast".as_ptr()) != 0 {
                                if *argument as core::ffi::c_int == '=' as i32 {
                                    let maxFast = -ZSTD_minCLevel() as u32;
                                    let mut fastLevel: u32 = 0;
                                    argument = argument.offset(1);
                                    fastLevel = readU32FromChar(&mut argument);
                                    fastLevel = Ord::min(fastLevel, maxFast);
                                    if fastLevel != 0 {
                                        cLevel = -(fastLevel as core::ffi::c_int);
                                        dictCLevel = cLevel;
                                    } else {
                                        badUsage(programName, originalArgument);
                                        operationResult = 1;
                                        break 'end;
                                    }
                                } else if *argument as core::ffi::c_int != 0 {
                                    badUsage(programName, originalArgument);
                                    operationResult = 1;
                                    break 'end;
                                } else {
                                    cLevel = -(1);
                                }
                            } else if longCommandWArg(&mut argument, c"--filelist".as_ptr()) != 0 {
                                let mut listName = core::ptr::null::<core::ffi::c_char>();
                                NEXT_FIELD!(listName);
                                UTIL_refFilename(file_of_names, listName);
                            } else {
                                badUsage(programName, originalArgument);
                                operationResult = 1;
                                break 'end;
                            }
                        }
                    } else {
                        argument = argument.offset(1);
                        while *argument.offset(0) as core::ffi::c_int != 0 {
                            if *argument as core::ffi::c_int >= '0' as i32
                                && *argument as core::ffi::c_int <= '9' as i32
                            {
                                cLevel = readU32FromChar(&mut argument) as core::ffi::c_int;
                                dictCLevel = cLevel;
                            } else {
                                match *argument.offset(0) as core::ffi::c_int {
                                    86 => {
                                        printVersion();
                                        operationResult = 0;
                                        break 'end;
                                    }
                                    72 => {
                                        usageAdvanced(programName);
                                        operationResult = 0;
                                        break 'end;
                                    }
                                    104 => {
                                        print!("{}", usage(programName));
                                        operationResult = 0;
                                        break 'end;
                                    }
                                    122 => {
                                        operation = zom_compress;
                                        argument = argument.offset(1);
                                    }
                                    100 => {
                                        benchParams.mode = BMK_decodeOnly;
                                        if operation == zom_bench {
                                            argument = argument.offset(1);
                                        } else {
                                            operation = zom_decompress;
                                            argument = argument.offset(1);
                                        }
                                    }
                                    99 => {
                                        forceStdout = 1;
                                        outFileName = stdoutmark.as_ptr();
                                        argument = argument.offset(1);
                                    }
                                    111 => {
                                        argument = argument.offset(1);
                                        NEXT_FIELD!(outFileName);
                                    }
                                    110 => {
                                        argument = argument.offset(1);
                                    }
                                    68 => {
                                        argument = argument.offset(1);
                                        NEXT_FIELD!(dictFileName);
                                    }
                                    102 => {
                                        FIO_overwriteMode(prefs);
                                        forceStdin = 1;
                                        forceStdout = 1;
                                        followLinks = 1;
                                        allowBlockDevices = 1;
                                        argument = argument.offset(1);
                                    }
                                    118 => {
                                        g_displayLevel += 1;
                                        argument = argument.offset(1);
                                    }
                                    113 => {
                                        g_displayLevel -= 1;
                                        argument = argument.offset(1);
                                    }
                                    107 => {
                                        removeSrcFile = 0;
                                        argument = argument.offset(1);
                                    }
                                    67 => {
                                        FIO_setChecksumFlag(prefs, 2);
                                        argument = argument.offset(1);
                                    }
                                    116 => {
                                        operation = zom_test;
                                        argument = argument.offset(1);
                                    }
                                    77 => {
                                        argument = argument.offset(1);
                                        memLimit = readU32FromChar(&mut argument);
                                    }
                                    108 => {
                                        operation = zom_list;
                                        argument = argument.offset(1);
                                    }
                                    114 => {
                                        recursive = 1;
                                        argument = argument.offset(1);
                                    }
                                    98 => {
                                        operation = zom_bench;
                                        argument = argument.offset(1);
                                    }
                                    101 => {
                                        argument = argument.offset(1);
                                        cLevelLast =
                                            readU32FromChar(&mut argument) as core::ffi::c_int;
                                    }
                                    105 => {
                                        argument = argument.offset(1);
                                        bench_nbSeconds = readU32FromChar(&mut argument);
                                    }
                                    66 => {
                                        argument = argument.offset(1);
                                        chunkSize = readU32FromChar(&mut argument) as usize;
                                    }
                                    83 => {
                                        argument = argument.offset(1);
                                        separateFiles = 1;
                                    }
                                    84 => {
                                        argument = argument.offset(1);
                                        nbWorkers = readU32FromChar(&mut argument);
                                        setThreads_non1 = (nbWorkers != 1) as core::ffi::c_int;
                                    }
                                    115 => {
                                        argument = argument.offset(1);
                                        dictSelect = readU32FromChar(&mut argument);
                                    }
                                    112 => {
                                        argument = argument.offset(1);
                                        if *argument as core::ffi::c_int >= '0' as i32
                                            && *argument as core::ffi::c_int <= '9' as i32
                                        {
                                            benchParams.additionalParam =
                                                readU32FromChar(&mut argument) as core::ffi::c_int;
                                        } else {
                                            main_pause = 1;
                                        }
                                    }
                                    80 => {
                                        argument = argument.offset(1);
                                        compressibility = readU32FromChar(&mut argument)
                                            as core::ffi::c_double
                                            / 100.0;
                                    }
                                    _ => {
                                        let mut shortArgument: [core::ffi::c_char; 3] =
                                            ['-' as i32 as core::ffi::c_char, 0, 0];
                                        *shortArgument.as_mut_ptr().offset(1) = *argument.offset(0);
                                        badUsage(programName, shortArgument.as_mut_ptr());
                                        operationResult = 1;
                                        break 'end;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    UTIL_refFilename(filenames, argument);
                }
            }
            argNb += 1;
        }

        if g_displayLevel >= 3 {
            eprintln!(
                "*** Zstandard CLI ({}-bit) v1.5.8, by Yann Collet ***",
                usize::BITS as core::ffi::c_int
            );
        }

        if cfg!(feature = "multithread") {
            if operation == zom_decompress && setThreads_non1 != 0 && g_displayLevel >= 2 {
                eprintln!("Warning : decompression does not support multi-threading");
            }
            if nbWorkers == NBWORKERS_AUTOCPU as core::ffi::c_uint && singleThread == 0 {
                if defaultLogicalCores != 0 {
                    nbWorkers = UTIL_countLogicalCores() as core::ffi::c_uint;
                    if g_displayLevel >= 3 {
                        eprintln!("Note: {} logical core(s) detected ", nbWorkers);
                    }
                } else {
                    nbWorkers = UTIL_countPhysicalCores() as core::ffi::c_uint;
                    if g_displayLevel >= 3 {
                        eprintln!("Note: {} physical core(s) detected ", nbWorkers);
                    }
                }
            }
            if operation == zom_compress && g_displayLevel >= 4 {
                eprintln!("Compressing with {} worker threads ", nbWorkers);
            }
        }

        g_utilDisplayLevel = g_displayLevel;
        if followLinks == 0 {
            let mut u: core::ffi::c_uint = 0;
            let mut fileNamesNb: core::ffi::c_uint = 0;
            let nbFilenames = (*filenames).tableSize as core::ffi::c_uint;
            u = 0;
            fileNamesNb = 0;
            while u < nbFilenames {
                if UTIL_isLink(*((*filenames).fileNames).offset(u as isize)) != 0
                    && UTIL_isFIFO(*((*filenames).fileNames).offset(u as isize)) == 0
                {
                    if g_displayLevel >= 2 {
                        eprintln!(
                            "Warning : {} is a symbolic link, ignoring ",
                            CStr::from_ptr(*((*filenames).fileNames).offset(u as isize))
                                .to_string_lossy()
                        );
                    }
                } else {
                    let fresh3 = fileNamesNb;
                    fileNamesNb = fileNamesNb.wrapping_add(1);
                    let fresh4 = &mut (*((*filenames).fileNames).offset(fresh3 as isize));
                    *fresh4 = *((*filenames).fileNames).offset(u as isize);
                }
                u = u.wrapping_add(1);
            }
            if fileNamesNb == 0 && nbFilenames > 0 {
                operationResult = 1;
                break 'end;
            } else {
                (*filenames).tableSize = fileNamesNb as usize;
            }
        }
        if (*file_of_names).tableSize != 0 {
            let nbFileLists = (*file_of_names).tableSize;
            let mut flNb: usize = 0;
            flNb = 0;
            loop {
                if flNb >= nbFileLists {
                    break;
                }
                let fnt =
                    UTIL_createFileNamesTable_fromFileList(*((*file_of_names).fileNames).add(flNb));
                if fnt.is_null() {
                    if g_displayLevel >= 1 {
                        eprintln!(
                            "zstd: error reading {} ",
                            CStr::from_ptr(*((*file_of_names).fileNames).add(flNb))
                                .to_string_lossy()
                        );
                    }
                    operationResult = 1;
                    break 'end;
                } else {
                    filenames = UTIL_mergeFileNamesTable(filenames, fnt);
                    flNb = flNb.wrapping_add(1);
                }
            }
        }
        nbInputFileNames = (*filenames).tableSize;
        if recursive != 0 {
            UTIL_expandFNT(&mut filenames, followLinks);
        }
        if operation == zom_list {
            let ret = FIO_listMultipleFiles(
                (*filenames).tableSize as core::ffi::c_uint,
                (*filenames).fileNames,
                g_displayLevel,
            );
            operationResult = ret;
        } else if operation == zom_bench {
            if cType != FIO_zstdCompression {
                if g_displayLevel >= 1 {
                    eprintln!("benchmark mode is only compatible with zstd format ");
                }
                operationResult = 1;
            } else {
                benchParams.chunkSizeMax = chunkSize;
                benchParams.targetCBlockSize = targetCBlockSize;
                benchParams.nbWorkers = nbWorkers as core::ffi::c_int;
                benchParams.realTime = setRealTimePrio as core::ffi::c_uint;
                benchParams.nbSeconds = bench_nbSeconds;
                benchParams.ldmFlag = ldmFlag;
                benchParams.ldmMinMatch = g_ldmMinMatch as core::ffi::c_int;
                benchParams.ldmHashLog = g_ldmHashLog as core::ffi::c_int;
                benchParams.useRowMatchFinder = useRowMatchFinder.to_i32();
                if g_ldmBucketSizeLog != LDM_PARAM_DEFAULT as u32 {
                    benchParams.ldmBucketSizeLog = g_ldmBucketSizeLog as core::ffi::c_int;
                }
                if g_ldmHashRateLog != LDM_PARAM_DEFAULT as u32 {
                    benchParams.ldmHashRateLog = g_ldmHashRateLog as core::ffi::c_int;
                }
                benchParams.literalCompressionMode = literalCompressionMode;
                if benchParams.mode == BMK_decodeOnly {
                    cLevelLast = 0;
                    cLevel = cLevelLast;
                }
                cLevel = Ord::min(cLevel, ZSTD_maxCLevel());
                cLevelLast = Ord::min(cLevelLast, ZSTD_maxCLevel());
                cLevelLast = Ord::max(cLevelLast, cLevel);
                if g_displayLevel >= 3 {
                    eprint!("Benchmarking ");
                }
                if (*filenames).tableSize > 1 && g_displayLevel >= 3 {
                    eprint!("{} files ", (*filenames).tableSize as core::ffi::c_uint);
                }
                if cLevelLast > cLevel {
                    if g_displayLevel >= 3 {
                        eprint!("from level {} to {} ", cLevel, cLevelLast);
                    }
                } else if g_displayLevel >= 3 {
                    eprint!("at level {} ", cLevel);
                }
                if g_displayLevel >= 3 {
                    eprintln!("using {} threads ", nbWorkers);
                }
                if (*filenames).tableSize > 0 {
                    if separateFiles != 0 {
                        let mut i: core::ffi::c_uint = 0;
                        i = 0;
                        while (i as usize) < (*filenames).tableSize {
                            operationResult = BMK_benchFilesAdvanced(
                                &*((*filenames).fileNames).offset(i as isize),
                                1,
                                dictFileName,
                                cLevel,
                                cLevelLast,
                                &compressionParams,
                                g_displayLevel,
                                &benchParams,
                            );
                            i = i.wrapping_add(1);
                        }
                    } else {
                        operationResult = BMK_benchFilesAdvanced(
                            (*filenames).fileNames,
                            (*filenames).tableSize as core::ffi::c_uint,
                            dictFileName,
                            cLevel,
                            cLevelLast,
                            &compressionParams,
                            g_displayLevel,
                            &benchParams,
                        );
                    }
                } else {
                    operationResult = BMK_syntheticTest(
                        compressibility,
                        cLevel,
                        cLevelLast,
                        &compressionParams,
                        g_displayLevel,
                        &benchParams,
                    );
                }
            }
        } else if operation == zom_train {
            let zParams = ZDICT_params_t {
                compressionLevel: dictCLevel,
                notificationLevel: g_displayLevel.max(0) as core::ffi::c_uint,
                dictID,
            };
            if dict == cover {
                let optimize = (coverParams.k == 0 || coverParams.d == 0) as core::ffi::c_int;
                coverParams.nbThreads = nbWorkers;
                coverParams.zParams = zParams;
                operationResult = DiB_trainFromFiles(
                    outFileName,
                    maxDictSize as usize,
                    (*filenames).fileNames,
                    (*filenames).tableSize as core::ffi::c_int,
                    chunkSize,
                    core::ptr::null_mut(),
                    &mut coverParams,
                    core::ptr::null_mut(),
                    optimize,
                    memLimit,
                );
            } else if dict == fastCover {
                let optimize_0 =
                    (fastCoverParams.k == 0 || fastCoverParams.d == 0) as core::ffi::c_int;
                fastCoverParams.nbThreads = nbWorkers;
                fastCoverParams.zParams = zParams;
                operationResult = DiB_trainFromFiles(
                    outFileName,
                    maxDictSize as usize,
                    (*filenames).fileNames,
                    (*filenames).tableSize as core::ffi::c_int,
                    chunkSize,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    &mut fastCoverParams,
                    optimize_0,
                    memLimit,
                );
            } else {
                let mut dictParams = ZDICT_legacy_params_t {
                    selectivityLevel: dictSelect,
                    zParams,
                };
                operationResult = DiB_trainFromFiles(
                    outFileName,
                    maxDictSize as usize,
                    (*filenames).fileNames,
                    (*filenames).tableSize as core::ffi::c_int,
                    chunkSize,
                    &mut dictParams,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    0,
                    memLimit,
                );
            }
        } else {
            if operation == zom_test {
                FIO_setTestMode(prefs, 1);
                outFileName = nulmark.as_ptr();
                removeSrcFile = 0;
            }
            if (*filenames).tableSize == 0 {
                if nbInputFileNames > 0 {
                    if g_displayLevel >= 1 {
                        eprintln!("please provide correct input file(s) or non-empty directories -- ignored ");
                    }
                    operationResult = 0;
                    break 'end;
                } else {
                    UTIL_refFilename(filenames, stdinmark.as_ptr());
                }
            }
            if (*filenames).tableSize == 1
                && strcmp(*((*filenames).fileNames).offset(0), stdinmark.as_ptr()) == 0
                && outFileName.is_null()
            {
                outFileName = stdoutmark.as_ptr();
            }
            if forceStdin == 0
                && UTIL_searchFileNamesTable(filenames, stdinmark.as_ptr()) != -(1)
                && UTIL_isConsole(StdStream::Stdin) != 0
            {
                if g_displayLevel >= 1 {
                    eprintln!("stdin is a console, aborting");
                }
                operationResult = 1;
            } else if (outFileName.is_null() || strcmp(outFileName, stdoutmark.as_ptr()) == 0)
                && UTIL_isConsole(StdStream::Stdout) != 0
                && UTIL_searchFileNamesTable(filenames, stdinmark.as_ptr()) != -(1)
                && forceStdout == 0
                && operation != zom_decompress
            {
                if g_displayLevel >= 1 {
                    eprintln!("stdout is a console, aborting");
                }
                operationResult = 1;
            } else {
                let maxCLevel = if ultra != 0 {
                    ZSTD_maxCLevel()
                } else {
                    ZSTDCLI_CLEVEL_MAX
                };
                if cLevel > maxCLevel {
                    if g_displayLevel >= 2 {
                        eprintln!(
                            "Warning : compression level higher than max, reduced to {} ",
                            maxCLevel
                        );
                    }
                    cLevel = maxCLevel;
                }
                if showDefaultCParams != 0 && operation == zom_decompress {
                    if g_displayLevel >= 1 {
                        eprintln!(
                            "error : can't use --show-default-cparams in decompression mode "
                        );
                    }
                    operationResult = 1;
                    break 'end;
                }
                if !dictFileName.is_null() && !patchFromDictFileName.is_null() {
                    if g_displayLevel >= 1 {
                        eprintln!("error : can't use -D and --patch-from=# at the same time ");
                    }
                    operationResult = 1;
                } else if !patchFromDictFileName.is_null() && (*filenames).tableSize > 1 {
                    if g_displayLevel >= 1 {
                        eprintln!("error : can't use --patch-from=# on multiple files ");
                    }
                    operationResult = 1;
                } else {
                    hasStdout = (!outFileName.is_null()
                        && strcmp(outFileName, stdoutmark.as_ptr()) == 0)
                        as core::ffi::c_int;
                    if hasStdout != 0 && g_displayLevel == 2 {
                        g_displayLevel = 1;
                    }
                    if UTIL_isConsole(StdStream::Stderr) == 0 && progress != FIO_ps_always {
                        progress = FIO_ps_never;
                    }
                    FIO_setProgressSetting(progress);
                    if hasStdout != 0 && removeSrcFile != 0 {
                        if g_displayLevel >= 3 {
                            eprintln!("Note: src files are not removed when output is stdout ");
                        }
                        removeSrcFile = 0;
                    }
                    FIO_setRemoveSrcFile(prefs, removeSrcFile);
                    FIO_setHasStdoutOutput(fCtx, hasStdout);
                    FIO_setNbFilesTotal(fCtx, (*filenames).tableSize as core::ffi::c_int);
                    FIO_determineHasStdinInput(fCtx, filenames);
                    FIO_setNotificationLevel(g_displayLevel);
                    FIO_setAllowBlockDevices(prefs, allowBlockDevices);
                    FIO_setPatchFromMode(
                        prefs,
                        (!patchFromDictFileName.is_null()) as core::ffi::c_int,
                    );
                    FIO_setMMapDict(prefs, mmapDict);
                    if memLimit == 0 {
                        if compressionParams.windowLog == 0 as core::ffi::c_uint {
                            memLimit = 1_u32 << g_defaultMaxWindowLog;
                        } else {
                            memLimit = 1_u32 << (compressionParams.windowLog & 31);
                        }
                    }
                    if !patchFromDictFileName.is_null() {
                        dictFileName = patchFromDictFileName;
                    }
                    FIO_setMemLimit(prefs, memLimit);
                    if operation == zom_compress {
                        FIO_setCompressionType(prefs, cType);
                        FIO_setContentSize(prefs, contentSize);
                        FIO_setNbWorkers(prefs, nbWorkers as core::ffi::c_int);
                        FIO_setJobSize(prefs, chunkSize as core::ffi::c_int);
                        if g_overlapLog != OVERLAP_LOG_DEFAULT as u32 {
                            FIO_setOverlapLog(prefs, g_overlapLog as core::ffi::c_int);
                        }
                        FIO_setLdmFlag(prefs, ldmFlag as core::ffi::c_uint);
                        FIO_setLdmHashLog(prefs, g_ldmHashLog as core::ffi::c_int);
                        FIO_setLdmMinMatch(prefs, g_ldmMinMatch as core::ffi::c_int);
                        if g_ldmBucketSizeLog != LDM_PARAM_DEFAULT as u32 {
                            FIO_setLdmBucketSizeLog(prefs, g_ldmBucketSizeLog as core::ffi::c_int);
                        }
                        if g_ldmHashRateLog != LDM_PARAM_DEFAULT as u32 {
                            FIO_setLdmHashRateLog(prefs, g_ldmHashRateLog as core::ffi::c_int);
                        }
                        FIO_setAdaptiveMode(prefs, adapt);
                        FIO_setUseRowMatchFinder(prefs, useRowMatchFinder.to_i32());
                        FIO_setAdaptMin(prefs, adaptMin);
                        FIO_setAdaptMax(prefs, adaptMax);
                        FIO_setRsyncable(prefs, rsyncable);
                        FIO_setStreamSrcSize(prefs, streamSrcSize);
                        FIO_setTargetCBlockSize(prefs, targetCBlockSize);
                        FIO_setSrcSizeHint(prefs, srcSizeHint);
                        FIO_setLiteralCompressionMode(prefs, literalCompressionMode);
                        FIO_setSparseWrite(prefs, 0);
                        cLevel = Ord::max(cLevel, adaptMin);
                        cLevel = Ord::min(cLevel, adaptMax);
                        let strategyBounds =
                            ZSTD_cParam_getBounds(ZSTD_cParameter::ZSTD_c_strategy);
                        assert_eq!(
                            ZSTD_NB_STRATEGIES as core::ffi::c_int,
                            strategyBounds.upperBound
                        );
                        if showDefaultCParams != 0 || g_displayLevel >= 4 {
                            let mut fileNb: usize = 0;
                            fileNb = 0;
                            while fileNb < (*filenames).tableSize {
                                if showDefaultCParams != 0 {
                                    printDefaultCParams(
                                        *((*filenames).fileNames).add(fileNb),
                                        dictFileName,
                                        cLevel,
                                    );
                                }
                                if g_displayLevel >= 4 {
                                    printActualCParams(
                                        *((*filenames).fileNames).add(fileNb),
                                        dictFileName,
                                        cLevel,
                                        &compressionParams,
                                    );
                                }
                                fileNb = fileNb.wrapping_add(1);
                            }
                        }
                        if g_displayLevel >= 4 {
                            FIO_displayCompressionParameters(prefs);
                        }
                        if (*filenames).tableSize == 1 && !outFileName.is_null() {
                            operationResult = FIO_compressFilename(
                                fCtx,
                                prefs,
                                outFileName,
                                *((*filenames).fileNames).offset(0),
                                dictFileName,
                                cLevel,
                                compressionParams,
                            );
                        } else {
                            operationResult = FIO_compressMultipleFilenames(
                                fCtx,
                                prefs,
                                (*filenames).fileNames,
                                outMirroredDirName,
                                outDirName,
                                outFileName,
                                suffix,
                                dictFileName,
                                cLevel,
                                compressionParams,
                            );
                        }
                    } else if (*filenames).tableSize == 1 && !outFileName.is_null() {
                        operationResult = FIO_decompressFilename(
                            fCtx,
                            prefs,
                            outFileName,
                            *((*filenames).fileNames).offset(0),
                            dictFileName,
                        );
                    } else {
                        operationResult = FIO_decompressMultipleFilenames(
                            fCtx,
                            prefs,
                            (*filenames).fileNames,
                            outMirroredDirName,
                            outDirName,
                            outFileName,
                            dictFileName,
                        );
                    }
                }
            }
        }
    }

    FIO_freePreferences(prefs);
    FIO_freeContext(fCtx);
    if main_pause != 0 {
        waitEnter();
    }
    UTIL_freeFileNamesTable(filenames);
    UTIL_freeFileNamesTable(file_of_names);
    TRACE_finish();
    operationResult
}
pub fn main() {
    let mut args: Vec<*mut std::ffi::c_char> = Vec::new();
    for arg in ::std::env::args() {
        args.push(
            (::std::ffi::CString::new(arg))
                .expect("Failed to convert argument into CString.")
                .into_raw(),
        );
    }
    args.push(::core::ptr::null_mut());
    unsafe {
        ::std::process::exit(main_0(
            (args.len() - 1) as std::ffi::c_int,
            args.as_mut_ptr() as *mut *const std::ffi::c_char,
        ) as i32)
    }
}
