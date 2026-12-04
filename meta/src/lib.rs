use proc_macro::TokenStream;
use quote::quote;
use syn::{Expr, Token, punctuated::Punctuated};

/// Contains the panics of a C API function: `#[capi_safe_unwind(fail_return)]`, or
/// `#[capi_safe_unwind(fail_return, error)]`, where `error` is the function's
/// `*mut vm_exec_error_t` argument, which then gets the short message of the panic. Its message
/// always goes to the last error.
#[proc_macro_attribute]
pub fn capi_safe_unwind(attr: TokenStream, item: TokenStream) -> TokenStream {
    let func = syn::parse_macro_input!(item as syn::ItemFn);
    let args = syn::parse_macro_input!(attr with Punctuated::<Expr, Token![,]>::parse_terminated);
    let mut args = args.into_iter();
    let fail_return = args.next().expect("the value returned on a panic");
    // the message always goes to the last error, and to the error argument, if any
    let error = match args.next() {
        Some(error) => quote! { #error },
        None => quote! { std::ptr::null_mut() },
    };
    let report_panic = quote! {
        crate::capi_error::report_panic(#error, &crate::capi_logger::panic_message(panic));
    };

    let signature = &func.sig;
    let body = &func.block;
    let attributes = &func.attrs;
    let vis = &func.vis;

    quote! {
        #(#attributes)*
        #vis #signature {
            crate::capi_logger::set_panic_handler();
            let result = std::panic::catch_unwind(|| #body);
            match result {
                Ok(result) => result,
                Err(panic) => {
                    #report_panic
                    #fail_return
                }
            }
        }
    }
    .into()
}
