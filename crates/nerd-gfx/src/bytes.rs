//! The only `unsafe` in the pure crates: viewing plain-old-data slices as bytes.

use crate::mesh::{Instance, Vertex};

mod sealed {
    pub trait Sealed {}
}

/// Types that are `repr(C)`, contain no padding and no pointers, so every byte is initialised.
pub trait Plain: sealed::Sealed + Copy {}

macro_rules! plain {
    ($($t:ty),*) => {$(
        impl sealed::Sealed for $t {}
        impl Plain for $t {}
    )*};
}
plain!(Vertex, Instance, u32);

// Padding would make the byte view read uninitialised memory; these fail the build if the layout drifts.
const _: () = assert!(std::mem::size_of::<Vertex>() == 20);
const _: () = assert!(std::mem::size_of::<Instance>() == 64);

/// View a slice of plain data as its raw bytes (native endianness, little-endian on every shipped target).
pub fn as_bytes<T: Plain>(s: &[T]) -> &[u8] {
    // SAFETY: `T: Plain` is sealed to types without padding or pointers, so all
    // `size_of_val(s)` bytes are initialised; u8 has alignment 1 and the lifetime is borrowed from `s`.
    unsafe { std::slice::from_raw_parts(s.as_ptr().cast::<u8>(), std::mem::size_of_val(s)) }
}
