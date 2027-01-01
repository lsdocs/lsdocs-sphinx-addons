//! First-party plugin for the directives and roles Sphinx adds to
//! docutils.
//!
//! It defines its directives and roles (see "Syntax extensions" in
//! `spec/wire.md`), so they work in every parser that supports them: in
//! reStructuredText as Sphinx writes them (`.. versionadded:: 2.0`,
//! `` :ref:`label` ``), and in Markdown in MyST's syntax
//! (```` ```{versionadded} 2.0 ````, `` {ref}`label` ``). The parsers turn
//! them into `directive` and `role` nodes; this plugin's hooks turn those
//! into core nodes (and a few custom ones renderers style), and its
//! cross-reference roles into `pending_reference` nodes, which
//! `transform-links` resolves against the `link-targets` collection. Its
//! hooks, `only` in stage `generate` (before the hooks that collect what
//! pages hold), `collect`, `titles` and `site` late in stage `draft` (after the
//! hooks that bring content in, such as apidoc's doc comments) and `apply`
//! early in stage `edit`:
//!
//! - `only` (document): replaces each `only` by its content, or by nothing.
//! - `collect` (document): expands a copy of each document with the
//!   plugin's nodes and records what other documents need from it
//!   (anchors, terms, toctrees, index entries, ...) in the collection
//!   `sphinx-addons-pages`, and writes its labels (`std:label`, by anchor
//!   id) and standard objects (`std:term`, `std:eq`, `std:cmdoption`,
//!   `std:envvar`, `std:confval`, `std:token`) and the reStructuredText
//!   domain's objects (`rst:directive`, `rst:directive:option`,
//!   `rst:role`) to `link-targets`;
//! - `titles` (document, every document): records the `title` metadata
//!   in `sphinx-addons-titles`, so documents `collect` is not sent still
//!   exist for `doc` and `toctree`, and writes each document to
//!   `link-targets` (`std:doc`, named by its path without extension,
//!   titled by its `title`);
//! - `site` (project): joins both into `sphinx-addons-site` and generates
//!   the index page, `genindex.md` (and its `std:doc` and `std:label`
//!   link targets, `genindex`); it also writes the reStructuredText
//!   domain's roles to `link-roles`, which `transform-links` resolves
//!   them with: `rst:dir` takes `directive` and `directive:option`
//!   targets, `rst:role` takes `role` targets;
//! - `apply` (document): expands the directives, sets `nav_children` from
//!   toctrees, resolves toctrees and todo lists with the site, and turns
//!   roles into what they stand for.
//!
//! `transform-links`, `transform-toc` and `transform-highlight` see what it
//! makes (the pending references of `ref`, `doc` and the other
//! cross-reference roles, the code blocks of `code-block` and
//! `literalinclude`), whatever the config order: `apply` writes what
//! `transform-links` reads in its stage, and the other two run in
//! `layout`. `code-block`, `sourcecode`, `math` and `rubric` override
//! reStructuredText's own directives.
//!
//! Directives:
//!
//! | Directive | Result |
//! |---|---|
//! | `code-block`, `sourcecode` | A code block; `:caption:` makes it a figure, `:name:` gives it an id. `:linenos:`, `:lineno-start:` and `:emphasize-lines:` go to the code block's `info`. |
//! | `literalinclude` | A code block from a file (`:lines:`, `:start-after:`, `:start-at:`, `:end-before:`, `:end-at:`, `:lineno-match:`, `:dedent:`, `:prepend:`, `:append:`, and those of `code-block`). The language defaults to the file's extension. |
//! | `highlight` | Sets the language of later code blocks that have none. |
//! | `versionadded`, `versionchanged`, `deprecated`, `versionremoved` | An admonition titled "Added in version 2.0" and the like. Options of these, `seealso` and `todo`: `:collapsible:` (the reader can fold it; `open` starts open), `:class:` and `:name:`. |
//! | `seealso` | A `seealso` admonition. |
//! | `todo`, `todolist` | A `todo` admonition, and the list of every todo, if `todo_include_todos` is on; nothing otherwise. |
//! | `only` | Its content if its tag expression is true (`html and not draft`); tags are `html`, `format_html`, `builder_html` and those of the `tags` option. |
//! | `centered` | A `custom:centered` node with a bold paragraph. |
//! | `hlist` | A `custom:hlist` node whose children are the columns: the bullet list in its content, split. |
//! | `glossary` | A `custom:glossary` node around a definition list of its entries, its content read as Sphinx reads it: lines not indented are terms (several in a row share a definition; `term : classifier` hides the classifier), the indented lines below them the definition. Terms are inline markup and definitions blocks, parsed by the document's parser (`host/parse`); each term gets an id (`term-<term>`) for `term` references and a main index entry. `:sorted:` sorts the entries by their first term. |
//! | `toctree` | A `custom:toctree` node with a nested list of links to the documents it names (their titles, and their sections to `:maxdepth:`), unless `:hidden:`. `:glob:`, `:caption:`, `:titlesonly:` and `:reversed:` work as in Sphinx. The pages a page's toctrees name (hidden ones too) become its `nav_children`, which `transform-nav` follows, those of a toctree with a `:caption:` in a group it titles; `:numbered:` numbers their sections (`1.2. Title`), with the pages each one's toctrees name after its sections. |
//! | `index` | An anchor, and index entries (`single`, `pair`, `triple`, `see`, `seealso`; `!` for main entries) for the generated index page, `genindex.md`. |
//! | `rubric` | A `custom:rubric` paragraph, or heading with `:heading-level:` (as `html_tag`). |
//! | `math` | Display math; with `:label:` (or the `math_number_all` option) it is numbered (`\tag{n}`) and gets the id `equation-<label>` for `eq`. |
//! | `sectionauthor`, `codeauthor` | A paragraph naming the author if `show_authors` is on; nothing otherwise. |
//! | `acks` | A `custom:acks` node with its content. |
//! | `tabularcolumns` | Nothing (it is for LaTeX). |
//! | `program` | Names the program the `option`s after it belong to (`None` for none). |
//! | `option`, `cmdoption` | A `custom:desc` node (`domain: std`, `objtype`) around a definition list: each signature (one per line, `-o FILE, --output=FILE`) a term, with an id per option (`cmdoption-<program>-<option>`) for `option` references and index entries, and the content its description. |
//! | `envvar`, `confval` | Likewise, with the ids `envvar-<name>` and `confval-<name>`; `confval`'s `:type:` and `:default:` come first in its description. |
//! | `describe`, `object` | Likewise, with no id or index entry. |
//! | `productionlist` | A `custom:productionlist` node (`html_tag: pre`) around a `custom:productions` inline (`html_tag: code`), drawn like a code block: grammar productions (`name: tokens`), one per line, the names aligned, each name with an id (`grammar-token-<group>-<name>`) for `token` references, and each `` `token` `` in them a reference. A first line without `:` names their group. |
//!
//! | `rst:directive` | A `custom:desc` node (`domain: rst`, `objtype: directive`), like `option`'s: each signature (`.. name:: args`, or `name`) a term shown as `.. name:: args`, with the id `directive-<name>` and the index entry "name (directive)". The `rst:directive:option`s in its content are its options. |
//! | `rst:directive:option` | Likewise for an option (`name: argument`, shown as `:name: argument`, then `(type)` from `:type:`): inside an `rst:directive`, named `<directive>:<name>` with the id `directive-option-<directive>-<name>` and a `pair` index entry with the directive; outside one, named `<name>` (`directive-option-<name>`). |
//! | `rst:role` | Likewise for a role (shown as `:name:`), with the id `role-<name>` and the index entry "name (role)". |
//!
//! `option`, `envvar`, `confval` and the `rst:` directives take
//! `:no-index:` (no ids), `:no-index-entry:`, `:no-contents-entry:` and
//! `:no-typesetting:` (the ids alone). The directives and roles of
//! Sphinx's standard domain can be written with its prefix too
//! (`std:option`, `` :std:ref:`label` ``); those of the reStructuredText
//! domain have no other names, as in Sphinx.
//!
//! Roles:
//!
//! Cross-references are `std` pending references, for `transform-links`
//! to resolve. One whose target this project has names its `link-targets`
//! entry (a document by its path from the source directory, an option by
//! its program, ...) and shows what the table says; one whose target this
//! project does not have (except `eq` and `download`) keeps its target as
//! written and shows its text, for an inventory plugin such as `ext-ref`;
//! the host warns about those left unresolved.
//!
//! | Role | Result |
//! |---|---|
//! | `ref` | A `std:ref` pending reference to a label (`` :ref:`text <label>` ``), which `transform-links` makes a link to a label of this project (without text, showing the title of what it points to; a figure's caption, for figures), or an inventory plugin to another project's. |
//! | `doc` | A link to another document, by its path without extension, relative to this one or (with a leading `/`) to the source directory; untitled, it shows the document's title. |
//! | `numref` | A link to a numbered figure, table or code block, as "Fig. 2" (`numfig_format`), or with the text given (`%s` or `{number}` for the number, `{name}` for the caption). Needs `numfig`. |
//! | `term` | A link to a glossary term. |
//! | `eq` | A link to a numbered equation, as "(2)". |
//! | `any` | A label, else a term, else a document. |
//! | `download` | A link to a file in the source directory. |
//! | `abbr` | `` :abbr:`LIFO (last-in, first-out)` ``: a `custom:abbr` inline with a `title`. |
//! | `kbd`, `guilabel`, `menuselection` | `custom` inlines of their name; `kbd` makes one per key (`Ctrl+C` is `Ctrl`, `+`, `C`; split on `-`, `+`, `^` or spaces, two-word keys like `Page Up` kept), `&` marks an accelerator key, `-->` separates menu items. |
//! | `file`, `samp` | Inline code, or a `custom` inline with the `{variable}` parts emphasized. |
//! | `command`, `program` | Strong text. |
//! | `dfn`, `mailheader`, `mimetype`, `newsgroup`, `manpage` | Emphasized text; `manpage` links to `manpages_url` if set. |
//! | `makevar`, `regexp` | Inline code. |
//! | `index` | The text, with an anchor and an index entry. |
//! | `option` | A link to a command line option, around its code: `-o` of the current `program`, or `prog -o`, `prog sub -o` (`-o=FILE` finds `-o`). |
//! | `envvar` | A link to an environment variable, around its code, with an index entry. |
//! | `confval`, `token` | A link to a configuration value or grammar token (`group:name`; `~group:name` shows `name`), around its code. |
//! | `keyword` | A link to a label, around its code. |
//! | `rst:dir`, `rst:role` | An `rst` pending reference to a directive or one of its options (`figure`, `figure:width`), or to a role, around its code. |
//!
//! `custom` inlines have the attribute `inline: true` (and `html_tag`,
//! `title` where they apply), which `render-html` draws as inline
//! elements.
//!
//! Options:
//!
//! | Option | Default | Meaning |
//! |---|---|---|
//! | `file_access` | `true` | Let `literalinclude` read files (the files read are the results' dependencies, for the cache). |
//! | `tags` | `[]` | Tags `only` expressions may test. |
//! | `todo_include_todos` | `false` | Show `todo` and `todolist`. |
//! | `numfig` | `false` | Number figures, tables and code blocks with a caption, and let `numref` refer to them. |
//! | `numfig_format` | Sphinx's | Formats by kind: `figure` (`"Fig. %s"`), `table`, `code-block`. |
//! | `math_number_all` | `false` | Number every `math` directive, labeled or not. |
//! | `highlight_language` | none | Language of code blocks with none (until a `highlight` directive). |
//! | `show_authors` | `false` | Show `sectionauthor` and `codeauthor`. |
//! | `manpages_url` | none | URL pattern for `manpage` (`{page}`, `{section}`, `{path}`). |
//! | `toctree_nav` | `true` | Set `nav_children` from toctrees. |
//! | `option_emphasise_placeholders` | `false` | Emphasize the `{placeholders}` of `option` signatures (`--output={FILE}`), as `samp` does, without their braces. |
//!
//! If any page has index entries, the plugin generates the index page,
//! `genindex.md` (`genindex.html`): entries by letter, with links to where
//! they are. `` :ref:`genindex` ``, `` :doc:`genindex` `` and a `genindex`
//! toctree entry link to it.
//!
//! Sphinx's standard and reStructuredText domains are here, as Sphinx adds
//! them (it registers both in every build); other domains
//! (`py:function` and the like) belong to the API documentation framework.

