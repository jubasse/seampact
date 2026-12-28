//! The text of a call whose last argument reads a value, laid out as `rustfmt` leaves it.

use crate::rust_writer::{CALL_WIDTH, INDENT, LINE_WIDTH};

const CLOSURE_HEAD: &str = "|value, issues|";
const BOX_CALL: &str = ".map(Box::new)";
/// What `rustfmt` adds after the opening brace of a closure to see whether it can stay beside its arguments.
const EMPTY_BLOCK_END: &str = "})";
/// The widest chain of calls `rustfmt` keeps on one line (`chain_width`).
const CHAIN_WIDTH: usize = 60;

/// The last argument of a call to the runtime: what checks and converts one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reader {
    /// A function, by its path.
    Function(String),
    /// A closure that boxes what a function, given by its path, returns.
    Boxed(String),
    /// A closure of one expression that takes one line.
    Expression(String),
    /// A closure of several statements, a blank line among them written as an empty text.
    Statements(Vec<String>),
    /// A closure that hands its value to another call, whose last argument is a reader too.
    Call(ReaderCall),
}

/// A call whose last argument is a reader: `opening`, `arguments`, the reader, then `)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReaderCall {
    /// The start of the call, up to its parenthesis.
    pub(crate) opening: String,
    /// The arguments before the reader.
    pub(crate) arguments: Vec<String>,
    /// The last argument.
    pub(crate) reader: Box<Reader>,
}

impl ReaderCall {
    /// The lines of `binding call;` at `indent` columns, `binding` ending with its equals sign.
    pub(crate) fn bound_to(&self, binding: &str, indent: usize) -> Vec<String> {
        if !fits_at(&format!("{binding} {};", self.opening), indent)
            && let Some(chained) = self.chained(binding, indent)
        {
            return chained;
        }

        let beside = self.lines(&format!("{binding} "), ";", indent);

        if beside.len() == 1 && fits(&beside, indent) {
            return beside;
        }

        let below = self.lines("", ";", indent + INDENT.len());
        let is_preferred = below.len() == 1
            || beside.len() > below.len() + 1
            || (opens_arguments(&beside) && !opens_arguments(&below));

        if fits(&beside, indent) && !(fits(&below, indent + INDENT.len()) && is_preferred) {
            return beside;
        }

        let mut lines = vec![binding.to_owned()];

        lines.extend(indented(below));

        lines
    }

    /// The call broken after its receiver, as `rustfmt` does when its opening does not fit beside `binding`; none for
    /// a call without a receiver, or a receiver that does not fit either.
    fn chained(&self, binding: &str, indent: usize) -> Option<Vec<String>> {
        let (receiver, method) = self.opening.split_once('.')?;
        let first = format!("{binding} {receiver}");

        if !fits_at(&format!("{first};"), indent) {
            return None;
        }

        let call = Self {
            opening: format!(".{method}"),
            ..self.clone()
        };
        let mut lines = vec![first];

        lines.extend(indented(call.lines("", ";", indent + INDENT.len())));

        Some(lines)
    }

    /// The lines of the call at `indent` columns, between `prefix` and `suffix`.
    pub(crate) fn lines(&self, prefix: &str, suffix: &str, indent: usize) -> Vec<String> {
        let opening = format!("{prefix}{}", self.opening);

        if let Some(reader) = self.reader.on_one_line() {
            let mut arguments = self.arguments.clone();

            arguments.push(reader);

            let arguments = arguments.join(", ");
            let line = format!("{opening}{arguments}){suffix}");

            if arguments.chars().count() <= CALL_WIDTH && fits_at(&line, indent) {
                return vec![line];
            }
        }

        if let Some(body) = self.reader.block(indent + INDENT.len()) {
            let mut arguments = self.arguments.clone();

            arguments.push(format!("{CLOSURE_HEAD} {{"));

            let arguments = arguments.join(", ");
            let head = format!("{opening}{arguments}");
            let has_room = fits_at(&format!("{head}{EMPTY_BLOCK_END}{suffix}"), indent);

            if arguments.chars().count() < CALL_WIDTH && has_room {
                let mut lines = vec![head];

                lines.extend(indented(body));
                lines.push(format!("}}){suffix}"));

                return lines;
            }
        }

        let mut lines = vec![opening];
        let arguments = self
            .arguments
            .iter()
            .map(|argument| format!("{argument},"))
            .collect();

        lines.extend(indented(arguments));
        lines.extend(indented(self.reader.on_its_own(indent + INDENT.len())));
        lines.push(format!("){suffix}"));

        lines
    }
}

impl Reader {
    fn on_one_line(&self) -> Option<String> {
        match self {
            Self::Function(path) => Some(path.clone()),
            Self::Expression(expression) => Some(format!("{CLOSURE_HEAD} {expression}")),
            Self::Boxed(path) => {
                let chain = format!("{path}(value, issues){BOX_CALL}");

                (chain.chars().count() <= CHAIN_WIDTH).then(|| format!("{CLOSURE_HEAD} {chain}"))
            }
            Self::Statements(_) => None,
            Self::Call(call) => {
                let reader = call.reader.on_one_line()?;
                let mut arguments = call.arguments.clone();

                arguments.push(reader);

                Some(format!(
                    "{CLOSURE_HEAD} {}{})",
                    call.opening,
                    arguments.join(", ")
                ))
            }
        }
    }

    /// The body of the closure between its braces, at `indent` columns; none for a function.
    fn block(&self, indent: usize) -> Option<Vec<String>> {
        match self {
            Self::Function(_) => None,
            Self::Boxed(path) => {
                let call = format!("{path}(value, issues)");
                let chain = format!("{call}{BOX_CALL}");

                if chain.chars().count() <= CHAIN_WIDTH && fits_at(&chain, indent) {
                    return Some(vec![chain]);
                }

                Some(vec![call, format!("{INDENT}{BOX_CALL}")])
            }
            Self::Expression(expression) => Some(vec![expression.clone()]),
            Self::Statements(statements) => Some(statements.clone()),
            Self::Call(call) => Some(call.lines("", "", indent)),
        }
    }

    /// The reader on its own lines at `indent` columns, among arguments that take a line each.
    fn on_its_own(&self, indent: usize) -> Vec<String> {
        if let Some(line) = self.on_one_line().map(|reader| format!("{reader},"))
            && fits_at(&line, indent)
        {
            return vec![line];
        }

        let Some(body) = self.block(indent + INDENT.len()) else {
            return self
                .on_one_line()
                .map(|reader| format!("{reader},"))
                .into_iter()
                .collect();
        };
        let mut lines = vec![format!("{CLOSURE_HEAD} {{")];

        lines.extend(indented(body));
        lines.push("},".to_owned());

        lines
    }
}

fn indented(lines: Vec<String>) -> impl Iterator<Item = String> {
    lines.into_iter().map(|line| {
        if line.is_empty() {
            line
        } else {
            format!("{INDENT}{line}")
        }
    })
}

/// Whether the first line ends where the arguments of a call start.
fn opens_arguments(lines: &[String]) -> bool {
    lines.first().is_some_and(|line| line.ends_with('('))
}

fn fits_at(line: &str, indent: usize) -> bool {
    indent + line.chars().count() <= LINE_WIDTH
}

fn fits(lines: &[String], indent: usize) -> bool {
    lines.iter().all(|line| fits_at(line, indent))
}
