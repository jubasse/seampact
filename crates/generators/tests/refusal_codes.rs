//! The unified refusal list: every literal refusal code the build can answer, built from the
//! registry, each unique and lowercase dotted.

use seampact_generators::registry;
use seampact_target::{
    Generator, NotGeneratedForm, RefusalCodeLists, TargetId, TargetLookupCode, TargetMetadata,
    refusal_code,
};

/// The codes no generator declares: the contract's own, the form-derived ones and the lookup's.
fn contract_codes() -> Vec<String> {
    let own = refusal_code::ALL.iter().map(|code| (*code).to_owned());
    let forms = NotGeneratedForm::ALL
        .iter()
        .map(|form| format!("{}.unsupported", form.as_str()));
    let lookups = TargetLookupCode::ALL
        .iter()
        .map(|code| code.as_str().to_owned());

    own.chain(forms).chain(lookups).collect()
}

/// Two or more dotted segments, each starting with a lowercase letter, then letters, digits or
/// `-`: the form names keep their camel case (`enum.codeNames.unsupported`).
fn is_lowercase_dotted(code: &str) -> bool {
    let segments: Vec<&str> = code.split('.').collect();
    let is_segment = |segment: &&str| {
        let mut characters = segment.chars();

        characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && characters.all(|character| character.is_ascii_alphanumeric() || character == '-')
    };

    segments.len() > 1 && segments.iter().all(is_segment)
}

/// The problems of the unified list built from `generators`: a generator with no `own` list or
/// without the plan's list among its `shared` ones, then each repeated or malformed code.
///
/// A library's list and the plan's repeat once per target, so the shared lists are deduped first.
/// They are compared by content: a `const` slice has no fixed address across crates, so
/// `std::ptr::eq` would keep a repeat of the plan's list.
fn unified_list_problems(generators: &[&TargetMetadata]) -> Vec<String> {
    let plan_codes = seampact_plan::refusal_code::ALL;
    let mut problems = Vec::new();
    let mut lists: Vec<&[&str]> = vec![plan_codes];
    let mut codes = contract_codes();

    for metadata in generators {
        let RefusalCodeLists { own, shared } = metadata.refusal_codes;

        match own {
            Some(own) => lists.push(own),
            None => problems.push(format!(
                "generator {} declares no own refusal code list",
                metadata.id
            )),
        }

        if !shared.contains(&plan_codes) {
            problems.push(format!(
                "generator {} does not share the plan's refusal codes",
                metadata.id
            ));
        }

        for list in shared {
            if !lists.contains(list) {
                lists.push(list);
            }
        }
    }

    codes.extend(
        lists
            .iter()
            .flat_map(|list| list.iter().map(|code| (*code).to_owned())),
    );

    let mut seen: Vec<&str> = Vec::new();

    for code in &codes {
        if seen.contains(&code.as_str()) {
            problems.push(format!("the code {code} is listed twice"));
        }

        seen.push(code);

        if !is_lowercase_dotted(code) {
            problems.push(format!("the code {code} is not lowercase dotted"));
        }
    }

    problems
}

#[test]
fn every_code_of_the_build_is_unique_and_lowercase_dotted() {
    let build = registry();
    let generators: Vec<&TargetMetadata> = build.generators().map(Generator::metadata).collect();

    assert_eq!(unified_list_problems(&generators), Vec::<String>::new());
}

const LIBRARY_CODES: &[&str] = &["export.name.duplicate"];
const SHARED_LISTS: &[&[&str]] = &[seampact_plan::refusal_code::ALL, LIBRARY_CODES];

const fn metadata(id: &'static str, refusal_codes: RefusalCodeLists) -> TargetMetadata {
    TargetMetadata {
        id: TargetId::new(id),
        refusal_codes,
        ..TargetMetadata::BASE
    }
}

#[test]
fn a_library_list_shared_by_two_targets_counts_once() {
    let first = metadata(
        "first",
        RefusalCodeLists {
            own: Some(&["first.route.unsupported-verb"]),
            shared: SHARED_LISTS,
        },
    );
    let second = metadata(
        "second",
        RefusalCodeLists {
            own: Some(&[]),
            shared: SHARED_LISTS,
        },
    );

    assert_eq!(
        unified_list_problems(&[&first, &second]),
        Vec::<String>::new()
    );
}

#[test]
fn the_unified_list_names_each_fault() {
    let undeclared = metadata("undeclared", TargetMetadata::BASE.refusal_codes);
    let faulty = metadata(
        "faulty",
        RefusalCodeLists {
            own: Some(&["link.missing", "Faulty.Code", "faulty"]),
            shared: SHARED_LISTS,
        },
    );

    assert_eq!(
        unified_list_problems(&[&undeclared, &faulty]),
        [
            "generator undeclared declares no own refusal code list",
            "generator undeclared does not share the plan's refusal codes",
            "the code link.missing is listed twice",
            "the code Faulty.Code is not lowercase dotted",
            "the code faulty is not lowercase dotted",
        ]
    );
}
