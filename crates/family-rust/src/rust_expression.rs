//! A nested value of a generated `static`, laid out as `rustfmt` leaves it under its default configuration.

use crate::rust_writer::{CALL_WIDTH, RustWriter};

/// A value made of calls, tuples and arrays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expression {
    /// A value that never breaks: a path or a literal.
    Text(String),
    /// Values between brackets.
    Group {
        /// What stands before the first value, its bracket included.
        opening: String,
        kind: GroupKind,
        items: Vec<Self>,
    },
}

/// The brackets of a group. `rustfmt` holds a group whose only value is a call to the width of a call, but not one whose
/// only value is an array or a tuple, which has its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupKind {
    Call,
    Tuple,
    Array,
}

impl GroupKind {
    const fn closing(self) -> &'static str {
        match self {
            Self::Call | Self::Tuple => ")",
            Self::Array => "]",
        }
    }
}

impl Expression {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// The call of `function`.
    pub(crate) fn call(function: &str, arguments: Vec<Self>) -> Self {
        Self::Group {
            opening: format!("{function}("),
            kind: GroupKind::Call,
            items: arguments,
        }
    }

    pub(crate) fn tuple(items: Vec<Self>) -> Self {
        Self::Group {
            opening: "(".to_owned(),
            kind: GroupKind::Tuple,
            items,
        }
    }

    pub(crate) fn borrowed_array(items: Vec<Self>) -> Self {
        Self::Group {
            opening: "&[".to_owned(),
            kind: GroupKind::Array,
            items,
        }
    }

    pub(crate) fn borrowed(self) -> Self {
        match self {
            Self::Text(text) => Self::Text(format!("&{text}")),
            Self::Group {
                opening,
                kind,
                items,
            } => Self::Group {
                opening: format!("&{opening}"),
                kind,
                items,
            },
        }
    }

    /// The value on one line; none when it has a group too wide for one.
    fn one_line(&self) -> Option<String> {
        let (opening, kind, items) = match self {
            Self::Text(text) => return Some(text.clone()),
            Self::Group {
                opening,
                kind,
                items,
            } => (opening, *kind, items),
        };
        let written: Vec<String> = items.iter().map(Self::one_line).collect::<Option<_>>()?;
        let written = written.join(", ");
        let is_as_wide_as_the_line = matches!(
            items.as_slice(),
            [Self::Text(_)
                | Self::Group {
                    kind: GroupKind::Array | GroupKind::Tuple,
                    ..
                }]
        );

        (is_as_wide_as_the_line || written.chars().count() <= CALL_WIDTH)
            .then(|| format!("{opening}{written}{}", kind.closing()))
    }

    /// The brackets that open on the first line when the value takes several, those that close them, and the values
    /// between. A lone group opens beside the group that holds it.
    fn broken(&self) -> (String, String, &[Self]) {
        match self {
            Self::Text(text) => (text.clone(), String::new(), &[]),
            Self::Group {
                opening,
                kind,
                items,
            } => {
                if let [inner @ Self::Group { .. }] = items.as_slice() {
                    let (inner_opening, inner_closing, inner_items) = inner.broken();

                    return (
                        format!("{opening}{inner_opening}"),
                        format!("{inner_closing}{}", kind.closing()),
                        inner_items,
                    );
                }

                (opening.clone(), kind.closing().to_owned(), items)
            }
        }
    }

    fn holds_a_lone_group(&self) -> bool {
        matches!(self, Self::Group { items, .. } if matches!(items.as_slice(), [Self::Group { .. }]))
    }

    /// Writes `head value;`, the value on the line below when it does not fit beside `head`.
    pub(crate) fn write_after(&self, writer: &mut RustWriter, head: &str) {
        let one_line = self.one_line();

        if let Some(value) = &one_line {
            let line = format!("{head} {value};");

            if writer.fits(&line) {
                writer.line(&line);

                return;
            }
        }

        let (opening, closing, _) = self.broken();
        // `rustfmt` counts the closing brackets of a lone group only.
        let counted_closing = if self.holds_a_lone_group() {
            closing.as_str()
        } else {
            ""
        };
        let first_line = format!("{head} {opening}{counted_closing}");
        let is_below = one_line.is_some() || !writer.fits(&first_line);

        if is_below {
            writer.line(head);
            writer.indented(|inner| self.write(inner, "", ";"));
        } else {
            self.write_broken(writer, &format!("{head} "), ";");
        }
    }

    /// Writes the value alone, as the last one of a block.
    pub(crate) fn write_last(&self, writer: &mut RustWriter) {
        self.write(writer, "", "");
    }

    fn write(&self, writer: &mut RustWriter, before: &str, after: &str) {
        if let Some(value) = self.one_line() {
            let line = format!("{before}{value}{after}");

            if writer.fits(&line) {
                writer.line(&line);

                return;
            }
        }

        self.write_broken(writer, before, after);
    }

    fn write_broken(&self, writer: &mut RustWriter, before: &str, after: &str) {
        let (opening, closing, items) = self.broken();

        if items.is_empty() {
            writer.line(&format!("{before}{opening}{closing}{after}"));

            return;
        }

        writer.line(&format!("{before}{opening}"));
        writer.indented(|inner| {
            for item in items {
                item.write(inner, "", ",");
            }
        });
        writer.line(&format!("{closing}{after}"));
    }
}