mod descriptions;
mod directives;
mod roles;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use lsdocs_plugin_sdk::doctree::{Custom, Document, LinkTarget, Node, Span, text};
use lsdocs_plugin_sdk::hooks::{
    Collection, DocumentOutput, Hook, InspectDocument, Priority, ProjectOutput, Rewrite,
    RewriteDocument, RunProject,
};
use lsdocs_plugin_sdk::protocol::{
    ArgumentSyntax, ContentSyntax, Defines, Definition, Diagnostic, DirectiveSyntax,
    NodeDefinition, OptionSpec, OptionSyntax, RoleSyntax, Severity, Stage, Syntax,
};
use lsdocs_plugin_sdk::shape::{Inline, Target};
use lsdocs_plugin_sdk::{Context, Kind, Plugin, PluginError, PluginResult, Shape};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What `collect` records of each document it is sent (see
/// [`roles::collect`]), one entry per document (its `source`).
const PAGES: Collection<Value> = Collection::new("sphinx-addons-pages");

/// Each document's `title` metadata, written by `titles`, one entry per
/// document (its `source`).
const TITLES: Collection<Title> = Collection::new("sphinx-addons-titles");

/// What `collect` records of every document, by source (a map, as the
/// legacy collected data was), written once by `site`.
const SITE: Collection<Value> = Collection::new("sphinx-addons-site");

/// The `link-targets` collection `transform-links` defines and resolves
/// `pending_reference` nodes against: this plugin writes the site's
/// documents (`std:doc`), labels (`std:label`) and the objects of the
/// standard domain its roles name (`std:term`, `std:cmdoption`, ...).
pub(crate) const LINK_TARGETS: Collection<LinkTargetEntry> = Collection::new("link-targets");

/// The `link-roles` collection `transform-links` defines: the roles of a
/// domain and the object types (`link-targets` `kind`s) each takes. This
/// plugin writes the reStructuredText domain's ([`RST_ROLES`]).
pub(crate) const LINK_ROLES: Collection<LinkRoleEntry> = Collection::new("link-roles");

/// An entry of [`LINK_ROLES`], with the shape `transform-links` reads:
/// one role of one domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Shape)]
pub(crate) struct LinkRoleEntry {
    /// The domain the role is written with: `rst`.
    pub domain: String,
    /// The role without its domain: `dir`.
    pub role: String,
    /// The object types (entry `kind`s) it takes; empty takes any.
    pub kinds: Vec<String>,
    /// The domains it searches, in order.
    pub domains: Vec<String>,
}

/// The reStructuredText domain's roles and the object types of the
/// `link-targets` entries each takes (those the domain's directives
/// write).
const RST_ROLES: [(&str, &[&str]); 2] = [
    ("dir", &["directive", "directive:option"]),
    ("role", &["role"]),
];

/// An entry of [`LINK_TARGETS`], with the shape `transform-links` reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Shape)]
pub(crate) struct LinkTargetEntry {
    /// `std`, for everything this plugin writes.
    pub domain: String,
    /// `doc`, `label`, `term`, `eq`, `cmdoption`, `envvar`, `confval` or
    /// `token`.
    pub kind: String,
    /// The name its references use.
    pub name: String,
    /// The document and anchor.
    pub target: Target,
    /// What an untitled reference to it shows.
    pub title: Option<Inline>,
    /// Lower wins among matches of one locality (missing is `0`).
    pub priority: Option<i64>,
}

impl LinkTargetEntry {
    /// A `std` entry of `kind` named `name`, at `anchor` of `document`.
    pub(crate) fn new(
        kind: &str,
        name: &str,
        document: &str,
        anchor: Option<&str>,
        title: Option<&str>,
    ) -> Self {
        Self {
            domain: "std".to_owned(),
            kind: kind.to_owned(),
            name: name.to_owned(),
            target: Target(LinkTarget {
                document: Some(document.to_owned()),
                anchor: anchor.map(str::to_owned),
                ..LinkTarget::default()
            }),
            title: title
                .filter(|t| !t.is_empty())
                .map(|t| Inline(vec![text(t)])),
            priority: None,
        }
    }
}

/// Core node kinds whose content `collect` and `apply` read besides the
/// plugin's own nodes: section and figure numbers, titles, and the ids a
/// document has (new ids are made unique against them).
const TREE_KINDS: [Kind; 5] = [
    Kind::Section,
    Kind::Heading,
    Kind::Figure,
    Kind::Anchor,
    Kind::ObjectTarget,
];

/// The custom node kinds the plugin inserts that are not its directives'
/// own (`custom:<directive>`, covered by the directive definitions): the
/// standard domain's object descriptions and grammar, and the inlines of
/// roles.
const NODES: &[&str] = &[
    "abbr",
    "accelerator",
    "desc",
    "file",
    "guilabel",
    "kbd",
    "menuselection",
    "productions",
    "samp",
];

/// The plugin, as registered with the host.
pub fn plugin() -> Plugin {
    Plugin::new("sphinx-addons", env!("CARGO_PKG_VERSION"))
        .settings(lsdocs_plugin_sdk::config::settings_toml_as::<Options>)
        .defines(|_| defines())
        .hook(
            // Sent the documents with an `only`. Writes every node kind:
            // what it holds may be any. In `generate` at 600: after the
            // generators (500), so their pages are settled too, and before
            // the hooks that collect what pages hold (700, apidoc's among
            // them), so they don't collect what the output leaves out.
            Hook::document("only", Stage::Generate)
                .priority(600)
                .reads_directive("only")
                .reads_format()
                .writes_all_nodes(),
            Only,
        )
        .hook(
            // Sent the documents with one of the plugin's directives or
            // roles or a node kind it collects; a document with none of
            // them has nothing to record but its title, which `titles`
            // records. Writes the labels and standard objects the document
            // defines to `link-targets`. In `draft`, late (700): after the
            // hooks that bring content in (apidoc's doc comments at 500,
            // extras' tab sets at 600), so it is collected too. What they
            // bring in may hold an `only`: it reads the format, as `apply`.
            reads_syntax(Hook::document("collect", Stage::Draft).priority(Priority::LATE))
                .reads_nodes(TREE_KINDS)
                .reads_metadata(&["title"])
                .reads_format()
                .writes(&PAGES)
                .writes(&LINK_TARGETS),
            Collect,
        )
        .hook(
            // Reads no node kind, so it is sent every document: the site's
            // documents, for `doc` and `toctree`, which it writes to
            // `link-targets` (`std:doc`). With `collect`, late in `draft`.
            Hook::document("titles", Stage::Draft)
                .priority(Priority::LATE)
                .reads_metadata(&["title"])
                .writes(&TITLES)
                .writes(&LINK_TARGETS),
            Titles,
        )
        .hook(
            // At 800, after `collect` and `titles`, whose collections it
            // reads. It writes the index page's link targets and generates
            // the index page, a late page (it is built from everything
            // the others hold), which every later stage's hooks see, and
            // writes the `rst` roles to `link-roles`.
            Hook::project("site", Stage::Draft)
                .priority(800)
                .reads(&PAGES)
                .reads(&TITLES)
                .writes(&SITE)
                .writes(&LINK_TARGETS)
                .writes(&LINK_ROLES)
                .writes_documents(),
            BuildSite,
        )
        .hook(
            // Sent the documents with one of the plugin's directives or
            // roles, a code block (`highlight_language`), or a node kind
            // it numbers or takes ids from. Writes every node kind: the
            // glossary's terms and definitions and `confval`'s `:type:`
            // and `:default:` are parsed by the document's parser, and
            // `todolist` copies the todos' content, so the kinds it
            // inserts are not known. Its cross-reference roles become
            // `pending_reference` nodes, which `transform-links` resolves
            // against `link-targets`. In `edit`, after `site` (in
            // `draft`), whose collection it reads; early (300), before
            // the hooks that read what it writes (transform-links). It
            // reads `nav_children` to keep a page's own value, and sets it
            // from toctrees.
            reads_syntax(Hook::document("apply", Stage::Edit).priority(Priority::EARLY))
                .reads_nodes([Kind::CodeBlock])
                .reads_nodes(TREE_KINDS)
                .reads_metadata(&["nav_children"])
                .reads_format()
                .reads(&SITE)
                .writes_all_nodes()
                .writes_metadata(&["nav_children"]),
            Apply,
        )
        .cacheable()
}

/// `hook`, reading the plugin's directives and roles (the parsers make
/// `directive` and `role` nodes of them).
fn reads_syntax<S>(mut hook: Hook<S>) -> Hook<S> {
    let syntax = syntax();
    for d in &syntax.directives {
        hook = hook.reads_directive(&d.name);
    }
    for r in &syntax.roles {
        hook = hook.reads_role(&r.name);
    }
    hook
}

/// What the plugin defines: its directives and roles, and the custom node
/// kinds it inserts ([`NODES`]).
fn defines() -> Defines {
    let syntax = syntax();
    Defines {
        nodes: NODES
            .iter()
            .map(|kind| NodeDefinition {
                name: format!("custom:{kind}"),
                ..NodeDefinition::default()
            })
            .collect(),
        directives: syntax
            .directives
            .into_iter()
            .map(|syntax| Definition {
                // `code-block`, `sourcecode`, `math` and `rubric` replace
                // reStructuredText's own.
                is_override: lsdocs_rst::standard_directives().contains(&syntax.name.as_str()),
                syntax,
            })
            .collect(),
        roles: syntax
            .roles
            .into_iter()
            .map(|syntax| Definition {
                is_override: lsdocs_rst::standard_roles().contains(&syntax.name.as_str()),
                syntax,
            })
            .collect(),
    }
}

/// One document's `title` metadata, if it is a string.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Shape)]
struct Title {
    title: Option<String>,
}

/// The `only` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct Only;

/// The `collect` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct Collect;

/// The `titles` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct Titles;

/// The `site` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuildSite;

/// The `apply` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct Apply;

/// The plugin's options.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Options {
    /// The tags the format sets for `only`; not a setting.
    #[serde(skip)]
    pub format_tags: Vec<String>,
    pub file_access: bool,
    pub tags: Vec<String>,
    pub todo_include_todos: bool,
    pub numfig: bool,
    pub numfig_format: BTreeMap<String, String>,
    pub math_number_all: bool,
    pub highlight_language: Option<String>,
    pub show_authors: bool,
    pub manpages_url: Option<String>,
    pub toctree_nav: bool,
    pub option_emphasise_placeholders: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            format_tags: Vec::new(),
            file_access: true,
            tags: Vec::new(),
            todo_include_todos: false,
            numfig: false,
            numfig_format: BTreeMap::new(),
            math_number_all: false,
            highlight_language: None,
            show_authors: false,
            manpages_url: None,
            toctree_nav: true,
            option_emphasise_placeholders: false,
        }
    }
}

