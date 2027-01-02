//! Where a name leads to, for someone who clicks on it.
//!
//! [`crate::CallGraph`] resolves every call of a workspace, which takes most of its time. A click asks about one, so the index
//! only keeps the facts of each file and resolves what it is asked. It reads nothing itself: whoever has it gives it the text,
//! which can be one that is not saved yet.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::adapters::{
    language_for, AdapterRegistry, CallFact, CallKind, CallableFact, ExtractedFile,
    LanguageResolver, Outcome, ProjectIndex, ResolutionContext, TargetRef, TypeKind, TypeRef,
};
use crate::api::CallGraphError;
use crate::model::{CallableKind, LanguageId};

/// A method or type that a click can lead to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub path: String,
    /// The type that has it. `None` for a type, and for a function outside of types.
    pub container: Option<String>,
    pub name: String,
    /// Where its name begins.
    pub start_byte: u32,
    /// It has no body, as in an interface.
    pub declared_only: bool,
    /// The framework is told to use this one, and not the others.
    pub wired: bool,
}

/// The facts of every file, by its path. See the module.
pub struct CodeIndex {
    adapters: AdapterRegistry,
    files: BTreeMap<String, Arc<ExtractedFile>>,
}

/// The place where someone clicks.
struct Place<'a> {
    path: &'a str,
    file: &'a ExtractedFile,
    offset: u32,
    resolver: &'a dyn LanguageResolver,
    project: ProjectIndex<'a>,
}

impl Default for CodeIndex {
    fn default() -> Self {
        Self {
            adapters: AdapterRegistry::builtin(),
            files: BTreeMap::new(),
        }
    }
}

impl CodeIndex {
    /// Whether the index knows enough about the language of this file: what implements a type, and which type a field has.
    pub fn covers(path: &str) -> bool {
        language_for(path).is_some_and(|language| {
            matches!(
                language,
                LanguageId::Java
                    | LanguageId::Kotlin
                    | LanguageId::CSharp
                    | LanguageId::Php
                    | LanguageId::Python
                    | LanguageId::Cpp
                    | LanguageId::TypeScript
                    | LanguageId::JavaScript
                    | LanguageId::Go
                    | LanguageId::Rust
            )
        })
    }

    /// Reads the facts of a file, without keeping them. So several files can be read at once.
    pub fn read(&self, path: &str, text: &str) -> Result<Arc<ExtractedFile>, CallGraphError> {
        let adapter = self.adapters.adapter_for_path(path).ok_or_else(|| {
            CallGraphError::InvalidRequest(format!("no adapter reads the language of {path}"))
        })?;
        adapter.extract(path, text).map(Arc::new)
    }

    /// Keeps the facts of a file, in place of those it had.
    pub fn insert(&mut self, path: String, facts: Arc<ExtractedFile>) {
        self.files.insert(path, facts);
    }

    pub fn remove(&mut self, path: &str) {
        self.files.remove(path);
    }

    /// Where the name at this byte leads to: from a call to everything that it may run, from a method to what implements or
    /// overrides it, and from a type to its declaration, or from there to the types below it. What has code comes first, and
    /// of that what a framework is told to use. Empty when nothing is known for sure.
    pub fn destinations(&self, path: &str, offset: u32, name: &str) -> Vec<Destination> {
        let Some(place) = self.place(path, offset) else {
            return Vec::new();
        };
        let calls = &place.file.calls;
        let is_here = |start: u32, end: u32| (start..=end).contains(&offset);
        let call = calls.iter().find(|call| is_here(call.start, call.end));
        if let Some(call) = call {
            let targets = place.targets(call);
            // The name of a type is also there when it is created.
            let can_be_type = matches!(call.kind, CallKind::Constructor | CallKind::Function);
            if !targets.is_empty() || !can_be_type {
                return self.methods(&place, &targets, None);
            }
        }
        let methods = &place.file.callables;
        let is_method =
            |one: &&CallableFact| one.kind == CallableKind::Method && is_here(one.start, one.end);
        if let Some(method) = methods.iter().find(is_method) {
            let target = TargetRef {
                path: path.to_owned(),
                key: method.key,
            };
            let below = place.resolver.implementations(&place.project, &target);
            return self.methods(&place, &below, method.container.as_deref());
        }
        let mut types = place.file.types.iter();
        let own = types.find(|ty| is_here(ty.start, ty.end));
        let found = match own {
            Some(ty) => {
                let own = TypeRef {
                    path: path.to_owned(),
                    key: ty.key,
                };
                place.resolver.types_below(&place.project, &own)
            }
            None => place.types_named(name),
        };
        let found = found.iter().filter_map(|ty| self.type_at(ty)).collect();
        self.ranked(&place, found, own.map(|ty| ty.name.as_str()))
    }

    fn place<'a>(&'a self, path: &'a str, offset: u32) -> Option<Place<'a>> {
        let file = self.files.get(path)?;
        let files = self.files.iter();
        Some(Place {
            path,
            file,
            offset,
            resolver: self.adapters.resolver_for(&file.language)?,
            project: ProjectIndex::new(files.map(|(path, file)| (path.as_str(), file.as_ref()))),
        })
    }

