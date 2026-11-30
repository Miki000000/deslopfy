//! A project's own knowledge, shipped as its own binary: a `Registry` lookup that fails when the
//! entry is absent, which this project treats as normal, so `let Ok(entry) = registry.lookup(key)
//! else { return };` is not a swallowed error when `registry` is declared as a `Registry`.
//!
//! Run it in a workspace with `cargo run --example exempt_rule -- lint`.

use std::process::ExitCode;

use deslopfy::syntax::ast::{self, AstNode as _};
use deslopfy::{Check, Finding, Findings, RuleInfo, SourceFile, flow};

const REGISTRY: &str = "Registry";
const LOOKUP: &str = "lookup";

struct AbsentEntryIsNormal;

/// The name of a path type, looking through one `&`/`&mut`.
fn type_name(ty: &ast::Type) -> Option<String> {
    if let ast::Type::RefType(reference) = ty {
        return type_name(&reference.ty()?);
    }
    let ast::Type::PathType(path) = ty else {
        return None;
    };
    Some(path.path()?.segment()?.name_ref()?.text().to_owned())
}

impl Check for AbsentEntryIsNormal {
    fn rules(&self) -> &'static [RuleInfo] {
        &[]
    }

    fn check(&self, _file: &SourceFile<'_>, _out: &mut Findings<'_>) {}

    fn exempts(&self, file: &SourceFile<'_>, finding: &Finding) -> bool {
        if finding.rule() != "swallowed-error" {
            return false;
        }
        let Some(binding) = finding
            .token(file)
            .and_then(|token| token.parent_ancestors().find_map(ast::LetStmt::cast))
        else {
            return false;
        };
        let Some(ast::Expr::MethodCallExpr(call)) = binding.initializer() else {
            return false;
        };
        let Some(ast::Expr::PathExpr(receiver)) = call.receiver() else {
            return false;
        };
        let Some(name) = receiver
            .path()
            .and_then(|path| path.as_single_name_ref())
            .map(|name| name.text().to_owned())
        else {
            return false;
        };
        call.name_ref()
            .is_some_and(|method| method.text() == LOOKUP)
            && flow::declared_type(&name, binding.syntax())
                .and_then(|ty| type_name(&ty))
                .is_some_and(|ty| ty == REGISTRY)
    }
}

fn main() -> ExitCode {
    deslopfy::cli::run_with(vec![Box::new(AbsentEntryIsNormal)])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::AbsentEntryIsNormal;
    use deslopfy::testing::{Explanations, check_fixtures_with_builtin};

    #[test]
    fn a_registry_lookup_is_exempt_and_nothing_else_is() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/fixtures/exempt_rule");
        let problems = check_fixtures_with_builtin(
            &dir,
            vec![Box::new(AbsentEntryIsNormal)],
            Explanations::Required,
        );
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }
}
