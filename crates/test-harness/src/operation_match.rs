//! The operation of a contract that answers a request.

use seampact_ir::{HttpMethod, Operation};

/// A request as a suite sent it: its method and its path, query included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentRequest<'request> {
    /// The method, in any case.
    pub method: &'request str,
    /// The path, with its query.
    pub path: &'request str,
}

/// The first operation with the method of the request (HEAD runs GET) whose path template fits.
pub(crate) fn operation_answering<'ir>(
    operations: &[&'ir Operation],
    request: SentRequest<'_>,
) -> Option<&'ir Operation> {
    let method = request.method.to_lowercase();
    let answered_method = if method == "head" {
        HttpMethod::Get.as_str()
    } else {
        method.as_str()
    };
    let path = request
        .path
        .split_once('?')
        .map_or(request.path, |(path, _query)| path);

    operations.iter().copied().find(|operation| {
        operation.method.as_str().to_lowercase() == answered_method
            && path_fits(&operation.path, path)
    })
}

/// Segment by segment; a `{parameter}` segment takes any segment but an empty one.
fn path_fits(template: &str, path: &str) -> bool {
    template.split('/').count() == path.split('/').count()
        && template
            .split('/')
            .zip(path.split('/'))
            .all(|(expected, segment)| {
                if is_path_parameter(expected) {
                    !segment.is_empty()
                } else {
                    expected == segment
                }
            })
}

fn is_path_parameter(segment: &str) -> bool {
    segment
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .is_some_and(|name| !name.is_empty() && !name.contains(['{', '}']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_fits_its_template_segment_by_segment() {
        let cases = [
            ("/tasks/t1", true),
            ("/tasks/", false),
            ("/tasks", false),
            ("/tasks/t1/x", false),
            ("/Tasks/t1", false),
        ];

        for (path, expected) in cases {
            assert_eq!(path_fits("/tasks/{taskId}", path), expected, "path {path}");
        }
    }
}