impl Options {
    /// The options given in the project config (null for none).
    pub fn read(value: &Value) -> Result<Self, PluginError> {
        if value.is_null() {
            return Ok(Self::default());
        }
        Self::deserialize(value).map_err(|e| PluginError::new(format!("invalid options: {e}")))
    }

    /// The options for a hook that settles an `only`, which reads the
    /// format.
    fn for_format(ctx: &Context) -> Result<Self, PluginError> {
        Ok(Self {
            format_tags: directives::format_tags(ctx.format()?),
            ..Self::read(ctx.settings())?
        })
    }

    /// The `numref` format for `kind` (`figure`, `table`, `code-block`).
    pub fn numfig_format(&self, kind: &str) -> String {
        if let Some(format) = self.numfig_format.get(kind) {
            return format.clone();
        }
        match kind {
            "table" => "Table %s",
            "code-block" => "Listing %s",
            "section" => "Section %s",
            _ => "Fig. %s",
        }
        .to_owned()
    }
}

/// A directive declaration.
fn directive(name: &str) -> DirectiveSyntax {
    DirectiveSyntax {
        name: name.to_owned(),
        ..DirectiveSyntax::default()
    }
}

fn option_kinds<const N: usize>(list: [(&str, OptionSyntax); N]) -> BTreeMap<String, OptionSpec> {
    option_kinds_of(list)
}

