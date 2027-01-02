//! Language-aware call resolution.
//!
//! [`LanguageResolver`] is the public contract. The built-in resolvers share one engine
//! ([`SchemeResolver`]) that implements lexical shadowing, member lookup, constructor lookup and
//! candidate handling once, while each language supplies a [`Scheme`] describing how names become
//! visible: which module an import denotes, which files share a package scope, and so on. No scheme
//! resolves by bare-name matching across the workspace.

mod calls;
mod lookup;
mod receivers;

use receivers::Typed;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use super::facts::*;
use crate::model::{LanguageId, SourceSpan};

/// A workspace callable identified by file and per-file key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TargetRef {
    pub path: String,
    pub key: u32,
}

/// A workspace type identified by file and per-file key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypeRef {
    pub path: String,
    pub key: u32,
}

/// What a resolver concluded about one call site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Resolved {
        target: TargetRef,
        rule: &'static str,
        explanation: String,
        span: Option<SourceSpan>,
    },
    Possible {
        targets: Vec<TargetRef>,
        rule: &'static str,
        explanation: String,
        span: Option<SourceSpan>,
    },
    Unresolved {
        rule: &'static str,
        explanation: String,
    },
    /// The callee was positively identified as living outside the workspace.
    External {
        name: String,
        rule: &'static str,
        explanation: String,
        span: Option<SourceSpan>,
    },
}

/// Every type below one, by the file and key of that one.
type TypesBelow = HashMap<(String, u32), Arc<[TypeHit]>>;
/// What was found for a name, by the file and namespace that it is in, and the name.
type Seen<T> = Mutex<HashMap<(String, String, String), T>>;
/// The types of what calls give back, by file and the bytes of the call.
type Results = HashMap<(String, u32, u32), Typed>;

/// Read-only view of every extracted file in one analysis generation.
pub struct ProjectIndex<'a> {
    files: BTreeMap<&'a str, &'a ExtractedFile>,
    /// The types that name a base, by the simple name of that base.
    subtypes: HashMap<&'a str, Vec<(&'a str, &'a TypeFact)>>,
    /// What gets a base outside of its declaration, by the simple name of that base and by its own.
    given_by_base: HashMap<&'a str, Vec<(&'a str, &'a ImplementsFact)>>,
    given_by_type: HashMap<&'a str, Vec<(&'a str, &'a ImplementsFact)>>,
    types: HashMap<&'a str, Vec<(&'a str, &'a TypeFact)>>,
    /// The files that have methods of a type with this name. Only for languages where that can be any file.
    members: HashMap<&'a str, Vec<&'a str>>,
    /// Methods by their own name, in languages where having them is all that an interface asks for.
    methods: HashMap<&'a str, Vec<(&'a str, &'a CallableFact)>>,
    folders: HashMap<&'a str, Vec<&'a str>>,
    /// The libraries of Rust.
    crate_roots: Vec<&'a str>,
    /// Many calls ask for the same.
    below: Mutex<TypesBelow>,
    types_seen: Seen<VisibleTypes>,
    imports_seen: Seen<ImportLookup>,
    results: Mutex<Results>,
}

impl<'a> ProjectIndex<'a> {
    pub fn new(files: impl IntoIterator<Item = (&'a str, &'a ExtractedFile)>) -> Self {
        let files: BTreeMap<_, _> = files.into_iter().collect();
        let mut index = Self {
            files: BTreeMap::new(),
            subtypes: HashMap::new(),
            given_by_base: HashMap::new(),
            given_by_type: HashMap::new(),
            types: HashMap::new(),
            members: HashMap::new(),
            methods: HashMap::new(),
            folders: HashMap::new(),
            crate_roots: Vec::new(),
            below: Mutex::default(),
            types_seen: Mutex::default(),
            imports_seen: Mutex::default(),
            results: Mutex::default(),
        };
        for (path, file) in &files {
            index.add(path, file);
        }
        index.files = files;
        index
    }

