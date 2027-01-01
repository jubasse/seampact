//! The headers of an operation's cache, on a success: `Cache-Control` for the caller's kind, and `Vary`.

use seampact_code_model::access_identity;
use seampact_ir::{Cache, CallerKind, Operation};

use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_writer::GoWriter;

const NO_STORE_DIRECTIVE: &str = "no-store";

/// Writes the statements that add the headers of the operation's cache to `reply`; nothing for a cache without any. A
/// 304 is made of this reply, so it has them too.
pub(super) fn write_cache_headers(
    operation: &Operation,
    input: &str,
    imports: &mut GoImports,
    body: &mut GoWriter,
) {
    let Some(cache) = &operation.cache else {
        return;
    };
    let control = CacheControl::of(operation, cache);

    if control == CacheControl::Same(None) && cache.vary.is_empty() {
        return;
    }

    imports.standard("net/http");
    body.block("if reply.Header == nil", |bare| {
        bare.line("reply.Header = http.Header{}");
    });
    body.blank_line();

    match control {
        CacheControl::Same(None) => {}
        CacheControl::Same(Some(directive)) => {
            write_cache_control(directive, body);
            body.blank_line();
        }
        CacheControl::ByCaller { guest, identified } => {
            write_for_caller(&format!("{input}.Principal == nil"), guest, body);
            write_for_caller(&format!("{input}.Principal != nil"), identified, body);
        }
    }

    if !cache.vary.is_empty() {
        write_added_header("Vary", &cache.vary.join(", "), body);
        body.blank_line();
    }
}

/// The value of `Cache-Control`, none for a caller the cache has no directive for.
#[derive(Debug, PartialEq)]
enum CacheControl<'operation> {
    Same(Option<&'operation str>),
    ByCaller {
        guest: Option<&'operation str>,
        identified: Option<&'operation str>,
    },
}

impl<'operation> CacheControl<'operation> {
    fn of(operation: &Operation, cache: &'operation Cache) -> Self {
        if cache.no_store {
            return Self::Same(Some(NO_STORE_DIRECTIVE));
        }

        let directive_of = |kind: &CallerKind| {
            cache
                .per_caller_kind
                .iter()
                .find(|entry| entry.caller == *kind)
                .map(|entry| entry.cache_control.as_str())
        };
        let guest = directive_of(&CallerKind::Anonymous);
        let identified = directive_of(&CallerKind::Identified);

        match access_identity(operation) {
            None => Self::Same(guest),
            Some(access) if access.optional && guest != identified => {
                Self::ByCaller { guest, identified }
            }
            Some(_) => Self::Same(identified),
        }
    }
}

fn write_for_caller(condition: &str, directive: Option<&str>, body: &mut GoWriter) {
    let Some(directive) = directive else {
        return;
    };

    body.block(&format!("if {condition}"), |caller| {
        write_cache_control(directive, caller);
    });
    body.blank_line();
}

fn write_cache_control(directive: &str, body: &mut GoWriter) {
    write_added_header("Cache-Control", directive, body);
}

/// Adds rather than sets: a header the handler answers under the same name stays.
fn write_added_header(name: &str, value: &str, body: &mut GoWriter) {
    body.line(&format!(
        "reply.Header.Add({}, {})",
        string_literal(name),
        string_literal(value)
    ));
}
