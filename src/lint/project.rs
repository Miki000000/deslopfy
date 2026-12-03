//! Facts gathered from every file before linting, since per-file rules cannot otherwise see
//! `src/state.rs` from `src/ui/*` or a callee's body from its caller.

use std::collections::{BTreeMap, BTreeSet};

use ra_ap_syntax::ast::{
    self, AstNode as _, HasGenericArgs as _, HasName as _, HasVisibility as _,
};
use ra_ap_syntax::{Parse, SyntaxKind, SyntaxNode, TextRange};

use super::blocking::{self, Site};
use super::paths::{Uses, segments};
use super::types;

/// A file the project model is built from.
#[derive(Debug, Clone, Copy)]
pub struct SourceRef<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub location: &'a Location,
    /// The package's declared minimum Rust version, if any.
    pub rust_version: Option<&'a str>,
    /// Whether the package may go to a registry, so its `pub` items are read outside the
    /// workspace.
    pub published: bool,
}

/// Which crate a file belongs to and its module path in it. `src/` is one crate (library and
/// binaries together); all files of `tests/` are one crate, since they share helpers through
/// `mod common;`; each file of `benches/`, `examples/` and `build.rs` is its own.
/// shortcut: `#[path]` and `mod` declarations are not followed, a file is placed by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub krate: String,
    pub module: Vec<String>,
}

impl Location {
    /// `rel` is the file's path inside the package, with `/` separators.
    pub fn in_package(package: &str, rel: &str) -> Self {
        if let Some(inside) = rel.strip_prefix("src/") {
            return Self {
                krate: package.to_owned(),
                module: module_of(inside),
            };
        }
        if let Some(inside) = rel.strip_prefix("tests/") {
            let module = if inside.contains('/') {
                module_of(inside)
            } else {
                vec!["crate".to_owned()]
            };
            return Self {
                krate: format!("{package}:tests"),
                module,
            };
        }
        Self {
            krate: format!("{package}:{rel}"),
            module: vec!["crate".to_owned()],
        }
    }
}

#[derive(Debug, Default)]
pub struct Project {
    crates: BTreeMap<String, CrateFacts>,
    workspace: WorkspaceFacts,
    /// `src/a/tests` for a `#[cfg(test)] mod tests;` in `src/a.rs`: the file `<it>.rs` and
    /// everything under `<it>/` is test code although no attribute in it says so.
    test_modules: BTreeSet<String>,
    /// Same for a `mod x;` under another `cfg` (`#[cfg(unix)] mod unix;`): code only some builds
    /// compile.
    cfg_modules: BTreeSet<String>,
    /// Each file's parse by path, so the tree of a file is built once for the project, the
    /// rules and the syntax-error warning.
    parses: BTreeMap<String, Parse<ast::SourceFile>>,
}

/// Facts across every crate of the workspace: a member's `pub` field may be read only by
/// another member.
#[derive(Debug, Default)]
pub struct WorkspaceFacts {
    /// Field names read in any crate, test code included.
    pub(crate) field_reads: BTreeSet<String>,
}

const _: () = {
    const fn shared_across_threads<T: Send + Sync>() {}
    shared_across_threads::<Parse<ast::SourceFile>>();
};

/// A crate function as calls name it: a module path, or `Type::name` for anything defined in
/// an `impl` or `trait`, however many files or modules that `impl` is split over.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FnKey {
    Path(String),
    Assoc { ty: String, name: String },
}

impl FnKey {
    fn shown(&self) -> String {
        match self {
            Self::Path(path) => path.trim_start_matches("crate::").to_owned(),
            Self::Assoc { ty, name } => format!("{ty}::{name}"),
        }
    }
}

/// Name of the type whose `impl` (or the `trait`) the node sits in.
pub fn enclosing_type(at: &SyntaxNode) -> Option<String> {
    let owner = at
        .ancestors()
        .find(|node| matches!(node.kind(), SyntaxKind::IMPL | SyntaxKind::TRAIT))?;
    if let Some(item) = ast::Impl::cast(owner.clone()) {
        let ast::Type::PathType(ty) = item.self_ty()? else {
            return None;
        };
        return Some(ty.path()?.segment()?.name_ref()?.text().to_owned());
    }
    Some(ast::Trait::cast(owner)?.name()?.text().to_owned())
}

/// `segs` as absolute `crate::…` segments, given the module the path is written in.
fn absolute(segs: &[String], module: &[String]) -> Vec<String> {
    let rest = |skip: usize| segs.get(skip..).unwrap_or_default();
    match segs.first().map(String::as_str) {
        Some("crate") => segs.to_vec(),
        Some("self") => [module, rest(1)].concat(),
        Some("super") => {
            let ups = segs.iter().take_while(|seg| *seg == "super").count();
            let keep = module.len().saturating_sub(ups).max(1);
            [module.get(..keep).unwrap_or_default(), rest(ups)].concat()
        }
        _ => [module, segs].concat(),
    }
}

#[derive(Debug, Clone)]
struct BlockSite {
    file: String,
    line: usize,
    what: String,
}

#[derive(Debug, Default)]
struct FnInfo {
    direct: Option<BlockSite>,
    calls: BTreeSet<FnKey>,
}

#[derive(Debug)]
enum Blocking {
    Direct(BlockSite),
    Via(FnKey),
}

/// A non-test function seen as a possible way for a test to fail: whether its own body can, and
/// the functions it calls as `(qualifying type, name)`.
#[derive(Debug)]
pub struct HelperFn {
    owner: Option<String>,
    name: String,
    fails: bool,
    calls: Vec<(Option<String>, String)>,
}

