//! The hash of the C header generated with this library.

include!(concat!(env!("OUT_DIR"), "/header_hash.rs"));

/// Returns the hash of the C header (`libvmexeccapi.h`) generated together with this library:
/// FNV-1a, 64 bits, of the whole file.
///
/// The host compiles against a copy of the header and loads the library separately. A library
/// built from another version of the header would read the host's structs at other offsets and
/// call other hooks than the ones meant, without any error. The host compares this value with the
/// hash of its own copy of the header, and refuses to use a library that does not match.
#[unsafe(no_mangle)]
pub extern "C" fn vm_exec_header_hash() -> u64 {
    HEADER_HASH
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same as the build script's, to check it against known values and the header.
    fn fnv1a_64(bytes: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    #[test]
    fn fnv1a_64_known_values() {
        // the reference values of FNV-1a 64
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn hash_is_the_hash_of_the_header() {
        let header =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/libvmexeccapi.h")).unwrap();
        assert_eq!(vm_exec_header_hash(), fnv1a_64(&header));
    }
}
