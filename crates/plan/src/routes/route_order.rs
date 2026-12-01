//! The order the Node server targets register their contract routes in: most specific first.

use std::cmp::Ordering;

use super::path_placeholder::contains_placeholder;

/// Compares two path templates segment by segment, a static segment before a param, so
/// `/tasks/search` comes before `/tasks/{id}`; when the shared segments tie, the path with fewer
/// segments first. Paths of the same form compare equal, so a stable sort keeps the contract's
/// order.
#[must_use]
pub fn compare_route_specificity(left_path: &str, right_path: &str) -> Ordering {
    let left_segments: Vec<&str> = left_path.split('/').collect();
    let right_segments: Vec<&str> = right_path.split('/').collect();

    for (left_segment, right_segment) in left_segments.iter().zip(&right_segments) {
        let left_is_param = contains_placeholder(left_segment);
        let right_is_param = contains_placeholder(right_segment);

        if left_is_param != right_is_param {
            return if left_is_param {
                Ordering::Greater
            } else {
                Ordering::Less
            };
        }
    }

    left_segments.len().cmp(&right_segments.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(paths: &[&'static str]) -> Vec<&'static str> {
        let mut ordered = paths.to_vec();

        ordered.sort_by(|left, right| compare_route_specificity(left, right));

        ordered
    }

    #[test]
    fn orders_the_member_collection_and_action_trio_static_first_whatever_the_contract_order() {
        let expected = vec!["/things", "/things/search", "/things/{id}"];

        assert_eq!(
            sorted(&["/things/{id}", "/things", "/things/search"]),
            expected
        );
        assert_eq!(
            sorted(&["/things/search", "/things", "/things/{id}"]),
            expected
        );
        assert_eq!(
            sorted(&["/things", "/things/{id}", "/things/search"]),
            expected
        );
    }

    #[test]
    fn a_static_segment_wins_at_the_first_segment_where_the_paths_differ_in_kind() {
        assert_eq!(
            compare_route_specificity("/a/{id}/b", "/a/b/{id}"),
            Ordering::Greater
        );
        assert_eq!(
            compare_route_specificity("/a/b/{id}", "/a/{id}/b"),
            Ordering::Less
        );
    }

    #[test]
    fn paths_of_the_same_form_compare_equal_so_a_stable_sort_keeps_the_contract_order() {
        assert_eq!(
            compare_route_specificity("/a/{x}", "/b/{y}"),
            Ordering::Equal
        );
        assert_eq!(sorted(&["/b/{y}", "/a/{x}"]), ["/b/{y}", "/a/{x}"]);
    }

    #[test]
    fn the_path_with_fewer_segments_comes_first_when_the_shared_segments_tie() {
        assert_eq!(compare_route_specificity("/a", "/a/b"), Ordering::Less);
        assert_eq!(compare_route_specificity("/a/", "/a"), Ordering::Greater);
    }
}
