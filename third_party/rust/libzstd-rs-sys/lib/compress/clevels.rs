use crate::lib::zstd::{
    ZSTD_btlazy2, ZSTD_btopt, ZSTD_btultra, ZSTD_btultra2, ZSTD_compressionParameters, ZSTD_dfast,
    ZSTD_fast, ZSTD_greedy, ZSTD_lazy, ZSTD_lazy2, ZSTD_strategy,
};

pub const ZSTD_MAX_CLEVEL: core::ffi::c_int = 22;

const fn cparams(
    windowLog: u32,
    chainLog: u32,
    hashLog: u32,
    searchLog: u32,
    minMatch: u32,
    targetLength: u32,
    strategy: ZSTD_strategy,
) -> ZSTD_compressionParameters {
    ZSTD_compressionParameters {
        windowLog,
        chainLog,
        hashLog,
        searchLog,
        minMatch,
        targetLength,
        strategy,
    }
}

#[rustfmt::skip]
pub(crate) static ZSTD_defaultCParameters: [[ZSTD_compressionParameters; ZSTD_MAX_CLEVEL as usize + 1]; 4] = [
    [
        // "default" - for any srcSize > 256 KB
        //      WL  CL  HL  SL  MM   TL  Strategy
        cparams(19, 12, 13,  1,  6,   1, ZSTD_fast),     // base for negative levels
        cparams(19, 13, 14,  1,  7,   0, ZSTD_fast),     // level  1
        cparams(20, 15, 16,  1,  6,   0, ZSTD_fast),     // level  2
        cparams(21, 16, 17,  1,  5,   0, ZSTD_dfast),    // level  3
        cparams(21, 18, 18,  1,  5,   0, ZSTD_dfast),    // level  4
        cparams(21, 18, 19,  3,  5,   2, ZSTD_greedy),   // level  5
        cparams(21, 18, 19,  3,  5,   4, ZSTD_lazy),     // level  6
        cparams(21, 19, 20,  4,  5,   8, ZSTD_lazy),     // level  7
        cparams(21, 19, 20,  4,  5,  16, ZSTD_lazy2),    // level  8
        cparams(22, 20, 21,  4,  5,  16, ZSTD_lazy2),    // level  9
        cparams(22, 21, 22,  5,  5,  16, ZSTD_lazy2),    // level 10
        cparams(22, 21, 22,  6,  5,  16, ZSTD_lazy2),    // level 11
        cparams(22, 22, 23,  6,  5,  32, ZSTD_lazy2),    // level 12
        cparams(22, 22, 22,  4,  5,  32, ZSTD_btlazy2),  // level 13
        cparams(22, 22, 23,  5,  5,  32, ZSTD_btlazy2),  // level 14
        cparams(22, 23, 23,  6,  5,  32, ZSTD_btlazy2),  // level 15
        cparams(22, 22, 22,  5,  5,  48, ZSTD_btopt),    // level 16
        cparams(23, 23, 22,  5,  4,  64, ZSTD_btopt),    // level 17
        cparams(23, 23, 22,  6,  3,  64, ZSTD_btultra),  // level 18
        cparams(23, 24, 22,  7,  3, 256, ZSTD_btultra2), // level 19
        cparams(25, 25, 23,  7,  3, 256, ZSTD_btultra2), // level 20
        cparams(26, 26, 24,  7,  3, 512, ZSTD_btultra2), // level 21
        cparams(27, 27, 25,  9,  3, 999, ZSTD_btultra2), // level 22
    ],
    [
        // for srcSize <= 256 KB
        //      WL  CL  HL  SL  MM   TL  Strategy
        cparams(18, 12, 13,  1,  5,   1, ZSTD_fast),     // base for negative levels
        cparams(18, 13, 14,  1,  6,   0, ZSTD_fast),     // level  1
        cparams(18, 14, 14,  1,  5,   0, ZSTD_dfast),    // level  2
        cparams(18, 16, 16,  1,  4,   0, ZSTD_dfast),    // level  3
        cparams(18, 16, 17,  3,  5,   2, ZSTD_greedy),   // level  4
        cparams(18, 17, 18,  5,  5,   2, ZSTD_greedy),   // level  5
        cparams(18, 18, 19,  3,  5,   4, ZSTD_lazy),     // level  6
        cparams(18, 18, 19,  4,  4,   4, ZSTD_lazy),     // level  7
        cparams(18, 18, 19,  4,  4,   8, ZSTD_lazy2),    // level  8
        cparams(18, 18, 19,  5,  4,   8, ZSTD_lazy2),    // level  9
        cparams(18, 18, 19,  6,  4,   8, ZSTD_lazy2),    // level 10
        cparams(18, 18, 19,  5,  4,  12, ZSTD_btlazy2),  // level 11
        cparams(18, 19, 19,  7,  4,  12, ZSTD_btlazy2),  // level 12
        cparams(18, 18, 19,  4,  4,  16, ZSTD_btopt),    // level 13
        cparams(18, 18, 19,  4,  3,  32, ZSTD_btopt),    // level 14
        cparams(18, 18, 19,  6,  3, 128, ZSTD_btopt),    // level 15
        cparams(18, 19, 19,  6,  3, 128, ZSTD_btultra),  // level 16
        cparams(18, 19, 19,  8,  3, 256, ZSTD_btultra),  // level 17
        cparams(18, 19, 19,  6,  3, 128, ZSTD_btultra2), // level 18
        cparams(18, 19, 19,  8,  3, 256, ZSTD_btultra2), // level 19
        cparams(18, 19, 19, 10,  3, 512, ZSTD_btultra2), // level 20
        cparams(18, 19, 19, 12,  3, 512, ZSTD_btultra2), // level 21
        cparams(18, 19, 19, 13,  3, 999, ZSTD_btultra2), // level 22
    ],
    [
        // for srcSize <= 128 KB
        //      WL  CL  HL  SL  MM   TL  Strategy
        cparams(17, 12, 12,  1,  5,   1, ZSTD_fast),     // base for negative levels
        cparams(17, 12, 13,  1,  6,   0, ZSTD_fast),     // level  1
        cparams(17, 13, 15,  1,  5,   0, ZSTD_fast),     // level  2
        cparams(17, 15, 16,  2,  5,   0, ZSTD_dfast),    // level  3
        cparams(17, 17, 17,  2,  4,   0, ZSTD_dfast),    // level  4
        cparams(17, 16, 17,  3,  4,   2, ZSTD_greedy),   // level  5
        cparams(17, 16, 17,  3,  4,   4, ZSTD_lazy),     // level  6
        cparams(17, 16, 17,  3,  4,   8, ZSTD_lazy2),    // level  7
        cparams(17, 16, 17,  4,  4,   8, ZSTD_lazy2),    // level  8
        cparams(17, 16, 17,  5,  4,   8, ZSTD_lazy2),    // level  9
        cparams(17, 16, 17,  6,  4,   8, ZSTD_lazy2),    // level 10
        cparams(17, 17, 17,  5,  4,   8, ZSTD_btlazy2),  // level 11
        cparams(17, 18, 17,  7,  4,  12, ZSTD_btlazy2),  // level 12
        cparams(17, 18, 17,  3,  4,  12, ZSTD_btopt),    // level 13
        cparams(17, 18, 17,  4,  3,  32, ZSTD_btopt),    // level 14
        cparams(17, 18, 17,  6,  3, 256, ZSTD_btopt),    // level 15
        cparams(17, 18, 17,  6,  3, 128, ZSTD_btultra),  // level 16
        cparams(17, 18, 17,  8,  3, 256, ZSTD_btultra),  // level 17
        cparams(17, 18, 17, 10,  3, 512, ZSTD_btultra),  // level 18
        cparams(17, 18, 17,  5,  3, 256, ZSTD_btultra2), // level 19
        cparams(17, 18, 17,  7,  3, 512, ZSTD_btultra2), // level 20
        cparams(17, 18, 17,  9,  3, 512, ZSTD_btultra2), // level 21
        cparams(17, 18, 17, 11,  3, 999, ZSTD_btultra2), // level 22
    ],
    [
        // for srcSize <= 16 KB
        //      WL  CL  HL  SL  MM   TL  Strategy
        cparams(14, 12, 13,  1,  5,   1, ZSTD_fast),     // base for negative levels
        cparams(14, 14, 15,  1,  5,   0, ZSTD_fast),     // level  1
        cparams(14, 14, 15,  1,  4,   0, ZSTD_fast),     // level  2
        cparams(14, 14, 15,  2,  4,   0, ZSTD_dfast),    // level  3
        cparams(14, 14, 14,  4,  4,   2, ZSTD_greedy),   // level  4
        cparams(14, 14, 14,  3,  4,   4, ZSTD_lazy),     // level  5
        cparams(14, 14, 14,  4,  4,   8, ZSTD_lazy2),    // level  6
        cparams(14, 14, 14,  6,  4,   8, ZSTD_lazy2),    // level  7
        cparams(14, 14, 14,  8,  4,   8, ZSTD_lazy2),    // level  8
        cparams(14, 15, 14,  5,  4,   8, ZSTD_btlazy2),  // level  9
        cparams(14, 15, 14,  9,  4,   8, ZSTD_btlazy2),  // level 10
        cparams(14, 15, 14,  3,  4,  12, ZSTD_btopt),    // level 11
        cparams(14, 15, 14,  4,  3,  24, ZSTD_btopt),    // level 12
        cparams(14, 15, 14,  5,  3,  32, ZSTD_btultra),  // level 13
        cparams(14, 15, 15,  6,  3,  64, ZSTD_btultra),  // level 14
        cparams(14, 15, 15,  7,  3, 256, ZSTD_btultra),  // level 15
        cparams(14, 15, 15,  5,  3,  48, ZSTD_btultra2), // level 16
        cparams(14, 15, 15,  6,  3, 128, ZSTD_btultra2), // level 17
        cparams(14, 15, 15,  7,  3, 256, ZSTD_btultra2), // level 18
        cparams(14, 15, 15,  8,  3, 256, ZSTD_btultra2), // level 19
        cparams(14, 15, 15,  8,  3, 512, ZSTD_btultra2), // level 20
        cparams(14, 15, 15,  9,  3, 512, ZSTD_btultra2), // level 21
        cparams(14, 15, 15, 10,  3, 999, ZSTD_btultra2), // level 22
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cparams_fields() {
        let params = cparams(1, 2, 3, 4, 5, 6, ZSTD_btopt);
        assert_eq!(params.windowLog, 1);
        assert_eq!(params.chainLog, 2);
        assert_eq!(params.hashLog, 3);
        assert_eq!(params.searchLog, 4);
        assert_eq!(params.minMatch, 5);
        assert_eq!(params.targetLength, 6);
        assert_eq!(params.strategy, ZSTD_btopt);
    }
}