/// What is known about the whole crate a file belongs to, gathered before any file is linted so
/// that a rule looking at one file can still ask about another.
#[derive(Debug, Default)]
pub struct CrateFacts {
    /// `(arity, index)` of every `bool` parameter, keyed by method name.
    pub(crate) bool_methods: BTreeMap<String, BTreeSet<(usize, usize)>>,
    /// Same, keyed by the last path segment of free and associated functions.
    pub(crate) bool_functions: BTreeMap<String, BTreeSet<(usize, usize)>>,
    /// The names given to each `bool` parameter, keyed by `(function, arity, index)`.
    pub(crate) bool_param_names: BTreeMap<(String, usize, usize), BTreeSet<String>>,
    /// `(name, arity)` of every method / free or associated function of the crate, true when
    /// some definition of that name and arity declares a `Result` in its return type.
    pub(crate) method_returns: BTreeMap<(String, usize), bool>,
    pub(crate) function_returns: BTreeMap<(String, usize), bool>,
    /// Same keys, true only when every definition declares a `Result`.
    every_method_returns: BTreeMap<(String, usize), bool>,
    every_function_returns: BTreeMap<(String, usize), bool>,
    /// `(name, arity, is_method)`, true only when every definition returns `Result<_, E>` with
    /// `E` equal to `Self` or to the written type of one of its parameters: the `Err` hands a
    /// value back instead of reporting a failure.
    hands_back: BTreeMap<(String, usize, bool), bool>,
    /// How many functions of each name read the clock (`Instant::now()`, other than to compare
    /// with it), so a deadline taken from one is computed afresh on every call.
    pub(crate) clock_fns: BTreeMap<String, usize>,
    /// How many functions of the crate share each name, so a name that is not unique is never
    /// trusted to mean one function.
    pub(crate) fn_names: BTreeMap<String, usize>,
    /// Functions named as a value (passed, stored, returned) rather than called.
    pub(crate) value_names: BTreeSet<String>,
    /// Each string literal written in a test function, with the tests that write it, so a
    /// temp-dir name used by one test only can be told from one shared by several.
    pub(crate) test_literals: BTreeMap<String, BTreeSet<String>>,
    /// Every name written in production code of the crate, and every name written in test code,
    /// so an item can be told dead (named nowhere) from used only by tests.
    pub(crate) prod_refs: BTreeSet<String>,
    pub(crate) test_refs: BTreeSet<String>,
    /// Per name production code mentions, the gate of each mention: `""` when every build
    /// compiles it, else the `cfg` that does (`#[cfg(unix)]`, a file declared by
    /// `#[cfg(windows)] mod win;`), so a name used only under other gates than an item's own is
    /// used in some of its builds alone. A name written after its type is also kept as
    /// `Type::name` (see [`qualified_mention`]), so a method is not taken for another type's.
    pub(crate) mention_gates: BTreeMap<String, BTreeSet<String>>,
    /// Every function body of the crate by its normalized form, for `duplicate-fn-body`.
    pub(crate) dup_sites: BTreeMap<String, Vec<super::dupes::Site>>,
    /// Every const of a module outside test code by `name: type = value`, for
    /// `duplicate-const`.
    pub(crate) const_sites: BTreeMap<String, Vec<super::dupes::Site>>,
    /// Field names read somewhere: `x.name` not being assigned, or named in a pattern. A field
    /// only written in a struct literal or by `=` is never read.
    pub(crate) field_reads: BTreeSet<String>,
    /// Names written as a value or call or in a struct-literal path (`Msg::Quit`,
    /// `Msg::Move(..)`, `Msg::Resize { .. }`), as opposed to in a pattern: what builds an enum
    /// variant, so a variant only matched on is never constructed. A qualified path is kept as
    /// `Enum::Variant` (`Self` resolved to the `impl` type), a bare one as `Variant`.
    pub(crate) constructed: BTreeSet<String>,
    /// Modules declared `pub mod name`, and whether the crate has a `src/lib.rs`, to tell an item
    /// reachable from outside from one only the crate itself can see.
    pub(crate) pub_modules: BTreeSet<String>,
    pub(crate) has_lib: bool,
    /// Whether the package may go to a registry, so code outside the workspace reads its API.
    pub(crate) published: bool,
    /// Top-level modules declared in `src/lib.rs` and in `src/main.rs`: one declared in both is
    /// compiled twice, once per crate, and each compilation judges what is dead on its own.
    pub(crate) lib_modules: BTreeSet<String>,
    pub(crate) bin_modules: BTreeSet<String>,
    /// Macros called without a path that std does not provide, and macros the crate defines:
    /// a name in the first and not the second comes from a `#[macro_use] extern crate`.
    pub(crate) bare_macros: BTreeSet<String>,
    pub(crate) local_macros: BTreeSet<String>,
    /// Names of macros that have an arm whose body can fail a test.
    failing_macros: BTreeSet<String>,
    /// Names of non-test functions whose body can itself fail a test (`unwrap`, `expect`, an
    /// assertion, a panic), so a test that calls one is not empty.
    pub(crate) helper_fns: Vec<HelperFn>,
    /// `(owner, name)` of the helpers that can fail a test, directly or through another helper.
    pub(crate) failing_helpers: BTreeSet<(Option<String>, String)>,
    /// Per helper name: how many helpers have it and how many of them can fail a test, so an
    /// unqualified call is trusted when every function it may reach can fail.
    pub(crate) helper_names: BTreeMap<String, (usize, usize)>,
    /// `(owner, name)` of every function defined in test code: a test file, a `#[cfg(test)]`
    /// item, or a module or file named like test support.
    pub(crate) test_defined: BTreeSet<(Option<String>, String)>,
    /// Names of functions whose first parameter has the same type as the `Ok` of their result,
    /// so falling back to the argument leaves it unchanged (`fn normalize(s: String) -> Result<String, _>`).
    pub(crate) identity_fns: BTreeSet<String>,
    /// Names of functions and methods declared `-> !`, which never hand control back.
    pub(crate) diverging_fns: BTreeSet<String>,
    pub(crate) modules: BTreeSet<String>,
    pub(crate) types: BTreeSet<String>,
    /// `(struct, field)` to the crate type the field holds, looking through `&`/`Arc`/`Rc`/`Box`.
    pub(crate) field_types: BTreeMap<(String, String), String>,
    /// `(type, name)` of every associated function without `self` that returns `Self`, mapped to
    /// whether the return is wrapped in `Result`/`Option` (so callers must unwrap it).
    pub(crate) constructors: BTreeMap<(String, String), bool>,
    functions: BTreeMap<FnKey, FnInfo>,
    blocking: BTreeMap<FnKey, Blocking>,
    /// Per blocking leaf (`what at file:line`): every async call site that reaches it, as
    /// `(file, offset)` to the enclosing function, so one finding can stand for all of them.
    reach: BTreeMap<String, BTreeMap<(String, usize), String>>,
}

impl CrateFacts {
    /// Whether a `macro_rules!` of the crate called `name` has an arm that writes an assertion,
    /// `unwrap`, `expect` or panic, so a test that calls the macro can fail through it.
    #[must_use]
    pub fn macro_can_fail(&self, name: &str) -> bool {
        self.failing_macros.contains(name)
    }

