//! WebAssembly text format (WAT) assembler, for tests and tooling.
//!
//! Executor-independent: it uses the `wat` crate directly and does not touch any
//! executor crate. Parsing only, the output is not validated, so deliberately invalid
//! modules (used by some tests) assemble fine. Never on the production path.

use crate::service_singleton::with_service;
use libc::c_int;
use meta::capi_safe_unwind;

fn read_leb_u32(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let mut result: u64 = 0;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        result |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return u32::try_from(result).ok();
        }
    }
    None
}

/// Removes the `name` custom section that the assembler emits for `$`-identifiers,
/// so the output matches what wabt's `wat2wasm` produces.
///
/// Malformed input is returned untouched.
fn strip_name_section(code: &[u8]) -> Vec<u8> {
    const HEADER_LEN: usize = 8;
    if code.len() < HEADER_LEN {
        return code.to_vec();
    }
    let mut out = code[..HEADER_LEN].to_vec();
    let mut pos = HEADER_LEN;
    while pos < code.len() {
        let start = pos;
        let id = code[pos];
        pos += 1;
        let Some(size) = read_leb_u32(code, &mut pos) else {
            return code.to_vec();
        };
        let end = pos + size as usize;
        if end > code.len() {
            return code.to_vec();
        }
        if id == 0 {
            let mut p = pos;
            if let Some(name_len) = read_leb_u32(code, &mut p) {
                let name_end = (p + name_len as usize).min(end);
                if &code[p..name_end] == b"name" {
                    pos = end;
                    continue;
                }
            }
        }
        out.extend_from_slice(&code[start..end]);
        pos = end;
    }
    out
}

/// Assembles WAT source into a binary module.
fn wat_to_wasm(wat: &[u8]) -> Result<Vec<u8>, String> {
    let code = wat::parse_bytes(wat).map_err(|err| err.to_string())?;
    Ok(strip_name_section(&code))
}

/// Assembles WebAssembly text format (WAT) into a binary module, for tests and tooling.
///
/// Parsing only, the output is not validated.
///
/// Writes the binary into `dest_buffer` and returns its length. If the buffer is too small,
/// nothing is written and the required length is returned, so the caller can retry with a
/// bigger buffer. Returns `-1` on error, see `vm_exec_last_error_message`.
///
/// # Safety
///
/// C API function, works with raw pointers.
#[unsafe(no_mangle)]
#[capi_safe_unwind(-1)]
pub unsafe extern "C" fn vm_wat_to_wasm(
    wat_ptr: *const u8,
    wat_len: c_int,
    dest_buffer: *mut u8,
    dest_buffer_len: c_int,
) -> c_int {
    if wat_ptr.is_null() || wat_len < 0 {
        with_service(|service| service.update_last_error_str("invalid WAT input".to_string()));
        return -1;
    }
    let wat = unsafe { std::slice::from_raw_parts(wat_ptr, wat_len as usize) };
    match wat_to_wasm(wat) {
        Ok(wasm) => {
            let Ok(len) = c_int::try_from(wasm.len()) else {
                with_service(|service| {
                    service.update_last_error_str("assembled module too large".to_string())
                });
                return -1;
            };
            if !dest_buffer.is_null() && len <= dest_buffer_len {
                unsafe { std::ptr::copy_nonoverlapping(wasm.as_ptr(), dest_buffer, wasm.len()) };
            }
            len
        }
        Err(msg) => {
            with_service(|service| service.update_last_error_str(msg));
            -1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wat_to_wasm;

    #[test]
    fn assembles_and_strips_name_section() {
        let wasm = wat_to_wasm(b"(module (func $f (export \"f\")))").unwrap();
        assert_eq!(&wasm[..4], b"\0asm");
        assert!(!wasm.windows(4).any(|w| w == b"name"));
    }

    #[test]
    fn does_not_validate() {
        // two memories: parses, but is invalid
        assert!(wat_to_wasm(b"(module (memory 1) (memory 1))").is_ok());
    }

    #[test]
    fn reports_parse_errors() {
        assert!(wat_to_wasm(b"(module (bogus))").is_err());
    }
}
