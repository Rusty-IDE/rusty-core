//! Helpers shared by the language modules.

use tree_sitter::Node;

use crate::adapters::collector::{CallSpec, Collector};
use crate::adapters::facts::{CallKind, Receiver};

/// Segments of a dotted/scoped name expression, or `None` for anything else.
pub(super) fn path_segments(node: Node<'_>, src: &str) -> Option<Vec<String>> {
    let text = |n: Node<'_>| src[n.byte_range()].to_owned();
    let join = |object: Option<Node<'_>>, name: Option<Node<'_>>| -> Option<Vec<String>> {
        let mut segments = path_segments(object?, src)?;
        segments.extend(path_segments(name?, src)?);
        Some(segments)
    };
    match node.kind() {
        "identifier"
        | "constant"
        | "type_identifier"
        | "namespace_identifier"
        | "package_identifier"
        | "field_identifier"
        | "property_identifier"
        | "name"
        | "private_property_identifier"
        | "simple_identifier" => Some(vec![text(node)]),
        "variable_name" => Some(vec![text(node).trim_start_matches('$').to_owned()]),
        "this" | "self" | "super" | "base" | "relative_scope" | "crate" => Some(vec![text(node)]),
        "member_expression" => join(
            node.child_by_field_name("object"),
            node.child_by_field_name("property"),
        ),
        "attribute" => join(
            node.child_by_field_name("object"),
            node.child_by_field_name("attribute"),
        ),
        "selector_expression" => join(
            node.child_by_field_name("operand"),
            node.child_by_field_name("field"),
        ),
        "member_access_expression" => join(
            node.child_by_field_name("expression"),
            node.child_by_field_name("name"),
        ),
        "field_access" => join(
            node.child_by_field_name("object"),
            node.child_by_field_name("field"),
        ),
        "field_expression" => join(
            node.child_by_field_name("value")
                .or_else(|| node.child_by_field_name("argument")),
            node.child_by_field_name("field"),
        ),
        "scope_resolution" => join(
            node.child_by_field_name("scope"),
            node.child_by_field_name("name"),
        ),
        "scoped_identifier" | "scoped_type_identifier" => join(
            node.child_by_field_name("path")
                .or_else(|| node.child_by_field_name("scope")),
            node.child_by_field_name("name"),
        ),
        "qualified_identifier" => join(
            node.child_by_field_name("scope"),
            node.child_by_field_name("name"),
        ),
        "qualified_name" => {
            let head = node
                .child_by_field_name("qualifier")
                .or_else(|| node.child_by_field_name("prefix"));
            match head {
                Some(head) => join(
                    Some(head),
                    node.child_by_field_name("name")
                        .or_else(|| node.named_child(node.named_child_count().saturating_sub(1))),
                ),
                None => Some(vec![text(node)]),
            }
        }
        "namespace_name" => {
            let mut cursor = node.walk();
            let parts: Vec<String> = node
                .named_children(&mut cursor)
                .map(|child| src[child.byte_range()].to_owned())
                .collect();
            (!parts.is_empty()).then_some(parts)
        }
        "dotted_name" => {
            let mut cursor = node.walk();
            let parts: Vec<String> = node
                .named_children(&mut cursor)
                .map(|child| src[child.byte_range()].to_owned())
                .collect();
            (!parts.is_empty()).then_some(parts)
        }
        "generic_type" | "generic_name" => node
            .child_by_field_name("name")
            .or_else(|| node.named_child(0))
            .and_then(|inner| path_segments(inner, src)),
        "parenthesized_expression" | "non_null_expression" => node
            .named_child(0)
            .and_then(|inner| path_segments(inner, src)),
        _ => None,
    }
}

/// Classifies a receiver expression.
pub(super) fn receiver_from(node: Node<'_>, src: &str) -> Receiver {
    match path_segments(node, src) {
        Some(segments) if segments.len() == 1 => match segments[0].as_str() {
            "this" | "self" => Receiver::SelfValue,
            "super" | "base" | "parent" => Receiver::Super,
            _ => Receiver::Path(segments),
        },
        Some(segments) if matches!(segments[0].as_str(), "this" | "self") => {
            Receiver::SelfPath(segments[1..].to_vec())
        }
        Some(segments) => Receiver::Path(segments),
        None => result_of(node, src).unwrap_or(Receiver::Expr),
    }
}

