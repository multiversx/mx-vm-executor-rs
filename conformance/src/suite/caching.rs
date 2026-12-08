//! Caching.

use multiversx_chain_vm_executor::{CacheArtifact, ExecutorFactory, InstanceFromCacheError};
use multiversx_chain_vm_executor_conformance_macros::conformance_test;

use crate::harness::{Backend, CONTRACT, config, metered_config, wasm};

/// Plain bytes passed off as an artifact, to check that the backends refuse them.
///
/// Breaks the contract of [`CacheArtifact::from_bytes_unchecked`] on purpose. What is tested is
/// that the header checks refuse these bytes before any code is mapped: a defence in depth, not
/// a licence to load untrusted bytes.
fn forged(bytes: &[u8]) -> &CacheArtifact {
    // SAFETY: deliberately not an artifact; see above.
    unsafe { CacheArtifact::from_bytes_unchecked(bytes) }
}

#[conformance_test]
pub fn an_artifact_round_trips(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let artifact = backend
        .instance(CONTRACT)
        .cache()
        .unwrap_or_else(|err| panic!("[{}] cache failed: {err}", backend.name()));

    assert!(
        !artifact.is_empty(),
        "[{}] an artifact cannot be empty",
        backend.name()
    );
    assert_ne!(
        artifact.as_bytes(),
        wasm(CONTRACT),
        "[{}] the artifact should be compiled code, not the wasm back again",
        backend.name()
    );

    let mut restored = backend
        .executor()
        .new_instance_from_cache(&artifact, config())
        .unwrap_or_else(|err| panic!("[{}] restoring from cache failed: {err}", backend.name()));

    backend.call_ok(&mut restored, "doNothing");
    assert_eq!(
        restored.get_exported_function_names(),
        backend.instance(CONTRACT).get_exported_function_names(),
        "[{}] a restored instance should describe the same module",
        backend.name()
    );
}

#[conformance_test]
pub fn a_restored_instance_is_metered_like_a_compiled_one(factory: &dyn ExecutorFactory) {
    // Metering is a compile-time transform, so the instrumentation has to be *in* the
    // artifact. If it were re-applied at instantiation, or looked up through state the
    // artifact does not carry, a restored instance would run for free.
    let backend = Backend::new(factory);
    let mut compiled = backend.instance_with(CONTRACT, metered_config());
    backend.call_ok(&mut compiled, "bump");
    let cost = compiled.get_points_used().unwrap();
    assert!(cost > 0);

    let artifact = compiled.cache().unwrap();
    let mut restored = backend
        .executor()
        .new_instance_from_cache(&artifact, metered_config())
        .unwrap_or_else(|err| panic!("[{}] restoring from cache failed: {err}", backend.name()));

    backend.call_ok(&mut restored, "bump");

    assert_eq!(
        restored.get_points_used().unwrap(),
        cost,
        "[{}] a restored instance must cost the same as the one it came from",
        backend.name()
    );
}

/// The artifact records the config its module was compiled under, and is refused under any other,
/// before the backend deserializes it: the costs and checks of a config are compiled into the
/// module.
#[conformance_test]
pub fn an_artifact_is_refused_under_another_config(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let artifact = backend.instance(CONTRACT).cache().unwrap();

    let result = backend
        .executor()
        .new_instance_from_cache(&artifact, metered_config());

    assert!(
        matches!(result, Err(InstanceFromCacheError::CacheConfigMismatch)),
        "[{}] expected CacheConfigMismatch, got {}",
        backend.name(),
        match result {
            Ok(_) => "an instance".to_string(),
            Err(err) => err.to_string(),
        }
    );
}

/// No instance serializes to nothing, so empty bytes are a bug of the host. Both backends catch
/// it before the deserializer, with the same error.
#[conformance_test]
pub fn an_empty_artifact_is_refused(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let result = backend
        .executor()
        .new_instance_from_cache(forged(&[]), config());

    assert!(
        matches!(result, Err(InstanceFromCacheError::CacheArtifactEmpty)),
        "[{}] expected CacheArtifactEmpty, got {}",
        backend.name(),
        match result {
            Ok(_) => "an instance".to_string(),
            Err(err) => err.to_string(),
        }
    );
}

#[conformance_test]
pub fn bytes_that_are_not_an_artifact_are_refused(factory: &dyn ExecutorFactory) {
    let backend = Backend::new(factory);
    let result = backend
        .executor()
        .new_instance_from_cache(forged(&wasm(CONTRACT)), config());

    // the config header is checked first, on every backend
    assert!(
        matches!(result, Err(InstanceFromCacheError::CacheHeaderMissing)),
        "[{}] expected CacheHeaderMissing, got {}",
        backend.name(),
        match result {
            Ok(_) => "an instance".to_string(),
            Err(err) => err.to_string(),
        }
    );
}
