//! Finding candidates: functions, methods, constructors and types by name, with the namespace and inheritance rules of the language.

use super::*;

use super::super::facts::*;
use crate::model::{CallableKind, SourceSpan};

impl<S: Scheme> Engine<'_, S> {
    pub(super) fn caller(&self) -> Option<&CallableFact> {
        self.ctx.file.callable(self.call.caller)
    }

    pub(super) fn call_namespace(&self) -> String {
        self.ctx.namespace.to_owned()
    }

    pub(super) fn lexical(&self, name: &str) -> Lexical {
        let file = self.ctx.file;
        let mut current = file.callable(self.call.caller);
        while let Some(callable) = current {
            if let Some(binding) = callable.locals.iter().find(|item| item.name == name) {
                return match binding.callable {
                    Some(key) => Lexical::Callable(key),
                    None => Lexical::Value,
                };
            }
            current = callable.parent.and_then(|parent| file.callable(parent));
        }
        match file.module_locals.iter().find(|item| item.name == name) {
            Some(binding) => match binding.callable {
                Some(key) => Lexical::Callable(key),
                None => Lexical::Value,
            },
            None => Lexical::None,
        }
    }

    /// A parameter or local of the callable, or of one around it.
    pub(super) fn local_binding(&self, name: &str) -> Option<&LocalBinding> {
        let file = self.ctx.file;
        let mut current = file.callable(self.call.caller);
        while let Some(callable) = current {
            if let Some(binding) = callable.locals.iter().find(|item| item.name == name) {
                return Some(binding);
            }
            current = callable.parent.and_then(|parent| file.callable(parent));
        }
        None
    }

    /// A value declared outside any callable and type.
    pub(super) fn module_binding(&self, name: &str) -> Option<&LocalBinding> {
        let mut bindings = self.ctx.file.module_locals.iter();
        bindings.find(|item| item.name == name)
    }

    // ----- declaration lookup -----

    pub(super) fn free_functions(
        &self,
        path: &str,
        name: &str,
        namespace: Option<&str>,
    ) -> Vec<TargetRef> {
        let Some(file) = self.ctx.project.file(path) else {
            return Vec::new();
        };
        let call_ns = self.call_namespace();
        file.callables
            .iter()
            .filter(|item| {
                item.parent.is_none()
                    && item.container.is_none()
                    && matches!(item.kind, CallableKind::Function | CallableKind::Closure)
                    && item.name == name
                    && match namespace {
                        Some(ns) => item.namespace == ns,
                        None if path == self.ctx.path => ns_visible(&call_ns, &item.namespace),
                        None => true,
                    }
            })
            .map(|item| TargetRef {
                path: path.to_owned(),
                key: item.key,
            })
            .collect()
    }

    pub(super) fn methods(&self, path: &str, ty: &TypeFact, name: &str) -> Vec<TargetRef> {
        self.members(path, ty, |one| {
            let kinds = [
                CallableKind::Function,
                CallableKind::Method,
                CallableKind::Constructor,
            ];
            one.name == name && kinds.contains(&one.kind)
        })
    }

    pub(super) fn constructors(&self, path: &str, ty: &TypeFact) -> Vec<TargetRef> {
        self.members(path, ty, |one| one.kind == CallableKind::Constructor)
    }

    /// What is declared in a type, in all files that have something of it.
    fn members(
        &self,
        path: &str,
        ty: &TypeFact,
        is_wanted: impl Fn(&CallableFact) -> bool,
    ) -> Vec<TargetRef> {
        let mut out = Vec::new();
        let mut add = |from: &str, is_its: &dyn Fn(&CallableFact) -> bool| {
            let callables = self.ctx.project.file(from).map(|file| &file.callables);
            let members = callables.into_iter().flatten().filter(|one| {
                one.parent.is_none()
                    && one.container.as_deref() == Some(ty.name.as_str())
                    && is_wanted(one)
                    && is_its(one)
            });
            out.extend(members.map(|one| TargetRef {
                path: from.to_owned(),
                key: one.key,
            }));
        };
        let in_namespace = |one: &CallableFact| one.namespace == ty.namespace;
        let mut files = self.scheme.related_files(self.ctx, path);
        for part in self.parts(path, ty) {
            if !files.contains(&part.path) {
                files.push(part.path);
            }
        }
        for file in &files {
            add(file, &in_namespace);
        }
        let elsewhere = self.ctx.project.members.get(ty.name.as_str());
        for other in elsewhere.into_iter().flatten() {
            match self.scheme.members_elsewhere() {
                Elsewhere::Nowhere => {}
                Elsewhere::SameFolder => {
                    if *other != path && dirname(other) == dirname(path) {
                        add(other, &in_namespace);
                    }
                }
                Elsewhere::WhereVisible => add(other, &|one| {
                    let is_known = *other == path && in_namespace(one);
                    !is_known && self.sees(other, &one.namespace, path, ty)
                }),
            }
        }
        out
    }

    /// Whether the name of this type means this type in another place.
    fn sees(&self, from: &str, namespace: &str, path: &str, ty: &TypeFact) -> bool {
        let is_it = |hit: &TypeHit| hit.path == path && hit.ty.key == ty.key;
        self.seen_from(from, namespace, |there| {
            there.visible_types(&ty.name).hits.iter().any(is_it)
        })
        .unwrap_or(false)
    }

    /// The other declarations that are the same type.
    fn parts(&self, path: &str, ty: &TypeFact) -> Vec<TypeHit> {
        if !self.scheme.types_have_parts() {
            return Vec::new();
        }
        let named = self.ctx.project.types.get(ty.name.as_str());
        let others = named.into_iter().flatten().filter(|(other, one)| {
            one.namespace == ty.namespace
                && (*other, one.key) != (path, ty.key)
                && self.share_types(other, path)
        });
        others
            .map(|(path, ty)| TypeHit::new(path, ty, "other-part"))
            .collect()
    }

    /// A type with its other parts.
    pub(super) fn whole(&self, hit: &TypeHit) -> Vec<TypeHit> {
        let mut all = vec![hit.clone()];
        all.extend(self.parts(&hit.path, &hit.ty));
        all
    }

    fn share_types(&self, one: &str, other: &str) -> bool {
        let language = |path| self.ctx.project.file(path).map(|file| &file.language);
        let languages = language(one).zip(language(other));
        languages.is_some_and(|(one, other)| share_types(one, other))
    }

    pub(super) fn types_in(
        &self,
        path: &str,
        name: &str,
        namespace: Option<&str>,
        rule: &'static str,
        span: Option<SourceSpan>,
    ) -> Vec<TypeHit> {
        let Some(file) = self.ctx.project.file(path) else {
            return Vec::new();
        };
        file.types
            .iter()
            .filter(|item| item.name == name && namespace.is_none_or(|ns| item.namespace == ns))
            .map(|item| TypeHit {
                path: path.to_owned(),
                ty: item.clone(),
                rule,
                span: span.clone(),
            })
            .collect()
    }

    /// Types visible by simple name from the call site.
    pub(super) fn visible_types(&self, name: &str) -> VisibleTypes {
        let seen = &self.ctx.project.types_seen;
        self.once(seen, name, || self.find_visible_types(name))
    }

    /// What an import of this file brings for the name.
    pub(super) fn named_import(&self, name: &str) -> ImportLookup {
        let seen = &self.ctx.project.imports_seen;
        self.once(seen, name, || self.scheme.named_import(self.ctx, name))
    }

    /// Many calls of a file ask for the same names.
    fn once<T: Clone>(&self, seen: &Seen<T>, name: &str, find: impl FnOnce() -> T) -> T {
        let key = (
            self.ctx.path.to_owned(),
            self.ctx.namespace.to_owned(),
            name.to_owned(),
        );
        let known = || seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = known().get(&key) {
            return known.clone();
        }
        let found = find();
        known().insert(key, found.clone());
        found
    }

    fn find_visible_types(&self, name: &str) -> VisibleTypes {
        let mut hits = Vec::new();
        let call_ns = self.call_namespace();
        for hit in self.types_in(self.ctx.path, name, None, "same-file-lexical", None) {
            if ns_visible(&call_ns, &hit.ty.namespace) {
                hits.push(hit);
            }
        }
        if !hits.is_empty() && !self.scheme.types_may_reopen() {
            return VisibleTypes {
                hits,
                external: None,
            };
        }
        let lookup = self.scheme.type_import(self.ctx, name);
        if hits.is_empty() {
            for import in &lookup.hits {
                if import.via_type.is_none() {
                    hits.extend(self.types_in(
                        &import.path,
                        &import.member,
                        import.namespace.as_deref(),
                        import.rule,
                        Some(import.span.clone()),
                    ));
                }
            }
            if !hits.is_empty() && !self.scheme.types_may_reopen() {
                return VisibleTypes {
                    hits,
                    external: None,
                };
            }
        }
        for peer in self.scheme.peers(self.ctx) {
            hits.extend(self.types_in(
                &peer.path,
                name,
                peer.namespace.as_deref(),
                peer.rule,
                peer.span.clone(),
            ));
        }
        dedupe_types(&mut hits);
        VisibleTypes {
            hits,
            external: lookup.external,
        }
    }

    /// Types reached through a qualifier path (`ns::Type`, `pkg.Type`, `Alias.Type`).
    pub(super) fn qualified_types(&self, prefix: &[String], name: &str) -> VisibleTypes {
        let mut hits = Vec::new();
        let module = self.scheme.module_alias(self.ctx, prefix);
        for hit in &module.hits {
            hits.extend(self.types_in(
                &hit.path,
                name,
                hit.namespace.as_deref(),
                hit.rule,
                Some(hit.span.clone()),
            ));
        }
        if hits.is_empty() {
            for (path, file) in self.ctx.project.files() {
                if file.language != self.ctx.file.language {
                    continue;
                }
                for hit in self.types_in(path, name, None, "qualified-namespace", None) {
                    if ns_matches_path(&hit.ty.namespace, prefix) && !hit.ty.namespace.is_empty() {
                        hits.push(hit);
                    }
                }
            }
        }
        dedupe_types(&mut hits);
        VisibleTypes {
            hits,
            external: module.external,
        }
    }

    /// Looks at names the way another file sees them, with the imports that are written there.
    pub(super) fn seen_from<R>(
        &self,
        path: &str,
        namespace: &str,
        look: impl FnOnce(&Engine<'_, S>) -> R,
    ) -> Option<R> {
        let ctx = ResolutionContext {
            path,
            file: self.ctx.project.file(path)?,
            project: self.ctx.project,
            namespace,
        };
        Some(look(&Engine {
            scheme: self.scheme,
            ctx: &ctx,
            call: self.call,
            depth: self.depth,
        }))
    }

    pub(super) fn base_types(&self, hit: &TypeHit) -> Vec<TypeHit> {
        let mut found = Vec::new();
        for part in self.whole(hit) {
            for base in &part.ty.bases {
                found.extend(self.base_named(&part.path, &part.ty.namespace, base));
            }
        }
        let given = self.ctx.project.given_by_type.get(hit.ty.name.as_str());
        for (path, given) in given.into_iter().flatten() {
            if self.sees(path, &given.namespace, &hit.path, &hit.ty) {
                found.extend(self.base_named(path, &given.namespace, &given.base));
            }
        }
        dedupe_types(&mut found);
        found
    }

    /// The type that is named as a base in this place. Empty when it can be more than one.
    fn base_named(&self, path: &str, namespace: &str, base: &str) -> Vec<TypeHit> {
        let simple = simple_name(base);
        self.seen_from(path, namespace, |there| {
            let mut found = there.types_in(path, simple, None, "base-type", None);
            if found.is_empty() {
                found = there.visible_types(simple).hits;
            }
            let is_part = |one: &TypeHit| {
                there.scheme.types_have_parts() && one.ty.namespace == found[0].ty.namespace
            };
            if found.len() > 1 && !found.iter().all(is_part) {
                found.clear();
            }
            found.truncate(1);
            found
        })
        .unwrap_or_default()
    }

    /// The methods with this name of the type, or of the nearest types above it, and the types that have them.
    fn inherited(&self, hit: &TypeHit, name: &str) -> (Vec<TypeHit>, Vec<TargetRef>) {
        let mut level = vec![hit.clone()];
        for _ in 0..=MAX_BASE_DEPTH {
            let mut owners = Vec::new();
            let mut targets = Vec::new();
            for ty in &level {
                let own = self.methods(&ty.path, &ty.ty, name);
                if !own.is_empty() {
                    owners.push(ty.clone());
                    targets.extend(own);
                }
            }
            if !targets.is_empty() {
                return (owners, targets);
            }
            level = level.iter().flat_map(|ty| self.base_types(ty)).collect();
            dedupe_types(&mut level);
            if level.is_empty() {
                break;
            }
        }
        (Vec::new(), Vec::new())
    }

    /// Declarations that may run for `name` on an instance of `hit`, following inheritance.
    pub(super) fn dispatch(&self, hit: &TypeHit, name: &str, exact: bool) -> Vec<TargetRef> {
        let (mut owners, mut targets) = self.inherited(hit, name);
        if !exact {
            for sub in self.subtypes(hit).iter() {
                targets.extend(self.methods(&sub.path, &sub.ty, name));
            }
            if hit.ty.kind == TypeKind::Trait {
                owners.push(hit.clone());
                dedupe_types(&mut owners);
                for owner in &owners {
                    targets.extend(self.methods_given(owner, name));
                }
            }
        }
        targets.sort();
        targets.dedup();
        targets
    }

    /// Where types get this base outside of their declaration.
    fn given(&self, base: &TypeHit) -> Vec<(&str, &ImplementsFact)> {
        let named = self.ctx.project.given_by_base.get(base.ty.name.as_str());
        let named = named.into_iter().flatten().copied();
        named
            .filter(|(path, given)| self.means(path, &given.namespace, base))
            .collect()
    }

    /// The types that get this base outside of their declaration. Those of the workspace.
    pub(super) fn types_given(&self, base: &TypeHit) -> Vec<TypeHit> {
        let types = |(path, given): (&str, &ImplementsFact)| {
            self.seen_from(path, &given.namespace, |there| {
                there.visible_types(simple_name(&given.ty)).hits
            })
        };
        self.given(base)
            .into_iter()
            .filter_map(types)
            .flatten()
            .collect()
    }

    /// The methods in the blocks that give types this base.
    fn methods_given(&self, base: &TypeHit, name: &str) -> Vec<TargetRef> {
        let mut found = Vec::new();
        for (path, given) in self.given(base) {
            let callables = self.ctx.project.file(path).map(|file| &file.callables);
            let methods = callables.into_iter().flatten().filter(|one| {
                one.name == name
                    && one.parent.is_none()
                    && given.node_start <= one.node_start
                    && one.node_end <= given.node_end
            });
            found.extend(methods.map(|one| TargetRef {
                path: path.to_owned(),
                key: one.key,
            }));
        }
        found
    }

    /// Every type below this one, however far.
    pub(super) fn subtypes(&self, hit: &TypeHit) -> Arc<[TypeHit]> {
        self.ctx.project.below(hit, || {
            if !self.scheme.implements_by_methods() {
                return self.find_subtypes(hit);
            }
            // A type that is embedded in another one is not a base of it: nobody can use the other one in its place.
            if hit.ty.kind != TypeKind::Interface {
                return Vec::new();
            }
            self.types_with_methods_of(hit)
        })
    }

    fn find_subtypes(&self, hit: &TypeHit) -> Vec<TypeHit> {
        let mut found = vec![hit.clone()];
        let mut next = 0;
        while let Some(above) = found.get(next).cloned() {
            next += 1;
            for (path, ty) in self.ctx.project.naming_as_base(&above.ty.name) {
                let one = TypeHit::new(path, ty, "subtype");
                let is_new = !found.iter().any(|known| known.is(&one));
                if is_new
                    && self.share_types(path, &above.path)
                    && self.means(path, &ty.namespace, &above)
                {
                    found.push(one);
                }
            }
        }
        found.remove(0);
        found
    }

    /// Whether the name of this base means it in another place, and not another type with the same name. When that file does
    /// not tell, the name has to do.
    fn means(&self, path: &str, namespace: &str, base: &TypeHit) -> bool {
        let is_base = |hit: &TypeHit| {
            // One type can be written in several files, such as a partial class.
            hit.is(base) || (!hit.ty.namespace.is_empty() && hit.ty.namespace == base.ty.namespace)
        };
        self.seen_from(path, namespace, |there| {
            let seen = there.visible_types(&base.ty.name);
            seen.hits.iter().any(is_base) || (seen.hits.is_empty() && seen.external.is_none())
        })
        .unwrap_or(false)
    }

    /// The types that have every method of this interface, as Go wants it.
    fn types_with_methods_of(&self, interface: &TypeHit) -> Vec<TypeHit> {
        let mut asked: Vec<&CallableFact> = Vec::new();
        let mut level = vec![interface.clone()];
        for _ in 0..=MAX_BASE_DEPTH {
            for ty in &level {
                let methods = self.members(&ty.path, &ty.ty, |one| one.declared_only);
                asked.extend(methods.iter().filter_map(|method| self.callable(method)));
            }
            level = level.iter().flat_map(|ty| self.base_types(ty)).collect();
        }
        let folder = dirname(&interface.path);
        let fits = |path: &str, asked: &CallableFact, one: &CallableFact| {
            let is_public = asked.name.starts_with(char::is_uppercase);
            !one.declared_only
                && takes(one) == takes(asked)
                && (is_public || dirname(path) == folder)
        };
        let mut found: Vec<TypeHit> = Vec::new();
        for method in &asked {
            let named = self.ctx.project.methods.get(method.name.as_str());
            for (path, one) in named.into_iter().flatten() {
                let Some(container) = one.container.as_ref().filter(|_| fits(path, method, one))
                else {
                    continue;
                };
                let named = self.ctx.project.types.get(container.as_str());
                let is_its = |(other, ty): &&(&str, &TypeFact)| {
                    dirname(other) == dirname(path) && ty.namespace == one.namespace
                };
                if let Some((path, ty)) = named.into_iter().flatten().find(is_its) {
                    found.push(TypeHit::new(path, ty, "subtype"));
                }
            }
        }
        dedupe_types(&mut found);
        found.retain(|ty| {
            asked.iter().all(|method| {
                let (_, own) = self.inherited(ty, &method.name);
                let mut own = own
                    .iter()
                    .filter_map(|one| Some((&one.path, self.callable(one)?)));
                own.any(|(path, one)| fits(path, method, one))
            })
        });
        found
    }

    pub(super) fn callable(&self, target: &TargetRef) -> Option<&CallableFact> {
        self.ctx.project.file(&target.path)?.callable(target.key)
    }

    pub(super) fn implementations(&self, method: &CallableFact) -> Vec<TargetRef> {
        let Some(own) = self
            .enclosing_type()
            .filter(|_| method.kind == CallableKind::Method)
        else {
            return Vec::new();
        };
        let below = self.subtypes(&own);
        let mut all: Vec<_> = below
            .iter()
            .flat_map(|ty| self.methods(&ty.path, &ty.ty, &method.name))
            .collect();
        if own.ty.kind == TypeKind::Trait {
            all.extend(self.methods_given(&own, &method.name));
        }
        all.sort();
        all.dedup();
        // Overloads have the same name. An override takes as many parameters, if the language counts them.
        let fits = |target: &TargetRef| {
            let found = self.callable(target);
            found.is_some_and(|found| takes(found) == takes(method))
        };
        if all.iter().any(fits) {
            all.retain(fits);
        }
        all
    }

    // ----- outcomes -----

    pub(super) fn targets_outcome(
        &self,
        mut targets: Vec<TargetRef>,
        rule: &'static str,
        what: &str,
        span: Option<SourceSpan>,
    ) -> Option<Outcome> {
        targets.sort();
        targets.dedup();
        match targets.len() {
            0 => None,
            1 => Some(Outcome::Resolved {
                target: targets.remove(0),
                rule,
                explanation: format!("resolved {what} to its single matching definition"),
                span,
            }),
            count => Some(Outcome::Possible {
                targets,
                rule,
                explanation: format!(
                    "{what} matches {count} definitions (overloads, redefinitions, or overriding \
                     subtypes); none is chosen"
                ),
                span,
            }),
        }
    }

    pub(super) fn external_outcome(
        &self,
        external: Option<(String, SourceSpan)>,
    ) -> Option<Outcome> {
        external.map(|(module, span)| Outcome::External {
            name: module.clone(),
            rule: "external-import",
            explanation: format!(
                "`{}` is imported from `{module}`, which is outside the analysed workspace",
                self.call.name
            ),
            span: Some(span),
        })
    }
}

/// How many parameters it has.
fn takes(one: &CallableFact) -> usize {
    one.locals.iter().filter(|local| local.is_param).count()
}
