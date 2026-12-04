//! Secret wrapper: no `Debug`, no `Serialize`, zeroised on drop.
use zeroize::Zeroize;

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
