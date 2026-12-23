#![cfg(unix)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(non_upper_case_globals)]
#![allow(unused_assignments)]
// FIXME I guess
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::nonminimal_bool)]
extern crate libc;

pub mod benchfn;
pub mod benchzstd;
pub mod datagen;
pub mod dibio;
pub mod fileio;
pub mod fileio_asyncio;
pub mod lorem;
pub mod timefn;
pub mod util;
pub mod zstdcli;
pub mod zstdcli_trace;

fn main() {
    zstdcli::main()
}
