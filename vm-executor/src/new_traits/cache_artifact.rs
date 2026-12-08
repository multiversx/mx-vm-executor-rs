use std::{borrow::Borrow, fmt, ops::Deref};

/// A module serialized by [`crate::Instance::cache`], borrowed: what
/// [`crate::Executor::new_instance_from_cache`] loads. [`CacheArtifactBuf`] is the owned form,
/// as `str` and `String`.
///
/// Loading an artifact maps the native code in it and runs it: the backends do not, and cannot,
/// validate it. Bytes that did not come from [`crate::Instance::cache`] can therefore make
/// the process do anything. Checking that the instance config matches does not help: it
/// authenticates nothing.
///
/// So the only way to make an artifact out of plain bytes is `unsafe`
/// ([`CacheArtifact::from_bytes_unchecked`], [`CacheArtifactBuf::from_vec_unchecked`]): the code
/// that takes the bytes from storage, or from another process, is the one that vouches for
/// them. Once it has, loading is safe.
#[repr(transparent)]
pub struct CacheArtifact([u8]);

impl CacheArtifact {
    /// Treats `bytes` as an artifact.
    ///
    /// # Safety
    ///
    /// `bytes` must be the output of [`crate::Instance::cache`], unaltered, from a backend built
    /// from the same code (the same executor and Wasmer versions) as the one that will load it.
    /// Loading anything else is undefined behaviour.
    pub unsafe fn from_bytes_unchecked(bytes: &[u8]) -> &CacheArtifact {
        // SAFETY: `CacheArtifact` is `repr(transparent)` over `[u8]`, so the two pointers have
        // the same layout and metadata, and the lifetime is carried over.
        unsafe { &*(bytes as *const [u8] as *const CacheArtifact) }
    }

    /// The serialized bytes, to store them.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// An empty artifact is never the output of [`crate::Instance::cache`]: the backends refuse
    /// it with [`crate::InstanceFromCacheError::CacheArtifactEmpty`].
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_artifact_buf(&self) -> CacheArtifactBuf {
        CacheArtifactBuf(self.0.to_vec())
    }
}

impl AsRef<[u8]> for CacheArtifact {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

/// Only the length: the bytes are compiled code.
impl fmt::Debug for CacheArtifact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CacheArtifact({} bytes)", self.len())
    }
}

/// A module serialized by [`crate::Instance::cache`], owned. Derefs to [`CacheArtifact`], so
/// `&artifact_buf` is what [`crate::Executor::new_instance_from_cache`] takes.
#[derive(Clone, PartialEq, Eq)]
pub struct CacheArtifactBuf(Vec<u8>);

impl CacheArtifactBuf {
    /// Treats `bytes` as an artifact. Backends call it in [`crate::Instance::cache`], on what
    /// they have just serialized.
    ///
    /// # Safety
    ///
    /// As [`CacheArtifact::from_bytes_unchecked`].
    pub unsafe fn from_vec_unchecked(bytes: Vec<u8>) -> CacheArtifactBuf {
        CacheArtifactBuf(bytes)
    }

    /// The serialized bytes, to store them.
    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }
}

impl Deref for CacheArtifactBuf {
    type Target = CacheArtifact;

    fn deref(&self) -> &CacheArtifact {
        // SAFETY: the bytes were vouched for when the `CacheArtifactBuf` was made.
        unsafe { CacheArtifact::from_bytes_unchecked(&self.0) }
    }
}

impl Borrow<CacheArtifact> for CacheArtifactBuf {
    fn borrow(&self) -> &CacheArtifact {
        self
    }
}

impl AsRef<CacheArtifact> for CacheArtifactBuf {
    fn as_ref(&self) -> &CacheArtifact {
        self
    }
}

impl AsRef<[u8]> for CacheArtifactBuf {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl ToOwned for CacheArtifact {
    type Owned = CacheArtifactBuf;

    fn to_owned(&self) -> CacheArtifactBuf {
        self.to_artifact_buf()
    }
}

/// Only the length: the bytes are compiled code.
impl fmt::Debug for CacheArtifactBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CacheArtifactBuf({} bytes)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_and_owned_hold_the_same_bytes() {
        let bytes = vec![1, 2, 3];
        // SAFETY: never loaded.
        let owned = unsafe { CacheArtifactBuf::from_vec_unchecked(bytes.clone()) };
        let borrowed = unsafe { CacheArtifact::from_bytes_unchecked(&bytes) };

        assert_eq!(owned.as_bytes(), borrowed.as_bytes());
        assert_eq!(borrowed.to_owned(), owned);
        assert_eq!(owned.len(), 3);
        assert_eq!(owned.into_vec(), bytes);
    }

    #[test]
    fn debug_shows_only_the_length() {
        // SAFETY: never loaded.
        let owned = unsafe { CacheArtifactBuf::from_vec_unchecked(vec![0; 5]) };
        assert_eq!(format!("{owned:?}"), "CacheArtifactBuf(5 bytes)");
        assert_eq!(format!("{:?}", &*owned), "CacheArtifact(5 bytes)");
    }
}
