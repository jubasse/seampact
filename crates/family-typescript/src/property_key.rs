//! A wire name as an object key.

use seampact_json::write_json_string;

/// The wire name that, as a plain key, would set the prototype of an object literal.
const PROTOTYPE_KEY: &str = "__proto__";

/// `wire_name` as an object key: bare when it is an identifier name, quoted otherwise, and
/// computed for `__proto__`.
#[must_use]
pub fn property_key(wire_name: &str) -> String {
    if wire_name == PROTOTYPE_KEY {
        return format!("[{}]", quoted(wire_name));
    }

    if is_identifier_name(wire_name) {
        wire_name.to_owned()
    } else {
        quoted(wire_name)
    }
}

/// `^[A-Za-z_$][A-Za-z0-9_$]*$`: ASCII only, as the TypeScript's pattern.
fn is_identifier_name(text: &str) -> bool {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let starts_a_name =
        |character: char| character.is_ascii_alphabetic() || matches!(character, '_' | '$');

    starts_a_name(first)
        && characters.all(|character| starts_a_name(character) || character.is_ascii_digit())
}

fn quoted(text: &str) -> String {
    let mut literal = String::new();

    write_json_string(&mut literal, text);

    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_an_identifier_name_bare() {
        for name in ["id", "_private", "$ref", "createdAt2", "A"] {
            assert_eq!(property_key(name), name);
        }
    }

    #[test]
    fn quotes_any_other_name() {
        assert_eq!(property_key(""), r#""""#);
        assert_eq!(property_key("2fa"), r#""2fa""#);
        assert_eq!(property_key("content-type"), r#""content-type""#);
        assert_eq!(property_key("café"), r#""café""#);
        assert_eq!(property_key("say \"hi\""), r#""say \"hi\"""#);
    }

    #[test]
    fn computes_the_prototype_key() {
        assert_eq!(property_key("__proto__"), r#"["__proto__"]"#);
    }
}