    fn add(&mut self, path: &'a str, file: &'a ExtractedFile) {
        self.folders.entry(dirname(path)).or_default().push(path);
        if path.ends_with("/src/lib.rs") {
            self.crate_roots.push(path);
        }
        for ty in &file.types {
            self.types.entry(&ty.name).or_default().push((path, ty));
            for base in &ty.bases {
                let named = self.subtypes.entry(simple_name(base)).or_default();
                named.push((path, ty));
            }
        }
        for given in &file.implements {
            let by_base = self.given_by_base.entry(simple_name(&given.base));
            by_base.or_default().push((path, given));
            let by_type = self.given_by_type.entry(simple_name(&given.ty));
            by_type.or_default().push((path, given));
        }
        if !matches!(file.language, LanguageId::Go | LanguageId::Rust) {
            return;
        }
        for one in file.callables.iter().filter(|one| one.parent.is_none()) {
            let Some(container) = &one.container else {
                continue;
            };
            let files = self.members.entry(container).or_default();
            if files.last() != Some(&path) {
                files.push(path);
            }
            if file.language == LanguageId::Go {
                self.methods.entry(&one.name).or_default().push((path, one));
            }
        }
    }

    pub fn file(&self, path: &str) -> Option<&'a ExtractedFile> {
        self.files.get(path).copied()
    }

    pub fn paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.files.keys().copied()
    }

    pub fn files(&self) -> impl Iterator<Item = (&'a str, &'a ExtractedFile)> + '_ {
        self.files.iter().map(|(path, file)| (*path, *file))
    }

    /// The types whose source names a base like this. It may be another one with the same name.
    fn naming_as_base(&self, name: &str) -> &[(&'a str, &'a TypeFact)] {
        self.subtypes.get(name).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn crate_roots(&self) -> &[&'a str] {
        &self.crate_roots
    }

    /// The files right in this folder.
    pub(crate) fn in_folder(&self, folder: &str) -> &[&'a str] {
        self.folders.get(folder).map_or(&[], Vec::as_slice)
    }

    /// The types below this one, which are only looked for once.
    fn below(&self, hit: &TypeHit, find: impl FnOnce() -> Vec<TypeHit>) -> Arc<[TypeHit]> {
        let key = (hit.path.clone(), hit.ty.key);
        let known = || self.below.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(below) = known().get(&key) {
            return below.clone();
        }
        let below: Arc<[TypeHit]> = find().into();
        known().insert(key, below.clone());
        below
    }

    pub fn contains(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }
}

/// Everything a resolver may consult for one call.
pub struct ResolutionContext<'a> {
    pub path: &'a str,
    pub file: &'a ExtractedFile,
    pub project: &'a ProjectIndex<'a>,
    /// Namespace, package or module in effect at the call site.
    pub namespace: &'a str,
}