/// What a call gives back, or fields of that. `None` when there is no call at the root of the expression.
pub(super) fn result_of(node: Node<'_>, src: &str) -> Option<Receiver> {
    match node.kind() {
        "call_expression"
        | "call"
        | "method_invocation"
        | "invocation_expression"
        | "object_creation_expression"
        | "new_expression"
        | "function_call_expression"
        | "member_call_expression"
        | "nullsafe_member_call_expression"
        | "scoped_call_expression" => Some(Receiver::ResultOf {
            start: node.start_byte() as u32,
            end: node.end_byte() as u32,
            fields: Vec::new(),
        }),
        // They give on what is in them, as far as its type matters.
        "parenthesized_expression"
        | "await_expression"
        | "await"
        | "try_expression"
        | "non_null_expression"
        | "reference_expression" => {
            let inner = node.named_child(0)?;
            match path_segments(inner, src) {
                Some(_) => Some(receiver_from(inner, src)),
                None => result_of(inner, src),
            }
        }
        "member_expression"
        | "attribute"
        | "selector_expression"
        | "member_access_expression"
        | "nullsafe_member_access_expression"
        | "field_access"
        | "field_expression"
        | "navigation_expression" => {
            let (first, last) = (
                node.named_child(0)?,
                node.named_children(&mut node.walk()).last()?,
            );
            let found = result_of(first, src)?;
            let name = src[last.byte_range()].to_owned();
            let is_name = name.chars().all(|ch| ch.is_alphanumeric() || ch == '_');
            match found {
                Receiver::ResultOf {
                    start,
                    end,
                    mut fields,
                } if is_name => {
                    fields.push(name);
                    Some(Receiver::ResultOf { start, end, fields })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The type of what can be called on a value of this type. Types that only stand around another one, such as a smart pointer,
/// a promise or an optional, are left out: `Arc<dyn Svc + Send>` is a `Svc`.
pub(super) fn type_within(text: &str, around: &[&str]) -> Option<String> {
    let mut text = text.trim();
    loop {
        let before = text;
        text = text.trim_start_matches(['&', '*', '?']).trim_start();
        if let Some(lifetime) = text.strip_prefix('\'') {
            text = lifetime.split_once(' ').map_or("", |(_, rest)| rest);
        }
        let inner = text
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'));
        text = inner.unwrap_or(text);
        for word in ["mut ", "const ", "dyn ", "impl ", "readonly "] {
            text = text.strip_prefix(word).unwrap_or(text).trim_start();
        }
        if let Some((name, inside)) = text.split_once('<') {
            if around.contains(&last_segment(name.trim())) {
                text = first_argument(inside);
            }
        }
        if text == before {
            break;
        }
    }
    let text = text.split(" + ").next().unwrap_or(text);
    // `A | null` is an `A` for whoever calls something on it.
    let mut parts = text.split('|').map(str::trim);
    let is_some = |part: &&str| !matches!(*part, "null" | "undefined" | "");
    let first = parts.find(is_some)?;
    if parts.any(|part| is_some(&part)) {
        return None;
    }
    simple_type(first)
}

/// Records a class that its annotations offer to Spring or another container of Java objects. `@Primary` is the one that is
/// used for what it implements.
pub(super) fn offer_bean<'a>(
    c: &mut Collector<'_>,
    annotations: impl Iterator<Item = &'a str>,
    name: &str,
    bases: &[String],
) {
    let names = annotations.map(|text| {
        let name = text.trim_start_matches('@').split('(').next();
        last_segment(name.unwrap_or_default().trim())
    });
    let (mut is_bean, mut is_primary) = (false, false);
    for annotation in names {
        is_primary |= annotation == "Primary";
        is_bean |= matches!(
            annotation,
            "Component" | "Service" | "Repository" | "Named" | "Singleton" | "ApplicationScoped"
        );
    }
    if is_primary {
        for base in bases {
            c.wired(Some(base.clone()), name.to_owned());
        }
    }
    if is_bean {
        c.wired(None, name.to_owned());
    }
}

/// The first node of this kind in another one.
pub(super) fn find_within<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    if node.kind() == kind {
        return Some(node);
    }
    let mut cursor = node.walk();
    let children: Vec<_> = node.named_children(&mut cursor).collect();
    children
        .into_iter()
        .find_map(|child| find_within(child, kind))
}

/// `A<B, C>` of `A<B, C>, D>`.
fn first_argument(inside: &str) -> &str {
    let mut depth = 0;
    for (at, ch) in inside.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ',' if depth == 0 => return inside[..at].trim(),
            '>' | ')' | ']' => depth -= 1,
            _ => {}
        }
    }
    inside.trim()
}

/// Registers a dynamic call whose callee is the expression `callee`.
pub(super) fn dynamic_call(c: &mut Collector<'_>, callee: Node<'_>) {
    let text = c.text(callee);
    let name: String = text.chars().take(48).collect();
    c.call(CallSpec {
        name,
        kind: CallKind::Dynamic,
        receiver: Receiver::None,
        range: (callee.start_byte(), callee.end_byte()),
    });
}

/// Strips generic arguments, pointers, references and nullable markers from a type name.
pub(super) fn simple_type(text: &str) -> Option<String> {
    let base = text.split('<').next()?.trim();
    let base = base.trim_start_matches(['&', '*']).trim();
    let base = base.trim_end_matches(['?', '*', '&', '[', ']']).trim();
    let base = base.trim_start_matches("const ").trim();
    (!base.is_empty()
        && base
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | ':' | '\\')))
    .then(|| base.to_owned())
}

pub(super) fn unquote(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, '"' | '\'' | '`'))
}

pub(super) fn last_segment(path: &str) -> &str {
    path.rsplit(['.', ':', '\\', '/']).next().unwrap_or(path)
}
