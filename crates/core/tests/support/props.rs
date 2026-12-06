//! `props!` runs property tests without the `proptest!` macro. In the `core`, `store` and `exec`
//! crates the name `core` is the workspace crate, so `::core::concat!` inside `proptest!` does
//! not resolve. This macro drives `TestRunner` directly. Shared by the three crates through
//! `#[path]`. Failures are not persisted to disk: a failing case is reported with its shrunk input and\n//! must be added as a fixed `regression_*` test.
#![allow(unused_macros, dead_code)]
macro_rules! props {
    ($($rest:tt)*) => { props_n! { 256; $($rest)* } };
}
/// Same as `props!` with an explicit case count (file-system properties use fewer cases).
macro_rules! props_n {
    ($cases:expr; $($(#[$meta:meta])* fn $name:ident($($arg:ident in $strat:expr),+ $(,)?) $body:block)*) => {$(
        $(#[$meta])*
        #[test]
        fn $name() {
            let config = proptest::test_runner::Config {
                cases: $cases,
                failure_persistence: None,
                ..proptest::test_runner::Config::default()
            };
            let mut runner = proptest::test_runner::TestRunner::new(config);
            let strategy = ($($strat,)+);
            let result = runner.run(&strategy, |($($arg,)+)| {
                $body
                Ok(())
            });
            if let Err(e) = result {
                panic!("{e}");
            }
        }
    )*};
}
/// `prop_assert!` replacement (the original expands to `::core::...`).
macro_rules! check {
    ($cond:expr) => {
        if !$cond {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "check failed: {} ({}:{})",
                stringify!($cond),
                file!(),
                line!()
            )));
        }
    };
}
macro_rules! check_eq {
    ($left:expr, $right:expr) => {{
        let (l, r) = (&$left, &$right);
        if l != r {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "check_eq failed: {:?} != {:?} ({}:{})",
                l,
                r,
                file!(),
                line!()
            )));
        }
    }};
}
macro_rules! assume {
    ($cond:expr) => {
        if !$cond {
            return Err(proptest::test_runner::TestCaseError::reject(stringify!(
                $cond
            )));
        }
    };
}