/// Language-specific resolution contract.
pub trait LanguageResolver: Send + Sync {
    fn language(&self) -> LanguageId;
    fn version(&self) -> &'static str;
    fn resolve(&self, ctx: &ResolutionContext<'_>, call: &CallFact) -> Outcome;
    /// The methods that implement or override this one, in every type below its own. Empty when
    /// there are none, or when the language cannot tell.
    fn implementations(&self, _project: &ProjectIndex<'_>, _target: &TargetRef) -> Vec<TargetRef> {
        Vec::new()
    }
    /// The types that this name means in this place. Empty when that is not known.
    fn types(
        &self,
        _project: &ProjectIndex<'_>,
        _path: &str,
        _namespace: &str,
        _name: &str,
    ) -> Vec<TypeRef> {
        Vec::new()
    }
    /// The types that extend or implement this one, however far below.
    fn types_below(&self, _project: &ProjectIndex<'_>, _ty: &TypeRef) -> Vec<TypeRef> {
        Vec::new()
    }
}

/// A name brought into scope by an import.
#[derive(Clone, Debug)]
pub(crate) struct ImportHit {
    pub path: String,
    /// Member name inside the target (differs from the local name for aliases).
    pub member: String,
    /// When set, `member` is a method/associated function of this type in `path`.
    pub via_type: Option<String>,
    /// Restricts the lookup to declarations in this namespace/module.
    pub namespace: Option<String>,
    pub rule: &'static str,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ImportLookup {
    pub hits: Vec<ImportHit>,
    /// Set when the import explicitly denotes a target outside the workspace.
    pub external: Option<(String, SourceSpan)>,
}

/// A file whose top-level declarations are visible without qualification.
#[derive(Clone, Debug)]
pub(crate) struct Peer {
    pub path: String,
    /// Restricts visible declarations to this namespace when set.
    pub namespace: Option<String>,
    /// Whether free functions (not only types) of the file are visible.
    pub functions: bool,
    pub rule: &'static str,
    pub span: Option<SourceSpan>,
}

/// A module/namespace bound to a local alias.
#[derive(Clone, Debug)]
pub(crate) struct ModuleHit {
    pub path: String,
    pub namespace: Option<String>,
    pub rule: &'static str,
    pub span: SourceSpan,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ModuleLookup {
    pub hits: Vec<ModuleHit>,
    pub external: Option<(String, SourceSpan)>,
}

/// How a language makes names visible. All hooks default to "nothing".
pub(crate) trait Scheme: Send + Sync {
    fn language(&self) -> LanguageId;
    fn version(&self) -> &'static str {
        "resolve-3"
    }
    /// Bare calls inside a method may denote methods of the enclosing type.
    fn bare_call_sees_enclosing_type(&self) -> bool {
        false
    }
    /// Fields of the enclosing type are visible without `this`.
    fn bare_name_sees_fields(&self) -> bool {
        false
    }
    /// What `Name(...)` means when `Name` is a visible type.
    fn bare_type_call(&self) -> BareTypeCall {
        BareTypeCall::Nothing
    }
    /// Classes may be reopened elsewhere, so same-file definitions never rule out peers.
    fn types_may_reopen(&self) -> bool {
        false
    }
    /// Files that may hold members (out-of-line definitions) of a type declared in `path`.
    fn related_files(&self, _ctx: &ResolutionContext<'_>, path: &str) -> Vec<String> {
        vec![path.to_owned()]
    }
    /// A type can be written in several parts, with the same name in the same namespace (C# `partial`).
    fn types_have_parts(&self) -> bool {
        false
    }
    /// Where else than in [`Self::related_files`] a type can have methods.
    fn members_elsewhere(&self) -> Elsewhere {
        Elsewhere::Nowhere
    }
    /// A type implements an interface by having its methods, without naming it (Go).
    fn implements_by_methods(&self) -> bool {
        false
    }
    /// Whether a method with this name, of something outside the workspace, gives back what it is called on or holds:
    /// `unwrap`, `clone`.
    fn hands_on(&self, _name: &str) -> bool {
        false
    }
    /// Like [`Self::named_import`], for a place that needs a type and not a value.
    fn type_import(&self, ctx: &ResolutionContext<'_>, name: &str) -> ImportLookup {
        self.named_import(ctx, name)
    }
    fn named_import(&self, _ctx: &ResolutionContext<'_>, _name: &str) -> ImportLookup {
        ImportLookup::default()
    }
    fn module_alias(&self, _ctx: &ResolutionContext<'_>, _path: &[String]) -> ModuleLookup {
        ModuleLookup::default()
    }
    fn peers(&self, _ctx: &ResolutionContext<'_>) -> Vec<Peer> {
        Vec::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BareTypeCall {
    /// `Name(...)` is an ordinary call.
    Nothing,
    /// `Name(...)` constructs a `Name` (Python, C++).
    Construct,
    /// `Name(...)` converts a value to `Name` (Go); it is not a call to workspace code.
    Conversion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Elsewhere {
    Nowhere,
    /// In the files next to it (Go).
    SameFolder,
    /// In every file that can see the type (Rust).
    WhereVisible,
}

pub(crate) struct SchemeResolver<S: Scheme>(pub S);

impl<S: Scheme> SchemeResolver<S> {
    /// Looks at names from a place where nothing is called.
    fn look<R: Default>(
        &self,
        project: &ProjectIndex<'_>,
        path: &str,
        namespace: &str,
        look: impl FnOnce(&Engine<'_, S>) -> R,
    ) -> R {
        let Some(file) = project.file(path) else {
            return R::default();
        };
        let ctx = ResolutionContext {
            path,
            file,
            project,
            namespace,
        };
        let call = CallFact {
            caller: u32::MAX,
            name: String::new(),
            kind: CallKind::Dynamic,
            receiver: Receiver::None,
            start: 0,
            end: 0,
            node_start: 0,
            node_end: 0,
        };
        look(&Engine {
            scheme: &self.0,
            ctx: &ctx,
            call: &call,
            depth: 0,
        })
    }
}

impl<S: Scheme> LanguageResolver for SchemeResolver<S> {
    fn language(&self) -> LanguageId {
        self.0.language()
    }

    fn version(&self) -> &'static str {
        self.0.version()
    }

    fn resolve(&self, ctx: &ResolutionContext<'_>, call: &CallFact) -> Outcome {
        Engine {
            scheme: &self.0,
            ctx,
            call,
            depth: 0,
        }
        .resolve()
    }

    fn implementations(&self, project: &ProjectIndex<'_>, target: &TargetRef) -> Vec<TargetRef> {
        let Some(file) = project.file(&target.path) else {
            return Vec::new();
        };
        let Some(method) = file.callable(target.key) else {
            return Vec::new();
        };
        let ctx = ResolutionContext {
            path: &target.path,
            file,
            project,
            namespace: &method.namespace,
        };
        // The engine looks from a call. This one stands for the place of the method itself.
        let call = CallFact {
            caller: method.key,
            name: method.name.clone(),
            kind: CallKind::Method,
            receiver: Receiver::SelfValue,
            start: method.start,
            end: method.end,
            node_start: method.start,
            node_end: method.end,
        };
        let engine = Engine {
            scheme: &self.0,
            ctx: &ctx,
            call: &call,
            depth: 0,
        };
        engine.implementations(method)
    }

    fn types(
        &self,
        project: &ProjectIndex<'_>,
        path: &str,
        namespace: &str,
        name: &str,
    ) -> Vec<TypeRef> {
        self.look(project, path, namespace, |there| {
            let found = there.visible_types(name).hits;
            found.iter().map(TypeHit::place).collect()
        })
    }

    fn types_below(&self, project: &ProjectIndex<'_>, ty: &TypeRef) -> Vec<TypeRef> {
        let file = project.file(&ty.path);
        let Some(fact) = file.and_then(|file| file.types.iter().find(|one| one.key == ty.key))
        else {
            return Vec::new();
        };
        self.look(project, &ty.path, &fact.namespace, |there| {
            let hit = TypeHit::new(&ty.path, fact, "declaration");
            let given = there.types_given(&hit);
            let below = there.subtypes(&hit);
            let mut all: Vec<_> = below.iter().chain(&given).map(TypeHit::place).collect();
            all.sort();
            all.dedup();
            all
        })
    }
}

/// Resolver used when a custom adapter has no matching resolver: everything stays unresolved.
pub(crate) struct UnresolvedResolver(pub LanguageId);

impl LanguageResolver for UnresolvedResolver {
    fn language(&self) -> LanguageId {
        self.0.clone()
    }

    fn version(&self) -> &'static str {
        "none"
    }

    fn resolve(&self, _ctx: &ResolutionContext<'_>, _call: &CallFact) -> Outcome {
        Outcome::Unresolved {
            rule: "no-resolver",
            explanation: "no resolver is registered for this language".into(),
        }
    }
}

const MAX_BASE_DEPTH: usize = 8;

/// `C` of `a.b.C`, `a::b::C` or `a\b\C`.
fn simple_name(name: &str) -> &str {
    name.rsplit(['.', ':', '\\']).next().unwrap_or(name)
}

/// Whether types of one language can be used in the other.
fn share_types(one: &LanguageId, other: &LanguageId) -> bool {
    let on_jvm = |language| matches!(language, &LanguageId::Java | &LanguageId::Kotlin);
    let is_script =
        |language| matches!(language, &LanguageId::JavaScript | &LanguageId::TypeScript);
    one == other || (on_jvm(one) && on_jvm(other)) || (is_script(one) && is_script(other))
}

struct Engine<'a, S: Scheme> {
    scheme: &'a S,
    ctx: &'a ResolutionContext<'a>,
    call: &'a CallFact,
    /// How many values were followed to get here.
    depth: usize,
}

/// A chain of calls that is longer is not followed.
const MAX_VALUE_DEPTH: usize = 16;

#[derive(Clone)]
struct TypeHit {
    path: String,
    ty: TypeFact,
    rule: &'static str,
    span: Option<SourceSpan>,
}

impl TypeHit {
    fn new(path: &str, ty: &TypeFact, rule: &'static str) -> Self {
        Self {
            path: path.to_owned(),
            ty: ty.clone(),
            rule,
            span: None,
        }
    }

