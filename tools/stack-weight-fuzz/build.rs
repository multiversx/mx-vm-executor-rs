//! Sets `cfg(optimized)` for builds with optimizations: the stack measurements of the tests are
//! only meaningful for them (debug builds use several times more native stack).

fn main() {
    println!("cargo:rustc-check-cfg=cfg(optimized)");
    if std::env::var("OPT_LEVEL").is_ok_and(|level| level != "0") {
        println!("cargo:rustc-cfg=optimized");
    }
}
