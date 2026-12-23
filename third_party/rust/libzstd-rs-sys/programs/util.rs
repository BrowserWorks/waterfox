use std::ffi::CStr;
use std::io::{self, IsTerminal};

#[cfg(target_os = "linux")]
use libc::__errno_location;
#[cfg(target_vendor = "apple")]
use libc::__error as __errno_location;
use libc::{
    calloc, chmod, chown, closedir, dirent, exit, fchmod, fchown, fclose, fopen, fread, free,
    fstat, getchar, lstat, malloc, memcpy, mkdir, mode_t, opendir, readdir, realloc, stat, strchr,
    strcmp, strdup, strlen, strncmp, strrchr, strstr, timespec, utimensat, AT_FDCWD, DIR, ENOMEM,
    FILE, S_IFBLK, S_IFDIR, S_IFIFO, S_IFLNK, S_IFMT, S_IFREG, UTIME_NOW,
};

extern "C" {
    fn qsort(
        __base: *mut core::ffi::c_void,
        __nmemb: usize,
        __size: usize,
        __compar: __compar_fn_t,
    );
}
pub type Stat = libc::stat;
type __compar_fn_t = Option<
    unsafe extern "C" fn(*const core::ffi::c_void, *const core::ffi::c_void) -> core::ffi::c_int,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct UTIL_HumanReadableSize_t {
    pub value: core::ffi::c_double,
    pub precision: core::ffi::c_int,
    pub suffix: *const core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union charunion {
    pub chr: *mut core::ffi::c_char,
    pub cchr: *const core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FileNamesTable {
    pub fileNames: *mut *const core::ffi::c_char,
    pub buf: *mut core::ffi::c_char,
    pub tableSize: usize,
    pub tableCapacity: usize,
}
pub const EOF: core::ffi::c_int = -(1);
pub const PATH_SEP: core::ffi::c_int = '/' as i32;
pub const UTIL_FILESIZE_UNKNOWN: core::ffi::c_int = -(1);
static mut g_traceDepth: core::ffi::c_int = 0;
pub static mut g_traceFileStat: core::ffi::c_int = 0;
unsafe fn UTIL_realloc(ptr: *mut core::ffi::c_void, size: usize) -> *mut core::ffi::c_void {
    let newptr = realloc(ptr, size);
    if !newptr.is_null() {
        return newptr;
    }
    free(ptr);
    core::ptr::null_mut()
}
pub static mut g_utilDisplayLevel: core::ffi::c_int = 0;
pub unsafe fn UTIL_requireUserConfirmation(
    prompt: *const core::ffi::c_char,
    abortMsg: *const core::ffi::c_char,
    acceptableLetters: *const core::ffi::c_char,
    hasStdinInput: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut ch: core::ffi::c_int = 0;
    let mut result: core::ffi::c_int = 0;
    if hasStdinInput != 0 {
        eprintln!("stdin is an input - not proceeding.");
        return 1;
    }
    eprint!("{}", CStr::from_ptr(prompt).to_string_lossy());
    ch = getchar();
    result = 0;
    if (strchr(acceptableLetters, ch)).is_null() {
        eprintln!("{} ", CStr::from_ptr(abortMsg).to_string_lossy());
        result = 1;
    }
    while ch != EOF && ch != '\n' as i32 {
        ch = getchar();
    }
    result
}
pub const LIST_SIZE_INCREASE: usize = 8usize * (1 << 10);
pub const MAX_FILE_OF_FILE_NAMES_SIZE: core::ffi::c_int = (1 << 20) * 50;
pub unsafe fn UTIL_traceFileStat() {
    g_traceFileStat = 1;
}
pub unsafe fn UTIL_fstat(
    fd: core::ffi::c_int,
    filename: *const core::ffi::c_char,
    statbuf: *mut Stat,
) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_stat({}, {})",
            fd,
            CStr::from_ptr(filename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    if fd >= 0 {
        ret = (fstat(fd, statbuf) == 0) as core::ffi::c_int;
    } else {
        ret = (stat(filename, statbuf) == 0) as core::ffi::c_int;
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_stat(
    filename: *const core::ffi::c_char,
    statbuf: *mut Stat,
) -> core::ffi::c_int {
    UTIL_fstat(-(1), filename, statbuf)
}
pub unsafe fn UTIL_isFdRegularFile(fd: core::ffi::c_int) -> core::ffi::c_int {
    let mut statbuf = core::mem::zeroed::<Stat>();
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!("UTIL_isFdRegularFile({})", fd);
        eprintln!();
        g_traceDepth += 1;
    }
    ret = (fd >= 0
        && UTIL_fstat(fd, c"".as_ptr(), &mut statbuf) != 0
        && UTIL_isRegularFileStat(&statbuf) != 0) as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_isRegularFile(infilename: *const core::ffi::c_char) -> core::ffi::c_int {
    let mut statbuf = core::mem::zeroed::<Stat>();
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isRegularFile({})",
            CStr::from_ptr(infilename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    ret = (UTIL_stat(infilename, &mut statbuf) != 0 && UTIL_isRegularFileStat(&statbuf) != 0)
        as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_isRegularFileStat(statbuf: *const Stat) -> core::ffi::c_int {
    (((*statbuf).st_mode & S_IFMT == S_IFREG) as core::ffi::c_int != 0) as core::ffi::c_int
}
pub unsafe fn UTIL_chmod(
    filename: *const core::ffi::c_char,
    statbuf: *const Stat,
    permissions: mode_t,
) -> core::ffi::c_int {
    UTIL_fchmod(-(1), filename, statbuf, permissions)
}
pub unsafe fn UTIL_fchmod(
    fd: core::ffi::c_int,
    filename: *const core::ffi::c_char,
    mut statbuf: *const Stat,
    permissions: mode_t,
) -> core::ffi::c_int {
    let mut localStatBuf = core::mem::zeroed::<Stat>();
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_chmod({}, {:>4})",
            CStr::from_ptr(filename).to_string_lossy(),
            format!("0{:o}", permissions),
        );
        eprintln!();
        g_traceDepth += 1;
    }
    if statbuf.is_null() {
        if UTIL_fstat(fd, filename, &mut localStatBuf) == 0 {
            if g_traceFileStat != 0 {
                g_traceDepth -= 1;
                eprintln!(
                    "Trace:FileStat: {:>w0$}< {}",
                    "",
                    0,
                    w0 = g_traceDepth as usize
                );
            }
            return 0;
        }
        statbuf = &mut localStatBuf;
    }
    if UTIL_isRegularFileStat(statbuf) == 0 {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                0,
                w0 = g_traceDepth as usize
            );
        }
        return 0;
    }
    if fd >= 0 {
        let mut ret: core::ffi::c_int = 0;
        if g_traceFileStat != 0 {
            eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
            eprint!("fchmod");
            eprintln!();
            g_traceDepth += 1;
        }
        ret = fchmod(fd, permissions);
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                ret,
                w0 = g_traceDepth as usize
            );
        }
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                ret,
                w0 = g_traceDepth as usize
            );
        }
        ret
    } else {
        let mut ret_0: core::ffi::c_int = 0;
        if g_traceFileStat != 0 {
            eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
            eprint!("chmod");
            eprintln!();
            g_traceDepth += 1;
        }
        ret_0 = chmod(filename, permissions);
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                ret_0,
                w0 = g_traceDepth as usize
            );
        }
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                ret_0,
                w0 = g_traceDepth as usize
            );
        }
        ret_0
    }
}
pub unsafe fn UTIL_utime(
    filename: *const core::ffi::c_char,
    statbuf: *const Stat,
) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!("UTIL_utime({})", CStr::from_ptr(filename).to_string_lossy());
        eprintln!();
        g_traceDepth += 1;
    }
    let mut timebuf: [timespec; 2] = [{
        timespec {
            tv_sec: 0,
            tv_nsec: UTIME_NOW,
        }
    }; 2];
    *timebuf.as_mut_ptr().offset(1) = timespec {
        tv_sec: (*statbuf).st_mtime,
        tv_nsec: (*statbuf).st_mtime_nsec,
    };
    ret = utimensat(
        AT_FDCWD,
        filename,
        timebuf.as_mut_ptr() as *const timespec,
        0,
    );
    *__errno_location() = 0;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_setFileStat(
    filename: *const core::ffi::c_char,
    statbuf: *const Stat,
) -> core::ffi::c_int {
    UTIL_setFDStat(-(1), filename, statbuf)
}
pub unsafe fn UTIL_setFDStat(
    fd: core::ffi::c_int,
    filename: *const core::ffi::c_char,
    statbuf: *const Stat,
) -> core::ffi::c_int {
    let mut res = 0;
    let mut curStatBuf = core::mem::zeroed::<Stat>();
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_setFileStat({}, {})",
            fd,
            CStr::from_ptr(filename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    if UTIL_fstat(fd, filename, &mut curStatBuf) == 0 || UTIL_isRegularFileStat(&curStatBuf) == 0 {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                -(1),
                w0 = g_traceDepth as usize
            );
        }
        return -(1);
    }
    if fd >= 0 {
        res += fchown(
            fd,
            -(1 as core::ffi::c_int) as libc::uid_t,
            (*statbuf).st_gid,
        );
    } else {
        res += chown(
            filename,
            -(1 as core::ffi::c_int) as libc::uid_t,
            (*statbuf).st_gid,
        );
    }
    res += UTIL_fchmod(
        fd,
        filename,
        &curStatBuf,
        ((*statbuf).st_mode & 0o777) as mode_t,
    );
    if fd >= 0 {
        res += fchown(
            fd,
            (*statbuf).st_uid,
            -(1 as core::ffi::c_int) as libc::gid_t,
        );
    } else {
        res += chown(
            filename,
            (*statbuf).st_uid,
            -(1 as core::ffi::c_int) as libc::gid_t,
        );
    }
    *__errno_location() = 0;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            -res,
            w0 = g_traceDepth as usize
        );
    }
    -res
}
pub unsafe fn UTIL_isDirectory(infilename: *const core::ffi::c_char) -> core::ffi::c_int {
    let mut statbuf = core::mem::zeroed::<Stat>();
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isDirectory({})",
            CStr::from_ptr(infilename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    ret = (UTIL_stat(infilename, &mut statbuf) != 0 && UTIL_isDirectoryStat(&statbuf) != 0)
        as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_isDirectoryStat(statbuf: *const Stat) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!("UTIL_isDirectoryStat()");
        eprintln!();
        g_traceDepth += 1;
    }
    ret = (((*statbuf).st_mode & S_IFMT == S_IFDIR) as core::ffi::c_int != 0) as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe extern "C" fn UTIL_compareStr(
    p1: *const core::ffi::c_void,
    p2: *const core::ffi::c_void,
) -> core::ffi::c_int {
    strcmp(
        *(p1 as *const *mut core::ffi::c_char),
        *(p2 as *const *mut core::ffi::c_char),
    )
}
pub unsafe fn UTIL_isSameFile(
    fName1: *const core::ffi::c_char,
    fName2: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    assert!(!fName1.is_null());
    assert!(!fName2.is_null());
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isSameFile({}, {})",
            CStr::from_ptr(fName1).to_string_lossy(),
            CStr::from_ptr(fName2).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    let mut file1Stat = core::mem::zeroed::<Stat>();
    let mut file2Stat = core::mem::zeroed::<Stat>();
    ret = (UTIL_stat(fName1, &mut file1Stat) != 0
        && UTIL_stat(fName2, &mut file2Stat) != 0
        && UTIL_isSameFileStat(fName1, fName2, &file1Stat, &file2Stat) != 0)
        as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_isSameFileStat(
    fName1: *const core::ffi::c_char,
    fName2: *const core::ffi::c_char,
    file1Stat: *const Stat,
    file2Stat: *const Stat,
) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    assert!(!fName1.is_null());
    assert!(!fName2.is_null());
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isSameFileStat({}, {})",
            CStr::from_ptr(fName1).to_string_lossy(),
            CStr::from_ptr(fName2).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    ret = ((*file1Stat).st_dev == (*file2Stat).st_dev && (*file1Stat).st_ino == (*file2Stat).st_ino)
        as core::ffi::c_int;
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_isFIFO(infilename: *const core::ffi::c_char) -> core::ffi::c_int {
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isFIFO({})",
            CStr::from_ptr(infilename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    let mut statbuf = core::mem::zeroed::<Stat>();
    if UTIL_stat(infilename, &mut statbuf) != 0 && UTIL_isFIFOStat(&statbuf) != 0 {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                1,
                w0 = g_traceDepth as usize
            );
        }
        return 1;
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            0,
            w0 = g_traceDepth as usize
        );
    }
    0
}
pub unsafe fn UTIL_isFIFOStat(statbuf: *const Stat) -> core::ffi::c_int {
    if (*statbuf).st_mode & S_IFMT == S_IFIFO {
        return 1;
    }
    0
}
pub unsafe fn UTIL_isFileDescriptorPipe(filename: *const core::ffi::c_char) -> core::ffi::c_int {
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isFileDescriptorPipe({})",
            CStr::from_ptr(filename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    if *filename.offset(0) as core::ffi::c_int == '/' as i32
        && strncmp(filename, c"/dev/fd/".as_ptr(), 8) == 0
    {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                1,
                w0 = g_traceDepth as usize
            );
        }
        return 1;
    }
    if *filename.offset(0) as core::ffi::c_int == '/' as i32
        && strncmp(filename, c"/proc/self/fd/".as_ptr(), 14) == 0
    {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                1,
                w0 = g_traceDepth as usize
            );
        }
        return 1;
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            0,
            w0 = g_traceDepth as usize
        );
    }
    0
}
pub unsafe fn UTIL_isBlockDevStat(statbuf: *const Stat) -> core::ffi::c_int {
    if (*statbuf).st_mode & S_IFMT == S_IFBLK {
        return 1;
    }
    0
}
pub unsafe fn UTIL_isLink(infilename: *const core::ffi::c_char) -> core::ffi::c_int {
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_isLink({})",
            CStr::from_ptr(infilename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    let mut statbuf = core::mem::zeroed::<Stat>();
    let r = lstat(infilename, &mut statbuf);
    if r == 0 && statbuf.st_mode & S_IFMT == S_IFLNK {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                1,
                w0 = g_traceDepth as usize
            );
        }
        return 1;
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            0,
            w0 = g_traceDepth as usize
        );
    }
    0
}
static mut g_fakeStdinIsConsole: core::ffi::c_int = 0;
static mut g_fakeStderrIsConsole: core::ffi::c_int = 0;
static mut g_fakeStdoutIsConsole: core::ffi::c_int = 0;
#[derive(Copy, Clone)]
pub enum StdStream {
    Stdin = 0,
    Stdout = 1,
    Stderr = 2,
}
pub unsafe fn UTIL_isConsole(stream: StdStream) -> core::ffi::c_int {
    let mut ret: core::ffi::c_int = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!("UTIL_isConsole({})", stream as core::ffi::c_int);
        eprintln!();
        g_traceDepth += 1;
    }
    let fake = match stream {
        StdStream::Stdin => g_fakeStdinIsConsole,
        StdStream::Stdout => g_fakeStdoutIsConsole,
        StdStream::Stderr => g_fakeStderrIsConsole,
    };
    if fake != 0 {
        ret = 1;
    } else {
        ret = core::ffi::c_int::from(match stream {
            StdStream::Stdin => io::stdin().is_terminal(),
            StdStream::Stdout => io::stdout().is_terminal(),
            StdStream::Stderr => io::stderr().is_terminal(),
        });
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            ret,
            w0 = g_traceDepth as usize
        );
    }
    ret
}
pub unsafe fn UTIL_fakeStdinIsConsole() {
    g_fakeStdinIsConsole = 1;
}
pub unsafe fn UTIL_fakeStdoutIsConsole() {
    g_fakeStdoutIsConsole = 1;
}
pub unsafe fn UTIL_fakeStderrIsConsole() {
    g_fakeStderrIsConsole = 1;
}
pub unsafe fn UTIL_getFileSize(infilename: *const core::ffi::c_char) -> u64 {
    let mut statbuf = core::mem::zeroed::<Stat>();
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!(
            "UTIL_getFileSize({})",
            CStr::from_ptr(infilename).to_string_lossy()
        );
        eprintln!();
        g_traceDepth += 1;
    }
    if UTIL_stat(infilename, &mut statbuf) == 0 {
        if g_traceFileStat != 0 {
            g_traceDepth -= 1;
            eprintln!(
                "Trace:FileStat: {:>w0$}< {}",
                "",
                -(1),
                w0 = g_traceDepth as usize
            );
        }
        return UTIL_FILESIZE_UNKNOWN as u64;
    }
    let size = UTIL_getFileSizeStat(&statbuf);
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            size as core::ffi::c_int,
            w0 = g_traceDepth as usize
        );
    }
    size
}
pub unsafe fn UTIL_getFileSizeStat(statbuf: *const Stat) -> u64 {
    if UTIL_isRegularFileStat(statbuf) == 0 {
        return UTIL_FILESIZE_UNKNOWN as u64;
    }
    if (*statbuf).st_mode & S_IFMT != S_IFREG {
        return UTIL_FILESIZE_UNKNOWN as u64;
    }
    (*statbuf).st_size as u64
}
pub unsafe fn UTIL_makeHumanReadableSize(size: u64) -> UTIL_HumanReadableSize_t {
    let mut hrs = UTIL_HumanReadableSize_t {
        value: 0.,
        precision: 0,
        suffix: core::ptr::null::<core::ffi::c_char>(),
    };
    if g_utilDisplayLevel > 3 {
        if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 53 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 20) as core::ffi::c_double;
            hrs.suffix = c" MiB".as_ptr();
            hrs.precision = 2;
        } else {
            hrs.value = size as core::ffi::c_double;
            hrs.suffix = c" B".as_ptr();
            hrs.precision = 0;
        }
    } else {
        if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 60 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 60) as core::ffi::c_double;
            hrs.suffix = c" EiB".as_ptr();
        } else if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 50 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 50) as core::ffi::c_double;
            hrs.suffix = c" PiB".as_ptr();
        } else if size as core::ffi::c_ulonglong
            >= (1 as core::ffi::c_ulonglong) << 40 as core::ffi::c_int
        {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 40) as core::ffi::c_double;
            hrs.suffix = c" TiB".as_ptr();
        } else if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 30 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 30) as core::ffi::c_double;
            hrs.suffix = c" GiB".as_ptr();
        } else if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 20 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 20) as core::ffi::c_double;
            hrs.suffix = c" MiB".as_ptr();
        } else if size as core::ffi::c_ulonglong >= (1 as core::ffi::c_ulonglong) << 10 {
            hrs.value = size as core::ffi::c_double
                / ((1 as core::ffi::c_ulonglong) << 10) as core::ffi::c_double;
            hrs.suffix = c" KiB".as_ptr();
        } else {
            hrs.value = size as core::ffi::c_double;
            hrs.suffix = c" B".as_ptr();
        }
        if hrs.value >= 100.0 || hrs.value as u64 == size {
            hrs.precision = 0;
        } else if hrs.value >= 10.0 {
            hrs.precision = 1;
        } else if hrs.value > 1.0 {
            hrs.precision = 2;
        } else {
            hrs.precision = 3;
        }
    }
    hrs
}
pub unsafe fn UTIL_getTotalFileSize(
    fileNamesTable: *const *const core::ffi::c_char,
    nbFiles: core::ffi::c_uint,
) -> u64 {
    let mut total = 0u64;
    let mut n: core::ffi::c_uint = 0;
    if g_traceFileStat != 0 {
        eprint!("Trace:FileStat: {:>w0$}> ", "", w0 = g_traceDepth as usize);
        eprint!("UTIL_getTotalFileSize({})", nbFiles);
        eprintln!();
        g_traceDepth += 1;
    }
    n = 0;
    while n < nbFiles {
        let size = UTIL_getFileSize(*fileNamesTable.offset(n as isize));
        if size == UTIL_FILESIZE_UNKNOWN as u64 {
            if g_traceFileStat != 0 {
                g_traceDepth -= 1;
                eprintln!(
                    "Trace:FileStat: {:>w0$}< {}",
                    "",
                    -(1),
                    w0 = g_traceDepth as usize
                );
            }
            return UTIL_FILESIZE_UNKNOWN as u64;
        }
        total = total.wrapping_add(size);
        n = n.wrapping_add(1);
    }
    if g_traceFileStat != 0 {
        g_traceDepth -= 1;
        eprintln!(
            "Trace:FileStat: {:>w0$}< {}",
            "",
            total as core::ffi::c_int,
            w0 = g_traceDepth as usize
        );
    }
    total
}
unsafe fn UTIL_readFileContent(
    inFile: *mut FILE,
    totalReadPtr: *mut usize,
) -> *mut core::ffi::c_char {
    let mut bufSize = (64 * (1 << 10)) as usize;
    let mut totalRead = 0;
    let mut bytesRead = 0;
    let mut buf = malloc(bufSize) as *mut core::ffi::c_char;
    if buf.is_null() {
        return core::ptr::null_mut();
    }
    loop {
        bytesRead = fread(
            buf.add(totalRead) as *mut core::ffi::c_void,
            1,
            bufSize.wrapping_sub(totalRead).wrapping_sub(1),
            inFile,
        );
        if bytesRead == 0 {
            break;
        }
        totalRead = totalRead.wrapping_add(bytesRead);
        if bufSize.wrapping_sub(totalRead) < (1 << 10) as usize {
            if bufSize >= MAX_FILE_OF_FILE_NAMES_SIZE as usize {
                free(buf as *mut core::ffi::c_void);
                return core::ptr::null_mut();
            }
            let newBufSize = Ord::min(bufSize * 2, MAX_FILE_OF_FILE_NAMES_SIZE as usize);
            let newBuf =
                realloc(buf as *mut core::ffi::c_void, newBufSize) as *mut core::ffi::c_char;
            if newBuf.is_null() {
                free(buf as *mut core::ffi::c_void);
                return core::ptr::null_mut();
            }
            buf = newBuf;
            bufSize = newBufSize;
        }
    }
    *buf.add(totalRead) = '\0' as i32 as core::ffi::c_char;
    *totalReadPtr = totalRead;
    buf
}
unsafe fn UTIL_processLines(buffer: *mut core::ffi::c_char, bufferSize: usize) -> usize {
    let mut lineCount = 0usize;
    let mut i = 0;
    while i < bufferSize {
        if *buffer.add(i) as core::ffi::c_int == '\n' as i32 {
            *buffer.add(i) = '\0' as i32 as core::ffi::c_char;
            lineCount = lineCount.wrapping_add(1);
        }
        i = i.wrapping_add(1);
    }
    if bufferSize > 0
        && (i == 0 || *buffer.add(i.wrapping_sub(1)) as core::ffi::c_int != '\0' as i32)
    {
        lineCount = lineCount.wrapping_add(1);
    }
    lineCount
}
unsafe fn UTIL_createLinePointers(
    buffer: *mut core::ffi::c_char,
    numLines: usize,
    bufferSize: usize,
) -> *mut *const core::ffi::c_char {
    let mut lineIndex = 0;
    let mut pos = 0;
    let bufferPtrs = malloc(numLines.wrapping_mul(size_of::<*mut *const core::ffi::c_char>()));
    let linePointers = bufferPtrs as *mut *const core::ffi::c_char;
    if bufferPtrs.is_null() {
        return core::ptr::null_mut();
    }
    while lineIndex < numLines && pos < bufferSize {
        let mut len = 0;
        let fresh0 = lineIndex;
        lineIndex = lineIndex.wrapping_add(1);
        let fresh1 = &mut (*linePointers.add(fresh0));
        *fresh1 = buffer.add(pos);
        while pos.wrapping_add(len) < bufferSize
            && *buffer.add(pos.wrapping_add(len)) as core::ffi::c_int != '\0' as i32
        {
            len = len.wrapping_add(1);
        }
        pos = pos.wrapping_add(len);
        if pos < bufferSize {
            pos = pos.wrapping_add(1);
        }
    }
    if lineIndex != numLines {
        free(bufferPtrs);
        return core::ptr::null_mut();
    }
    linePointers
}
pub unsafe fn UTIL_createFileNamesTable_fromFileList(
    fileList: *const core::ffi::c_char,
) -> *mut FileNamesTable {
    let mut statbuf = core::mem::zeroed::<Stat>();
    let mut buffer = core::ptr::null_mut();
    let mut numLines = 0;
    let mut bufferSize = 0;
    if UTIL_stat(fileList, &mut statbuf) == 0 {
        return core::ptr::null_mut();
    }
    if UTIL_isRegularFileStat(&statbuf) == 0
        && UTIL_isFIFOStat(&statbuf) == 0
        && UTIL_isFileDescriptorPipe(fileList) == 0
    {
        return core::ptr::null_mut();
    }
    let inFile = fopen(fileList, c"rb".as_ptr());
    if inFile.is_null() {
        return core::ptr::null_mut();
    }
    buffer = UTIL_readFileContent(inFile, &mut bufferSize);
    fclose(inFile);
    if buffer.is_null() {
        return core::ptr::null_mut();
    }
    numLines = UTIL_processLines(buffer, bufferSize);
    if numLines == 0 {
        free(buffer as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    let linePointers = UTIL_createLinePointers(buffer, numLines, bufferSize);
    if linePointers.is_null() {
        free(buffer as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    UTIL_assembleFileNamesTable(linePointers, numLines, buffer)
}
unsafe fn UTIL_assembleFileNamesTable2(
    filenames: *mut *const core::ffi::c_char,
    tableSize: usize,
    tableCapacity: usize,
    buf: *mut core::ffi::c_char,
) -> *mut FileNamesTable {
    let table = malloc(size_of::<FileNamesTable>()) as *mut FileNamesTable;
    if table.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : table != NULL", 803);
        }
        exit(1);
    }
    (*table).fileNames = filenames;
    (*table).buf = buf;
    (*table).tableSize = tableSize;
    (*table).tableCapacity = tableCapacity;
    table
}
pub unsafe fn UTIL_assembleFileNamesTable(
    filenames: *mut *const core::ffi::c_char,
    tableSize: usize,
    buf: *mut core::ffi::c_char,
) -> *mut FileNamesTable {
    UTIL_assembleFileNamesTable2(filenames, tableSize, tableSize, buf)
}
pub unsafe fn UTIL_freeFileNamesTable(table: *mut FileNamesTable) {
    if table.is_null() {
        return;
    }
    free((*table).fileNames as *mut core::ffi::c_void);
    free((*table).buf as *mut core::ffi::c_void);
    free(table as *mut core::ffi::c_void);
}
pub unsafe fn UTIL_allocateFileNamesTable(tableSize: usize) -> *mut FileNamesTable {
    let fnTable = malloc(tableSize.wrapping_mul(size_of::<*const core::ffi::c_char>()))
        as *mut *const core::ffi::c_char;
    let mut fnt = core::ptr::null_mut::<FileNamesTable>();
    if fnTable.is_null() {
        return core::ptr::null_mut();
    }
    fnt = UTIL_assembleFileNamesTable(fnTable, tableSize, core::ptr::null_mut());
    (*fnt).tableSize = 0;
    fnt
}
pub unsafe fn UTIL_searchFileNamesTable(
    table: *mut FileNamesTable,
    name: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let mut i: usize = 0;
    i = 0;
    while i < (*table).tableSize {
        if strcmp(*((*table).fileNames).add(i), name) == 0 {
            return i as core::ffi::c_int;
        }
        i = i.wrapping_add(1);
    }
    -(1)
}
pub unsafe fn UTIL_refFilename(fnt: *mut FileNamesTable, filename: *const core::ffi::c_char) {
    assert!((*fnt).tableSize < (*fnt).tableCapacity);
    let fresh2 = &mut (*((*fnt).fileNames).add((*fnt).tableSize));
    *fresh2 = filename;
    (*fnt).tableSize = ((*fnt).tableSize).wrapping_add(1);
}
unsafe fn getTotalTableSize(table: *mut FileNamesTable) -> usize {
    let mut fnb: usize = 0;
    let mut totalSize = 0usize;
    fnb = 0;
    while fnb < (*table).tableSize && !(*((*table).fileNames).add(fnb)).is_null() {
        totalSize =
            totalSize.wrapping_add((strlen(*((*table).fileNames).add(fnb))).wrapping_add(1));
        fnb = fnb.wrapping_add(1);
    }
    totalSize
}
pub unsafe fn UTIL_mergeFileNamesTable(
    table1: *mut FileNamesTable,
    table2: *mut FileNamesTable,
) -> *mut FileNamesTable {
    let mut newTableIdx = 0 as core::ffi::c_uint;
    let mut pos = 0;
    let mut newTotalTableSize: usize = 0;
    let mut buf = core::ptr::null_mut::<core::ffi::c_char>();
    let newTable = UTIL_assembleFileNamesTable(core::ptr::null_mut(), 0, core::ptr::null_mut());
    if newTable.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : newTable != NULL", 870);
        }
        exit(1);
    }
    newTotalTableSize = (getTotalTableSize(table1)).wrapping_add(getTotalTableSize(table2));
    buf = calloc(newTotalTableSize, size_of::<core::ffi::c_char>()) as *mut core::ffi::c_char;
    if buf.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : buf != NULL", 875);
        }
        exit(1);
    }
    (*newTable).buf = buf;
    (*newTable).tableSize = ((*table1).tableSize).wrapping_add((*table2).tableSize);
    (*newTable).fileNames = calloc((*newTable).tableSize, size_of::<*const core::ffi::c_char>())
        as *mut *const core::ffi::c_char;
    if ((*newTable).fileNames).is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : newTable->fileNames != NULL", 880);
        }
        exit(1);
    }
    let mut idx1: core::ffi::c_uint = 0;
    idx1 = 0;
    while (idx1 as usize) < (*table1).tableSize
        && !(*((*table1).fileNames).offset(idx1 as isize)).is_null()
        && pos < newTotalTableSize
    {
        let curLen = strlen(*((*table1).fileNames).offset(idx1 as isize));
        memcpy(
            buf.add(pos) as *mut core::ffi::c_void,
            *((*table1).fileNames).offset(idx1 as isize) as *const core::ffi::c_void,
            curLen,
        );
        assert!(newTableIdx as usize <= (*newTable).tableSize);
        let fresh3 = &mut (*((*newTable).fileNames).offset(newTableIdx as isize));
        *fresh3 = buf.add(pos);
        pos = pos.wrapping_add(curLen.wrapping_add(1));
        idx1 = idx1.wrapping_add(1);
        newTableIdx = newTableIdx.wrapping_add(1);
    }
    let mut idx2: core::ffi::c_uint = 0;
    idx2 = 0;
    while (idx2 as usize) < (*table2).tableSize
        && !(*((*table2).fileNames).offset(idx2 as isize)).is_null()
        && pos < newTotalTableSize
    {
        let curLen_0 = strlen(*((*table2).fileNames).offset(idx2 as isize));
        memcpy(
            buf.add(pos) as *mut core::ffi::c_void,
            *((*table2).fileNames).offset(idx2 as isize) as *const core::ffi::c_void,
            curLen_0,
        );
        assert!((newTableIdx as usize) < (*newTable).tableSize);
        let fresh4 = &mut (*((*newTable).fileNames).offset(newTableIdx as isize));
        *fresh4 = buf.add(pos);
        pos = pos.wrapping_add(curLen_0.wrapping_add(1));
        idx2 = idx2.wrapping_add(1);
        newTableIdx = newTableIdx.wrapping_add(1);
    }
    assert!(pos <= newTotalTableSize);
    (*newTable).tableSize = newTableIdx as usize;
    UTIL_freeFileNamesTable(table1);
    UTIL_freeFileNamesTable(table2);
    newTable
}
unsafe fn UTIL_prepareFileList(
    dirName: *const core::ffi::c_char,
    bufStart: *mut *mut core::ffi::c_char,
    pos: *mut usize,
    bufEnd: *mut *mut core::ffi::c_char,
    followLinks: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut dir = core::ptr::null_mut::<DIR>();
    let mut entry = core::ptr::null_mut::<dirent>();
    let mut dirLength: usize = 0;
    let mut nbFiles = 0;
    dir = opendir(dirName);
    if dir.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprintln!(
                "Cannot open directory '{}': {}",
                CStr::from_ptr(dirName).to_string_lossy(),
                io::Error::last_os_error(),
            );
        }
        return 0;
    }
    dirLength = strlen(dirName);
    *__errno_location() = 0;
    loop {
        entry = readdir(dir);
        if entry.is_null() {
            break;
        }
        let mut path = core::ptr::null_mut::<core::ffi::c_char>();
        let mut fnameLength: usize = 0;
        let mut pathLength: usize = 0;
        if strcmp(((*entry).d_name).as_mut_ptr(), c"..".as_ptr()) == 0
            || strcmp(((*entry).d_name).as_mut_ptr(), c".".as_ptr()) == 0
        {
            continue;
        }
        fnameLength = strlen(((*entry).d_name).as_mut_ptr());
        path =
            malloc(dirLength.wrapping_add(fnameLength).wrapping_add(2)) as *mut core::ffi::c_char;
        if path.is_null() {
            closedir(dir);
            return 0;
        }
        memcpy(
            path as *mut core::ffi::c_void,
            dirName as *const core::ffi::c_void,
            dirLength,
        );
        *path.add(dirLength) = '/' as i32 as core::ffi::c_char;
        memcpy(
            path.add(dirLength).offset(1) as *mut core::ffi::c_void,
            ((*entry).d_name).as_mut_ptr() as *const core::ffi::c_void,
            fnameLength,
        );
        pathLength = dirLength.wrapping_add(1).wrapping_add(fnameLength);
        *path.add(pathLength) = 0;
        if followLinks == 0 && UTIL_isLink(path) != 0 {
            if g_utilDisplayLevel >= 2 {
                eprintln!(
                    "Warning : {} is a symbolic link, ignoring",
                    CStr::from_ptr(path).to_string_lossy()
                );
            }
            free(path as *mut core::ffi::c_void);
        } else {
            if UTIL_isDirectory(path) != 0 {
                nbFiles += UTIL_prepareFileList(path, bufStart, pos, bufEnd, followLinks);
                if (*bufStart).is_null() {
                    free(path as *mut core::ffi::c_void);
                    closedir(dir);
                    return 0;
                }
            } else {
                if (*bufStart).add(*pos).add(pathLength) >= *bufEnd {
                    let newListSize = (*bufEnd).offset_from(*bufStart) as core::ffi::c_long
                        + LIST_SIZE_INCREASE as core::ffi::c_long;
                    assert!(newListSize >= 0);
                    *bufStart =
                        UTIL_realloc(*bufStart as *mut core::ffi::c_void, newListSize as usize)
                            as *mut core::ffi::c_char;
                    if !(*bufStart).is_null() {
                        *bufEnd = (*bufStart).offset(newListSize as isize);
                    } else {
                        free(path as *mut core::ffi::c_void);
                        closedir(dir);
                        return 0;
                    }
                }
                if (*bufStart).add(*pos).add(pathLength) < *bufEnd {
                    memcpy(
                        (*bufStart).add(*pos) as *mut core::ffi::c_void,
                        path as *const core::ffi::c_void,
                        pathLength.wrapping_add(1),
                    );
                    *pos = (*pos).wrapping_add(pathLength.wrapping_add(1));
                    nbFiles += 1;
                }
            }
            free(path as *mut core::ffi::c_void);
            *__errno_location() = 0;
        }
    }
    if io::Error::last_os_error().raw_os_error().unwrap() != 0 {
        if g_utilDisplayLevel >= 1 {
            eprintln!(
                "readdir({}) error: {}",
                CStr::from_ptr(dirName).to_string_lossy(),
                io::Error::last_os_error(),
            );
        }
        free(*bufStart as *mut core::ffi::c_void);
        *bufStart = core::ptr::null_mut();
    }
    closedir(dir);
    nbFiles
}
pub unsafe fn UTIL_isCompressedFile(
    inputName: *const core::ffi::c_char,
    extensionList: &[&CStr],
) -> core::ffi::c_int {
    let ext = UTIL_getFileExtension(inputName);
    for &candidate_ext in extensionList {
        let isCompressedExtension = strcmp(ext, candidate_ext.as_ptr());
        if isCompressedExtension == 0 {
            return 1;
        }
    }
    0
}
pub unsafe fn UTIL_getFileExtension(
    infilename: *const core::ffi::c_char,
) -> *const core::ffi::c_char {
    let extension: *const core::ffi::c_char = strrchr(infilename, '.' as i32);
    if extension.is_null() || extension == infilename {
        return c"".as_ptr();
    }
    extension
}
unsafe fn pathnameHas2Dots(pathname: *const core::ffi::c_char) -> core::ffi::c_int {
    let mut needle = pathname;
    loop {
        needle = strstr(needle, c"..".as_ptr());
        if needle.is_null() {
            return 0;
        }
        if (needle == pathname || *needle.offset(-1_isize) as core::ffi::c_int == PATH_SEP)
            && (*needle.offset(2) as core::ffi::c_int == '\0' as i32
                || *needle.offset(2) as core::ffi::c_int == PATH_SEP)
        {
            return 1;
        }
        needle = needle.offset(1);
    }
}
unsafe fn isFileNameValidForMirroredOutput(filename: *const core::ffi::c_char) -> core::ffi::c_int {
    (pathnameHas2Dots(filename) == 0) as core::ffi::c_int
}
pub const DIR_DEFAULT_MODE: core::ffi::c_int = 0o755 as core::ffi::c_int;
unsafe fn getDirMode(dirName: *const core::ffi::c_char) -> mode_t {
    let mut st = core::mem::zeroed::<Stat>();
    if UTIL_stat(dirName, &mut st) == 0 {
        eprintln!(
            "zstd: failed to get DIR stats {}: {}",
            CStr::from_ptr(dirName).to_string_lossy(),
            io::Error::last_os_error(),
        );
        return DIR_DEFAULT_MODE as mode_t;
    }
    if UTIL_isDirectoryStat(&st) == 0 {
        eprintln!(
            "zstd: expected directory: {}",
            CStr::from_ptr(dirName).to_string_lossy()
        );
        return DIR_DEFAULT_MODE as mode_t;
    }
    st.st_mode as mode_t
}
unsafe fn makeDir(dir: *const core::ffi::c_char, mode: mode_t) -> core::ffi::c_int {
    let ret = mkdir(dir, mode);
    if ret != 0 {
        if io::Error::last_os_error().kind() == io::ErrorKind::AlreadyExists {
            return 0;
        }
        eprintln!(
            "zstd: failed to create DIR {}: {}",
            CStr::from_ptr(dir).to_string_lossy(),
            io::Error::last_os_error(),
        );
    }
    ret
}
unsafe fn convertPathnameToDirName(pathname: *mut core::ffi::c_char) {
    let mut len = 0;
    let mut pos = core::ptr::null_mut();
    assert!(!pathname.is_null());
    len = strlen(pathname);
    assert!(len > 0);
    while *pathname.add(len) as core::ffi::c_int == PATH_SEP {
        *pathname.add(len) = 0;
        len = len.wrapping_sub(1);
    }
    if len == 0 {
        return;
    }
    pos = strrchr(pathname, PATH_SEP);
    if pos.is_null() {
        *pathname.offset(0) = '.' as i32 as core::ffi::c_char;
        *pathname.offset(1) = '\0' as i32 as core::ffi::c_char;
    } else {
        *pos = '\0' as i32 as core::ffi::c_char;
    }
}
unsafe fn trimLeadingRootChar(pathname: *const core::ffi::c_char) -> *const core::ffi::c_char {
    assert!(!pathname.is_null());
    if *pathname.offset(0) as core::ffi::c_int == PATH_SEP {
        return pathname.offset(1);
    }
    pathname
}
unsafe fn trimLeadingCurrentDirConst(
    pathname: *const core::ffi::c_char,
) -> *const core::ffi::c_char {
    assert!(!pathname.is_null());
    if *pathname.offset(0) as core::ffi::c_int == '.' as i32
        && *pathname.offset(1) as core::ffi::c_int == PATH_SEP
    {
        return pathname.offset(2);
    }
    pathname
}
unsafe fn trimLeadingCurrentDir(pathname: *mut core::ffi::c_char) -> *mut core::ffi::c_char {
    let mut ptr = charunion {
        chr: core::ptr::null_mut::<core::ffi::c_char>(),
    };
    ptr.cchr = trimLeadingCurrentDirConst(pathname);
    ptr.chr
}
unsafe fn trimPath(pathname: *const core::ffi::c_char) -> *const core::ffi::c_char {
    trimLeadingRootChar(trimLeadingCurrentDirConst(pathname))
}
unsafe fn mallocAndJoin2Dir(
    dir1: *const core::ffi::c_char,
    dir2: *const core::ffi::c_char,
) -> *mut core::ffi::c_char {
    assert!(!dir1.is_null() && !dir2.is_null());
    let dir1Size = strlen(dir1);
    let dir2Size = strlen(dir2);
    let mut outDirBuffer = core::ptr::null_mut::<core::ffi::c_char>();
    let mut buffer = core::ptr::null_mut::<core::ffi::c_char>();
    outDirBuffer =
        malloc(dir1Size.wrapping_add(dir2Size).wrapping_add(2)) as *mut core::ffi::c_char;
    if outDirBuffer.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : outDirBuffer != NULL", 1216);
        }
        exit(1);
    }
    memcpy(
        outDirBuffer as *mut core::ffi::c_void,
        dir1 as *const core::ffi::c_void,
        dir1Size,
    );
    *outDirBuffer.add(dir1Size) = 0;
    buffer = outDirBuffer.add(dir1Size);
    if dir1Size > 0 && *buffer.offset(-(1)) as core::ffi::c_int != PATH_SEP {
        *buffer = PATH_SEP as core::ffi::c_char;
        buffer = buffer.offset(1);
    }
    memcpy(
        buffer as *mut core::ffi::c_void,
        dir2 as *const core::ffi::c_void,
        dir2Size,
    );
    *buffer.add(dir2Size) = 0;
    outDirBuffer
}
pub unsafe fn UTIL_createMirroredDestDirName(
    srcFileName: *const core::ffi::c_char,
    outDirRootName: *const core::ffi::c_char,
) -> *mut core::ffi::c_char {
    let mut pathname = core::ptr::null_mut();
    if isFileNameValidForMirroredOutput(srcFileName) == 0 {
        return core::ptr::null_mut();
    }
    pathname = mallocAndJoin2Dir(outDirRootName, trimPath(srcFileName));
    convertPathnameToDirName(pathname);
    pathname
}
unsafe fn mirrorSrcDir(
    srcDirName: *mut core::ffi::c_char,
    outDirName: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let mut srcMode: mode_t = 0;
    let mut status = 0;
    let newDir = mallocAndJoin2Dir(outDirName, trimPath(srcDirName));
    if newDir.is_null() {
        return -ENOMEM;
    }
    srcMode = getDirMode(srcDirName);
    status = makeDir(newDir, srcMode);
    free(newDir as *mut core::ffi::c_void);
    status
}
unsafe fn mirrorSrcDirRecursive(
    srcDirName: *mut core::ffi::c_char,
    outDirName: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let mut status = 0;
    let mut pp = trimLeadingCurrentDir(srcDirName);
    let mut sp = core::ptr::null_mut();
    loop {
        sp = strchr(pp, PATH_SEP);
        if sp.is_null() {
            break;
        }
        if sp != pp {
            *sp = '\0' as i32 as core::ffi::c_char;
            status = mirrorSrcDir(srcDirName, outDirName);
            if status != 0 {
                return status;
            }
            *sp = PATH_SEP as core::ffi::c_char;
        }
        pp = sp.offset(1);
    }
    status = mirrorSrcDir(srcDirName, outDirName);
    status
}
unsafe fn makeMirroredDestDirsWithSameSrcDirMode(
    srcDirNames: *mut *mut core::ffi::c_char,
    nbFile: core::ffi::c_uint,
    outDirName: *const core::ffi::c_char,
) {
    let mut i = 0;
    i = 0;
    while i < nbFile {
        mirrorSrcDirRecursive(*srcDirNames.offset(i as isize), outDirName);
        i = i.wrapping_add(1);
    }
}
unsafe fn firstIsParentOrSameDirOfSecond(
    firstDir: *const core::ffi::c_char,
    secondDir: *const core::ffi::c_char,
) -> core::ffi::c_int {
    let firstDirLen = strlen(firstDir);
    let secondDirLen = strlen(secondDir);
    (firstDirLen <= secondDirLen
        && (*secondDir.add(firstDirLen) as core::ffi::c_int == PATH_SEP
            || *secondDir.add(firstDirLen) as core::ffi::c_int == '\0' as i32)
        && 0 == strncmp(firstDir, secondDir, firstDirLen)) as core::ffi::c_int
}
unsafe extern "C" fn compareDir(
    pathname1: *const core::ffi::c_void,
    pathname2: *const core::ffi::c_void,
) -> core::ffi::c_int {
    let s1 = trimPath(*(pathname1 as *const *mut core::ffi::c_char));
    let s2 = trimPath(*(pathname2 as *const *mut core::ffi::c_char));
    strcmp(s1, s2)
}
unsafe fn makeUniqueMirroredDestDirs(
    srcDirNames: *mut *mut core::ffi::c_char,
    nbFile: core::ffi::c_uint,
    outDirName: *const core::ffi::c_char,
) {
    let mut i = 0;
    let mut uniqueDirNr = 0 as core::ffi::c_uint;
    let mut uniqueDirNames = core::ptr::null_mut();
    if nbFile == 0 {
        return;
    }
    uniqueDirNames = malloc((nbFile as usize).wrapping_mul(size_of::<*mut core::ffi::c_char>()))
        as *mut *mut core::ffi::c_char;
    if uniqueDirNames.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : uniqueDirNames != NULL", 1317);
        }
        exit(1);
    }
    qsort(
        srcDirNames as *mut core::ffi::c_void,
        nbFile as usize,
        size_of::<*mut core::ffi::c_char>(),
        Some(
            compareDir
                as unsafe extern "C" fn(
                    *const core::ffi::c_void,
                    *const core::ffi::c_void,
                ) -> core::ffi::c_int,
        ),
    );
    uniqueDirNr = 1;
    let fresh5 = &mut (*uniqueDirNames.offset(uniqueDirNr.wrapping_sub(1) as isize));
    *fresh5 = *srcDirNames.offset(0);
    i = 1;
    while i < nbFile {
        let prevDirName = *srcDirNames.offset(i.wrapping_sub(1) as isize);
        let currDirName = *srcDirNames.offset(i as isize);
        if firstIsParentOrSameDirOfSecond(trimPath(prevDirName), trimPath(currDirName)) == 0 {
            uniqueDirNr = uniqueDirNr.wrapping_add(1);
        }
        let fresh6 = &mut (*uniqueDirNames.offset(uniqueDirNr.wrapping_sub(1) as isize));
        *fresh6 = currDirName;
        i = i.wrapping_add(1);
    }
    makeMirroredDestDirsWithSameSrcDirMode(uniqueDirNames, uniqueDirNr, outDirName);
    free(uniqueDirNames as *mut core::ffi::c_void);
}
unsafe fn makeMirroredDestDirs(
    srcFileNames: *mut *mut core::ffi::c_char,
    nbFile: core::ffi::c_uint,
    outDirName: *const core::ffi::c_char,
) {
    let mut i = 0;
    i = 0;
    while i < nbFile {
        convertPathnameToDirName(*srcFileNames.offset(i as isize));
        i = i.wrapping_add(1);
    }
    makeUniqueMirroredDestDirs(srcFileNames, nbFile, outDirName);
}
pub unsafe fn UTIL_mirrorSourceFilesDirectories(
    inFileNames: *mut *const core::ffi::c_char,
    nbFile: core::ffi::c_uint,
    outDirName: *const core::ffi::c_char,
) {
    let mut i = 0;
    let mut validFilenamesNr = 0 as core::ffi::c_uint;
    let srcFileNames = malloc((nbFile as usize).wrapping_mul(size_of::<*mut core::ffi::c_char>()))
        as *mut *mut core::ffi::c_char;
    if srcFileNames.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : srcFileNames != NULL", 1359);
        }
        exit(1);
    }
    i = 0;
    while i < nbFile {
        if isFileNameValidForMirroredOutput(*inFileNames.offset(i as isize)) != 0 {
            let fname = strdup(*inFileNames.offset(i as isize));
            if fname.is_null() {
                if g_utilDisplayLevel >= 1 {
                    eprint!("Error : util.c, {} : fname != NULL", 1365);
                }
                exit(1);
            }
            let fresh7 = validFilenamesNr;
            validFilenamesNr = validFilenamesNr.wrapping_add(1);
            let fresh8 = &mut (*srcFileNames.offset(fresh7 as isize));
            *fresh8 = fname;
        }
        i = i.wrapping_add(1);
    }
    if validFilenamesNr > 0 {
        makeDir(outDirName, DIR_DEFAULT_MODE as mode_t);
        makeMirroredDestDirs(srcFileNames, validFilenamesNr, outDirName);
    }
    i = 0;
    while i < validFilenamesNr {
        free(*srcFileNames.offset(i as isize) as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    free(srcFileNames as *mut core::ffi::c_void);
}
pub unsafe fn UTIL_createExpandedFNT(
    inputNames: *const *const core::ffi::c_char,
    nbIfns: usize,
    followLinks: core::ffi::c_int,
) -> *mut FileNamesTable {
    let mut nbFiles: core::ffi::c_uint = 0;
    let mut buf = malloc(LIST_SIZE_INCREASE) as *mut core::ffi::c_char;
    let mut bufend = buf.add(LIST_SIZE_INCREASE);
    if buf.is_null() {
        return core::ptr::null_mut();
    }
    let mut ifnNb: usize = 0;
    let mut pos: usize = 0;
    ifnNb = 0;
    pos = 0;
    nbFiles = 0;
    while ifnNb < nbIfns {
        if UTIL_isDirectory(*inputNames.add(ifnNb)) == 0 {
            let len = strlen(*inputNames.add(ifnNb));
            if buf.add(pos).add(len) >= bufend {
                let newListSize = bufend.offset_from(buf) as core::ffi::c_long
                    + LIST_SIZE_INCREASE as core::ffi::c_long;
                assert!(newListSize >= 0);
                buf = UTIL_realloc(buf as *mut core::ffi::c_void, newListSize as usize)
                    as *mut core::ffi::c_char;
                if buf.is_null() {
                    return core::ptr::null_mut();
                }
                bufend = buf.offset(newListSize as isize);
            }
            if buf.add(pos).add(len) < bufend {
                memcpy(
                    buf.add(pos) as *mut core::ffi::c_void,
                    *inputNames.add(ifnNb) as *const core::ffi::c_void,
                    len.wrapping_add(1),
                );
                pos = pos.wrapping_add(len.wrapping_add(1));
                nbFiles = nbFiles.wrapping_add(1);
            }
        } else {
            nbFiles = nbFiles.wrapping_add(UTIL_prepareFileList(
                *inputNames.add(ifnNb),
                &mut buf,
                &mut pos,
                &mut bufend,
                followLinks,
            ) as core::ffi::c_uint);
            if buf.is_null() {
                return core::ptr::null_mut();
            }
        }
        ifnNb = ifnNb.wrapping_add(1);
    }
    let mut ifnNb_0: usize = 0;
    let mut pos_0: usize = 0;
    let fntCapacity = nbFiles.wrapping_add(1) as usize;
    let fileNamesTable = malloc(fntCapacity.wrapping_mul(size_of::<*const core::ffi::c_char>()))
        as *mut *const core::ffi::c_char;
    if fileNamesTable.is_null() {
        free(buf as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    ifnNb_0 = 0;
    pos_0 = 0;
    while ifnNb_0 < nbFiles as usize {
        let fresh9 = &mut (*fileNamesTable.add(ifnNb_0));
        *fresh9 = buf.add(pos_0);
        if buf.add(pos_0) > bufend {
            free(buf as *mut core::ffi::c_void);
            free(fileNamesTable as *mut core::ffi::c_void);
            return core::ptr::null_mut();
        }
        pos_0 = pos_0.wrapping_add((strlen(*fileNamesTable.add(ifnNb_0))).wrapping_add(1)) as usize
            as usize;
        ifnNb_0 = ifnNb_0.wrapping_add(1);
    }
    UTIL_assembleFileNamesTable2(fileNamesTable, nbFiles as usize, fntCapacity, buf)
}
pub unsafe fn UTIL_expandFNT(fnt: *mut *mut FileNamesTable, followLinks: core::ffi::c_int) {
    let newFNT = UTIL_createExpandedFNT((**fnt).fileNames, (**fnt).tableSize, followLinks);
    if newFNT.is_null() {
        if g_utilDisplayLevel >= 1 {
            eprint!("Error : util.c, {} : newFNT != NULL", 1430);
        }
        exit(1);
    }
    UTIL_freeFileNamesTable(*fnt);
    *fnt = newFNT;
}
pub unsafe fn UTIL_createFNT_fromROTable(
    filenames: *mut *const core::ffi::c_char,
    nbFilenames: usize,
) -> *mut FileNamesTable {
    let sizeof_FNTable = nbFilenames.wrapping_mul(size_of::<*const core::ffi::c_char>());
    let newFNTable = malloc(sizeof_FNTable) as *mut *const core::ffi::c_char;
    if newFNTable.is_null() {
        return core::ptr::null_mut();
    }
    memcpy(
        newFNTable as *mut core::ffi::c_void,
        filenames as *const core::ffi::c_void,
        sizeof_FNTable,
    );
    UTIL_assembleFileNamesTable(newFNTable, nbFilenames, core::ptr::null_mut())
}

fn UTIL_countCores() -> core::ffi::c_int {
    std::thread::available_parallelism().map_or(1, |n| {
        core::ffi::c_int::try_from(n.get()).unwrap_or(core::ffi::c_int::MAX)
    })
}
pub fn UTIL_countPhysicalCores() -> core::ffi::c_int {
    UTIL_countCores()
}
pub fn UTIL_countLogicalCores() -> core::ffi::c_int {
    UTIL_countCores()
}