    /// Whether the crate defines a type (struct, enum, union or trait) called `name`.
    #[must_use]
    pub fn defines_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }

    /// Whether the crate has a module called `name`, from a file or an inline `mod`.
    #[must_use]
    pub fn defines_module(&self, name: &str) -> bool {
        self.modules.contains(name)
    }

    /// Whether a path names this crate's own item; `None` when it cannot be told.
    #[must_use]
    pub fn owns(&self, path: &ast::Path, uses: &Uses, anchor: Option<&SyntaxNode>) -> Option<bool> {
        let written = segments(path)?;
        let resolved = uses.resolve_at(path, anchor)?;
        let first = resolved.first()?.as_str();
        let unimported = written.len() == 1 && resolved == written;
        Some(
            unimported
                || matches!(first, "crate" | "self" | "super" | "Self")
                || self.modules.contains(first)
                || self.types.contains(first),
        )
    }

    /// `a → b → .is_dir() at src/x.rs:7`, or `None` when the callee never blocks.
    pub(crate) fn blocking_chain(&self, key: &FnKey) -> Option<String> {
        let mut hops = Vec::new();
        let mut current = key;
        loop {
            hops.push(format!("`{}`", current.shown()));
            match self.blocking.get(current)? {
                Blocking::Direct(site) => {
                    let path = hops.join(" → ");
                    return Some(format!(
                        "{path} → `{}` at {}:{}",
                        site.what, site.file, site.line
                    ));
                }
                Blocking::Via(next) => current = next,
            }
        }
    }

    /// The chain of the first of `keys` that blocks, with its leaf (the last hop).
    pub(crate) fn blocking_chain_of(&self, keys: &[FnKey]) -> Option<(String, String)> {
        let chain = keys.iter().find_map(|key| self.blocking_chain(key))?;
        let leaf = chain.rsplit(" → ").next().unwrap_or_default().to_owned();
        Some((chain, leaf))
    }

    /// Every async call site that reaches `leaf`, in crate order.
    pub(crate) fn blocking_reach(&self, leaf: &str) -> Option<&BTreeMap<(String, usize), String>> {
        self.reach.get(leaf)
    }

    /// Whether a free or associated function of the crate named `name` with `arity` parameters
    /// returns a `Result`: `Some(true)` when some definition of that name and arity declares
    /// one, `Some(false)` when none does, `None` when the crate has no such function. A name is
    /// all there is without types, so a same-named function of another crate can still differ.
    #[must_use]
    pub fn function_returns_result(&self, name: &str, arity: usize) -> Option<bool> {
        self.function_returns
            .get(&(name.to_owned(), arity))
            .copied()
    }

    /// [`CrateFacts::function_returns_result`] for methods (`self` not counted in `arity`).
    #[must_use]
    pub fn method_returns_result(&self, name: &str, arity: usize) -> Option<bool> {
        self.method_returns.get(&(name.to_owned(), arity)).copied()
    }

    /// Like [`CrateFacts::function_returns_result`], but `Some(true)` only when every
    /// definition of that name and arity declares a `Result`, so a call cannot mean one that
    /// does not.
    #[must_use]
    pub fn every_function_returns_result(&self, name: &str, arity: usize) -> Option<bool> {
        self.every_function_returns
            .get(&(name.to_owned(), arity))
            .copied()
    }

    /// [`CrateFacts::every_function_returns_result`] for methods (`self` not counted in `arity`).
    #[must_use]
    pub fn every_method_returns_result(&self, name: &str, arity: usize) -> Option<bool> {
        self.every_method_returns
            .get(&(name.to_owned(), arity))
            .copied()
    }

    /// Whether every crate method called `name` with `arity` parameters returns its own `Self`
    /// or one of its parameters in the `Err` of a `Result`.
    #[must_use]
    pub fn method_hands_back_error(&self, name: &str, arity: usize) -> bool {
        self.hands_back_for((name, arity, true))
    }

    /// [`CrateFacts::method_hands_back_error`] for free and associated functions.
    #[must_use]
    pub fn function_hands_back_error(&self, name: &str, arity: usize) -> bool {
        self.hands_back_for((name, arity, false))
    }

    fn hands_back_for(&self, (name, arity, is_method): (&str, usize, bool)) -> bool {
        self.hands_back
            .get(&(name.to_owned(), arity, is_method))
            .copied()
            .unwrap_or_default()
    }

    /// How many functions and methods of the crate are called `name`: a call by a name that
    /// several share cannot be trusted to mean one of them.
    #[must_use]
    pub fn functions_named(&self, name: &str) -> usize {
        self.fn_names.get(name).copied().unwrap_or_default()
    }

    /// Whether a function of the crate called `name` is declared `-> !`, so a call to it ends
    /// the program or the thread.
    #[must_use]
    pub fn diverges(&self, name: &str) -> bool {
        self.diverging_fns.contains(name)
    }

    /// Whether every crate function called `name` reads the clock, so a value it returns is
    /// new on each call; one that does not may hand back a stored deadline.
    #[must_use]
    pub fn reads_clock(&self, name: &str) -> bool {
        self.clock_fns
            .get(name)
            .is_some_and(|count| self.fn_names.get(name) == Some(count))
    }

    /// Whether calling `name`, qualified by a type or not, can fail a test. An unqualified or
    /// method call is trusted only when every helper of the crate with that name can fail:
    /// `check` and `test_case` recur across a large crate, and any of them may be the one called.
    #[must_use]
    pub fn calls_failing_helper(&self, qualifier: Option<&str>, name: &str) -> bool {
        let every_one_fails = || {
            self.helper_names
                .get(name)
                .is_some_and(|(helpers, failing)| helpers == failing)
        };
        qualifier
            .filter(|owner| self.types.contains(*owner))
            .map_or_else(every_one_fails, |owner| {
                self.failing_helpers
                    .contains(&(Some(owner.to_owned()), name.to_owned()))
            })
    }

    /// Whether a call may reach a function defined in test code (shortcut: an unqualified or
    /// module-qualified name matches a free function of that name, production ones included).
    pub fn calls_test_code(&self, qualifier: Option<&str>, name: &str) -> bool {
        let owner = qualifier
            .filter(|owner| self.types.contains(*owner))
            .map(str::to_owned);
        self.test_defined.contains(&(owner, name.to_owned()))
    }

    /// Fixed point over the helper calls: a helper fails a test if its body can or if it calls
    /// one that can.
    fn close_over_helpers(&mut self) {
        let mut fails: Vec<bool> = self.helper_fns.iter().map(|helper| helper.fails).collect();
        loop {
            self.failing_helpers = self
                .helper_fns
                .iter()
                .zip(&fails)
                .filter(|(_, failing)| **failing)
                .map(|(helper, _)| (helper.owner.clone(), helper.name.clone()))
                .collect();
            self.helper_names.clear();
            for (helper, failing) in self.helper_fns.iter().zip(&fails) {
                let (helpers, failing_count) =
                    self.helper_names.entry(helper.name.clone()).or_default();
                *helpers += 1;
                *failing_count += usize::from(*failing);
            }
            let newly: Vec<usize> = self
                .helper_fns
                .iter()
                .enumerate()
                .filter(|(index, _)| fails.get(*index) == Some(&false))
                .filter(|(_, helper)| {
                    helper.calls.iter().any(|(qualifier, name)| {
                        self.calls_failing_helper(qualifier.as_deref(), name)
                    })
                })
                .map(|(index, _)| index)
                .collect();
            if newly.is_empty() {
                return;
            }
            for index in newly {
                if let Some(failing) = fails.get_mut(index) {
                    *failing = true;
                }
            }
        }
    }

    /// Fixed point over the call graph: a function blocks if its body does or if it calls one
    /// that does. Iterating to a fixed point instead of recursing makes cycles harmless.
    fn close_over_calls(&mut self) {
        self.blocking = self
            .functions
            .iter()
            .filter_map(|(key, func)| Some((key.clone(), Blocking::Direct(func.direct.clone()?))))
            .collect();
        loop {
            let newly: Vec<(FnKey, FnKey)> = self
                .functions
                .iter()
                .filter(|(key, _)| !self.blocking.contains_key(*key))
                .filter_map(|(key, func)| {
                    let callee = func
                        .calls
                        .iter()
                        .find(|callee| self.blocking.contains_key(*callee))?;
                    Some((key.clone(), callee.clone()))
                })
                .collect();
            if newly.is_empty() {
                return;
            }
            self.blocking.extend(
                newly
                    .into_iter()
                    .map(|(key, callee)| (key, Blocking::Via(callee))),
            );
        }
    }
}

/// Where a file sits in its crate, to turn written call paths into `FnKey`s.
#[derive(Debug, Clone)]
pub struct FileOrigin {
    module: Vec<String>,
}

impl FileOrigin {
    /// The module path of the file, starting at `crate`.
    pub fn module(&self) -> &[String] {
        &self.module
    }

    pub fn new(location: &Location) -> Self {
        Self {
            module: location.module.clone(),
        }
    }

    /// The module of `at`: this file's, plus the inline `mod`s around the node.
    fn module_at(&self, at: &SyntaxNode) -> Vec<String> {
        let mut inline: Vec<String> =
            names_of(at.ancestors().filter_map(ast::Module::cast)).collect();
        inline.reverse();
        [&self.module[..], &inline[..]].concat()
    }

