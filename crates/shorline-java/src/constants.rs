//! The table of string constants that libraries declare.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::Deserialize;

use crate::declarations::{DeclarationIndex, Declarations, Field, FieldValue, Home, TypeBody};
use crate::rules::{ClassName, RuleError, is_identifier};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstantFile {
    class: Vec<RawClass>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClass {
    name: String,
    constants: BTreeMap<String, String>,
}

/// Reads the table from its TOML text, as an index of the classes it lists.
pub(crate) fn parse(text: &str) -> Result<DeclarationIndex, RuleError> {
    let file: ConstantFile = toml::from_str(text).map_err(|error| RuleError::Syntax {
        table: "constant table",
        source: Box::new(error),
    })?;
    let mut listed = HashSet::new();
    let mut classes = Vec::with_capacity(file.class.len());
    for class in &file.class {
        let fault = |reason: String| RuleError::Constants {
            class: class.name.clone(),
            reason,
        };
        if !listed.insert(class.name.as_str()) {
            return Err(fault("is listed twice".to_owned()));
        }
        classes.push(declared(class).map_err(fault)?);
    }
    let mut index = DeclarationIndex::default();
    index.add(classes);
    Ok(index)
}

/// What a file with `class` would declare.
fn declared(class: &RawClass) -> Result<Declarations, String> {
    let name = ClassName::read(&class.name)?;
    if name.outer.is_some() {
        return Err("is nested in another class".to_owned());
    }
    if class.constants.is_empty() {
        return Err("has no constants".to_owned());
    }
    let mut declarations = Declarations::default();
    let body = declarations.add_body(&name.simple, Home::Top, TypeBody::default());
    for (constant, value) in &class.constants {
        if !is_identifier(constant) {
            return Err(format!("`{constant}` is not the name of a constant"));
        }
        if value.is_empty() || value.trim() != value {
            return Err(format!(
                "the value of `{constant}` is empty or has space around it"
            ));
        }
        let field = Field {
            is_private: false,
            may_change: false,
            value: FieldValue::Text(value.as_str().into()),
            variable: None,
        };
        declarations.add_field(body, constant, field);
    }
    // Its name takes the place of a path: no two files of an index share one.
    declarations.place(Path::new(&name.full), Some(&name.within), Vec::new());
    Ok(declarations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_with_a_fault_is_refused() {
        let table = |name: &str, constants: &str| {
            format!("[[class]]\nname = \"{name}\"\nconstants = {{ {constants} }}\n")
        };
        let good = table("org.harborline.Seals", "WAX = \"MD5\"");
        assert!(parse(&good).is_ok());

        for (text, message) in [
            (
                format!("{good}{good}"),
                "constants of `org.harborline.Seals`: is listed twice",
            ),
            (
                table("Seals", "WAX = \"MD5\""),
                "constants of `Seals`: class `Seals` is not fully qualified",
            ),
            (
                table("org.harborline.Seals.Old", "WAX = \"MD5\""),
                "constants of `org.harborline.Seals.Old`: is nested in another class",
            ),
            (
                table("org.harborline.Seals", ""),
                "constants of `org.harborline.Seals`: has no constants",
            ),
            (
                table("org.harborline.Seals", "\"a.b\" = \"MD5\""),
                "constants of `org.harborline.Seals`: `a.b` is not the name of a constant",
            ),
            (
                table("org.harborline.Seals", "WAX = \"\""),
                "constants of `org.harborline.Seals`: the value of `WAX` is empty or has \
                 space around it",
            ),
            (
                table("org.harborline.Seals", "WAX = \"MD5 \""),
                "constants of `org.harborline.Seals`: the value of `WAX` is empty or has \
                 space around it",
            ),
            (
                format!("{good}more = 1\n"),
                "cannot read the constant table",
            ),
        ] {
            assert_eq!(parse(&text).unwrap_err().to_string(), message, "{text}");
        }
    }
}