fn option_kinds_of<'n>(
    list: impl IntoIterator<Item = (&'n str, OptionSyntax)>,
) -> BTreeMap<String, OptionSpec> {
    list.into_iter()
        .map(|(n, k)| (n.to_owned(), k.into()))
        .collect()
}

/// Options `code-block` and `literalinclude` share.
fn code_options() -> Vec<(&'static str, OptionSyntax)> {
    use OptionSyntax::{Flag, Required, Value};
    vec![
        ("linenos", Flag),
        ("lineno-start", Required),
        ("emphasize-lines", Required),
        ("caption", Value),
        ("name", Required),
        ("class", Value),
        ("dedent", Value),
        ("force", Flag),
    ]
}

/// The directives and roles the plugin handles.
pub(crate) fn syntax() -> Syntax {
    use OptionSyntax::{Flag, Required, Value};
    let blocks = ContentSyntax::Blocks;
    let mut directives = Vec::new();
    for name in ["code-block", "sourcecode"] {
        directives.push(DirectiveSyntax {
            optional_arguments: 1,
            options: option_kinds_of(code_options()),
            content: ContentSyntax::Text,
            ..directive(name)
        });
    }
    let mut include = code_options();
    include.extend([
        ("language", Required),
        ("lines", Required),
        ("start-after", Required),
        ("start-at", Required),
        ("end-before", Required),
        ("end-at", Required),
        ("lineno-match", Flag),
        ("prepend", Required),
        ("append", Required),
        ("encoding", Required),
        ("tab-width", Required),
        ("pyobject", Required),
        ("diff", Required),
    ]);
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        options: option_kinds_of(include),
        ..directive("literalinclude")
    });
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        options: option_kinds([("linenothreshold", Value), ("force", Flag)]),
        ..directive("highlight")
    });
    let admonition = [("class", Value), ("name", Required), ("collapsible", Value)];
    for name in [
        "versionadded",
        "versionchanged",
        "deprecated",
        "versionremoved",
    ] {
        directives.push(DirectiveSyntax {
            required_arguments: 1,
            optional_arguments: 1,
            final_argument_whitespace: true,
            argument: ArgumentSyntax::Inline,
            options: option_kinds(admonition),
            content: blocks,
            ..directive(name)
        });
    }
    directives.push(DirectiveSyntax {
        optional_arguments: 1,
        final_argument_whitespace: true,
        argument: ArgumentSyntax::Inline,
        options: option_kinds(admonition),
        content: blocks,
        ..directive("seealso")
    });
    directives.push(DirectiveSyntax {
        options: option_kinds(admonition),
        content: blocks,
        ..directive("todo")
    });
    directives.push(directive("todolist"));
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        content: blocks,
        ..directive("only")
    });
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        argument: ArgumentSyntax::Inline,
        ..directive("centered")
    });
    directives.push(DirectiveSyntax {
        options: option_kinds([("columns", Required)]),
        content: blocks,
        ..directive("hlist")
    });
    directives.push(DirectiveSyntax {
        options: option_kinds([("sorted", Flag)]),
        // Read as Sphinx reads it (terms, then indented definitions), not
        // as a definition list.
        content: ContentSyntax::Text,
        ..directive("glossary")
    });
    directives.push(DirectiveSyntax {
        options: option_kinds([
            ("maxdepth", Required),
            ("caption", Required),
            ("name", Required),
            ("class", Value),
            ("hidden", Flag),
            ("glob", Flag),
            ("titlesonly", Flag),
            ("numbered", Value),
            ("reversed", Flag),
            ("includehidden", Flag),
        ]),
        content: ContentSyntax::Text,
        ..directive("toctree")
    });
    directives.push(DirectiveSyntax {
        optional_arguments: 1,
        final_argument_whitespace: true,
        options: option_kinds([("name", Required)]),
        content: ContentSyntax::Text,
        ..directive("index")
    });
    directives.push(DirectiveSyntax {
        optional_arguments: 1,
        final_argument_whitespace: true,
        options: option_kinds([
            ("label", Required),
            ("name", Required),
            ("class", Value),
            ("nowrap", Flag),
        ]),
        content: ContentSyntax::Text,
        ..directive("math")
    });
    for name in ["sectionauthor", "codeauthor"] {
        directives.push(DirectiveSyntax {
            required_arguments: 1,
            final_argument_whitespace: true,
            argument: ArgumentSyntax::Inline,
            ..directive(name)
        });
    }
    directives.push(DirectiveSyntax {
        content: blocks,
        ..directive("acks")
    });
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        argument: ArgumentSyntax::Inline,
        options: option_kinds([
            ("class", Value),
            ("name", Required),
            ("heading-level", Required),
        ]),
        ..directive("rubric")
    });
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        ..directive("tabularcolumns")
    });
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        ..directive("program")
    });
    let object_flags = [
        ("no-index", Flag),
        ("noindex", Flag),
        ("no-index-entry", Flag),
        ("noindexentry", Flag),
        ("no-contents-entry", Flag),
        ("no-typesetting", Flag),
    ];
    for name in ["option", "cmdoption", "envvar", "describe", "object"] {
        directives.push(DirectiveSyntax {
            required_arguments: 1,
            final_argument_whitespace: true,
            options: option_kinds(object_flags),
            content: blocks,
            ..directive(name)
        });
    }
    let mut confval = object_flags.to_vec();
    confval.extend([("type", Required), ("default", Required)]);
    directives.push(DirectiveSyntax {
        required_arguments: 1,
        final_argument_whitespace: true,
        options: option_kinds_of(confval),
        content: blocks,
        ..directive("confval")
    });
    // The productions are its argument in reStructuredText (as Sphinx),
    // its content in Markdown.
    directives.push(DirectiveSyntax {
        optional_arguments: 1,
        final_argument_whitespace: true,
        content: ContentSyntax::Text,
        ..directive("productionlist")
    });
    // The standard domain's names, with its prefix.
    let prefixed: Vec<DirectiveSyntax> = directives
        .iter()
        .filter(|d| directives::std_domain::DOMAIN_DIRECTIVES.contains(&d.name.as_str()))
        .map(|d| DirectiveSyntax {
            name: format!("std:{}", d.name),
            ..d.clone()
        })
        .collect();
    directives.extend(prefixed);
    // The reStructuredText domain's, which have no names without it.
    for name in directives::rst_domain::DIRECTIVES {
        let mut options = object_flags.to_vec();
        if *name == "rst:directive:option" {
            options.push(("type", Required));
        }
        directives.push(DirectiveSyntax {
            required_arguments: 1,
            final_argument_whitespace: true,
            options: option_kinds_of(options),
            content: blocks,
            ..directive(name)
        });
    }
    let mut roles: Vec<RoleSyntax> = roles::NAMES
        .iter()
        .map(|name| RoleSyntax {
            name: (*name).to_owned(),
            ..RoleSyntax::default()
        })
        .collect();
    for name in directives::std_domain::DOMAIN_ROLES {
        roles.push(RoleSyntax {
            name: format!("std:{name}"),
            ..RoleSyntax::default()
        });
    }
    for name in directives::rst_domain::ROLES {
        roles.push(RoleSyntax {
            name: (*name).to_owned(),
            ..RoleSyntax::default()
        });
    }
    describe(&mut directives, &mut roles);
    Syntax { directives, roles }
}