    fn place(&self) -> TypeRef {
        TypeRef {
            path: self.path.clone(),
            key: self.ty.key,
        }
    }

    fn is(&self, other: &Self) -> bool {
        self.path == other.path && self.ty.key == other.ty.key
    }
}

fn unresolved(rule: &'static str, explanation: impl Into<String>) -> Outcome {
    Outcome::Unresolved {
        rule,
        explanation: explanation.into(),
    }
}

fn span_of(path: &str, start: u32, end: u32) -> SourceSpan {
    SourceSpan {
        path: path.to_owned(),
        start_byte: start,
        end_byte: end,
    }
}

fn ns_visible(call_ns: &str, target_ns: &str) -> bool {
    target_ns.is_empty()
        || call_ns == target_ns
        || ["::", "\\", "."]
            .iter()
            .any(|sep| call_ns.starts_with(&format!("{target_ns}{sep}")))
}

fn ns_matches_path(target_ns: &str, prefix: &[String]) -> bool {
    if prefix.is_empty() {
        return true;
    }
    let normalized = target_ns.replace(['\\', ':'], ".");
    let joined = prefix.join(".");
    let normalized = normalized.trim_matches('.').replace("..", ".");
    normalized == joined || normalized.ends_with(&format!(".{joined}"))
}

impl<S: Scheme> Engine<'_, S> {
    fn resolve(&self) -> Outcome {
        let file = self.ctx.file;
        let caller_range = self
            .caller()
            .map(|caller| (caller.node_start, caller.node_end))
            .unwrap_or((self.call.start, self.call.end));
        if file.overlaps_error(self.call.start, self.call.end)
            || file.overlaps_error(caller_range.0, caller_range.1)
        {
            return unresolved(
                "syntax-error-affected",
                "the call or its owner overlaps a syntax error; exact resolution is withheld",
            );
        }
        match self.call.kind {
            CallKind::Dynamic => unresolved(
                "dynamic-callee",
                "the callee is computed at runtime and has no static name",
            ),
            CallKind::Function => self.function(),
            CallKind::Constructor => self.constructor(),
            CallKind::Method | CallKind::Static => self.member(),
        }
    }
}

#[derive(Clone)]
struct VisibleTypes {
    hits: Vec<TypeHit>,
    external: Option<(String, SourceSpan)>,
}

enum Lexical {
    None,
    Callable(u32),
    Value,
}

fn dedupe_types(hits: &mut Vec<TypeHit>) {
    let mut seen = BTreeSet::new();
    hits.retain(|hit| seen.insert((hit.path.clone(), hit.ty.key)));
}

// ----- path helpers shared by schemes -----

/// Directory part of a root-relative path (`""` for root files).
pub(crate) fn dirname(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Joins `relative` onto `base_dir`, resolving `.` and `..`; `None` if it leaves the root.
pub(crate) fn join_normalized(base_dir: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').collect()
    };
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

pub(crate) fn project_span(path: &str, start: u32, end: u32) -> SourceSpan {
    span_of(path, start, end)
}