    fn methods(
        &self,
        place: &Place<'_>,
        targets: &[TargetRef],
        clicked: Option<&str>,
    ) -> Vec<Destination> {
        let found = targets.iter().filter_map(|target| {
            let callable = self.files.get(&target.path)?.callable(target.key)?;
            Some(Destination {
                path: target.path.clone(),
                container: callable.container.clone(),
                name: callable.name.clone(),
                start_byte: callable.start,
                declared_only: callable.declared_only,
                wired: false,
            })
        });
        self.ranked(place, found.collect(), clicked)
    }

    fn type_at(&self, ty: &TypeRef) -> Option<Destination> {
        let types = &self.files.get(&ty.path)?.types;
        let found = types.iter().find(|one| one.key == ty.key)?;
        Some(Destination {
            path: ty.path.clone(),
            container: None,
            name: found.name.clone(),
            start_byte: found.start,
            declared_only: matches!(found.kind, TypeKind::Interface | TypeKind::Trait),
            wired: false,
        })
    }

    /// The best first. `clicked` is the type that was clicked on, when it is not among those that were found.
    fn ranked(
        &self,
        place: &Place<'_>,
        found: Vec<Destination>,
        clicked: Option<&str>,
    ) -> Vec<Destination> {
        let types = found.iter().map(Destination::ty);
        let asked: Vec<String> = types.chain(clicked).map(str::to_owned).collect();
        let level = |one: &Destination| self.wiring(place, one, &asked);
        let mut found: Vec<_> = found.into_iter().map(|one| (level(&one), one)).collect();
        found.sort_by(|(level, one), (other_level, other)| {
            let order = |level: u8, one: &Destination| (one.declared_only, Reverse(level));
            order(*level, one)
                .cmp(&order(*other_level, other))
                .then_with(|| one.path.cmp(&other.path))
                .then(one.start_byte.cmp(&other.start_byte))
        });
        let code = found.iter().filter(|(_, one)| !one.declared_only);
        let levels: Vec<u8> = code.map(|(level, _)| *level).collect();
        let best = levels.iter().copied().max().unwrap_or_default();
        // It says nothing when all of them are.
        let is_choice = levels.iter().any(|level| *level < best);
        let mark = |(level, mut one): (u8, Destination)| {
            one.wired = is_choice && level == best && !one.declared_only;
            one
        };
        found.into_iter().map(mark).collect()
    }

    /// 2 when a framework is told to use this for one of the types that were asked for, 1 when it is only offered to it.
    fn wiring(&self, place: &Place<'_>, one: &Destination, asked: &[String]) -> u8 {
        let ty = one.ty();
        let mut best = 0;
        for (path, file) in &self.files {
            for wired in file.wired.iter().filter(|wired| wired.implementation == ty) {
                let level = match &wired.service {
                    Some(service) if asked.contains(service) => 2,
                    Some(_) => continue,
                    None => 1,
                };
                let Some(resolver) = self.adapters.resolver_for(&file.language) else {
                    continue;
                };
                let (project, name) = (&place.project, &wired.implementation);
                let named = resolver.types(project, path, &wired.namespace, name);
                if level > best && (named.is_empty() || named.iter().any(|ty| ty.path == one.path))
                {
                    best = level;
                }
            }
        }
        best
    }
}

impl Destination {
    /// The type that it is, or that has it.
    fn ty(&self) -> &str {
        self.container.as_ref().unwrap_or(&self.name)
    }
}

impl Place<'_> {
    /// Everything that this call may run.
    fn targets(&self, call: &CallFact) -> Vec<TargetRef> {
        let caller = self.file.callable(call.caller);
        let ctx = ResolutionContext {
            path: self.path,
            file: self.file,
            project: &self.project,
            namespace: caller.map_or("", |caller| caller.namespace.as_str()),
        };
        match self.resolver.resolve(&ctx, call) {
            Outcome::Resolved { target, .. } => vec![target],
            Outcome::Possible { targets, .. } => targets,
            Outcome::Unresolved { .. } | Outcome::External { .. } => Vec::new(),
        }
    }

    /// The types that this name means here, unless it is the name of a local.
    fn types_named(&self, name: &str) -> Vec<TypeRef> {
        let around = self.file.callables.iter().filter(|one| {
            one.node_start <= self.offset
                && self.offset <= one.node_end
                && one.kind != CallableKind::Synthetic
        });
        let around: Vec<_> = around.collect();
        let mut locals = around.iter().flat_map(|one| &one.locals);
        if locals.any(|local| local.name == name) {
            return Vec::new();
        }
        let inner = around.iter().max_by_key(|one| one.node_start);
        let types = self.file.types.iter();
        let before = types.rev().find(|ty| ty.key <= self.offset);
        let namespace = inner
            .map(|one| one.namespace.as_str())
            .or(before.map(|ty| ty.namespace.as_str()))
            .or(self.file.package.as_deref());
        let namespace = namespace.unwrap_or_default();
        self.resolver
            .types(&self.project, self.path, namespace, name)
    }
}