/// Fills the descriptions of `directives`, their options and `roles`
/// (see [`descriptions`]); a `std:` prefix reads as the name without it.
fn describe(directives: &mut [DirectiveSyntax], roles: &mut [RoleSyntax]) {
    fn base(name: &str) -> &str {
        name.strip_prefix("std:").unwrap_or(name)
    }
    for d in directives {
        let name = base(&d.name).to_owned();
        d.description = descriptions::directive(&name).map(str::to_owned);
        for (option, spec) in &mut d.options {
            spec.description = descriptions::option(&name, option).map(str::to_owned);
        }
    }
    for r in roles {
        r.description = descriptions::role(base(&r.name)).map(str::to_owned);
    }
}

/// A warning about a directive or role.
pub(crate) fn warning(span: Option<Span>, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        message: message.into(),
        span,
        code: Some("sphinx".into()),
        ..Diagnostic::default()
    }
}

/// Turns the plugin's `directive` and `role` nodes into the `custom`
/// nodes the expansion works on: a directive's as `custom:<name>` with
/// the attributes `argument`, `options` and `content`, a role's as
/// `custom:role` with `name` and `text`. Those of other plugins are left
/// alone.
pub(crate) fn adopt(nodes: &mut [Node], syntax: &Syntax) {
    for node in nodes.iter_mut() {
        match node {
            Node::Directive(d) if syntax.directives.iter().any(|s| s.name == d.name) => {
                let d = std::mem::take(d);
                let mut attrs = BTreeMap::new();
                if let Some(argument) = d.argument {
                    attrs.insert("argument".to_owned(), Value::String(argument));
                }
                if !d.options.is_empty() {
                    attrs.insert(
                        "options".to_owned(),
                        Value::Object(d.options.into_iter().collect()),
                    );
                }
                if let Some(content) = d.content {
                    attrs.insert("content".to_owned(), Value::String(content));
                }
                *node = Node::Custom(Custom {
                    span: d.span,
                    kind: d.name,
                    attrs,
                    children: d.children,
                });
            }
            Node::Role(r) if syntax.roles.iter().any(|s| s.name == r.name) => {
                let r = std::mem::take(r);
                let mut attrs = BTreeMap::new();
                attrs.insert("name".to_owned(), Value::String(r.name));
                attrs.insert("text".to_owned(), Value::String(r.text));
                *node = Node::Custom(Custom {
                    span: r.span,
                    kind: "role".to_owned(),
                    attrs,
                    children: r.children,
                });
            }
            _ => {}
        }
        if let Some(children) = node.children_mut() {
            adopt(children, syntax);
        }
    }
}

