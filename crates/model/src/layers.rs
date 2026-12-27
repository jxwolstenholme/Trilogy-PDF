//! Whether layers (optional content, ISO 32000-2 §8.11) let content show.
use std::collections::HashSet;
use std::sync::Arc;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

/// Resolve `o` through references to references, a bounded number of them.
pub fn resolve_chain(doc: &Document, o: &Object) -> Arc<Object> {
    let mut o = doc.resolve(o);
    for _ in 0..16 {
        if !matches!(*o, Object::Ref(_)) {
            break;
        }
        o = doc.resolve(&o);
    }
    o
}

/// Is this dictionary's `/Type` the given name? An indirect `/Type` is followed, as a viewer
/// follows it: a group or membership dictionary must not escape classification through one.
pub fn has_type(doc: &Document, d: &Dict, name: &[u8]) -> bool {
    d.get(b"Type").is_some_and(|t| resolve_chain(doc, t).as_name() == Some(name))
}

/// The groups a membership dictionary (OCMD) lists.
pub fn members(doc: &Document, d: &Dict) -> Vec<ObjRef> {
    match d.get(b"OCGs").map(|g| (*doc.resolve(g)).clone()) {
        Some(Object::Array(a)) => a.iter().filter_map(Object::as_ref).collect(),
        Some(_) => d.get(b"OCGs").and_then(Object::as_ref).into_iter().collect(),
        None => Vec::new(),
    }
}

/// Is content that belongs to `o` (an OCG or an OCMD) hidden while the groups `hidden` are off?
pub fn hides(doc: &Document, hidden: &HashSet<ObjRef>, o: &Object) -> bool {
    if o.as_ref().is_some_and(|r| hidden.contains(&r)) {
        return true;
    }
    let d = doc.resolve(o);
    let Some(d) = d.as_dict().filter(|d| has_type(doc, d, b"OCMD")) else { return false };
    let groups = members(doc, d);
    let fail_closed = || groups.iter().any(|g| hidden.contains(g));
    if let Some(expression) = d.get(b"VE") {
        return match visibility_expression(hidden, doc, expression, 0, &mut HashSet::new(), &mut 4096) {
            Some(visible) => !visible,
            None => fail_closed() || expression_mentions_hidden(hidden, doc, expression, 0, &mut HashSet::new(), &mut 4096),
        };
    }
    if groups.is_empty() {
        return false;
    }
    let any_on = groups.iter().any(|g| !hidden.contains(g));
    let all_on = groups.iter().all(|g| !hidden.contains(g));
    // The default policy is AnyOn.
    let policy = d.get(b"P").map(|p| doc.resolve(p)).and_then(|p| p.as_name().map(|name| name.to_vec()));
    match (d.get(b"P"), policy.as_deref()) {
        (None, _) | (Some(_), Some(b"AnyOn")) => !any_on,
        (Some(_), Some(b"AllOn")) => !all_on,
        (Some(_), Some(b"AnyOff")) => all_on,
        (Some(_), Some(b"AllOff")) => any_on,
        // An invalid policy must not make content that may be hidden pass for shown.
        _ => fail_closed(),
    }
}

/// Evaluate an optional-content visibility expression (`/VE`) against the default config.
/// Malformed, cyclic, or excessive expressions return `None` so the caller can fail closed.
fn visibility_expression(
    hidden: &HashSet<ObjRef>,
    doc: &Document,
    expression: &Object,
    depth: usize,
    path: &mut HashSet<ObjRef>,
    budget: &mut usize,
) -> Option<bool> {
    if depth > 64 || *budget == 0 {
        return None;
    }
    *budget -= 1;
    let reference = expression.as_ref();
    // A reference to a reference is no listed group: the renderer rejects the alias, so it
    // is not taken as visible because the object it names isn't hidden.
    if reference.is_some_and(|r| matches!(*doc.get(r), Object::Ref(_))) {
        return None;
    }
    if let Some(r) = reference
        && !path.insert(r)
    {
        return None;
    }
    let resolved = doc.resolve(expression);
    let result = match &*resolved {
        Object::Dict(d) if has_type(doc, d, b"OCG") => reference.map(|r| !hidden.contains(&r)),
        Object::Array(items) if (2..=4097).contains(&items.len()) => {
            let operator = match items.first() {
                Some(Object::Name(n)) => n.as_slice(),
                _ => return None,
            };
            match operator {
                b"And" if items.len() >= 2 => {
                    let mut visible = true;
                    for item in items.iter().skip(1) {
                        visible &= visibility_expression(hidden, doc, item, depth + 1, path, budget)?;
                    }
                    Some(visible)
                }
                b"Or" if items.len() >= 2 => {
                    let mut visible = false;
                    for item in items.iter().skip(1) {
                        visible |= visibility_expression(hidden, doc, item, depth + 1, path, budget)?;
                    }
                    Some(visible)
                }
                b"Not" if items.len() == 2 => Some(!visibility_expression(hidden, doc, items.get(1)?, depth + 1, path, budget)?),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(r) = reference {
        path.remove(&r);
    }
    result
}

/// Conservatively find hidden groups in an expression that could not be evaluated. Unknown
/// syntax, cycles, and exhausted budgets count as a possible hidden reference.
fn expression_mentions_hidden(
    hidden: &HashSet<ObjRef>,
    doc: &Document,
    expression: &Object,
    depth: usize,
    path: &mut HashSet<ObjRef>,
    budget: &mut usize,
) -> bool {
    if depth > 64 || *budget == 0 {
        return true;
    }
    *budget -= 1;
    if let Some(r) = expression.as_ref() {
        if hidden.contains(&r) {
            return true;
        }
        if matches!(*doc.get(r), Object::Ref(_)) {
            return true;
        }
        if !path.insert(r) {
            return true;
        }
    }
    let resolved = doc.resolve(expression);
    let found = match &*resolved {
        Object::Array(items) => items.iter().any(|item| expression_mentions_hidden(hidden, doc, item, depth + 1, path, budget)),
        Object::Dict(d) if has_type(doc, d, b"OCG") => expression.as_ref().is_none_or(|r| hidden.contains(&r)),
        Object::Dict(_) => true,
        _ => false,
    };
    if let Some(r) = expression.as_ref() {
        path.remove(&r);
    }
    found
}