    /// Every function a call path may mean. More than one only when the name came from a glob
    /// of this crate, whose contents are not known until the whole crate is read.
    pub fn call_keys(
        &self,
        path: &ast::Path,
        uses: &Uses,
        anchor: Option<&SyntaxNode>,
    ) -> Vec<FnKey> {
        let at = anchor.unwrap_or_else(|| path.syntax());
        let Some(written) = segments(path) else {
            return Vec::new();
        };
        if let [owner, name] = written.as_slice()
            && owner == "Self"
        {
            return Self::method_key(at, name).into_iter().collect();
        }
        let Some(resolved) = uses.resolve_at(path, anchor) else {
            return Vec::new();
        };
        if let [.., ty, name] = resolved.as_slice()
            && ty.starts_with(char::is_uppercase)
        {
            let (ty, name) = (ty.clone(), name.clone());
            return vec![FnKey::Assoc { ty, name }];
        }
        let path_key = |segs: Vec<String>| FnKey::Path(segs.join("::"));
        let mut keys = vec![path_key(absolute(&resolved, &self.module_at(at)))];
        if let [name] = written.as_slice()
            && resolved == written
        {
            for (scope, glob) in uses.crate_globs_at(at) {
                let base = absolute(&glob, &self.module_at(&scope));
                keys.push(path_key([base, vec![name.clone()]].concat()));
            }
        }
        keys
    }

    /// `self.name()` or `Self::name()` written at `at`.
    pub fn method_key(at: &SyntaxNode, name: &str) -> Option<FnKey> {
        Some(FnKey::Assoc {
            ty: enclosing_type(at)?,
            name: name.to_owned(),
        })
    }
}

#[derive(Debug)]
pub struct FileFacts<'p> {
    pub facts: Option<&'p CrateFacts>,
    pub workspace: &'p WorkspaceFacts,
    pub origin: FileOrigin,
    /// Whether the whole file is test code: under `tests/`, or declared by a test-only `mod x;`.
    pub is_test_file: bool,
    /// The bases of the `#[cfg(..)] mod x;` declarations the file sits under: code there is
    /// compiled with the file in every build that compiles the file.
    pub gates: Vec<String>,
}

