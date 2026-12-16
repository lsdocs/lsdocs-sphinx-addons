//! Sphinx's reStructuredText domain (`sphinx.domains.rst`): the
//! directives `rst:directive`, `rst:directive:option` and `rst:role`,
//! which describe markup, and the roles `rst:dir` and `rst:role`, which
//! name what they describe. Ids, names and index entries are Sphinx's
//! (9.2); the objects are `rst` object targets, collected for
//! `link-targets` like the standard domain's.

use lsdocs_plugin_sdk::doctree::{
    Custom, DefinitionDescription, DefinitionList, DefinitionTerm, InlineCode, Node, Strong, Text,
};
use serde_json::json;
use std::collections::BTreeMap;

use super::{Expand, Parts, object_target_in};

/// The directives of the domain.
pub(crate) const DIRECTIVES: &[&str] = &["rst:directive", "rst:directive:option", "rst:role"];

/// The roles of the domain.
pub(crate) const ROLES: &[&str] = &["rst:dir", "rst:role"];

/// `.. name:: args` (or `name`) as Sphinx's `parse_directive` reads it:
/// the directive's name and its arguments (with a leading space).
fn parse_directive(signature: &str) -> (String, String) {
    let signature = signature.trim();
    let Some(rest) = signature.strip_prefix(".. ") else {
        return (signature.to_owned(), String::new());
    };
    // Sphinx: `\.\. (.+?)::(.*)$`.
    match rest.find("::").filter(|&i| i > 0) {
        Some(i) => {
            let args = rest[i + 2..].trim();
            let args = if args.is_empty() {
                String::new()
            } else {
                format!(" {args}")
            };
            (rest[..i].trim().to_owned(), args)
        }
        None => (signature.to_owned(), String::new()),
    }
}

/// `name: argument` as Sphinx's `rst:directive:option` reads it (split
/// at the first `:` followed by whitespace).
fn parse_option(signature: &str) -> (String, Option<String>) {
    let signature = signature.trim();
    let bytes = signature.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b':' && bytes.get(i + 1).is_some_and(u8::is_ascii_whitespace) {
            let name = signature[..i].trim_end();
            let argument = signature[i + 1..].trim_start();
            return (name.to_owned(), Some(argument.to_owned()));
        }
    }
    (signature.to_owned(), None)
}

fn code(value: &str) -> Node {
    Node::InlineCode(InlineCode {
        span: None,
        value: value.to_owned(),
    })
}

fn plain(value: &str) -> Node {
    Node::Text(Text {
        span: None,
        value: value.to_owned(),
    })
}

/// The name of a signature, as Sphinx's `desc_name`.
fn name(value: &str) -> Node {
    Node::Strong(Strong {
        span: None,
        children: vec![code(value)],
    })
}

impl Expand<'_> {
    /// `rst:directive`, `rst:directive:option` and `rst:role`: each
    /// signature (one per line) a term, with its target and index entry,
    /// and the content its description. The options described inside an
    /// `rst:directive` are that directive's.
    pub(super) fn rst_object(&mut self, mut d: Parts) -> Vec<Node> {
        let objtype = d.kind.strip_prefix("rst:").unwrap_or(&d.kind).to_owned();
        let indexed = !(d.flag("no-index") || d.flag("noindex"));
        let entries = indexed && !(d.flag("no-index-entry") || d.flag("noindexentry"));
        let mut list = Vec::new();
        let mut anchors = Vec::new();
        let mut first = None;
        for signature in super::std_domain::signatures(&d.argument) {
            let mut term = Vec::new();
            let (object, prefix, index) = match objtype.as_str() {
                "directive" => {
                    let (directive, args) = parse_directive(&signature);
                    term.push(name(&format!(".. {directive}::")));
                    if !args.is_empty() {
                        term.push(code(&args));
                    }
                    let entry = ("single".to_owned(), format!("{directive} (directive)"));
                    (directive.clone(), directive, entry)
                }
                "directive:option" => {
                    let (option, argument) = parse_option(&signature);
                    term.push(name(&format!(":{option}:")));
                    if let Some(argument) = argument.filter(|a| !a.is_empty()) {
                        term.push(plain(&format!(" {argument}")));
                    }
                    if let Some(ty) = d.option("type").filter(|t| !t.is_empty()) {
                        term.push(plain(&format!(" ({ty})")));
                    }
                    let text = format!(":{option}: (directive option)");
                    match self.rst_directives.last() {
                        Some(directive) => (
                            format!("{directive}:{option}"),
                            option,
                            (
                                "pair".to_owned(),
                                format!("{directive} (directive); {text}"),
                            ),
                        ),
                        None => (option.clone(), option, ("single".to_owned(), text)),
                    }
                }
                _ => {
                    let role = signature.trim().to_owned();
                    term.push(name(&format!(":{role}:")));
                    let entry = ("single".to_owned(), format!("{role} (role)"));
                    (role.clone(), role, entry)
                }
            };
            first.get_or_insert_with(|| prefix.clone());
            if indexed {
                // An option's id has its directive: `directive:option-<directive>-<option>`.
                let id_prefix = match (objtype.as_str(), self.rst_directives.last()) {
                    ("directive:option", Some(directive)) => format!("{objtype}-{directive}"),
                    _ => objtype.clone(),
                };
                let id = self.make_id(&id_prefix, &prefix);
                self.notes
                    .rst_objects
                    .push((objtype.clone(), object.clone(), id.clone()));
                if entries {
                    self.add_index_entries(vec![(index.0, index.1, false)], &id, d.span);
                }
                let target = object_target_in("rst", &id, &objtype, &object);
                anchors.push(target.clone());
                term.insert(0, target);
            }
            list.push(Node::DefinitionTerm(DefinitionTerm {
                span: d.span,
                children: term,
            }));
        }
        // The options described in a directive's content are its own.
        let nested = objtype == "directive" && first.is_some();
        if nested {
            self.rst_directives.push(first.unwrap_or_default());
        }
        let children = self.nodes(std::mem::take(&mut d.children));
        if nested {
            self.rst_directives.pop();
        }
        if d.flag("no-typesetting") {
            return anchors;
        }
        list.push(Node::DefinitionDescription(DefinitionDescription {
            span: d.span,
            children,
        }));
        let mut attrs = BTreeMap::new();
        attrs.insert("domain".to_owned(), json!("rst"));
        attrs.insert("objtype".to_owned(), json!(objtype));
        vec![Node::Custom(Custom {
            span: d.span,
            kind: "desc".into(),
            attrs,
            children: vec![Node::DefinitionList(DefinitionList {
                span: d.span,
                children: list,
            })],
        })]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_as_sphinx_reads_them() {
        assert_eq!(
            parse_directive(".. toctree:: a  b "),
            ("toctree".into(), " a  b".into())
        );
        assert_eq!(parse_directive(".. note::"), ("note".into(), String::new()));
        assert_eq!(parse_directive("note"), ("note".into(), String::new()));
        assert_eq!(
            parse_option("caption: text"),
            ("caption".into(), Some("text".into()))
        );
        assert_eq!(parse_option("linenos"), ("linenos".into(), None));
        assert_eq!(parse_option("a:b"), ("a:b".into(), None));
    }
}
