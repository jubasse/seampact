//! The case fold pairs of `packages/core/spec/vectors/generated-paths`, which every writer (PHP, JVM,
//! Python too) proves its fold on.

use seampact_paths::{OutputPathSet, RelativeOutputPath};

const CASE_FOLD: &str =
    include_str!("../../../packages/core/spec/vectors/generated-paths/case-fold.json");

#[test]
fn two_output_paths_clash_exactly_when_the_vectors_say() -> Result<(), Box<dyn std::error::Error>> {
    let vectors: serde_json::Value = serde_json::from_str(CASE_FOLD)?;
    let pairs = vectors["pairs"].as_array().ok_or("no pairs")?;

    assert_ne!(pairs.len(), 0);

    for pair in pairs {
        let first = pair["first"].as_str().ok_or("no first path")?;
        let second = pair["second"].as_str().ok_or("no second path")?;
        let collide = pair["collide"].as_bool().ok_or("no collide flag")?;
        let mut written = OutputPathSet::new();

        assert_eq!(
            written.insert(&RelativeOutputPath::try_new(first)?),
            None,
            "{first}"
        );

        let clash = written.insert(&RelativeOutputPath::try_new(second)?);

        assert_eq!(clash.is_some(), collide, "{first} and {second}");
    }

    Ok(())
}
