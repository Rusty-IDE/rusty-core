//! Resolving member calls by what the receiver is: `self`, `super`, a path or a typed local.

use super::*;

use super::super::facts::*;
use crate::model::CallableKind;

impl<S: Scheme> Engine<'_, S> {
    pub(super) fn enclosing_type(&self) -> Option<TypeHit> {
        let caller = self.caller()?;
        let container = caller.container.clone()?;
        self.types_in(
            self.ctx.path,
            &container,
            Some(caller.namespace.as_str()),
            "same-file-lexical",
            None,
        )
        .into_iter()
        .next()
        .or_else(|| {
            self.types_in(self.ctx.path, &container, None, "same-file-lexical", None)
                .into_iter()
                .next()
        })
        // The methods of a type may be in another file than the type, as in C++.
        .or_else(|| self.visible_types(&container).hits.into_iter().next())
    }

    /// The field of this type, or of one above it, and the type that declares it.
    fn field(&self, owner: &TypeHit, name: &str) -> Option<(TypeHit, FieldFact)> {
        let mut level = vec![owner.clone()];
        for _ in 0..=MAX_BASE_DEPTH {
            for ty in level.iter().flat_map(|ty| self.whole(ty)) {
                if let Some(field) = ty.ty.fields.iter().find(|field| field.name == name) {
                    return Some((ty.clone(), field.clone()));
                }
            }
            level = level.iter().flat_map(|ty| self.base_types(ty)).collect();
        }
        None
    }

    /// What is at the end of these fields, seen from an object of type `owner`.
    fn through_fields(&self, owner: &TypeHit, fields: &[String]) -> Option<Typed> {
        let (first, rest) = fields.split_first()?;
        let (holder, field) = self.field(owner, first)?;
        // The name of its type means what it means where the field is written.
        let visible = self.seen_from(&holder.path, &holder.ty.namespace, |there| {
            there.types_named(&field.ty)
        })?;
        if rest.is_empty() {
            return Some(Typed {
                name: field.ty,
                exact: field.ty_exact,
                visible,
            });
        }
        self.through_fields(visible.hits.first()?, rest)
    }

    /// The type of the value that something is called on. `None` when it is not written anywhere.
    fn type_of(&self, value: &Receiver) -> Option<Typed> {
        match value {
            Receiver::SelfValue => self.enclosing_type().map(Typed::one),
            Receiver::SelfPath(fields) => self.through_fields(&self.enclosing_type()?, fields),
            Receiver::Path(path) => self.type_of_path(path),
            Receiver::ResultOf { start, end, fields } => {
                let calls = &self.ctx.file.calls;
                // They are in the order in which they begin.
                let first = calls.partition_point(|call| call.node_start < *start);
                let mut here = calls[first..]
                    .iter()
                    .take_while(|call| call.node_start == *start);
                let typed = self.type_of_result(here.find(|call| call.node_end == *end)?)?;
                if fields.is_empty() {
                    return Some(typed);
                }
                self.through_fields(typed.visible.hits.first()?, fields)
            }
            Receiver::None | Receiver::Super | Receiver::Expr => None,
        }
    }

    /// The type of `a.b`, where `a` is a local, or a field that can be seen without `this`.
    fn type_of_path(&self, path: &[String]) -> Option<Typed> {
        let (root, fields) = path.split_first()?;
        let binding = self.local_binding(root);
        if binding.is_none() && self.scheme.bare_name_sees_fields() {
            let own = self.enclosing_type();
            let typed = own.and_then(|own| self.through_fields(&own, path));
            if typed.is_some() {
                return typed;
            }
        }
        let typed = self.type_of_binding(binding.or_else(|| self.module_binding(root))?)?;
        if fields.is_empty() {
            return Some(typed);
        }
        self.through_fields(typed.visible.hits.first()?, fields)
    }

    fn type_of_binding(&self, binding: &LocalBinding) -> Option<Typed> {
        if let Some(ty) = &binding.ty {
            return Some(Typed {
                visible: self.types_named(ty),
                name: ty.clone(),
                exact: binding.ty_exact,
            });
        }
        self.deeper(self.call)?.type_of(binding.value.as_ref()?)
    }

    /// Looks at another call of the same file. `None` when that goes on for too long, as in a circle.
    fn deeper<'c>(&'c self, call: &'c CallFact) -> Option<Engine<'c, S>> {
        (self.depth < MAX_VALUE_DEPTH).then(|| Engine {
            scheme: self.scheme,
            ctx: self.ctx,
            call,
            depth: self.depth + 1,
        })
    }

    /// The type of what a call gives back. Each call in a chain asks for the one before, so what is known is kept.
    fn type_of_result(&self, call: &CallFact) -> Option<Typed> {
        let key = (self.ctx.path.to_owned(), call.node_start, call.node_end);
        let results = &self.ctx.project.results;
        let known = || results.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(typed) = known().get(&key) {
            return Some(typed.clone());
        }
        let found = self.find_type_of_result(call)?;
        known().insert(key, found.clone());
        Some(found)
    }

    fn find_type_of_result(&self, call: &CallFact) -> Option<Typed> {
        let there = self.deeper(call)?;
        // Without the type of the call before, this one cannot be found either.
        if matches!(call.receiver, Receiver::ResultOf { .. }) {
            there.type_of(&call.receiver)?;
        }
        let created = |visible: VisibleTypes| {
            (!visible.hits.is_empty()).then(|| Typed {
                name: call.name.clone(),
                exact: true,
                visible,
            })
        };
        if call.kind == CallKind::Constructor {
            return created(match &call.receiver {
                Receiver::Path(prefix) => there.qualified_types(prefix, &call.name),
                _ => there.visible_types(&call.name),
            });
        }
        let targets = match there.resolve() {
            Outcome::Resolved { target, .. } => vec![target],
            Outcome::Possible { targets, .. } => targets,
            Outcome::Unresolved { .. } | Outcome::External { .. } => Vec::new(),
        };
        let Some(first) = targets.first().and_then(|target| self.callable(target)) else {
            let constructs = self.scheme.bare_type_call() == BareTypeCall::Construct;
            if call.kind == CallKind::Function && constructs {
                return created(there.visible_types(&call.name));
            }
            if !self.scheme.hands_on(&call.name) {
                return None;
            }
            return there.type_of(&call.receiver);
        };
        if first.kind == CallableKind::Constructor {
            return created(there.visible_types(first.container.as_ref()?));
        }
        // An implementation can promise more than the interface does, but any of them may run.
        let all = targets
            .iter()
            .filter_map(|target| Some((target, self.callable(target)?)));
        let all = all.filter(|(_, one)| one.returns.is_some());
        let (target, one) = all.max_by_key(|(_, one)| one.declared_only)?;
        let returns = one.returns.as_ref()?;
        let is_itself = matches!(returns.as_str(), "Self" | "self" | "static" | "this");
        let name = if is_itself {
            one.container.clone()?
        } else {
            returns.clone()
        };
        let look = |there: &Engine<'_, S>| there.types_named(&name);
        let visible = self.seen_from(&target.path, &one.namespace, look)?;
        Some(Typed {
            name,
            exact: false,
            visible,
        })
    }

    /// `this.a.b.f()`.
    pub(super) fn own_field_member(&self, fields: &[String], name: &str) -> Outcome {
        match self.type_of(&self.call.receiver) {
            Some(typed) => self.member_of(typed, name),
            None => unresolved(
                "dynamic-receiver",
                format!("no type is written for the field `{}`", fields.join(".")),
            ),
        }
    }

    /// `make().f()`.
    pub(super) fn result_member(&self, name: &str) -> Outcome {
        match self.type_of(&self.call.receiver) {
            Some(typed) => self.member_of(typed, name),
            None => unresolved(
                "dynamic-receiver",
                "the receiver is what a call gives back, and its type is not known",
            ),
        }
    }

    /// `a.b.f()`, where `a` is a local or a field that can be seen without `this`.
    fn value_member(&self, path: &[String], name: &str) -> Option<Outcome> {
        if let Some(typed) = self.type_of_path(path) {
            return Some(self.member_of(typed, name));
        }
        let [root] = path else {
            return None;
        };
        let binding = self
            .local_binding(root)
            .or_else(|| self.module_binding(root))?;
        Some(unresolved(
            "dynamic-receiver",
            format!(
                "`{}` is a local with no statically known type",
                binding.name
            ),
        ))
    }

    pub(super) fn self_member(&self, name: &str) -> Outcome {
        let Some(hit) = self.enclosing_type() else {
            return unresolved(
                "self-outside-type",
                "`self`/`this` is used where no enclosing type is known",
            );
        };
        let targets = self.dispatch(&hit, name, false);
        self.targets_outcome(
            targets,
            "self-method",
            &format!("`{name}` on `{}`", hit.ty.name),
            None,
        )
        .unwrap_or_else(|| {
            unresolved(
                "method-not-in-type",
                format!(
                    "`{name}` is not declared on `{}` or its workspace base types; mixins, \
                     dynamic members, or external bases are not modelled",
                    hit.ty.name
                ),
            )
        })
    }

    pub(super) fn super_member(&self, name: &str) -> Outcome {
        let Some(hit) = self.enclosing_type() else {
            return unresolved(
                "self-outside-type",
                "`super` is used where no enclosing type is known",
            );
        };
        let mut targets = Vec::new();
        for base in self.base_types(&hit) {
            targets.extend(self.dispatch(&base, name, true));
        }
        self.targets_outcome(
            targets,
            "super-method",
            &format!("`super.{name}` from `{}`", hit.ty.name),
            None,
        )
        .unwrap_or_else(|| {
            unresolved(
                "super-not-found",
                "the base type or method is outside the workspace or not statically known",
            )
        })
    }

    pub(super) fn path_member(&self, path: &[String], name: &str) -> Outcome {
        if let Some(outcome) = self.value_member(path, name) {
            return outcome;
        }
        // `Alias.f()` / `pkg.sub.f()` where the path names a module or namespace.
        let module = self.scheme.module_alias(self.ctx, path);
        let mut targets = Vec::new();
        let mut rule = "module-member";
        let mut span = None;
        for hit in &module.hits {
            rule = hit.rule;
            span = Some(hit.span.clone());
            targets.extend(self.free_functions(&hit.path, name, hit.namespace.as_deref()));
        }
        if let Some(outcome) =
            self.targets_outcome(targets, rule, &format!("`{}.{name}`", path.join(".")), span)
        {
            return outcome;
        }
        // `Type.f()` / `ns::Type::f()` static or associated call.
        let owner = path.last().map(String::as_str).unwrap_or_default();
        let visible = if path.len() > 1 {
            let q = self.qualified_types(&path[..path.len() - 1], owner);
            if q.hits.is_empty() {
                self.visible_types(owner)
            } else {
                q
            }
        } else if matches!(owner, "Self" | "self") {
            VisibleTypes {
                hits: self.enclosing_type().into_iter().collect(),
                external: None,
            }
        } else {
            self.visible_types(owner)
        };
        let mut targets = Vec::new();
        let mut rule = "static-member";
        let mut span = None;
        for hit in &visible.hits {
            rule = if hit.rule == "same-file-lexical" {
                "static-member"
            } else {
                hit.rule
            };
            span = hit.span.clone();
            targets.extend(self.dispatch(hit, name, true));
        }
        if let Some(outcome) =
            self.targets_outcome(targets, rule, &format!("`{}.{name}`", path.join(".")), span)
        {
            return outcome;
        }
        // Free functions inside a namespace/inline module reached by path (`ns::f()`).
        if !path.is_empty() {
            let mut targets = Vec::new();
            for (candidate, file) in self.ctx.project.files() {
                if file.language != self.ctx.file.language {
                    continue;
                }
                for target in self.free_functions_in_namespace(candidate, name, path) {
                    targets.push(target);
                }
            }
            if let Some(outcome) = self.targets_outcome(
                targets,
                "qualified-namespace",
                &format!("`{}::{name}`", path.join("::")),
                None,
            ) {
                return outcome;
            }
        }
        if !visible.hits.is_empty() {
            return unresolved(
                "method-not-in-type",
                format!("`{name}` is not declared on `{owner}` in the workspace"),
            );
        }
        if let Some(outcome) = self.external_outcome(module.external.or(visible.external)) {
            return outcome;
        }
        unresolved(
            "dynamic-receiver",
            format!(
                "`{}` is not a known module, type, or typed local; the receiver is not statically known",
                path.join(".")
            ),
        )
    }

    pub(super) fn free_functions_in_namespace(
        &self,
        path: &str,
        name: &str,
        prefix: &[String],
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
                    && item.kind == CallableKind::Function
                    && item.name == name
                    && !item.namespace.is_empty()
                    && (ns_matches_path(&item.namespace, prefix)
                        || ns_matches_path(&format!("{call_ns}.{}", item.namespace), prefix))
            })
            .map(|item| TargetRef {
                path: path.to_owned(),
                key: item.key,
            })
            .collect()
    }

    /// The types that this name, which may have a qualifier, means here.
    fn types_named(&self, ty: &str) -> VisibleTypes {
        let simple = simple_name(ty);
        if simple == ty {
            return self.visible_types(simple);
        }
        let prefix = ty
            .split(['.', ':', '\\'])
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        self.qualified_types(&prefix[..prefix.len().saturating_sub(1)], simple)
    }

    fn member_of(&self, on: Typed, name: &str) -> Outcome {
        let Typed {
            name: ty,
            exact,
            visible,
        } = on;
        if visible.hits.is_empty() {
            if let Some(outcome) = self.external_outcome(visible.external) {
                return outcome;
            }
            return unresolved(
                "dynamic-receiver",
                format!("receiver type `{ty}` is not a workspace type"),
            );
        }
        let simple = simple_name(&ty);
        let mut targets = Vec::new();
        for hit in &visible.hits {
            targets.extend(self.dispatch(hit, name, exact));
        }
        let rule = if exact {
            "typed-receiver"
        } else {
            "declared-type-receiver"
        };
        let what = format!("`{name}` on `{simple}`");
        self.targets_outcome(targets, rule, &what, visible.hits[0].span.clone())
            .unwrap_or_else(|| {
                unresolved(
                    "method-not-in-type",
                    format!("`{name}` is not declared on `{simple}` or its workspace base types"),
                )
            })
    }
}

/// A value whose type is known by name.
#[derive(Clone)]
pub(super) struct Typed {
    /// As it is written.
    name: String,
    exact: bool,
    /// What the name means.
    visible: VisibleTypes,
}

impl Typed {
    /// Any object of this type.
    fn one(hit: TypeHit) -> Self {
        Self {
            name: hit.ty.name.clone(),
            exact: false,
            visible: VisibleTypes {
                hits: vec![hit],
                external: None,
            },
        }
    }
}
