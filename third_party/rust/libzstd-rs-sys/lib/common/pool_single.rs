/// This pool implementation replaces the worker-thread pool in `pool.rs` when `multithread` is disabled.
///
/// It runs jobs on the calling thread directly so dictionary training can use the same internal pool API
/// on targets without threads.
#[non_exhaustive]
pub struct POOL_ctx;

pub type POOL_function = unsafe fn(*mut core::ffi::c_void);
pub type ZSTD_threadPool = POOL_ctx;

pub unsafe fn POOL_create(_numThreads: usize, _queueSize: usize) -> *mut POOL_ctx {
    static POOL: POOL_ctx = POOL_ctx;
    core::ptr::from_ref(&POOL).cast_mut()
}

pub unsafe fn POOL_free(_ctx: *mut POOL_ctx) {}

pub fn POOL_joinJobs(_ctx: &POOL_ctx) {}

impl POOL_ctx {
    /// Runs `function(opaque)` to completion on the calling thread.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the data used by `function(opaque)` is valid for the call.
    pub unsafe fn add(&self, function: POOL_function, opaque: *mut core::ffi::c_void) {
        function(opaque);
    }
}
