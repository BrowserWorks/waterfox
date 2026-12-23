use core::ptr;
use std::io::{self, Write};

use libc::{exit, free, malloc, memcpy, perror};

type fixedPoint_24_8 = u32;
pub const LTLOG: core::ffi::c_int = 13;
pub const LTSIZE: core::ffi::c_int = 1 << LTLOG;
pub const LTMASK: core::ffi::c_int = LTSIZE - 1;
unsafe fn RDG_rand(src: *mut u32) -> u32 {
    static prime1: u32 = 2654435761;
    static prime2: u32 = 2246822519;
    let mut rand32 = *src;
    rand32 *= prime1;
    rand32 ^= prime2;
    rand32 = rand32.rotate_left(13);
    *src = rand32;
    rand32 >> 5
}
unsafe fn RDG_fillLiteralDistrib(ldt: *mut u8, ld: fixedPoint_24_8) {
    let firstChar = (if ld as core::ffi::c_double <= 0.0f64 {
        0
    } else {
        '(' as i32
    }) as u8;
    let lastChar = (if ld as core::ffi::c_double <= 0.0f64 {
        255
    } else {
        '}' as i32
    }) as u8;
    let mut character = (if ld as core::ffi::c_double <= 0.0f64 {
        0
    } else {
        '0' as i32
    }) as u8;
    let mut u: u32 = 0;
    u = 0;
    while u < LTSIZE as u32 {
        let weight = (((LTSIZE as u32).wrapping_sub(u) * ld) >> 8).wrapping_add(1);
        let end = if u.wrapping_add(weight) < (1 << 13) as u32 {
            u.wrapping_add(weight)
        } else {
            (1 << 13) as u32
        };
        while u < end {
            let fresh0 = u;
            u = u.wrapping_add(1);
            *ldt.offset(fresh0 as isize) = character;
        }
        character = character.wrapping_add(1);
        if character as core::ffi::c_int > lastChar as core::ffi::c_int {
            character = firstChar;
        }
    }
}
unsafe fn RDG_genChar(seed: *mut u32, ldt: *const u8) -> u8 {
    let id = RDG_rand(seed) & LTMASK as u32;
    *ldt.offset(id as isize)
}
unsafe fn RDG_rand15Bits(seedPtr: *mut u32) -> u32 {
    RDG_rand(seedPtr) & 0x7fff
}
unsafe fn RDG_randLength(seedPtr: *mut u32) -> u32 {
    if RDG_rand(seedPtr) & 7 != 0 {
        return RDG_rand(seedPtr) & 0xf;
    }
    (RDG_rand(seedPtr) & 0x1ff).wrapping_add(0xf)
}
unsafe fn RDG_genBlock(
    buffer: *mut core::ffi::c_void,
    buffSize: usize,
    prefixSize: usize,
    matchProba: core::ffi::c_double,
    ldt: *const u8,
    seedPtr: *mut u32,
) {
    let buffPtr = buffer as *mut u8;
    let matchProba32 = (32768.0f64 * matchProba) as u32;
    let mut pos = prefixSize;
    let mut prevOffset = 1;
    if matchProba >= 1.0f64 {
        loop {
            let mut size0 = (RDG_rand(seedPtr) & 3u32) as usize;
            size0 = 1usize << 16usize.wrapping_add(size0 * 2);
            size0 = size0.wrapping_add(RDG_rand(seedPtr) as usize & size0.wrapping_sub(1));
            if buffSize < pos.wrapping_add(size0) {
                core::ptr::write_bytes(buffPtr.add(pos), 0, buffSize.wrapping_sub(pos));
                return;
            }
            core::ptr::write_bytes(buffPtr.add(pos), 0, size0);
            pos = pos.wrapping_add(size0);
            *buffPtr.add(pos.wrapping_sub(1)) = RDG_genChar(seedPtr, ldt);
        }
    }
    if pos == 0 {
        *buffPtr.offset(0) = RDG_genChar(seedPtr, ldt);
        pos = 1;
    }
    while pos < buffSize {
        if RDG_rand15Bits(seedPtr) < matchProba32 {
            let length = (RDG_randLength(seedPtr)).wrapping_add(4);
            let d = (if pos.wrapping_add(length as usize) < buffSize {
                pos.wrapping_add(length as usize)
            } else {
                buffSize
            }) as u32;
            let repeatOffset = u32::from(RDG_rand(seedPtr) & 15 == 2);
            let randOffset = (RDG_rand15Bits(seedPtr)).wrapping_add(1);
            let offset = if repeatOffset != 0 {
                prevOffset
            } else {
                (if (randOffset as usize) < pos {
                    randOffset as usize
                } else {
                    pos
                }) as u32
            };
            let mut match_0 = pos.wrapping_sub(offset as usize);
            while pos < d as usize {
                let fresh1 = match_0;
                match_0 = match_0.wrapping_add(1);
                let fresh2 = pos;
                pos = pos.wrapping_add(1);
                *buffPtr.add(fresh2) = *buffPtr.add(fresh1);
            }
            prevOffset = offset;
        } else {
            let length_0 = RDG_randLength(seedPtr);
            let d_0 = (if pos.wrapping_add(length_0 as usize) < buffSize {
                pos.wrapping_add(length_0 as usize)
            } else {
                buffSize
            }) as u32;
            while pos < d_0 as usize {
                let fresh3 = pos;
                pos = pos.wrapping_add(1);
                *buffPtr.add(fresh3) = RDG_genChar(seedPtr, ldt);
            }
        }
    }
}
pub unsafe fn RDG_genBuffer(
    buffer: *mut core::ffi::c_void,
    size: usize,
    matchProba: core::ffi::c_double,
    mut litProba: core::ffi::c_double,
    seed: core::ffi::c_uint,
) {
    let mut seed32 = seed;
    let mut ldt: [u8; 8192] = [0; 8192];
    ptr::write_bytes(ldt.as_mut_ptr(), b'0', size_of::<[u8; 8192]>());
    if litProba <= 0.0f64 {
        litProba = matchProba / 4.5f64;
    }
    RDG_fillLiteralDistrib(
        ldt.as_mut_ptr(),
        (litProba * 256.0 + 0.001f64) as fixedPoint_24_8,
    );
    RDG_genBlock(buffer, size, 0, matchProba, ldt.as_mut_ptr(), &mut seed32);
}
pub unsafe fn RDG_genStdout(
    size: core::ffi::c_ulonglong,
    matchProba: core::ffi::c_double,
    mut litProba: core::ffi::c_double,
    seed: core::ffi::c_uint,
) {
    let mut seed32 = seed;
    let stdBlockSize = (128 * (1 << 10)) as usize;
    let stdDictSize = (32 * (1 << 10)) as usize;
    let buff = malloc(stdDictSize.wrapping_add(stdBlockSize)) as *mut u8;
    let mut total = 0u64;
    let mut ldt: [u8; 8192] = [0; 8192];
    if buff.is_null() {
        perror(c"datagen".as_ptr());
        exit(1);
    }
    if litProba <= 0.0f64 {
        litProba = matchProba / 4.5f64;
    }
    ptr::write_bytes(ldt.as_mut_ptr(), b'0', size_of::<[u8; 8192]>());
    RDG_fillLiteralDistrib(
        ldt.as_mut_ptr(),
        (litProba * 256.0 + 0.001f64) as fixedPoint_24_8,
    );
    RDG_genBlock(
        buff as *mut core::ffi::c_void,
        stdDictSize,
        0,
        matchProba,
        ldt.as_mut_ptr(),
        &mut seed32,
    );
    while (total as core::ffi::c_ulonglong) < size {
        let genBlockSize = (if (stdBlockSize as core::ffi::c_ulonglong)
            < size.wrapping_sub(total as core::ffi::c_ulonglong)
        {
            stdBlockSize as core::ffi::c_ulonglong
        } else {
            size.wrapping_sub(total as core::ffi::c_ulonglong)
        }) as usize;
        RDG_genBlock(
            buff as *mut core::ffi::c_void,
            stdDictSize.wrapping_add(stdBlockSize),
            stdDictSize,
            matchProba,
            ldt.as_mut_ptr(),
            &mut seed32,
        );
        total = total.wrapping_add(genBlockSize as u64);
        let _ = io::stdout()
            .lock()
            .write_all(core::slice::from_raw_parts(buff, genBlockSize));
        memcpy(
            buff as *mut core::ffi::c_void,
            buff.add(stdBlockSize) as *const core::ffi::c_void,
            stdDictSize,
        );
    }
    free(buff as *mut core::ffi::c_void);
}