/// Expands the directives of a document.
fn expand(
    document: &mut Document,
    options: &Options,
    ctx: &Context,
) -> (directives::Notes, Vec<Diagnostic>) {
    let mut cx = directives::Expand::new(options, &document.source, ctx.project());
    cx.document(document);
    (cx.notes, cx.diagnostics)
}

impl RewriteDocument for Only {
    async fn run(
        &self,
        document: &mut Document,
        out: &mut DocumentOutput<Rewrite>,
        ctx: &Context,
    ) -> PluginResult<()> {
        let options = Options::for_format(ctx)?;
        for diagnostic in directives::settle_only(&mut document.children, &options) {
            out.diagnostic(diagnostic);
        }
        Ok(())
    }
}

impl InspectDocument for Collect {
    async fn run(
        &self,
        doc: &Document,
        out: &mut DocumentOutput,
        ctx: &Context,
    ) -> PluginResult<()> {
        let options = Options::for_format(ctx)?;
        let mut document = doc.clone();
        adopt(&mut document.children, &syntax());
        directives::std_domain::parse_pieces(&mut document, ctx).await;
        let (notes, _) = expand(&mut document, &options, ctx);
        for file in &notes.files {
            out.depends_on(file.clone());
        }
        for entry in roles::link_targets(&document, &notes) {
            out.add(&LINK_TARGETS, entry)?;
        }
        out.add(&PAGES, roles::collect(&document, &notes, &options))
    }
}

