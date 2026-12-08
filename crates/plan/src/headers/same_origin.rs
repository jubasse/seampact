//! The comparison of two IR origins, shared by the response header readers.

use seampact_ir::Origin;

/// Whether both origins exist and name the same layer and pointer.
pub(crate) fn is_same_origin(left: Option<&Origin>, right: Option<&Origin>) -> bool {
    matches!(
        (left, right),
        (Some(left_origin), Some(right_origin))
            if left_origin.layer == right_origin.layer
                && left_origin.pointer == right_origin.pointer
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_a_layer_and_pointer_both_equal_make_two_origins_the_same() {
        let origin = |layer: &str, pointer: &str| -> Origin {
            serde_json::from_value(json!({ "layer": layer, "pointer": pointer })).unwrap()
        };

        assert!(is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("api", "/a"))
        ));
        assert!(!is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("shared", "/a"))
        ));
        assert!(!is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("api", "/b"))
        ));
        assert!(!is_same_origin(None, None));
        assert!(!is_same_origin(Some(&origin("api", "/a")), None));
    }
}