impl Project {
    /// Reads every file once, so rules that follow calls across files see the whole crate.
    pub fn build(files: &[SourceRef<'_>]) -> Self {
        let mut project = Self::default();
        let parsed: Vec<(&SourceRef<'_>, SyntaxNode, Uses)> = files
            .iter()
            .map(|file| {
                let parse = super::parse_any_edition(file.text);
                let root = parse.syntax_node();
                project.parses.extend([(file.path.to_owned(), parse)]);
                let uses = Uses::new(&root);
                (file, root, uses)
            })
            .collect();
        project.collect(&parsed);
        for (file, root, uses) in &parsed {
            if let Some(facts) = project.crates.get_mut(&file.location.krate) {
                let fields = field_types(facts, root, uses);
                facts.field_types.extend(fields);
            }
        }
        for (file, root, uses) in &parsed {
            if let Some(facts) = project.crates.get_mut(&file.location.krate) {
                record_functions(facts, file, root, uses);
            }
        }
        for facts in project.crates.values_mut() {
            facts.close_over_calls();
            facts.close_over_helpers();
        }
        project.record_reach(&parsed);
        project
    }

    /// The passes that need only the files themselves: which `mod x;` declarations gate a file
    /// behind a test or another `cfg`, then each crate's items and mentions, then the field reads
    /// of the whole workspace.
    fn collect(&mut self, parsed: &[(&SourceRef<'_>, SyntaxNode, Uses)]) {
        for (file, root, _) in parsed {
            self.test_modules
                .extend(module_bases(file.path, root, super::attrs::is_test_attr));
            self.cfg_modules
                .extend(module_bases(file.path, root, super::dead::is_build_cfg));
        }
        for (file, root, uses) in parsed {
            let test_file = self.is_test_file(file.path);
            let gates = bases_of(&self.cfg_modules, file.path);
            let facts = self.crates.entry(file.location.krate.clone()).or_default();
            collect_items(facts, file, root, test_file);
            record_mentions(
                facts,
                (file.path, root, uses),
                test_file,
                gates.last().map(String::as_str),
            );
        }
        self.workspace.field_reads = self
            .crates
            .values()
            .flat_map(|facts| facts.field_reads.iter().cloned())
            .collect();
    }

    /// Groups every async call site of the crate by the blocking leaf its chain ends in.
    fn record_reach(&mut self, parsed: &[(&SourceRef<'_>, SyntaxNode, Uses)]) {
        let mut reached = Vec::new();
        for (file, root, uses) in parsed {
            let located = self.file(file);
            let Some(facts) = located.facts else {
                continue;
            };
            for call in blocking::async_calls(root, uses, &located, file.path) {
                if let Some((_, leaf)) = facts.blocking_chain_of(&call.keys) {
                    let site = (file.path.to_owned(), call.offset);
                    reached.push((file.location.krate.clone(), leaf, site, call.func));
                }
            }
        }
        for (krate, leaf, site, func) in reached {
            if let Some(facts) = self.crates.get_mut(&krate) {
                facts.reach.entry(leaf).or_default().extend([(site, func)]);
            }
        }
    }

    /// Whether the whole file is test code: under a `tests/` directory, or the file of a
    /// `mod x;` that carries a test attribute in its parent.
    pub fn is_test_file(&self, path: &str) -> bool {
        super::is_test_path(path) || declared_under(&self.test_modules, path)
    }

    /// The parse made when the project was built, if `path` was part of it.
    pub fn parse_of(&self, path: &str) -> Option<&Parse<ast::SourceFile>> {
        self.parses.get(path)
    }

    /// The facts of the crate a file belongs to, plus where in it the file sits.
    pub fn file(&self, source: &SourceRef<'_>) -> FileFacts<'_> {
        FileFacts {
            facts: self.crates.get(&source.location.krate),
            workspace: &self.workspace,
            origin: FileOrigin::new(source.location),
            is_test_file: self.is_test_file(source.path),
            gates: bases_of(&self.cfg_modules, source.path),
        }
    }
}

/// The path (without `.rs`) of each file a body-less `mod name;` of this file declares under an
/// attribute that `gate` accepts, with `<module dir>/name` as `src/a/name` for `src/a.rs` and
/// `src/a/mod.rs`.
/// shortcut: `lib.rs` and `main.rs` count as the module dir's root wherever they are.
fn module_bases(path: &str, root: &SyntaxNode, gate: fn(&ast::Attr) -> bool) -> Vec<String> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let module_dir = match file {
        "lib.rs" | "main.rs" | "mod.rs" => dir.to_owned(),
        other => {
            let stem = other.strip_suffix(".rs").unwrap_or(other);
            if dir.is_empty() {
                stem.to_owned()
            } else {
                format!("{dir}/{stem}")
            }
        }
    };
    root.children()
        .filter_map(ast::Module::cast)
        .filter(|module| module.item_list().is_none())
        .filter(|module| super::attrs::attrs_of(module.syntax()).any(|attr| gate(&attr)))
        .filter_map(|module| Some(module.name()?.text().to_owned()))
        .map(|name| {
            if module_dir.is_empty() {
                name
            } else {
                format!("{module_dir}/{name}")
            }
        })
        .collect()
}

/// Whether `path` is the file of one of `bases`, or sits in its directory.
fn declared_under(bases: &BTreeSet<String>, path: &str) -> bool {
    !bases_of(bases, path).is_empty()
}

/// Each of `bases` that `path` is the file of or sits in the directory of, outermost first.
fn bases_of(bases: &BTreeSet<String>, path: &str) -> Vec<String> {
    path.match_indices('/')
        .filter_map(|(slash, _)| path.get(..slash))
        .chain(path.strip_suffix(".rs"))
        .filter(|base| bases.contains(*base))
        .map(str::to_owned)
        .collect()
}

/// `ui/lists.rs` inside `src/` is `crate::ui::lists`; `main.rs`/`lib.rs` at the top and `mod.rs`
/// are the module that holds them; `bin/x.rs` and `bin/x/main.rs` are roots of their own.
fn module_of(inside_src: &str) -> Vec<String> {
    let stem = inside_src.strip_suffix(".rs").unwrap_or(inside_src);
    let parts: Vec<&str> = stem.split('/').collect();
    let parts: &[&str] = match parts.as_slice() {
        ["bin", _single] => &[],
        ["bin", _name, rest @ ..] => rest,
        all => all,
    };
    let parts = match parts {
        ["main" | "lib"] => &[],
        [init @ .., "mod"] => init,
        all => all,
    };
    std::iter::once("crate")
        .chain(parts.iter().copied())
        .map(str::to_owned)
        .collect()
}

fn names_of<N: ast::HasName>(items: impl Iterator<Item = N>) -> impl Iterator<Item = String> {
    items
        .filter_map(|item| item.name())
        .map(|name| name.text().to_owned())
}

fn collect_items(facts: &mut CrateFacts, file: &SourceRef<'_>, root: &SyntaxNode, test_file: bool) {
    facts
        .modules
        .extend(FileOrigin::new(file.location).module.into_iter().skip(1));
    facts
        .modules
        .extend(names_of(root.descendants().filter_map(ast::Module::cast)));
    facts
        .types
        .extend(names_of(root.descendants().filter_map(ast::Adt::cast)));
    facts
        .types
        .extend(names_of(root.descendants().filter_map(ast::Trait::cast)));
    record_values(facts, root);
    record_visibility(facts, file, root);
    if !test_file {
        super::dupes::record(facts, file.path, file.text, root);
    }
    for function in root.descendants().filter_map(ast::Fn::cast) {
        record_signature(facts, &function);
        record_test_literals(facts, file, &function);
        record_failing_helper(facts, &function);
        record_test_defined(facts, file, test_file, &function);
    }
}

/// Module or file names that hold test support code.
const TEST_SUPPORT: [&str; 5] = ["test_utils", "testing", "testchild", "test", "tests"];

fn record_test_defined(
    facts: &mut CrateFacts,
    file: &SourceRef<'_>,
    test_file: bool,
    function: &ast::Fn,
) {
    let Some(name) = function.name() else { return };
    let named_support = file
        .path
        .trim_end_matches(".rs")
        .split('/')
        .map(str::to_owned)
        .chain(names_of(
            function.syntax().ancestors().filter_map(ast::Module::cast),
        ))
        .any(|part| TEST_SUPPORT.contains(&part.as_str()));
    if test_file || named_support || super::attrs::in_test(function.syntax()) {
        facts
            .test_defined
            .extend([(enclosing_type(function.syntax()), name.text().to_owned())]);
    }
}

/// Macros of the standard library and the language, which need no `#[macro_use]`.
const STD_MACROS: [&str; 33] = [
    "println",
    "print",
    "eprintln",
    "eprint",
    "format",
    "format_args",
    "write",
    "writeln",
    "vec",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "panic",
    "unreachable",
    "unimplemented",
    "todo",
    "matches",
    "dbg",
    "cfg",
    "env",
    "option_env",
    "include",
    "include_str",
    "include_bytes",
    "concat",
    "stringify",
    "line",
    "file",
    "column",
    "module_path",
];

/// The last segment of every path used as an expression, which is where a variant is built.
fn record_constructions(facts: &mut CrateFacts, root: &SyntaxNode) {
    let expression_paths = root
        .descendants()
        .filter_map(ast::PathExpr::cast)
        .filter_map(|expr| expr.path());
    let literal_paths = root
        .descendants()
        .filter_map(ast::RecordExpr::cast)
        .filter_map(|expr| expr.path());
    for path in expression_paths.chain(literal_paths) {
        let Some(name) = path.segment().and_then(|segment| segment.name_ref()) else {
            continue;
        };
        let key = match path.qualifier().and_then(|qualifier| qualifier.segment()) {
            None => name.text().to_owned(),
            Some(owner) => match owner.name_ref() {
                Some(owner) if owner.text() == "Self" => {
                    let Some(enum_name) = enclosing_impl_type(path.syntax()) else {
                        continue;
                    };
                    format!("{enum_name}::{}", name.text())
                }
                Some(owner) => format!("{}::{}", owner.text(), name.text()),
                None => continue,
            },
        };
        facts.constructed.extend([key]);
    }
}

/// The last path segment of the type of the `impl` around `node`.
fn enclosing_impl_type(node: &SyntaxNode) -> Option<String> {
    let item = node.ancestors().find_map(ast::Impl::cast)?;
    let ast::Type::PathType(ty) = item.self_ty()? else {
        return None;
    };
    Some(ty.path()?.segment()?.name_ref()?.text().to_owned())
}

/// The fields that are read somewhere, as `x.name` or in a pattern. A `.name` inside a macro's
/// tokens (`format!("{}", x.name)`) counts too, since the parser does not see an expression
/// there.
fn record_field_reads(facts: &mut CrateFacts, root: &SyntaxNode) {
    for access in root.descendants().filter_map(ast::FieldExpr::cast) {
        let assigned = access
            .syntax()
            .parent()
            .and_then(ast::BinExpr::cast)
            .is_some_and(|assign| {
                assign.op_kind() == Some(ast::BinaryOp::Assignment { op: None })
                    && assign
                        .lhs()
                        .is_some_and(|target| target.syntax() == access.syntax())
            });
        if let (false, Some(name)) = (assigned, access.name_ref()) {
            facts.field_reads.extend([name.text().to_owned()]);
        }
    }
    for pattern in root.descendants().filter_map(ast::RecordPatField::cast) {
        if let Some(name) = pattern.field_name() {
            facts.field_reads.extend([name.to_string()]);
        }
    }
    for tree in root.descendants().filter_map(ast::TokenTree::cast) {
        let after_dot = tree
            .syntax()
            .children_with_tokens()
            .filter_map(ra_ap_syntax::SyntaxElement::into_token)
            .filter(|tok| matches!(tok.kind(), SyntaxKind::IDENT | SyntaxKind::INT_NUMBER))
            .filter(|tok| {
                tok.prev_token()
                    .is_some_and(|prev| prev.kind() == SyntaxKind::DOT)
            });
        facts
            .field_reads
            .extend(after_dot.map(|tok| tok.text().to_owned()));
    }
}

/// Which modules are `pub`, which macros and fields the file uses, and what it builds.
fn record_visibility(facts: &mut CrateFacts, file: &SourceRef<'_>, root: &SyntaxNode) {
    facts.has_lib |= file.path == "src/lib.rs" || file.path.ends_with("/src/lib.rs");
    facts.published |= file.published;
    for module in root.descendants().filter_map(ast::Module::cast) {
        let public = module
            .visibility()
            .is_some_and(|vis| vis.syntax().text() == "pub");
        if let (true, Some(name)) = (public, module.name()) {
            facts.pub_modules.extend([name.text().to_owned()]);
        }
    }
    let declared: BTreeSet<String> = root
        .children()
        .filter_map(ast::Module::cast)
        .filter_map(|module| Some(module.name()?.text().to_owned()))
        .collect();
    if file.path == "src/lib.rs" || file.path.ends_with("/src/lib.rs") {
        facts.lib_modules.extend(declared);
    } else if file.path == "src/main.rs" || file.path.ends_with("/src/main.rs") {
        facts.bin_modules.extend(declared);
    }
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let bare = mac.path().and_then(|path| path.as_single_name_ref());
        if let Some(name) = bare.filter(|name| !STD_MACROS.contains(&name.text())) {
            facts.bare_macros.extend([name.text().to_owned()]);
        }
    }
    facts.local_macros.extend(
        root.descendants()
            .filter_map(ast::MacroRules::cast)
            .filter_map(|defined| Some(defined.name()?.text().to_owned())),
    );
    record_failing_macros(facts, root);
    record_field_reads(facts, root);
    record_constructions(facts, root);
}

/// Which names production and test code mention, and under which gate each production mention
/// is compiled: `""` in every build, `path@offset` under a `cfg` attribute other than
/// `cfg(test)`, or `file_gate`, the base of the `#[cfg(..)] mod x;` that declares the file.
fn record_mentions(
    facts: &mut CrateFacts,
    (path, root, uses): (&str, &SyntaxNode, &Uses),
    in_tests_dir: bool,
    file_gate: Option<&str>,
) {
    let gated: Vec<TextRange> = root
        .descendants()
        .filter(|node| super::attrs::attrs_of(node).any(|attr| super::dead::is_build_cfg(&attr)))
        .map(|node| node.text_range())
        .collect();
    for name in root.descendants().filter_map(ast::NameRef::cast) {
        let mentioned = name.text().to_owned();
        if in_tests_dir || super::attrs::in_test(name.syntax()) {
            facts.test_refs.extend([mentioned]);
            continue;
        }
        let range = name.syntax().text_range();
        let gate = gated
            .iter()
            .find(|scope| scope.contains_range(range))
            .map(|scope| format!("{path}@{}", u32::from(scope.start())))
            .or_else(|| file_gate.map(str::to_owned))
            .unwrap_or_default();
        if let Some(qualified) = qualified_mention(&name, uses) {
            facts
                .mention_gates
                .entry(qualified)
                .or_default()
                .extend([gate.clone()]);
        }
        facts
            .mention_gates
            .entry(mentioned.clone())
            .or_default()
            .extend([gate]);
        facts.prod_refs.extend([mentioned]);
    }
}

/// `Type::name` for a name written after its type: `Type::name`, `Type::<T>::name`,
/// `<Type>::name`, `Self::name` with `Self` taken from the `impl`, and an alias resolved through
/// the file's `use`. A method call (`.name()`) says nothing of its type, so it has none.
pub fn qualified_mention(name: &ast::NameRef, uses: &Uses) -> Option<String> {
    let path = name
        .syntax()
        .parent()
        .and_then(ast::PathSegment::cast)?
        .syntax()
        .parent()
        .and_then(ast::Path::cast)?;
    let qualifier = path.qualifier()?;
    let owner_path = if let ast::PathSegmentKind::Type {
        type_ref: Some(ast::Type::PathType(anchor)),
        trait_ref: None,
    } = qualifier.segment()?.kind()?
    {
        anchor.path()?
    } else {
        qualifier
    };
    let owner = uses.resolve(&owner_path)?.pop()?;
    let owner = if owner == "Self" {
        enclosing_type(name.syntax())?
    } else {
        owner
    };
    Some(format!("{owner}::{}", name.text()))
}

/// Marks each `macro_rules!` with an arm that writes something able to fail a test.
fn record_failing_macros(facts: &mut CrateFacts, root: &SyntaxNode) {
    for definition in root.descendants().filter_map(ast::MacroRules::cast) {
        let Some(name) = definition.name() else {
            continue;
        };
        let fails = super::macros::macro_arms(&definition).iter().any(|arm| {
            arm.root
                .descendants()
                .filter_map(ast::Fn::cast)
                .find(|function| function.name().is_some_and(|n| n.text() == "_macro_arm"))
                .and_then(|function| function.body())
                .is_some_and(|body| super::test_rules::has_failure_point(&body))
        });
        if fails {
            facts.failing_macros.extend([name.text().to_owned()]);
        }
    }
}

fn record_failing_helper(facts: &mut CrateFacts, function: &ast::Fn) {
    let (Some(name), Some(body)) = (function.name(), function.body()) else {
        return;
    };
    if super::test_rules::is_test_fn(function) {
        return;
    }
    facts.helper_fns.push(HelperFn {
        owner: enclosing_type(function.syntax()),
        name: name.text().to_owned(),
        fails: super::test_rules::has_failure_point(&body),
        calls: body
            .syntax()
            .descendants()
            .filter_map(|node| callee_of(&node))
            .collect(),
    });
}

/// The type qualifying a called path (`Pipeline` in `Pipeline::new(..)`, with `Self` resolved)
/// and the called name; a method call has no known type.
pub fn callee_of(node: &SyntaxNode) -> Option<(Option<String>, String)> {
    if let Some(call) = ast::CallExpr::cast(node.clone()) {
        let ast::Expr::PathExpr(callee) = call.expr()? else {
            return None;
        };
        let mut segments = segments(&callee.path()?)?;
        let name = segments.pop()?;
        let qualifier = segments.pop().map(|owner| {
            if owner == "Self" {
                enclosing_type(node).unwrap_or(owner)
            } else {
                owner
            }
        });
        return Some((qualifier, name));
    }
    let call = ast::MethodCallExpr::cast(node.clone())?;
    Some((None, call.name_ref()?.text().to_owned()))
}

fn record_test_literals(facts: &mut CrateFacts, file: &SourceRef<'_>, function: &ast::Fn) {
    let Some(name) = function.name() else { return };
    let parameterized = super::attrs::attrs_of(function.syntax()).any(|attr| {
        super::attrs::path_of(&attr)
            .last()
            .is_some_and(|last| matches!(last.as_str(), "rstest" | "case" | "test_case"))
    });
    if !(super::test_rules::is_test_fn(function) || parameterized) {
        return;
    }
    let test = format!("{}::{}", file.path, name.text());
    for literal in string_tokens(function.syntax()) {
        let tests = facts.test_literals.entry(literal).or_default();
        tests.extend([test.clone()]);
        if parameterized {
            tests.extend([format!("{test}#cases")]);
        }
    }
}

/// The text of every string token under `node`, including the ones inside macro arguments.
pub fn string_tokens(node: &SyntaxNode) -> Vec<String> {
    node.descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::STRING)
        .map(|tok| tok.text().to_owned())
        .collect()
}

/// Needs every type of the crate known, so it runs after `collect_items` of all files.
fn field_types(
    facts: &CrateFacts,
    root: &SyntaxNode,
    uses: &Uses,
) -> Vec<((String, String), String)> {
    let scope = types::Scope {
        uses,
        facts,
        anchor: None,
    };
    root.descendants()
        .filter_map(ast::Struct::cast)
        .filter_map(|item| {
            let owner = item.name()?.text().to_owned();
            let ast::FieldList::RecordFieldList(list) = item.field_list()? else {
                return None;
            };
            Some(
                list.fields()
                    .filter_map(|field| {
                        let name = field.name()?.text().to_owned();
                        let ty = scope.local_type(&field.ty()?)?;
                        Some(((owner.clone(), name), ty))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect()
}

/// Needs field types and constructors of the whole crate, so it runs last.
fn record_functions(facts: &mut CrateFacts, file: &SourceRef<'_>, root: &SyntaxNode, uses: &Uses) {
    let origin = FileOrigin::new(file.location);
    for function in root.descendants().filter_map(ast::Fn::cast) {
        if function.async_token().is_none() {
            record_function(facts, file, &function, &origin, uses);
        }
    }
}

/// Functions named without being called: passed on, stored, returned.
fn record_values(facts: &mut CrateFacts, root: &SyntaxNode) {
    for path in root.descendants().filter_map(ast::PathExpr::cast) {
        let called = path
            .syntax()
            .parent()
            .and_then(ast::CallExpr::cast)
            .and_then(|call| call.expr())
            .is_some_and(|callee| callee.syntax() == path.syntax());
        let last = path.path().and_then(|full| full.segment()?.name_ref());
        if let (false, Some(last)) = (called, last) {
            facts.value_names.extend([last.text().to_owned()]);
        }
    }
}

/// Notes whether a function or method of this name and arity returns a `Result`, both for
/// "some definition does" and "every definition does".
fn record_returns(
    facts: &mut CrateFacts,
    (name, arity): (&str, usize),
    is_method: bool,
    returns_result: bool,
) {
    let (some, every) = if is_method {
        (&mut facts.method_returns, &mut facts.every_method_returns)
    } else {
        (
            &mut facts.function_returns,
            &mut facts.every_function_returns,
        )
    };
    *some.entry((name.to_owned(), arity)).or_default() |= returns_result;
    *every.entry((name.to_owned(), arity)).or_insert(true) &= returns_result;
}
fn returns_param_in_err(function: &ast::Fn) -> bool {
    let Some(ast::Type::PathType(returned)) = function.ret_type().and_then(|written| written.ty())
    else {
        return false;
    };
    let Some(segment) = returned.path().and_then(|path| path.segment()) else {
        return false;
    };
    if segment
        .name_ref()
        .is_none_or(|name| name.text() != "Result")
    {
        return false;
    }
    let Some(error) = segment
        .generic_arg_list()
        .and_then(|args| args.generic_args().nth(1))
    else {
        return false;
    };
    let error = error.syntax().text().to_string();
    error == "Self"
        || function.param_list().is_some_and(|list| {
            list.params().any(|param| {
                param
                    .ty()
                    .is_some_and(|ty| ty.syntax().text() == error.as_str())
            })
        })
}

/// What callers can see of a function: its name, arity, bool parameters and whether it returns
/// a `Result`.
fn record_signature(facts: &mut CrateFacts, function: &ast::Fn) {
    let Some(fn_name) = function.name().map(|name| name.text().to_owned()) else {
        return;
    };
    let params = function.param_list();
    let is_method = params
        .as_ref()
        .and_then(ast::ParamList::self_param)
        .is_some();
    record_bool_params(facts, &fn_name, is_method, params.as_ref());
    let arity = params.as_ref().map_or(0, |list| list.params().count());
    let returns_result = function
        .ret_type()
        .and_then(|returned| returned.ty())
        .is_some_and(|ty| {
            ty.syntax()
                .descendants()
                .filter_map(ast::NameRef::cast)
                .any(|segment| segment.text() == "Result")
        });
    record_returns(facts, (&fn_name, arity), is_method, returns_result);
    *facts
        .hands_back
        .entry((fn_name.clone(), arity, is_method))
        .or_insert(true) &= returns_param_in_err(function);
    if !is_method
        && let Some(owner) = enclosing_type(function.syntax())
        && let Some(wrapped) = function
            .ret_type()
            .and_then(|returned| returned.ty())
            .and_then(|ty| returns_owner(&ty, &owner))
    {
        facts
            .constructors
            .extend([((owner, fn_name.clone()), wrapped)]);
    }
    record_divergence(facts, function, &fn_name);
    let reads_clock = function.body().is_some_and(|body| {
        body.syntax()
            .descendants()
            .filter_map(ast::NameRef::cast)
            .any(|name| name.text() == "now" && !only_compared(name.syntax()))
    });
    if reads_clock {
        *facts.clock_fns.entry(fn_name.clone()).or_default() += 1;
    }
    record_identity(facts, function, &fn_name);
    *facts.fn_names.entry(fn_name).or_default() += 1;
}

/// Whether a `now()` call is an operand of a comparison: it checks a stored deadline, so the
/// value the function returns is not taken from the clock.
fn only_compared(name: &SyntaxNode) -> bool {
    name.ancestors()
        .find_map(ast::CallExpr::cast)
        .and_then(|call| call.syntax().parent().and_then(ast::BinExpr::cast))
        .is_some_and(|bin| matches!(bin.op_kind(), Some(ast::BinaryOp::CmpOp(_))))
}

/// Words that say a function turns a value into another form of itself, so a `fn load(p: String)
/// -> Result<String>` that reads a file is not one just because the types match.
const IDENTITY_NAME_WORDS: [&str; 7] = [
    "canonical",
    "normaliz",
    "resolv",
    "clean",
    "expand",
    "unescape",
    "decode",
];

/// Notes a function that maps its first parameter to a `Result` of the same type.
fn record_identity(facts: &mut CrateFacts, function: &ast::Fn, name: &str) {
    let squash = |text: String| -> String {
        text.chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '&')
            .collect::<String>()
            .replace("mut", "")
    };
    let lower = name.to_lowercase();
    if !IDENTITY_NAME_WORDS.iter().any(|word| lower.contains(word)) {
        return;
    }
    let Some(param) = function
        .param_list()
        .and_then(|list| list.params().next())
        .and_then(|param| param.ty())
    else {
        return;
    };
    let ok = function
        .ret_type()
        .and_then(|returned| returned.ty())
        .and_then(|ty| {
            let ast::Type::PathType(path) = ty else {
                return None;
            };
            path.path()?.segment()?.generic_arg_list()
        })
        .and_then(|args| args.generic_args().next())
        .and_then(|arg| ast::TypeArg::cast(arg.syntax().clone())?.ty());
    if ok.is_some_and(|ok| {
        squash(ok.syntax().text().to_string()) == squash(param.syntax().text().to_string())
    }) {
        facts.identity_fns.extend([name.to_owned()]);
    }
}

/// Notes a function declared `-> !`, so a closure calling it is known never to return.
fn record_divergence(facts: &mut CrateFacts, function: &ast::Fn, name: &str) {
    let never = matches!(
        function.ret_type().and_then(|returned| returned.ty()),
        Some(ast::Type::NeverType(_))
    );
    if never {
        facts.diverging_fns.extend([name.to_owned()]);
    }
}

/// `Some(false)` for `Self` or the owner itself, `Some(true)` for `Result<Self..>`/`Option<Self>`.
fn returns_owner(ty: &ast::Type, owner: &str) -> Option<bool> {
    let ast::Type::PathType(path_type) = ty else {
        return None;
    };
    let segment = path_type.path()?.segment()?;
    let name = segment.name_ref()?.text().to_owned();
    if name == "Self" || name == owner {
        return Some(false);
    }
    let inner = segment
        .generic_arg_list()?
        .generic_args()
        .find_map(|arg| ast::TypeArg::cast(arg.syntax().clone())?.ty())?;
    (matches!(name.as_str(), "Result" | "Option") && returns_owner(&inner, owner) == Some(false))
        .then_some(true)
}

fn record_bool_params(
    facts: &mut CrateFacts,
    fn_name: &str,
    is_method: bool,
    params: Option<&ast::ParamList>,
) {
    let positions = bool_positions(params);
    for (arity, index, param) in &positions {
        facts
            .bool_param_names
            .entry((fn_name.to_owned(), *arity, *index))
            .or_default()
            .extend(param.clone());
    }
    let target = if is_method {
        &mut facts.bool_methods
    } else {
        &mut facts.bool_functions
    };
    target.entry(fn_name.to_owned()).or_default().extend(
        positions
            .into_iter()
            .map(|(arity, index, _)| (arity, index)),
    );
}

/// `(arity, index, name)` of each `bool` parameter; the name is `None` for a pattern.
fn bool_positions(params: Option<&ast::ParamList>) -> Vec<(usize, usize, Option<String>)> {
    let list: Vec<ast::Param> = params
        .into_iter()
        .flat_map(ast::ParamList::params)
        .collect();
    list.iter()
        .enumerate()
        .filter(|(_, param)| param.ty().is_some_and(|ty| ty.syntax().text() == "bool"))
        .map(|(index, param)| {
            let name = if let Some(ast::Pat::IdentPat(ident)) = param.pat() {
                ident.name().map(|name| name.text().to_owned())
            } else {
                None
            };
            (list.len(), index, name)
        })
        .collect()
}

fn function_key(function: &ast::Fn, name: &str, origin: &FileOrigin) -> FnKey {
    let owner = function
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| {
            matches!(
                node.kind(),
                SyntaxKind::IMPL | SyntaxKind::TRAIT | SyntaxKind::FN | SyntaxKind::MODULE
            )
        })
        .filter(|node| matches!(node.kind(), SyntaxKind::IMPL | SyntaxKind::TRAIT));
    if let Some(ty) = owner.as_ref().and_then(enclosing_type) {
        return FnKey::Assoc {
            ty,
            name: name.to_owned(),
        };
    }
    FnKey::Path(
        [&origin.module_at(function.syntax())[..], &[name.to_owned()]]
            .concat()
            .join("::"),
    )
}

fn record_function(
    facts: &mut CrateFacts,
    file: &SourceRef<'_>,
    function: &ast::Fn,
    origin: &FileOrigin,
    uses: &Uses,
) {
    let (Some(name), Some(body)) = (function.name(), function.body()) else {
        return;
    };
    let found = blocking::sync_body(body.syntax(), uses, origin, Some(facts));
    let direct = found
        .sites
        .into_iter()
        .find(Site::blocks)
        .map(|site| BlockSite {
            file: file.path.to_owned(),
            line: file
                .text
                .get(..site.offset)
                .map_or(1, |before| before.matches('\n').count() + 1),
            what: site.what,
        });
    let func = facts
        .functions
        .entry(function_key(function, name.text(), origin))
        .or_default();
    if func.direct.is_none() {
        func.direct = direct;
    }
    func.calls
        .extend(found.calls.into_iter().flat_map(|call| call.keys));
}

#[cfg(test)]
mod tests {
    use super::{Location, Project, SourceRef};

    #[test]
    fn every_definition_must_return_a_result() {
        let location = Location::in_package("pkg", "src/lib.rs");
        let text = "fn a() -> Result<(), E> { Ok(()) }\nfn a(x: u8) {}\nfn b() -> Result<(), E> { Ok(()) }\nmod m { fn b() -> Result<(), E> { Ok(()) } }\nstruct S;\nimpl S { fn go(&self) -> Result<(), E> { Ok(()) } }\nimpl T { fn go(&self) {} }\nimpl S { fn run(&self) -> Result<(), E> { Ok(()) } }\n";
        let source = SourceRef {
            path: "src/lib.rs",
            text,
            location: &location,
            rust_version: None,
            published: true,
        };
        let project = Project::build(&[source]);
        let facts = project.file(&source).facts.expect("crate facts");
        assert_eq!(
            facts.every_function_returns_result("a", 0),
            Some(true),
            "one definition"
        );
        assert_eq!(
            facts.every_function_returns_result("a", 1),
            Some(false),
            "no Result"
        );
        assert_eq!(
            facts.every_function_returns_result("b", 0),
            Some(true),
            "both return one"
        );
        assert_eq!(
            facts.every_function_returns_result("c", 0),
            None,
            "undefined"
        );
        assert_eq!(
            facts.every_method_returns_result("go", 0),
            Some(false),
            "one does not"
        );
        assert_eq!(
            facts.every_method_returns_result("run", 0),
            Some(true),
            "its only one does"
        );
    }

    #[test]
    fn macros_that_can_fail_a_test_are_known() {
        let location = Location::in_package("pkg", "src/lib.rs");
        let text = "macro_rules! fails { () => { assert!(false); }; }\n\
                    macro_rules! quiet { () => { let _x = 1; }; }\n\
                    macro_rules! mixed { (a) => { let _x = 1; }; (b) => { panic!(); }; }\n";
        let source = SourceRef {
            path: "src/lib.rs",
            text,
            location: &location,
            rust_version: None,
            published: true,
        };
        let project = Project::build(&[source]);
        let facts = project.file(&source).facts.expect("crate facts");
        assert!(facts.macro_can_fail("fails"), "an assertion arm");
        assert!(facts.macro_can_fail("mixed"), "one failing arm is enough");
        assert!(!facts.macro_can_fail("quiet"), "no failure point");
        assert!(!facts.macro_can_fail("missing"), "not defined");
    }

    fn module(rel: &str) -> Vec<String> {
        Location::in_package("pkg", rel).module
    }

    #[test]
    fn module_paths_follow_the_file_tree() {
        assert_eq!(module("src/main.rs"), ["crate"], "main is the root");
        assert_eq!(module("src/lib.rs"), ["crate"], "lib is the root");
        assert_eq!(
            module("src/ui/lists.rs"),
            ["crate", "ui", "lists"],
            "nested file"
        );
        assert_eq!(
            module("src/ui/mod.rs"),
            ["crate", "ui"],
            "mod.rs is its directory"
        );
        assert_eq!(
            module("src/ui/main.rs"),
            ["crate", "ui", "main"],
            "main is a root only at the top"
        );
    }

    #[test]
    fn bins_are_roots_of_their_own() {
        assert_eq!(module("src/bin/tool.rs"), ["crate"], "single-file bin");
        assert_eq!(module("src/bin/tool/main.rs"), ["crate"], "directory bin");
        assert_eq!(
            module("src/bin/tool/args.rs"),
            ["crate", "args"],
            "bin module"
        );
    }

    #[test]
    fn integration_tests_are_one_crate_and_benches_and_build_scripts_are_their_own() {
        let first = Location::in_package("pkg", "tests/a.rs");
        let second = Location::in_package("pkg", "tests/b.rs");
        assert_eq!(first.krate, second.krate, "one crate for tests/");
        assert_eq!(first.module, ["crate"], "a root file");
        assert_eq!(
            module("tests/common/mod.rs"),
            ["crate", "common"],
            "a helper module"
        );
        assert_ne!(
            first.krate,
            Location::in_package("pkg", "src/lib.rs").krate,
            "not the library"
        );
        assert_ne!(
            Location::in_package("pkg", "benches/a.rs").krate,
            Location::in_package("pkg", "benches/b.rs").krate,
            "one crate per bench"
        );
        assert_ne!(
            Location::in_package("pkg", "build.rs").krate,
            Location::in_package("pkg", "examples/a.rs").krate,
            "build script and example apart"
        );
    }

    #[test]
    fn a_test_only_module_declaration_makes_its_files_test_code() {
        let location = Location::in_package("pkg", "src/parser.rs");
        let text = "#[cfg(test)]\nmod tests;\nmod util;\n#[cfg(test)]\nmod inline { }\n";
        let source = SourceRef {
            path: "src/parser.rs",
            text,
            location: &location,
            rust_version: None,
            published: true,
        };
        let project = Project::build(&[source]);
        for test in [
            "src/parser/tests.rs",
            "src/parser/tests/mod.rs",
            "src/parser/tests/deep/x.rs",
        ] {
            assert!(project.is_test_file(test), "{test}");
        }
        for production in [
            "src/parser/util.rs",
            "src/parser.rs",
            "src/parser/tests_extra.rs",
            "src/inline.rs",
        ] {
            assert!(!project.is_test_file(production), "{production}");
        }
    }
}