impl InspectDocument for Titles {
    async fn run(
        &self,
        doc: &Document,
        out: &mut DocumentOutput,
        _ctx: &Context,
    ) -> PluginResult<()> {
        let title = doc
            .metadata
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_owned);
        out.add(
            &LINK_TARGETS,
            LinkTargetEntry::new(
                "doc",
                &roles::document_name(&doc.source),
                &doc.source,
                None,
                title.as_deref(),
            ),
        )?;
        out.add(&TITLES, Title { title })
    }
}

impl RunProject for BuildSite {
    async fn run(&self, out: &mut ProjectOutput, ctx: &Context) -> PluginResult<()> {
        let options = Options::read(ctx.settings())?;
        let pages = ctx.entries(&PAGES)?;
        let titles = ctx.entries(&TITLES)?;
        let mut site: serde_json::Map<String, Value> = pages
            .iter()
            .filter_map(|e| Some((e.source.clone()?, e.value.clone())))
            .collect();
        // A document `collect` was not sent has none of the nodes it
        // reads: it records what `collect` would have, its title alone.
        for entry in titles.iter() {
            let (Some(source), title) = (&entry.source, &entry.value) else {
                continue;
            };
            if !site.contains_key(source) {
                let mut document = Document::new(source.clone());
                if let Some(title) = &title.title {
                    document
                        .metadata
                        .insert("title".to_owned(), Value::String(title.clone()));
                }
                let page = roles::collect(&document, &directives::Notes::default(), &options);
                site.insert(source.clone(), page);
            }
        }
        for (role, kinds) in RST_ROLES {
            out.add(
                &LINK_ROLES,
                LinkRoleEntry {
                    domain: "rst".to_owned(),
                    role: role.to_owned(),
                    kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
                    domains: vec!["rst".to_owned()],
                },
            )?;
        }
        let site = Value::Object(site);
        if let Some(index) = roles::genindex(&site) {
            out.document(index);
            // `:doc:`genindex`` and `:ref:`genindex`` reach it. As in
            // Sphinx, `genindex` is a reserved label: it names the page
            // itself, ahead of any anchor of that name (the index page's
            // own section has one).
            let title = Some("Index");
            out.add(
                &LINK_TARGETS,
                LinkTargetEntry::new("doc", "genindex", roles::GENINDEX, None, title),
            )?;
            out.add(
                &LINK_TARGETS,
                LinkTargetEntry {
                    priority: Some(-1),
                    ..LinkTargetEntry::new("label", "genindex", roles::GENINDEX, None, title)
                },
            )?;
        }
        out.add(&SITE, site)
    }
}

impl RewriteDocument for Apply {
    async fn run(
        &self,
        document: &mut Document,
        out: &mut DocumentOutput<Rewrite>,
        ctx: &Context,
    ) -> PluginResult<()> {
        let options = Options::for_format(ctx)?;
        adopt(&mut document.children, &syntax());
        directives::std_domain::parse_pieces(document, ctx).await;
        let (notes, mut diagnostics) = expand(document, &options, ctx);
        let collected = ctx.entries(&SITE)?;
        let empty = Value::Null;
        let collected = collected.first().map_or(&empty, |e| &e.value);
        let site = roles::Site::new(collected, &ctx.project().files, &options);
        // The pages toctrees name are this page's children in the
        // navigation (`transform-nav`), unless the page says otherwise.
        let children = site.toctree_children(&document.source);
        if options.toctree_nav && !children.is_empty() {
            document
                .metadata
                .entry("nav_children".to_owned())
                .or_insert(Value::Array(children));
        }
        site.resolve(document, &mut diagnostics);
        for diagnostic in diagnostics {
            out.diagnostic(diagnostic);
        }
        for file in notes.files {
            out.depends_on(file);
        }
        Ok(())
    }
}
