//! The two generator versions the oracle sets side by side: the one the frozen fixtures were
//! recorded with and the one of the Rust build.

/// The version of the TypeScript generators the frozen fixtures were recorded with; the stub
/// runtime packages of every case tree and the generated `generatorVersion` of the expected
/// files carry it. Never read from the workspace packages, which move with the next release.
pub(crate) const RECORDED_TYPESCRIPT_VERSION: &str = "1.1.0";

/// The version of the Rust build, which its outputs may name.
pub(crate) const RUST_VERSION: &str = env!("CARGO_PKG_VERSION");
