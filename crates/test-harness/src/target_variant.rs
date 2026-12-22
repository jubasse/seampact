//! The consumers that run a server target in another framework major or module format.

/// Each report target variant, and the server target it runs. The checklist script reads the same
/// table from the TypeScript `target-variant.ts`.
const TARGET_VARIANTS: [(&str, &str); 3] = [
    ("nestjs-cjs", "nestjs"),
    ("adonis6", "adonis"),
    ("express4", "express"),
];

/// The server target a report target names: a variant mapped to its target, else the name.
#[must_use]
pub fn base_target_of(report_target: &str) -> &str {
    TARGET_VARIANTS
        .iter()
        .find(|(variant, _)| *variant == report_target)
        .map_or(report_target, |(_, target)| target)
}
