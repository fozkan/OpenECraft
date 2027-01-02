//! The schemes BMEcat catalogs are imported with (roadmap F13.14), a library kind. What a scheme does is in
//! `openecraft_parts::parts_import`.

use super::Project;
use openecraft_i18n::{tr, tr_fmt};
pub use openecraft_parts::parts_import::{FeatureRule, GroupRule, PartsImportScheme, SchemeProblem};

/// The library kind.
pub const KIND: &str = "parts_import_scheme";

/// The schemes of the project's standards and its own, each name once.
pub fn schemes(prj: &Project) -> Vec<&PartsImportScheme> {
    let mut all = prj.resolved_items(KIND, |s| s.parts_import_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn problem_text(problem: SchemeProblem) -> String {
    match problem {
        SchemeProblem::NoName => tr("The scheme needs a name").to_string(),
        SchemeProblem::Feature(n) => tr_fmt!("Rule {} of the features needs a feature and a property", n),
        SchemeProblem::Group(n) => tr_fmt!("Rule {} of the product groups needs a class and a product group", n),
        SchemeProblem::Property(name) => tr_fmt!("A feature cannot go to the property {}", name),
        SchemeProblem::Placeholder(name) => tr_fmt!("The pattern has an unknown placeholder {}", name),
        SchemeProblem::TooLarge => tr("The scheme has too many rules or a text that is too long").to_string(),
    }
}

/// Adds the scheme to the project's own or replaces the one of its name.
pub fn set(prj: &mut Project, scheme: PartsImportScheme) -> Result<(), String> {
    if let Some(problem) = scheme.problem() {
        return Err(problem_text(problem));
    }
    prj.refuse_shadowed(KIND, &scheme.name)?;
    match prj.parts_import_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.parts_import_schemes.push(scheme),
    }
    Ok(())
}

/// Removes the project's own scheme `name`.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.parts_import_schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no parts import scheme {}", name))?;
    prj.parts_import_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}
