//! The `#[conformance_test]` marker.
//!
//! The attribute changes nothing about the function it is put on. It exists so that the
//! conformance generator can find the tests by parsing the suite's source, and so that rustc
//! accepts the marker in the first place: an attribute that is not defined anywhere does not
//! compile.

use proc_macro::TokenStream;
use quote::quote;

/// Marks a function in the conformance suite as a test every backend has to run.
///
/// The function must be `pub` and take a single `&dyn ExecutorFactory`. The generated test
/// files call it by path, so a function that does not fit the shape fails to compile there;
/// checking the visibility here gives the clearer error, at the place the mistake was made.
#[proc_macro_attribute]
pub fn conformance_test(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        return syn::Error::new_spanned(
            proc_macro2::TokenStream::from(attr),
            "#[conformance_test] takes no arguments; ignores belong in the conformance crate's src/backends.rs",
        )
        .to_compile_error()
        .into();
    }

    let func = syn::parse_macro_input!(item as syn::ItemFn);
    if !matches!(func.vis, syn::Visibility::Public(_)) {
        return syn::Error::new_spanned(
            &func.sig.ident,
            "a #[conformance_test] function must be `pub`, the generated tests call it from the backend crates",
        )
        .to_compile_error()
        .into();
    }

    quote!(#func).into()
}
