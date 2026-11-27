extern crate cbindgen;

use cbindgen::{Builder, Config, Language, RenameRule, Style};
use std::{env, fs, path::PathBuf};

const HEADER_FILE_NAME: &str = "libvmexeccapi";

fn main() {
    let crate_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut crate_wasmer_header_file = PathBuf::from(&crate_dir);
    crate_wasmer_header_file.push(HEADER_FILE_NAME);

    let out_dir = env::var("OUT_DIR").unwrap();
    let mut out_wasmer_header_file = PathBuf::from(&out_dir);
    out_wasmer_header_file.push(HEADER_FILE_NAME);

    // Generate the C bindings in the `OUT_DIR`.
    out_wasmer_header_file.set_extension("h");
    let mut config = Config {
        language: Language::C,
        // Keep the historical formatting: no line wrapping, `typedef struct { ... } name;`
        // without a tag. Both differ from the cbindgen defaults and would otherwise rewrite
        // the whole header on every re-generation.
        line_length: usize::MAX,
        style: Style::Both,
        ..Config::default()
    };
    // The error codes (`ErrorCode`, in `vm-executor`), as C constants: the host refers to them by
    // name (`VM_EXEC_ERROR_CODE_EMPTY_CODE`), so a code that changes changes the header, and its
    // hash (see below), which the host checks against the library. Only the file that defines
    // them is read, not the whole crate, whose other public items have no place in the C API.
    config.export.include = vec!["ErrorCode".to_string()];
    config
        .export
        .rename
        .insert("ErrorCode".to_string(), "vm_exec_error_code".to_string());
    config.enumeration.rename_variants = RenameRule::ScreamingSnakeCase;
    config.enumeration.prefix_with_name = true;
    let error_codes = PathBuf::from(&crate_dir).join("../vm-executor/src/error/error_code.rs");
    // naming one input turns off the default (rerun on any change in the package): name them all
    println!("cargo:rerun-if-changed={}", error_codes.display());
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    Builder::new()
        .with_config(config)
        .with_crate(&crate_dir)
        .with_src(error_codes)
        .generate()
        .expect("Unable to generate C bindings")
        .write_to_file(out_wasmer_header_file.as_path());

    // The hash of the header, compiled into the library (`vm_exec_header_hash`), so that the
    // host can check that the library it loads was built with the header it was compiled with.
    let header = fs::read(out_wasmer_header_file.as_path()).expect("Unable to read the header");
    fs::write(
        PathBuf::from(&out_dir).join("header_hash.rs"),
        format!(
            "pub const HEADER_HASH: u64 = {:#018x};\n",
            fnv1a_64(&header)
        ),
    )
    .expect("Unable to write the header hash");

    // Copy the generated C bindings from `OUT_DIR` to
    // `CARGO_MANIFEST_DIR`.
    crate_wasmer_header_file.set_extension("h");
    out_wasmer_header_file.set_extension("h");
    fs::copy(
        out_wasmer_header_file.as_path(),
        crate_wasmer_header_file.as_path(),
    )
    .expect("Unable to copy the generated C bindings");
}

/// FNV-1a, 64 bits: the same as Go's `hash/fnv` `New64a`.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
