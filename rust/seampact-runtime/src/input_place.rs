//! Where a value of a request is, written as a pointer only when an issue needs one.

use crate::issue::{Issue, RequestPart, pointer_token};

/// The place of a value: a part of the request, or a step from the value that holds it.
#[derive(Clone, Copy)]
pub(crate) enum Place<'walk> {
    Part(RequestPart),
    Member {
        parent: &'walk Place<'walk>,
        name: &'walk str,
    },
    Item {
        parent: &'walk Place<'walk>,
        index: usize,
    },
}

impl Place<'_> {
    pub(crate) fn issue(&self, rule: &'static str) -> Issue {
        let mut tokens: Vec<String> = Vec::new();
        let mut place = self;

        let part = loop {
            match place {
                Self::Part(part) => break *part,
                Self::Member { parent, name } => {
                    tokens.push(pointer_token(name));
                    place = parent;
                }
                Self::Item { parent, index } => {
                    tokens.push(index.to_string());
                    place = parent;
                }
            }
        };
        let pointer: String = tokens.iter().rev().flat_map(|token| ["/", token]).collect();

        Issue::new(part, pointer, rule)
    }
}
