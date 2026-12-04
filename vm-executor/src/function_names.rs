//! Rules for the names of the functions (endpoints) that a contract exports.
//!
//! They are protocol rules, the same for every executor implementation, and the same that the Go
//! host applied on deploy and upgrade (`verifyCallFunction`). The Go host read the names from a
//! `|`-separated, NUL-terminated list from the C API, so a name containing NUL or `|` corrupted
//! that list and hid the exports after it from the host's checks. The alphabet below excludes both,
//! so for a module that passes the list is always complete.
//!
//! Not covered here: the arity of the functions, the reserved names (VM hooks, built-in functions, ...)
//! and the protected names. The host keeps checking them.

/// Exclusive upper bound of the length of a function name, in bytes.
pub const MAX_FUNCTION_NAME_LENGTH: usize = 256;

/// Checks the format of the name of an exported function. `Err` carries the reason.
pub fn check_function_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("function name is empty");
    }
    if name.len() >= MAX_FUNCTION_NAME_LENGTH {
        return Err("function name is too long");
    }
    if name.as_bytes()[0].is_ascii_digit() {
        return Err("function name starts with a digit");
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("function name has characters other than letters, digits and underscore");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_names() {
        for name in ["init", "callBack", "_x", "a1_B2", "upgrade", "getGasLeft"] {
            assert_eq!(check_function_name(name), Ok(()), "{name}");
        }
        assert_eq!(
            check_function_name(&"a".repeat(MAX_FUNCTION_NAME_LENGTH - 1)),
            Ok(())
        );
    }

    #[test]
    fn refuses_bad_names() {
        let long = "a".repeat(MAX_FUNCTION_NAME_LENGTH);
        for name in [
            "", "1a", "a b", "a|b", "a\0b", "a\0", "é", "a-b", "a.b", &long,
        ] {
            assert!(check_function_name(name).is_err(), "{name:?}");
        }
    }
}
