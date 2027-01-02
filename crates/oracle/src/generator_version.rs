//! The two generator versions the oracle knows: the one the stub runtime packages of the case
//! trees were recorded with and the one of the Rust build.

/// The version of the TypeScript generators the frozen fixtures were recorded with, which the stub
/// runtime packages of every case tree carry. Never read from the workspace packages, which move
/// with the next release.
///
/// An expected file that names a first-party pack (`@seampact/pack-*`) at this version, in the
/// IR's `packs` or in a source map's path of a vendored file, expects [`RUST_VERSION`] instead,
/// since those packs are the ones of the workspace, unless the fixture carries its own copy. Any
/// other version of a pack, and any other pack, is expected as written.
pub(crate) const RECORDED_TYPESCRIPT_VERSION: &str = "1.1.0";

/// The version of the Rust build, which its outputs may name.
pub(crate) const RUST_VERSION: &str = env!("CARGO_PKG_VERSION");
