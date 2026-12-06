//! Secret wrapper: no `Debug`, no `Serialize`, zeroised on drop.
use zeroize::Zeroize;

/// A value that must never be printed, serialised or copied by accident.
///
/// The control compiles: the secret can be built and read through `expose`.
///
/// ```
/// use core::secret::Secret;
/// let s = Secret::new(String::from("canary"));
/// assert_eq!(s.expose(), "canary");
/// ```
///
/// No `Debug`, so it cannot be formatted into a log or an error:
///
/// ```compile_fail
/// use core::secret::Secret;
/// let s = Secret::new(String::from("canary"));
/// let _ = format!("{:?}", s);
/// ```
///
/// No `Serialize`, so it cannot reach the UI or a file:
///
/// ```compile_fail
/// use core::secret::Secret;
/// let s = Secret::new(String::from("canary"));
/// let _ = serde_json::to_string(&s);
/// ```
///
/// No `Clone`, so copies are explicit through `expose`:
///
/// ```compile_fail
/// use core::secret::Secret;
/// let s = Secret::new(String::from("canary"));
/// let _copy = s.clone();
/// ```
pub struct Secret<T: Zeroize>(T);

impl<T: Zeroize> Secret<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// Explicit access; callers must not log or serialise the result.
    pub fn expose(&self) -> &T {
        &self.0
    }
}

impl<T: Zeroize> Drop for Secret<T> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_value() {
        let s = Secret::new(String::from("canary"));
        assert_eq!(s.expose(), "canary");
    }

    #[test]
    fn zeroize_clears_buffer() {
        let mut v = vec![1u8, 2, 3];
        v.zeroize();
        assert!(v.is_empty());
    }
}
