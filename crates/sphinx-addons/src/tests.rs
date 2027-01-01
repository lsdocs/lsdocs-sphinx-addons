#![allow(clippy::unwrap_used, clippy::panic)]

use lsdocs_plugin_sdk::Priority;
use lsdocs_plugin_sdk::doctree::{Document, Link, Node, plain_text};
use lsdocs_plugin_sdk::protocol::{
    CollectionParams, Diagnostic, DirectiveSyntax, FormatInfo, HookDocumentParams,
    InitializeParams, ProjectInfo, Stage,
};
use lsdocs_plugin_sdk::relative_path;
use lsdocs_plugin_sdk::testing::{self, context_with_parsers, run};
use serde_json::{Value, json};

use super::{LinkTargetEntry, Options, directives, plugin, syntax};

/// Parses `files` (by extension, with the plugin's syntax) and runs the
/// plugin over them.
async fn build(files: &[(&str, &str)], options: Value) -> Vec<(Document, Vec<Diagnostic>)> {
    build_in(files, options, None).await
}

async fn build_in(
    files: &[(&str, &str)],
    options: Value,
    source_dir: Option<&str>,
) -> Vec<(Document, Vec<Diagnostic>)> {
    build_site(files, &[], options, source_dir).await
}

/// Like `build_in`, with `assets` among the site's files too: files no
/// parser takes, whatever their extension. `.myst` files are parsed as
/// MyST, standing for a parser with an extension of its own.
async fn build_site(
    files: &[(&str, &str)],
    assets: &[&str],
    options: Value,
    source_dir: Option<&str>,
) -> Vec<(Document, Vec<Diagnostic>)> {
    let (mut documents, targets) = unresolved(files, assets, options, source_dir).await;
    for (doc, _) in &mut documents {
        let source = doc.source.clone();
        resolve(&mut doc.children, &targets, &source);
    }
    documents
}

/// Like `build_site`, without resolving references: the documents and
/// the `link-targets` entries the plugin wrote.
async fn unresolved(
    files: &[(&str, &str)],
    assets: &[&str],
    options: Value,
    source_dir: Option<&str>,
) -> (Vec<(Document, Vec<Diagnostic>)>, Vec<LinkTargetEntry>) {
    // Settings are checked here, as the host does before the build.
    Options::read(&options).unwrap();
    let syntax = syntax();
    let mut documents = Vec::new();
    let mut names: Vec<String> = assets.iter().map(|a| (*a).to_owned()).collect();
    for (source, text) in files {
        names.push((*source).to_owned());
        let (doc, diagnostics) = if source.ends_with(".rst") {
            lsdocs_parser_rst::parse(source, text, None, &syntax)
        } else if source.ends_with(".md") || source.ends_with(".myst") {
            lsdocs_parser_markdown::myst::parse_with_syntax(source, text, &syntax)
        } else {
            continue;
        };
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        documents.push(doc);
    }
    names.sort();
    let init = lsdocs_plugin_sdk::Setup::with_settings(
        InitializeParams {
            project: ProjectInfo {
                files: names,
                source_dir: source_dir.map(str::to_owned),
                ..ProjectInfo::default()
            },
            ..InitializeParams::default()
        },
        options,
    );
    // `host/parse` goes to the parsers, as in a site.
    let parsers = vec![
        lsdocs_parser_rst::plugin(),
        lsdocs_parser_markdown::myst::plugin(),
    ];
    let ctx = context_with_parsers(&plugin(), &init, parsers);
    let run = run(&plugin(), &ctx, documents).await.unwrap();
    let targets: Vec<LinkTargetEntry> = run
        .entries("link-targets")
        .into_iter()
        .map(|e| serde_json::from_value(e.value).unwrap())
        .collect();
    (run.documents, targets)
}

/// Resolves `pending_reference` nodes against the plugin's `link-targets`
/// entries, standing in for `transform-links` (which these tests do not
/// run): a role takes the kinds `transform-links` gives it (`ref` and
/// `numref` labels, `keyword` keywords and labels, `option` command line
/// options, `any` everything, the others their own name), labels and terms
/// compare lower-cased, and the lowest `priority` wins, then the first
/// entry. The link's URL is relative to the document, with the anchor.
fn resolve(nodes: &mut [Node], targets: &[LinkTargetEntry], source: &str) {
    for node in nodes.iter_mut() {
        if let Node::PendingReference(r) = node {
            let kinds: &[&str] = match r.role.as_str() {
                "ref" | "numref" => &["label"],
                "keyword" => &["keyword", "label"],
                "option" => &["cmdoption", "option"],
                "dir" => &["directive", "directive:option"],
                "any" => &[],
                role => &[role][..],
            };
            let key = |kind: &str, name: &str| {
                if matches!(kind, "label" | "term") {
                    name.to_lowercase()
                } else {
                    name.to_owned()
                }
            };
            let found = targets
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.domain == r.domain
                        && (kinds.is_empty() || kinds.contains(&e.kind.as_str()))
                        && key(&e.kind, &e.name) == key(&e.kind, &r.target)
                })
                .min_by_key(|(i, e)| (e.priority.unwrap_or(0), *i))
                .map(|(_, e)| e);
            if let Some(entry) = found {
                let target = entry.target.0.clone();
                let document = target.document.clone().unwrap_or_default();
                let mut url = if document == source {
                    String::new()
                } else {
                    relative_path(source, &document)
                };
                if let Some(anchor) = &target.anchor {
                    url.push('#');
                    url.push_str(anchor);
                }
                let mut children = std::mem::take(&mut r.children);
                if children.is_empty()
                    && let Some(title) = &entry.title
                {
                    children = title.0.clone();
                }
                *node = Node::Link(Link {
                    span: r.span,
                    url,
                    title: None,
                    target: Some(target),
                    children,
                });
                continue;
            }
        }
        if let Some(children) = node.children_mut() {
            resolve(children, targets, source);
        }
    }
}

/// `value` without spans, for comparing trees from different sources.
fn without_spans(mut value: Value) -> Value {
    match &mut value {
        Value::Object(map) => {
            map.remove("span");
            for v in map.values_mut() {
                *v = without_spans(v.take());
            }
        }
        Value::Array(items) => {
            for v in items {
                *v = without_spans(v.take());
            }
        }
        _ => {}
    }
    value
}

fn tree(doc: &Document) -> Value {
    without_spans(serde_json::to_value(&doc.children).unwrap())
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.message.as_str()).collect()
}

/// The same page in reStructuredText and in Markdown gives the same tree.
async fn same(rst: &str, md: &str, options: Value) -> Value {
    let out = build(&[("a.rst", rst), ("a.md", md)], options).await;
    let (r, rd) = &out[0];
    let (m, md) = &out[1];
    assert!(rd.is_empty(), "{rd:?}");
    assert!(md.is_empty(), "{md:?}");
    assert_eq!(tree(r), tree(m));
    tree(r)
}

#[tokio::test]
async fn version_notes_and_see_also() {
    let t = same(
        ".. versionadded:: 2.0 The *new* thing.\n\n\
         .. deprecated:: 3.1\n\n   Use other.\n\n\
         .. seealso:: Module *zipfile*\n",
        "```{versionadded} 2.0 The *new* thing.\n```\n\n\
         ```{deprecated} 3.1\nUse other.\n```\n\n\
         ~~~{seealso} Module *zipfile*\n~~~\n",
        Value::Null,
    )
    .await;
    assert_eq!(t[0]["type"], "admonition");
    assert_eq!(t[0]["kind"], "versionadded");
    assert_eq!(t[0]["title"], "Added in version 2.0");
    assert_eq!(t[0]["children"][0]["children"][0]["value"], "The ");
    assert_eq!(t[0]["children"][0]["children"][1]["type"], "emphasis");
    assert_eq!(t[1]["title"], "Deprecated since version 3.1");
    assert_eq!(t[1]["children"][0]["children"][0]["value"], "Use other.");
    assert_eq!(t[2]["kind"], "seealso");
}

/// The top-level admonitions of `rst` and `md`, which are to-do lists of
/// both: the same but for the links.
async fn admonitions(rst: &str, md: &str) -> Vec<Value> {
    let options = json!({"todo_include_todos": true});
    let out = build(&[("a.rst", rst), ("a.md", md)], options).await;
    let of = |document: &Document| -> Vec<Value> {
        let nodes = document.children.iter().filter_map(|n| match n {
            Node::Admonition(a) => Some(json!({
                "kind": a.kind, "title": a.title, "collapsible": a.collapsible,
                "text": plain_text(a.children[..1.min(a.children.len())].iter()
                    .flat_map(Node::children).cloned().collect::<Vec<_>>().as_slice()),
            })),
            _ => None,
        });
        nodes.collect()
    };
    for (_, diagnostics) in &out {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }
    assert_eq!(of(&out[0].0), of(&out[1].0));
    of(&out[0].0)
}

/// The renderer titles an admonition that is only its kind's name, so that
/// a setting can; what a title adds to it stays.
#[tokio::test]
async fn kinds_titles_are_the_renderers() {
    let found = admonitions(
        ".. seealso:: That.\n\n.. todo:: This.\n\n.. todolist::\n\n.. versionadded:: 1.0\n",
        "```{seealso} That.\n```\n\n```{todo}\nThis.\n```\n\n```{todolist}\n```\n\n\
         ```{versionadded} 1.0\n```\n",
    )
    .await;
    let titles: Vec<_> = found
        .iter()
        .map(|a| (a["kind"].as_str().unwrap(), a["title"].as_str()))
        .collect();
    // The list has the to-do of both documents.
    assert_eq!(
        titles,
        [
            ("seealso", None),
            ("todo", None),
            ("todo", None),
            ("todo", None),
            ("versionadded", Some("Added in version 1.0")),
        ]
    );
}

#[tokio::test]
async fn collapsible_on_its_admonitions() {
    for directive in [
        "versionadded",
        "versionchanged",
        "deprecated",
        "versionremoved",
        "seealso",
        "todo",
    ] {
        // A to-do has no argument.
        let argument = if directive == "todo" { "" } else { " 1.0" };
        for (option, expected) in [
            (":collapsible: open", json!("open")),
            (":collapsible: no", json!("closed")),
            (":collapsible:", json!("closed")),
            (":class: x", Value::Null),
        ] {
            let found = admonitions(
                &format!(".. {directive}::{argument}\n   {option}\n\n   Text.\n\n.. todolist::\n"),
                &format!(
                    "```{{{directive}}}{argument}\n{option}\n\nText.\n```\n\n```{{todolist}}\n```\n"
                ),
            )
            .await;
            // A to-do is in its list twice, from both documents.
            assert_eq!(found.len(), if directive == "todo" { 3 } else { 1 });
            for node in found {
                assert_eq!(node["collapsible"], expected, "{directive} {option}");
                let text = if directive == "seealso" {
                    "1.0"
                } else {
                    "Text."
                };
                assert_eq!(node["text"], text, "{directive} {option}");
            }
        }
    }
}

/// Their option `name` is a label.
#[tokio::test]
async fn admonitions_have_labels() {
    for directive in ["versionadded", "deprecated", "seealso"] {
        let t = same(
            &format!(".. {directive}:: 1.0\n   :name: My Label\n\n   Text.\n"),
            &format!("```{{{directive}}} 1.0\n:name: My Label\n\nText.\n```\n"),
            Value::Null,
        )
        .await;
        assert_eq!(
            t[0],
            json!({"type": "object_target", "id": "my-label", "domain": "std",
                   "kind": "label", "name": "My Label"})
        );
        assert_eq!(t[1]["kind"], directive);
    }
    // A name that has no ASCII letters.
    let t = same(
        ".. seealso::\n   :name: \u{437}\u{430} \u{43c}\u{435}\n\n   Text.\n",
        "```{seealso}\n:name: \u{437}\u{430} \u{43c}\u{435}\n\nText.\n```\n",
        Value::Null,
    )
    .await;
    assert_eq!(t[0]["id"], "\u{437}\u{430}-\u{43c}\u{435}");
}

#[tokio::test]
async fn code_blocks_and_highlight() {
    let t = same(
        ".. code-block:: python\n   :caption: Example\n   :name: ex\n   :emphasize-lines: 2\n   :linenos:\n\n   a = 1\n   b = 2\n\n\
         .. highlight:: rust\n\n\
         .. code-block::\n\n   fn main() {}\n",
        "```{code-block} python\n:caption: Example\n:name: ex\n:emphasize-lines: 2\n:linenos:\n\na = 1\nb = 2\n```\n\n\
         ```{highlight} rust\n```\n\n\
         ```{code-block}\nfn main() {}\n```\n",
        Value::Null,
    )
    .await;
    assert_eq!(
        t[0],
        json!({"type": "figure", "id": "ex", "children": [
            {"type": "code_block", "language": "python", "info": "linenos emphasize-lines=2",
             "value": "a = 1\nb = 2"},
            {"type": "caption", "children": [{"type": "text", "value": "Example"}]},
        ]})
    );
    assert_eq!(
        t[1],
        json!({"type": "code_block", "language": "rust", "value": "fn main() {}"})
    );
    // A literal block after `highlight` takes its language.
    let out = build(
        &[("a.rst", ".. highlight:: c\n\nCode::\n\n   int x;\n")],
        Value::Null,
    )
    .await;
    assert_eq!(tree(&out[0].0)[1]["language"], "c");
}

#[tokio::test]
async fn literalinclude_reads_files() {
    let dir = std::env::temp_dir().join(format!("lsdocs-sphinx-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("guide")).unwrap();
    std::fs::write(
        dir.join("guide/code.py"),
        "# start\ndef f():\n    return 1\n# end\nrest\n",
    )
    .unwrap();
    let rst = ".. literalinclude:: code.py\n   :start-after: # start\n   :end-before: # end\n   :lineno-match:\n   :dedent: 4\n\n\
               .. literalinclude:: /guide/code.py\n   :lines: 1, 3-\n   :language: text\n\n\
               .. literalinclude:: missing.py\n";
    let out = build_in(
        &[("guide/a.rst", rst)],
        Value::Null,
        Some(dir.to_str().unwrap()),
    )
    .await;
    std::fs::remove_dir_all(&dir).ok();
    let (doc, diagnostics) = &out[0];
    let t = tree(doc);
    assert_eq!(
        t[0],
        json!({"type": "code_block", "language": "py", "info": "linenos lineno-start=2",
               "value": "f():\nreturn 1"})
    );
    assert_eq!(t[1]["value"], "# start\n    return 1\n# end\nrest");
    assert_eq!(t[1]["language"], "text");
    assert_eq!(
        messages(diagnostics),
        [
            "literalinclude: cannot find \"missing.py\"",
            "non-whitespace stripped by dedent"
        ]
        .iter()
        .rev()
        .copied()
        .collect::<Vec<_>>()
    );
}

/// `only` is settled on its own, before the hooks that read what a page
/// holds: another plugin's directives in it stay or go with it.
#[tokio::test]
async fn only_leaves_its_content_to_the_other_plugins() {
    let mut syntax = syntax();
    syntax.directives.push(DirectiveSyntax {
        name: "py:function".into(),
        required_arguments: 1,
        ..DirectiveSyntax::default()
    });
    let page = "`````{only} html\n```{py:function} shown\n```\n````{only} not draft\n```{py:function} hidden\n```\n````\n`````\n\n\
                > ```{only} not html\n> Hidden.\n> ```\n> Kept.\n\n```{only} html and\nBroken.\n```\n";
    let (mut document, diagnostics) =
        lsdocs_parser_markdown::myst::parse_with_syntax("a.md", page, &syntax);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let options = Options {
        tags: vec!["draft".into()],
        format_tags: directives::format_tags(&FormatInfo::default()),
        ..Options::default()
    };
    let diagnostics = directives::settle_only(&mut document.children, &options);
    let names: Vec<_> = document
        .descendants()
        .filter_map(|n| match n {
            Node::Directive(d) => Some((d.name.as_str(), d.argument.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(names, [("py:function", Some("shown"))]);
    assert_eq!(plain_text(&document.children).trim(), "Kept.");
    let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["invalid \"only\" expression \"html and\": unexpected end"]
    );
    assert!(diagnostics[0].span.is_some());
}

/// The same page in a build of each format, also where `only` comes in
/// after the hook of that name.
#[tokio::test]
async fn only_follows_the_format() {
    let conditions = [
        "html",
        "latex",
        "pdf",
        "typst",
        "print",
        "builder_html",
        "not html",
        "format_latex or format_pdf",
    ];
    let page = |also: &str| -> Document {
        let blocks: String = (1..)
            .zip(conditions)
            .map(|(n, c)| format!(".. only:: {c}{also}\n\n   {n}\n\n"))
            .collect();
        let (document, diagnostics) = lsdocs_parser_rst::parse("a.rst", &blocks, None, &syntax());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        document
    };
    let format = |name: &str, markup: &str| FormatInfo {
        name: name.into(),
        markup: markup.into(),
    };
    let setup =
        |options| lsdocs_plugin_sdk::Setup::with_settings(InitializeParams::default(), options);
    for (format, kept) in [
        (format("html", "html"), "1 6"),
        (format("latex", "latex"), "2 5 7 8"),
        (format("pdf", "typst"), "3 4 5 7 8"),
    ] {
        let name = format.name.clone();
        let text = |document: &Document| -> String {
            let blocks: Vec<_> = document
                .children
                .iter()
                .map(|n| plain_text(std::slice::from_ref(n)))
                .collect();
            blocks.join(" ")
        };
        let ctx = testing::context_for(&setup(Value::Null), format.clone());
        let out = run(&plugin(), &ctx, vec![page("")]).await.unwrap();
        assert_eq!(text(&out.documents[0].0), kept, "{name}");

        // `apply` alone, as for a doc comment's.
        let params = HookDocumentParams {
            hook: "apply".into(),
            document: page(""),
            format: format.clone(),
        };
        plugin()
            .collection(
                CollectionParams {
                    name: "sphinx-addons-site".into(),
                    entries: Vec::new(),
                    format: format.clone(),
                },
                &ctx,
            )
            .await
            .unwrap();
        let result = plugin().hook_document(params, &ctx).await.unwrap();
        assert_eq!(text(&result.document.unwrap()), kept, "{name}");

        // The setting's tags hold in each.
        let ctx = testing::context_for(&setup(json!({"tags": ["draft"]})), format);
        let out = run(&plugin(), &ctx, vec![page(" or draft")]).await.unwrap();
        assert_eq!(text(&out.documents[0].0), "1 2 3 4 5 6 7 8", "{name}");
    }
}

#[tokio::test]
async fn todos_only_and_authors() {
    let options = json!({"todo_include_todos": true, "tags": ["draft"], "show_authors": true});
    let t = same(
        ".. todo:: Write this.\n\n\
         .. only:: html and draft\n\n   Shown.\n\n\
         .. only:: not html\n\n   Hidden.\n\n\
         .. sectionauthor:: Ann *Author*\n",
        "```{todo}\nWrite this.\n```\n\n\
         ```{only} html and draft\nShown.\n```\n\n\
         ```{only} not html\nHidden.\n```\n\n\
         ```{sectionauthor} Ann *Author*\n```\n",
        options.clone(),
    )
    .await;
    assert_eq!(t[0], json!({"type": "anchor", "id": "todo-1"}));
    assert_eq!(t[1]["kind"], "todo");
    assert_eq!(t[2]["children"][0]["value"], "Shown.");
    assert_eq!(t.as_array().unwrap().len(), 4);
    let author: Document =
        serde_json::from_value(json!({"source": "x", "children": [t[3]]})).unwrap();
    assert_eq!(plain_text(&author.children), "Section author: Ann Author");
    // The todo list has the todos of every document, with links to them.
    let out = build(
        &[
            ("a.rst", ".. todo:: First.\n"),
            ("b.md", "```{todo}\nSecond.\n```\n\n```{todolist}\n```\n"),
        ],
        options,
    )
    .await;
    let t = tree(&out[1].0);
    let listed: Vec<_> = t.as_array().unwrap()[2..]
        .iter()
        .map(|n| n["kind"].clone())
        .collect();
    assert_eq!(listed, [json!("todo"), json!("todo")]);
    assert_eq!(t[2]["children"][0]["children"][0]["value"], "First.");
    assert_eq!(t[2]["children"][1]["children"][1]["url"], "a.rst#todo-1");
    assert_eq!(t[3]["children"][1]["children"][1]["url"], "#todo-1");
    // Off by default.
    let out = build(
        &[(
            "a.rst",
            ".. todo:: x\n\n.. todolist::\n\n.. sectionauthor:: me\n",
        )],
        Value::Null,
    )
    .await;
    assert_eq!(out[0].0.children, []);
}

/// The spans of a to-do are of the page it is written on, so in a list on
/// another page its nodes are at the list.
#[tokio::test]
async fn listed_todos_are_at_their_list() {
    let out = build(
        &[
            ("a.md", "Some text first.\n\n```{todo}\nSee *this*.\n```\n"),
            ("b.md", "```{todolist}\n```\n"),
        ],
        json!({"todo_include_todos": true}),
    )
    .await;
    let list = out[1].0.children[0].span().unwrap();
    assert_eq!((list.start, list.source), (0, None));
    let mut seen = 0;
    for node in out[1].0.children.iter().flat_map(|n| n.descendants()) {
        if let Some(span) = node.span() {
            assert_eq!(span, list, "{node:?}");
            seen += 1;
        }
    }
    assert!(seen > 3, "{:#?}", out[1].0);
}

/// What a listed to-do says means what it does on its own page.
#[tokio::test]
async fn listed_todos_are_resolved() {
    let todo = "(lab)=\n# A\n\n````{todo}\n\
        {ref}`lab`, {doc}`other`, {kbd}`Ctrl`, {download}`f.txt`, {eq}`none`,\n\
        [page](other.md#x), [here](#lab), [web](https://x.y/a#b), [list](../b.md#c), ![P](p.png?v=1)\n\n\
        (inner)=\nInner.\n\n\
        ```{todolist}\n```\n````\n";
    let run = |list: &'static str| async move {
        let files = [
            ("sub/a.md", todo),
            ("sub/other.md", "# O\n"),
            (list, "```{todolist}\n```\n"),
        ];
        let (mut documents, targets) =
            unresolved(&files, &[], json!({"todo_include_todos": true}), None).await;
        let (mut document, _) = documents.remove(2);
        resolve(&mut document.children, &targets, list);
        document
    };
    let urls = |document: &Document| -> Vec<String> {
        document
            .descendants()
            .filter_map(|n| match n {
                Node::Link(l) => Some(l.url.clone()),
                Node::Image(i) => Some(i.url.clone()),
                _ => None,
            })
            .collect()
    };
    let expected = |sub: &str, b: &str| {
        [
            &format!("{sub}a.md#lab"),
            &format!("{sub}other.md"),
            &format!("{sub}f.txt"),
            &format!("{sub}other.md#x"),
            &format!("{sub}a.md#lab"),
            "https://x.y/a#b",
            b,
            &format!("{sub}p.png?v=1"),
            &format!("{sub}a.md#todo-1"),
        ]
        .map(str::to_owned)
    };
    let list = run("b.md").await;
    assert_eq!(urls(&list), expected("sub/", "#c"));
    let kinds: Vec<_> = list.descendants().map(Node::kind).collect();
    // Its anchors are on its page, and it does not list itself.
    assert!(kinds.iter().all(|k| k != "anchor"), "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| *k == "admonition").count(), 1);
    let customs = |document: &Document| -> Vec<String> {
        let customs = document.descendants().filter_map(|n| match n {
            Node::Custom(c) => Some(c.kind.clone()),
            _ => None,
        });
        customs.collect()
    };
    assert_eq!(customs(&list), ["kbd"]);
    let list = run("z/y/b.md").await;
    assert_eq!(urls(&list), expected("../../sub/", "../../b.md#c"));
}

#[test]
fn moved_urls_lead_to_the_same_place() {
    for (url, from, to, expected) in [
        // Directories.
        ("./", "sub/a.md", "sub/b.md", "./"),
        ("./", "a.md", "b.md", "./"),
        ("../guide/", "sub/a.md", "guide/c.md", "./"),
        ("../guide", "sub/a.md", "guide/b.md", "../guide"),
        ("../", "sub/a.md", "b.md", "./"),
        ("..", "sub/a.md", "b.md", "./"),
        ("../", "sub/a.md", "z/b.md", "../"),
        ("../../", "x/y/a.md", "x/y/z/b.md", "../../../"),
        ("img/", "sub/a.md", "b.md", "sub/img/"),
        // Above the source directory.
        ("../README.md", "a.md", "dev/b.md", "../../README.md"),
        ("../../x/y.md#z", "dev/a.md", "b.md", "../x/y.md#z"),
        // Names with characters that mean something in a URL.
        ("p.png", "c#/a.md", "b.md", "c%23/p.png"),
        ("p%20q.png", "100%/a.md", "b.md", "100%25/p%20q.png"),
        ("p.png", "c#/a.md", "c#/d/b.md", "../p.png"),
        ("#x", "c?/a.md", "b.md", "c%3F/a.md#x"),
        ("#x", "sub/a.md", "sub/b.md", "a.md#x"),
        // Not relative.
        ("/p.png", "sub/a.md", "b.md", "/p.png"),
        ("mailto:me@x.y", "sub/a.md", "b.md", "mailto:me@x.y"),
    ] {
        let moved = crate::roles::move_url(url, from, to);
        assert_eq!(moved, expected, "{url} from {from} to {to}");
    }
}

/// A problem in a to-do is reported where it is written, not at each list.
#[tokio::test]
async fn problems_in_todos_are_reported_once() {
    let out = build(
        &[
            (
                "a.md",
                "```{todo}\nSee {eq}`none` and {ref}`nowhere`.\n```\n",
            ),
            ("b.md", "```{todolist}\n```\n"),
        ],
        json!({"todo_include_todos": true}),
    )
    .await;
    assert_eq!(out[0].1.len(), 1, "{:?}", out[0].1);
    assert!(out[1].1.is_empty(), "{:?}", out[1].1);
    let optional = |d: &Document| -> Vec<bool> {
        let references = d.descendants().filter_map(|n| match n {
            Node::PendingReference(r) => Some(r.optional),
            _ => None,
        });
        references.collect()
    };
    assert_eq!(optional(&out[0].0), [false]);
    assert_eq!(optional(&out[1].0), [true]);
}

#[tokio::test]
async fn glossary_terms_and_references() {
    let options = json!({"numfig": true});
    let out = build(
        &[
            (
                "terms.rst",
                ".. glossary::\n   :sorted:\n\n   Zebra\n      An animal.\n\n   Apple\n      A fruit.\n\n\
                 .. _fig-one:\n\n.. figure:: pic.png\n\n   The caption.\n\n\
                 .. math:: e^{i\\pi} = -1\n   :label: euler\n",
            ),
            (
                "use.md",
                "# Use\n\nSee {term}`apple`, {term}`the animal <Zebra>`, {numref}`fig-one`, \
                 {numref}`Figure {number}: {name} <fig-one>`, {eq}`euler`, {ref}`fig-one`, \
                 {ref}`text <fig-one>`, {doc}`terms` and {any}`apple`.\n",
            ),
        ],
        options,
    )
    .await;
    let (terms, d) = &out[0];
    assert!(d.is_empty(), "{d:?}");
    let t = tree(terms);
    assert_eq!(t[0]["kind"], "glossary");
    let list = &t[0]["children"][0]["children"];
    assert_eq!(
        list[0]["children"][0],
        json!({"type": "object_target", "id": "term-Apple", "domain": "std", "kind": "term", "name": "Apple"})
    );
    assert_eq!(list[2]["children"][0]["id"], "term-Zebra");
    // numfig numbers the caption.
    let caption = &t[1]["children"][1]["children"];
    assert_eq!(caption[0]["value"], "Fig. 1 ");
    assert_eq!(t[2], json!({"type": "anchor", "id": "equation-euler"}));
    assert_eq!(t[3]["value"], "e^{i\\pi} = -1 \\tag{1}");

    let (doc, d) = &out[1];
    assert!(d.is_empty(), "{d:?}");
    let links: Vec<_> = doc
        .descendants()
        .filter_map(|n| match n {
            Node::Link(l) => Some(json!([l.url, l.target, plain_text(&l.children)])),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            json!(["terms.rst#term-Apple", {"document": "terms.rst", "anchor": "term-Apple"}, "apple"]),
            json!(["terms.rst#term-Zebra", {"document": "terms.rst", "anchor": "term-Zebra"}, "the animal"]),
            json!(["terms.rst#fig-one", {"document": "terms.rst", "anchor": "fig-one"}, "Fig. 1"]),
            json!(["terms.rst#fig-one", {"document": "terms.rst", "anchor": "fig-one"}, "Figure 1: The caption."]),
            json!(["terms.rst#equation-euler", {"document": "terms.rst", "anchor": "equation-euler"}, "(1)"]),
            // `ref` shows the caption or title.
            json!(["terms.rst#fig-one", {"document": "terms.rst", "anchor": "fig-one"}, "The caption."]),
            json!(["terms.rst#fig-one", {"document": "terms.rst", "anchor": "fig-one"}, "text"]),
            json!(["terms.rst", {"document": "terms.rst"}, ""]),
            json!(["terms.rst#term-Apple", {"document": "terms.rst", "anchor": "term-Apple"}, "apple"]),
        ]
    );
    // Misses are left for other resolvers, showing the text; a disabled
    // `numref` is a warning.
    let out = build(
        &[("a.md", "{term}`nope` {doc}`nope` {numref}`x`\n")],
        Value::Null,
    )
    .await;
    assert_eq!(
        messages(&out[0].1),
        ["numfig is disabled. :numref: is ignored."]
    );
    assert_eq!(plain_text(&out[0].0.children), "nope nope x");
}

/// `kbd`: a key per part, as Sphinx splits them: on `-`, `+`, `^` or
/// spaces between two characters, two-word keys (`Page Up`) kept whole.
#[tokio::test]
async fn compound_keys() {
    let t = same(
        ":kbd:`Ctrl+Alt+Del` :kbd:`Ctrl+-` :kbd:`Shift Page Up` :kbd:`Caps Lock` :kbd:`-`\n",
        "{kbd}`Ctrl+Alt+Del` {kbd}`Ctrl+-` {kbd}`Shift Page Up` {kbd}`Caps Lock` {kbd}`-`\n",
        Value::Null,
    )
    .await;
    // Each key a `kbd`, separators text: what the keys and text are.
    let shape = |nodes: &Value| -> Vec<String> {
        nodes
            .as_array()
            .unwrap()
            .iter()
            .map(|n| match n["kind"].as_str() {
                Some("kbd") => format!("[{}]", plain(&n["children"])),
                _ => n["value"].as_str().unwrap().to_owned(),
            })
            .collect()
    };
    assert_eq!(
        shape(&t[0]["children"]),
        [
            "[Ctrl]",
            "+",
            "[Alt]",
            "+",
            "[Del]",
            " ",
            "[Ctrl]",
            "+",
            "[-]",
            " ",
            "[Shift]",
            " ",
            "[Page Up]",
            " ",
            "[Caps Lock]",
            " ",
            "[-]",
        ]
    );
}

#[tokio::test]
async fn inline_roles() {
    let t = same(
        ":kbd:`Enter` :abbr:`LIFO (last-in, first-out)` :guilabel:`&Cancel` \
         :menuselection:`File --> &Open` :samp:`print({x})` :file:`a.txt` \
         :command:`ls` :dfn:`term` :regexp:`a+`\n",
        "{kbd}`Enter` {abbr}`LIFO (last-in, first-out)` {guilabel}`&Cancel` \
         {menuselection}`File --> &Open` {samp}`print({x})` {file}`a.txt` \
         {command}`ls` {dfn}`term` {regexp}`a+`\n",
        Value::Null,
    )
    .await;
    let p = &t[0]["children"];
    assert_eq!(
        p[0],
        json!({"type": "custom", "kind": "kbd", "attrs": {"inline": true, "html_tag": "kbd"},
               "children": [{"type": "text", "value": "Enter"}]})
    );
    assert_eq!(p[2]["attrs"]["title"], "last-in, first-out");
    assert_eq!(p[2]["children"][0]["value"], "LIFO");
    assert_eq!(p[4]["children"][0]["kind"], "accelerator");
    assert_eq!(p[4]["children"][1]["value"], "ancel");
    assert_eq!(p[6]["children"][0]["value"], "File \u{2023} ");
    assert_eq!(p[8]["kind"], "samp");
    assert_eq!(p[8]["children"][1]["type"], "emphasis");
    assert_eq!(p[10], json!({"type": "inline_code", "value": "a.txt"}));
    assert_eq!(p[12]["type"], "strong");
    assert_eq!(p[14]["type"], "emphasis");
    assert_eq!(p[16], json!({"type": "inline_code", "value": "a+"}));
}

#[tokio::test]
async fn hlist_and_centered() {
    let t = same(
        ".. hlist::\n   :columns: 2\n\n   * a\n   * b\n   * c\n\n\
         .. centered:: Big *news*\n",
        "```{hlist}\n:columns: 2\n\n* a\n\n* b\n\n* c\n```\n\n\
         ```{centered} Big *news*\n```\n",
        Value::Null,
    )
    .await;
    assert_eq!(t[0]["kind"], "hlist");
    let sizes: Vec<_> = t[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["children"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, [2, 1]);
    assert_eq!(t[1]["kind"], "centered");
    assert_eq!(t[1]["children"][0]["children"][0]["type"], "strong");
}

#[tokio::test]
async fn toctrees_list_documents_and_sections() {
    let out = build(
        &[
            (
                "index.rst",
                "Home\n====\n\n.. toctree::\n   :caption: Contents\n   :maxdepth: 2\n\n   guide/intro\n   Elsewhere <https://x.test>\n\n\
                 .. toctree::\n   :glob:\n   :hidden:\n\n   ref/*\n",
            ),
            (
                "guide/intro.md",
                "# Intro {#intro}\n\n## Setup {#setup}\n\n### Deep {#deep}\n",
            ),
            ("ref/a.rst", "A\n=\n"),
            ("ref/b.md", "# B\n"),
        ],
        Value::Null,
    )
    .await;
    let (index, d) = &out[0];
    assert!(d.is_empty(), "{d:?}");
    let t = tree(index);
    let toctree = &t[0]["children"][1];
    assert_eq!(toctree["kind"], "toctree");
    assert_eq!(
        toctree["children"][0]["children"][0]["children"][0]["value"],
        "Contents"
    );
    let items = &toctree["children"][1]["children"];
    let intro = &items[0]["children"];
    assert_eq!(intro[0]["children"][0]["url"], "guide/intro.md");
    // Sections to depth 2: Setup, not Deep.
    let setup = &intro[1]["children"][0]["children"];
    assert_eq!(setup[0]["children"][0]["url"], "guide/intro.md#setup");
    assert_eq!(setup.as_array().unwrap().len(), 1);
    assert_eq!(
        items[1]["children"][0]["children"][0]["url"],
        "https://x.test"
    );
    // The hidden toctree shows nothing; glob found both.
    assert_eq!(t[0]["children"].as_array().unwrap().len(), 2);
    // A bad entry is a warning.
    let out = build(&[("index.rst", ".. toctree::\n\n   nope\n")], Value::Null).await;
    assert_eq!(
        messages(&out[0].1),
        ["toctree contains reference to nonexisting document \"nope\""]
    );
}

/// Documents are the files parsers took, whatever their extension: not
/// the files with a document's extension.
#[tokio::test]
async fn documents_are_the_parsed_files() {
    let out = build_site(
        &[
            (
                "index.rst",
                "Home\n====\n\nSee :doc:`notes` and :doc:`old`.\n\n\
                 .. toctree::\n   :glob:\n\n   notes\n   old\n   ref/*\n",
            ),
            ("notes.myst", "# Notes\n"),
            ("ref/a.myst", "# A\n"),
        ],
        &["old.md", "ref/b.rst"],
        Value::Null,
        None,
    )
    .await;
    let (index, d) = &out[0];
    assert_eq!(
        messages(d),
        ["toctree contains reference to nonexisting document \"old\"",]
    );
    let t = tree(index);
    let para = &t[0]["children"][1]["children"];
    assert_eq!(para[1]["url"], "notes.myst");
    let items = &t[0]["children"][2]["children"][0]["children"];
    let urls: Vec<&str> = items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["children"][0]["children"][0]["url"].as_str().unwrap())
        .collect();
    assert_eq!(urls, ["notes.myst", "ref/a.myst"]);
}

#[test]
fn line_specs_and_globs() {
    use crate::directives::{glob, line_spec};
    assert_eq!(line_spec("1,3-4,6-", 7).unwrap(), [1, 3, 4, 6, 7]);
    assert_eq!(line_spec("-2", 5).unwrap(), [1, 2]);
    assert!(line_spec("x", 5).is_err());
    assert!(glob("ref/*", "ref/a"));
    assert!(!glob("ref/*", "ref/sub/a"));
    assert!(glob("ref/**", "ref/sub/a"));
    assert!(glob("r?f/a", "ref/a"));
}

#[test]
fn invalid_options_are_an_error() {
    let err = Options::read(&json!({"nope": 1})).unwrap_err();
    assert!(err.message().contains("nope"), "{err}");
}

#[tokio::test]
async fn index_entries_make_an_index_page() {
    let out = build(
        &[
            (
                "a.rst",
                ".. index::\n   single: loop; for\n   pair: list; tuple\n\n\
                 .. index::\n   !Python\n   see: snake; Python\n\n\
                 Some :index:`banana` and :index:`text <apple, pear>`.\n\n\
                 See :ref:`genindex`.\n",
            ),
            ("b.md", "{index}`Apple`\n"),
        ],
        Value::Null,
    )
    .await;
    assert!(out[0].1.is_empty(), "{:?}", out[0].1);
    let a = tree(&out[0].0);
    assert_eq!(a[0], json!({"type": "anchor", "id": "index-0"}));
    let para = &a[2]["children"];
    assert_eq!(para[1], json!({"type": "anchor", "id": "index-2"}));
    assert_eq!(para[2]["value"], "banana");
    assert_eq!(para[5]["value"], "text");
    let link = &a[3]["children"][1];
    assert_eq!(link["target"], json!({"document": "genindex.md"}));
    assert_eq!(link["children"][0]["value"], "Index");
    // The generated page comes last.
    let (index, d) = &out[2];
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(index.source, "genindex.md");
    assert_eq!(index.metadata["nav_exclude"], json!(true));
    let mut lines = Vec::new();
    fn walk(nodes: &[Node], depth: usize, out: &mut Vec<String>) {
        for node in nodes {
            match node {
                Node::Heading(h) => out.push(format!("# {}", plain_text(&h.children))),
                Node::ListItem(item) => {
                    let line = item
                        .children
                        .first()
                        .map(|p| {
                            p.children()
                                .iter()
                                .map(|n| match n {
                                    Node::Link(l) => {
                                        format!("[{}]({})", plain_text(&l.children), l.url)
                                    }
                                    other => plain_text(std::slice::from_ref(other)),
                                })
                                .collect::<String>()
                        })
                        .unwrap_or_default();
                    out.push(format!("{}{line}", "  ".repeat(depth)));
                    walk(&item.children[1..], depth + 1, out);
                    continue;
                }
                Node::List(l) => walk(&l.children, depth, out),
                _ => walk(node.children(), depth, out),
            }
        }
    }
    walk(&index.children, 0, &mut lines);
    assert_eq!(
        lines,
        [
            "# Index",
            "# A",
            "[Apple](a.rst#index-3), [[2]](b.md#index-0)",
            "# B",
            "[banana](a.rst#index-2)",
            "# L",
            "list",
            "  [tuple](a.rst#index-0)",
            "loop",
            "  [for](a.rst#index-0)",
            "# P",
            "[pear](a.rst#index-3)",
            "[Python](a.rst#index-1)",
            "# S",
            "snake",
            "  see Python",
            "# T",
            "tuple",
            "  [list](a.rst#index-0)",
        ],
        "{lines:#?}"
    );
}

#[tokio::test]
async fn rubrics() {
    let t = same(
        ".. rubric:: Notes *here*\n   :heading-level: 3\n\n.. rubric:: Plain\n",
        "```{rubric} Notes *here*\n:heading-level: 3\n```\n\n```{rubric} Plain\n```\n",
        Value::Null,
    )
    .await;
    assert_eq!(t[0]["kind"], "rubric");
    assert_eq!(t[0]["attrs"], json!({"html_tag": "h3"}));
    assert_eq!(t[0]["children"][1]["type"], "emphasis");
    assert_eq!(t[1]["attrs"], json!({"html_tag": "p"}));
}

#[tokio::test]
async fn numbered_toctrees_and_navigation() {
    let out = build(
        &[
            (
                "index.rst",
                "Home\n====\n\n.. toctree::\n   :numbered:\n   :hidden:\n\n   one\n   two\n",
            ),
            (
                "one.md",
                "# One {#one}\n\n## Part {#part}\n\nSee {numref}`part` and {numref}`Sec. %s <two>`.\n\n\
                 ```{toctree}\nsub\n```\n",
            ),
            ("two.md", "# Two {#two}\n"),
            ("sub.md", "# Sub {#sub}\n"),
        ],
        json!({"numfig": true}),
    )
    .await;
    let (index, _) = &out[0];
    assert_eq!(
        index.metadata["nav_children"],
        json!(["/one.md", "/two.md"])
    );
    // Hidden: nothing shown.
    assert_eq!(tree(index)[0]["children"].as_array().unwrap().len(), 1);
    let (one, d) = &out[1];
    assert!(d.is_empty(), "{d:?}");
    let headings: Vec<String> = one
        .descendants()
        .filter_map(|n| match n {
            Node::Heading(h) => Some(plain_text(&h.children)),
            _ => None,
        })
        .collect();
    assert_eq!(headings, ["1. One", "1.1. Part"]);
    let links: Vec<String> = one
        .descendants()
        .filter_map(|n| match n {
            Node::Link(l) => Some(format!("{} -> {}", plain_text(&l.children), l.url)),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            "Section 1.1 -> #part",
            "Sec. 2 -> two.md#two",
            "1.2. Sub -> sub.md"
        ]
    );
    assert_eq!(one.metadata["nav_children"], json!(["/sub.md"]));
    let (sub, _) = &out[3];
    assert_eq!(plain_text(&sub.children), "1.2. Sub");
}

/// The pages of a captioned toctree are a group in the navigation.
#[tokio::test]
async fn captions_group_the_navigation() {
    let out = build(
        &[
            (
                "index.rst",
                "Home\n====\n\n\
                 .. toctree::\n\n   one\n\n\
                 .. toctree::\n   :caption: Guide\n   :hidden:\n\n   two\n\n\
                 .. toctree::\n   :caption: Guide\n   :glob:\n\n   sub/*\n\n\
                 .. toctree::\n\n   three\n\n\
                 .. toctree::\n   :caption: Links\n\n   Site <https://example.com>\n",
            ),
            (
                "one.md",
                "---\nnav_children: [two.md]\n---\n\n# One\n\n\
                 ```{toctree}\n:caption: Mine\nthree\n```\n",
            ),
            ("sub/a.md", "# A\n"),
            ("sub/b.md", "# B\n"),
            ("three.md", "# Three\n"),
            ("two.md", "# Two\n"),
        ],
        Value::Null,
    )
    .await;
    assert_eq!(
        out[0].0.metadata["nav_children"],
        json!([
            "/one.md",
            {"title": "Guide", "children": ["/two.md"]},
            {"title": "Guide", "children": ["/sub/a.md", "/sub/b.md"]},
            "/three.md",
        ])
    );
    // A page's own list wins.
    assert_eq!(out[1].0.metadata["nav_children"], json!(["two.md"]));
}

/// The ids a tree's anchors and object targets have, in order.
fn anchor_ids(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match value {
        Value::Object(map) => {
            if map.get("type") == Some(&json!("anchor"))
                || map.get("type") == Some(&json!("object_target"))
            {
                out.push(map["id"].as_str().unwrap().to_owned());
            }
            for v in map.values() {
                out.extend(anchor_ids(v));
            }
        }
        Value::Array(items) => {
            for v in items {
                out.extend(anchor_ids(v));
            }
        }
        _ => {}
    }
    out
}

/// The text of a tree.
fn plain(value: &Value) -> String {
    match value {
        Value::Object(map) => match map.get("value") {
            Some(Value::String(s)) => s.clone(),
            _ => map.get("children").map(plain).unwrap_or_default(),
        },
        Value::Array(items) => items.iter().map(plain).collect(),
        _ => String::new(),
    }
}

/// The links of a tree (`url`), in order.
fn urls(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match value {
        Value::Object(map) => {
            if map.get("type") == Some(&json!("link")) {
                out.push(map["url"].as_str().unwrap().to_owned());
            }
            for v in map.values() {
                out.extend(urls(v));
            }
        }
        Value::Array(items) => {
            for v in items {
                out.extend(urls(v));
            }
        }
        _ => {}
    }
    out
}

#[tokio::test]
async fn std_objects() {
    let t = same(
        ".. program:: git commit\n\n\
         .. option:: -m MSG, --message=MSG\n\n   Commit.\n\n\
         .. std:envvar:: GIT_DIR\n\n\
         .. confval:: core.editor\n   :type: string\n   :default: vi\n\n   The editor.\n\n\
         .. describe:: anything at all\n\n\
         .. productionlist:: git\n   rev: `name` | `name` \"~\" DIGIT+\n      : | `~other:x`\n   n: DIGIT+\n",
        "```{program} git commit\n```\n\n\
         ```{option} -m MSG, --message=MSG\n\nCommit.\n```\n\n\
         ```{std:envvar} GIT_DIR\n```\n\n\
         ```{confval} core.editor\n:type: string\n:default: vi\n\nThe editor.\n```\n\n\
         ```{describe} anything at all\n```\n\n\
         ```{productionlist} git\nrev: `name` | `name` \"~\" DIGIT+\n   : | `~other:x`\nn: DIGIT+\n```\n",
        Value::Null,
    )
    .await;
    assert_eq!(
        anchor_ids(&t),
        [
            "cmdoption-git-commit-m",
            "cmdoption-git-commit-message",
            "envvar-GIT_DIR",
            "confval-core.editor",
            "grammar-token-git-rev",
            "grammar-token-git-n",
        ]
    );
    let option = &t[0];
    assert_eq!(option["kind"], "desc");
    assert_eq!(
        option["attrs"],
        json!({"domain": "std", "objtype": "option"})
    );
    // The signature, then the description.
    let list = &option["children"][0]["children"];
    assert_eq!(list.as_array().unwrap().len(), 2);
    let signature = &list[0]["children"];
    assert_eq!(signature[2]["children"][0]["value"], "-m");
    assert_eq!(signature[3]["value"], " MSG");
    assert_eq!(signature[5]["children"][0]["value"], "--message");
    assert_eq!(signature[6]["value"], "=MSG");
    // confval: its type and default before its content.
    let confval = &t[2]["children"][0]["children"][1]["children"];
    assert_eq!(plain(&confval[0]), "Type: string");
    assert_eq!(plain(&confval[1]), "Default: vi");
    assert_eq!(plain(&confval[2]), "The editor.");
    // describe: no target, no domain.
    assert_eq!(t[3]["attrs"], json!({"objtype": "describe"}));
    // productionlist: drawn like a code block, `pre` around one `code`
    // holding the productions, a newline apart, the names aligned; a token
    // no production names is pending (linked ones: `std_references`).
    let list = &t[4];
    assert_eq!(list["attrs"], json!({"group": "git", "html_tag": "pre"}));
    let code = &list["children"][0];
    assert_eq!(code["kind"], "productions");
    assert_eq!(code["attrs"], json!({"html_tag": "code", "inline": true}));
    let production = &code["children"];
    assert_eq!(
        production[1],
        json!({"type": "strong", "children": [{"type": "text", "value": "rev"}]})
    );
    assert_eq!(production[2]["value"], " ::= ");
    // A token no production names is left for other resolvers.
    assert_eq!(production[3]["type"], "pending_reference");
    assert_eq!(plain(&production[3]), "name");
    let continued = production
        .as_array()
        .unwrap()
        .iter()
        .position(|n| n["value"] == "\n")
        .unwrap();
    assert_eq!(production[continued + 1]["value"], "        ");
    assert_eq!(
        plain(code),
        "rev ::= name | name \"~\" DIGIT+\n        | x\nn   ::= DIGIT+"
    );
}

#[tokio::test]
async fn std_references() {
    let out = build(
        &[
            (
                "cli.rst",
                ".. _commands:\n\nCommands\n========\n\n\
                 .. option:: --version\n            -V\n\n\
                 .. program:: git commit\n\n\
                 .. option:: -m MSG\n\n\
                 .. program:: None\n\n\
                 .. option:: -v\n\n\
                 .. envvar:: GIT_DIR\n\n\
                 .. confval:: core.editor\n\n\
                 .. productionlist:: git\n   rev: `name`\n   name: WORD\n",
            ),
            (
                "use.md",
                "# Use\n\n\
                 {option}`--version`, {option}`-V`, {option}`git commit -m`,\n\
                 {option}`-v`, {std:option}`-v`, {envvar}`GIT_DIR`, {confval}`core.editor`,\n\
                 {token}`~git:rev`, {token}`git:name`, {keyword}`commands`.\n\n\
                 ```{program} git commit\n```\n\n\
                 {option}`-m=hi`\n\n\
                 {option}`-x`, {keyword}`nope`, {confval}`nope`, {envvar}`NOPE`, {token}`nope`\n",
            ),
        ],
        Value::Null,
    )
    .await;
    let (use_md, d) = &out[1];
    // Misses are left for other resolvers, an option with its program.
    assert!(d.is_empty(), "{d:?}");
    let t = tree(use_md);
    let missed: Vec<_> = of_type(&t, "pending_reference")
        .into_iter()
        .map(|r| {
            (
                r["role"].clone(),
                r["target"].clone(),
                r.get("scope").cloned(),
            )
        })
        .collect();
    assert_eq!(
        missed,
        [
            (json!("option"), json!("-x"), Some(json!(["git-commit"]))),
            (json!("keyword"), json!("nope"), None),
            (json!("confval"), json!("nope"), None),
            (json!("envvar"), json!("NOPE"), None),
            (json!("token"), json!("nope"), None),
        ]
    );
    assert_eq!(
        urls(&t),
        [
            "cli.rst#cmdoption-version",
            "cli.rst#cmdoption-V",
            "cli.rst#cmdoption-git-commit-m",
            "cli.rst#cmdoption-v",
            "cli.rst#cmdoption-v",
            "cli.rst#envvar-GIT_DIR",
            "cli.rst#confval-core.editor",
            "cli.rst#grammar-token-git-rev",
            "cli.rst#grammar-token-git-name",
            "cli.rst#commands",
            // After `program`, `-m` is git commit's, with or without a value.
            "cli.rst#cmdoption-git-commit-m",
        ]
    );
    let para = &t[0]["children"][1]["children"];
    // References show code; `~group:name` shows the name.
    assert_eq!(para[0]["children"][0]["type"], "inline_code");
    let shown: Vec<String> = para
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["type"] == "link")
        .map(plain)
        .collect();
    assert_eq!(shown[7], "rev");
    assert_eq!(shown[8], "git:name");
    // `envvar` is an index entry where it is too.
    assert!(anchor_ids(para).contains(&"index-0".to_owned()));
    // A signature per line in reStructuredText, each with its targets
    // (`-V` is the second); tokens link within their group.
    let cli = tree(&out[0].0);
    // (After the heading and the section's label.)
    let version = &cli[0]["children"][2]["children"][0]["children"];
    assert_eq!(version[1]["children"][0]["id"], "cmdoption-V");
    assert!(urls(&cli).contains(&"#grammar-token-git-name".to_owned()));
}

#[tokio::test]
async fn rst_objects() {
    let t = same(
        ".. rst:directive:: .. figure:: path\n\n   A figure.\n\n\
         \x20  .. rst:directive:option:: width: length\n      :type: length\n\n\
         .. rst:directive:option:: class\n\n\
         .. rst:role:: math\n   :no-index-entry:\n\n\
         .. rst:directive:: note\n   :no-index:\n",
        "````{rst:directive} .. figure:: path\n\nA figure.\n\n\
         ```{rst:directive:option} width: length\n:type: length\n```\n````\n\n\
         ```{rst:directive:option} class\n```\n\n\
         ```{rst:role} math\n:no-index-entry:\n```\n\n\
         ```{rst:directive} note\n:no-index:\n```\n",
        Value::Null,
    )
    .await;
    let targets: Vec<(Value, Value, Value)> = of_type(&t, "object_target")
        .into_iter()
        .map(|o| {
            assert_eq!(o["domain"], "rst");
            (o["id"].clone(), o["kind"].clone(), o["name"].clone())
        })
        .collect();
    assert_eq!(
        targets,
        [
            (
                json!("directive-figure"),
                json!("directive"),
                json!("figure")
            ),
            // An option inside a directive is the directive's.
            (
                json!("directive-option-figure-width"),
                json!("directive:option"),
                json!("figure:width")
            ),
            (
                json!("directive-option-class"),
                json!("directive:option"),
                json!("class")
            ),
            (json!("role-math"), json!("role"), json!("math")),
        ]
    );
    let figure = &t[0];
    assert_eq!(
        figure["attrs"],
        json!({"domain": "rst", "objtype": "directive"})
    );
    let signature = &figure["children"][0]["children"][0]["children"];
    assert_eq!(plain(&signature[1]), ".. figure::");
    assert_eq!(signature[2]["value"], " path");
    let width = &figure["children"][0]["children"][1]["children"][1];
    assert_eq!(
        plain(&width["children"][0]["children"][0]),
        ":width: length (length)"
    );
    // `:no-index-entry:` keeps the target, `:no-index:` makes none.
    assert_eq!(plain(&t[2]["children"][0]["children"][0]), ":math:");
    assert_eq!(plain(&t[3]["children"][0]["children"][0]), ".. note::");
    // Index entries as Sphinx makes them: an option of a directive is a
    // pair with it.
    let out = build(
        &[(
            "a.rst",
            ".. rst:directive:: figure\n\n   .. rst:directive:option:: width\n\n\
             .. rst:role:: math\n",
        )],
        Value::Null,
    )
    .await;
    let (index, _) = &out[1];
    assert_eq!(index.source, "genindex.md");
    let text = plain_text(&index.children);
    for entry in [
        "figure (directive)",
        ":width: (directive option)",
        "math (role)",
    ] {
        assert!(text.contains(entry), "{entry}: {text}");
    }
}

#[tokio::test]
async fn rst_references() {
    let out = build(
        &[
            (
                "markup.rst",
                ".. rst:directive:: figure\n\n\
                 \x20  .. rst:directive:option:: width\n\n\
                 .. rst:role:: math\n",
            ),
            (
                "use.md",
                "{rst:dir}`figure`, {rst:dir}`figure:width`, {rst:role}`math`,\n\
                 {rst:dir}`the figure <figure>`, {rst:role}`nope`\n",
            ),
        ],
        Value::Null,
    )
    .await;
    let t = tree(&out[1].0);
    assert_eq!(
        urls(&t),
        [
            "markup.rst#directive-figure",
            "markup.rst#directive-option-figure-width",
            "markup.rst#role-math",
            "markup.rst#directive-figure",
        ]
    );
    let para = &t[0]["children"];
    assert_eq!(para[0]["children"][0]["type"], "inline_code");
    assert_eq!(plain(&para[6]), "the figure");
    let missed = of_type(&t, "pending_reference");
    assert_eq!(missed.len(), 1);
    assert_eq!(
        (
            &missed[0]["domain"],
            &missed[0]["role"],
            &missed[0]["target"]
        ),
        (&json!("rst"), &json!("role"), &json!("nope"))
    );
}

#[tokio::test]
async fn std_objects_without_targets() {
    let out = build(
        &[(
            "a.rst",
            ".. option:: -a\n   :no-index:\n\n\
             .. option:: -b\n   :no-index-entry:\n\n\
             .. envvar:: HIDDEN\n   :no-typesetting:\n\n\
             .. option:: =bad\n\n\
             :option:`-a` :option:`-b`\n",
        )],
        Value::Null,
    )
    .await;
    let (a, d) = &out[0];
    assert_eq!(
        messages(d),
        [
            "Malformed option description \"=bad\", should look like \"opt\", \"-opt args\", \
             \"--opt args\", \"/opt args\" or \"+opt args\"",
        ]
    );
    let t = tree(a);
    // No index: no target; no typesetting: the target alone.
    assert_eq!(anchor_ids(&t), ["cmdoption-b", "envvar-HIDDEN"]);
    assert_eq!(t[2]["type"], "object_target");
    // A malformed signature is shown as written.
    assert_eq!(plain(&t[3]), "=bad");
    // The index has HIDDEN (no typesetting keeps the entry), not -b.
    let index = plain(&tree(&out[1].0));
    assert!(index.contains("HIDDEN"), "{index}");
    assert!(!index.contains("-b"), "{index}");
}

#[tokio::test]
async fn confval_options_are_inline_markup() {
    let t = same(
        ".. confval:: jobs\n   :type: ``int``\n   :default: *all* cores\n",
        "```{confval} jobs\n:type: `int`\n:default: *all* cores\n```\n",
        Value::Null,
    )
    .await;
    let fields = &t[0]["children"][0]["children"][1]["children"];
    assert_eq!(
        fields[0]["children"][2],
        json!({"type": "inline_code", "value": "int"})
    );
    assert_eq!(fields[1]["children"][2]["type"], "emphasis");
    assert_eq!(plain(&fields[1]), "Default: all cores");
}

#[tokio::test]
async fn option_placeholders() {
    let rst = ".. option:: --output={FILE}, -j[={N}]\n";
    let off = build(&[("a.rst", rst)], Value::Null).await;
    let term = &tree(&off[0].0)[0]["children"][0]["children"][0]["children"];
    assert_eq!(term[3], json!({"type": "inline_code", "value": "={FILE}"}));
    let on = build(
        &[("a.rst", rst)],
        json!({"option_emphasise_placeholders": true}),
    )
    .await;
    let term = &tree(&on[0].0)[0]["children"][0]["children"][0]["children"];
    let args = &term[3];
    assert_eq!(args["kind"], "samp");
    assert_eq!(args["children"][0]["value"], "=");
    assert_eq!(args["children"][1]["type"], "emphasis");
    assert_eq!(plain(&args["children"][1]), "FILE");
    assert_eq!(plain(&term[6]), "[=N]");
}

/// Ids are unique in a document, as Sphinx makes them: a taken one is
/// `<prefix>-<n>`.
#[tokio::test]
async fn std_ids_are_unique() {
    let out = build(
        &[(
            "a.rst",
            ".. _envvar-home:\n\nHome\n====\n\n\
             .. envvar:: home\n\n.. envvar:: home\n\n\
             .. option:: -v\n\n.. option:: -v\n",
        )],
        Value::Null,
    )
    .await;
    let ids = anchor_ids(&tree(&out[0].0));
    assert_eq!(
        ids.iter()
            .filter(|i| i.starts_with("envvar") || i.starts_with("cmdoption"))
            .collect::<Vec<_>>(),
        // The label first; the envvars it takes the id of get numbers.
        [
            "envvar-home",
            "envvar-0",
            "envvar-1",
            "cmdoption-v",
            "cmdoption-0"
        ]
    );
}

/// A glossary entry may have several terms (as Sphinx reads glossaries:
/// lines not indented are terms, the indented ones below them the
/// definition), in both syntaxes; `term : classifier` hides the
/// classifier; terms are inline markup, definitions blocks.
#[tokio::test]
async fn glossary_entries_with_several_terms() {
    let t = same(
        ".. glossary::\n\n   environment\n   ``env``\n      Where *everything* is.\n\n      Kept.\n\n\
         \x20  source : files\n      Read from it.\n",
        "```{glossary}\nenvironment\n`env`\n   Where *everything* is.\n\n   Kept.\n\n\
         source : files\n   Read from it.\n```\n",
        Value::Null,
    )
    .await;
    let list = &t[0]["children"][0]["children"];
    let kinds: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "definition_term",
            "definition_term",
            "definition_description",
            "definition_term",
            "definition_description",
        ]
    );
    assert_eq!(
        anchor_ids(&t[0]),
        ["term-environment", "term-env", "term-source"]
    );
    // The term as inline markup, the classifier not shown.
    assert_eq!(
        list[1]["children"][1],
        json!({"type": "inline_code", "value": "env"})
    );
    assert_eq!(plain(&list[3]), "source");
    // The definition as blocks, its roles resolved.
    let definition = &list[2]["children"];
    assert_eq!(definition.as_array().unwrap().len(), 2);
    assert_eq!(definition[0]["children"][1]["type"], "emphasis");
    // Roles in a definition are resolved.
    let out = build(
        &[(
            "a.rst",
            ".. glossary::\n\n   env\n      Itself: :term:`env`.\n",
        )],
        Value::Null,
    )
    .await;
    assert_eq!(urls(&tree(&out[0].0)), ["#term-env"]);
}

#[tokio::test]
async fn glossary_format_warnings() {
    let out = build(
        &[(
            "a.rst",
            ".. glossary::\n\n   one\n\n   two\n      Both.\n   three\n      Too close.\n",
        )],
        Value::Null,
    )
    .await;
    assert_eq!(
        messages(&out[0].1),
        [
            "glossary terms must not be separated by empty lines",
            "glossary term must be preceded by empty line",
        ]
    );
    // The terms of an entry stay one entry.
    let list = &tree(&out[0].0)[0]["children"][0]["children"];
    assert_eq!(list.as_array().unwrap().len(), 5);
}

/// Glossary terms are main index entries; what the host parsed for a
/// directive has its span (not spans within the piece).
#[tokio::test]
async fn glossary_index_and_spans() {
    let out = build(
        &[(
            "a.rst",
            "Intro.\n\n.. glossary::\n\n   env\n      Where *it* is.\n",
        )],
        Value::Null,
    )
    .await;
    let doc = serde_json::to_value(&out[0].0.children).unwrap();
    let glossary = &doc[1];
    assert_eq!(glossary["kind"], "glossary");
    let span = glossary["span"].clone();
    assert!(span.is_object(), "{glossary}");
    let definition = &glossary["children"][0]["children"][1]["children"][0];
    assert_eq!(definition["type"], "paragraph");
    assert_eq!(definition["span"], span);
    assert_eq!(definition["children"][1]["span"], span);
    // The index: the term, as a main entry (in `strong`).
    let index = tree(&out[1].0);
    let entry = &index[0]["children"][1]["children"][1]["children"][0]["children"][0];
    assert_eq!(plain(entry), "env");
    assert_eq!(entry["children"][0]["type"], "link");
    assert_eq!(entry["children"][0]["children"][0]["type"], "strong");
}

/// The nodes of `type` in a tree, in order.
fn of_type<'v>(value: &'v Value, ty: &str) -> Vec<&'v Value> {
    let mut out = Vec::new();
    match value {
        Value::Object(map) => {
            if map.get("type") == Some(&json!(ty)) {
                out.push(value);
            }
            for v in map.values() {
                out.extend(of_type(v, ty));
            }
        }
        Value::Array(items) => {
            for v in items {
                out.extend(of_type(v, ty));
            }
        }
        _ => {}
    }
    out
}

#[tokio::test]
async fn ref_is_a_pending_reference() {
    let out = build(
        &[(
            "a.md",
            "(My Label)=\n# Title\n\n{ref}`My Label` and {ref}`there <elsewhere>`.\n",
        )],
        Value::Null,
    )
    .await;
    let (a, d) = &out[0];
    assert!(d.is_empty(), "{d:?}");
    let t = tree(a);
    let refs = of_type(&t, "pending_reference");
    assert_eq!(refs.len(), 2, "{t:#}");
    assert_eq!(
        (&refs[0]["domain"], &refs[0]["role"], &refs[0]["target"]),
        (&json!("std"), &json!("ref"), &json!("My Label"))
    );
    assert_eq!(refs[0].get("explicit"), None);
    assert_eq!(refs[1]["target"], "elsewhere");
    assert_eq!(refs[1]["explicit"], true);
    assert_eq!(plain(refs[1]), "there");
}

/// Cross-reference roles are left for `transform-links`: `pending_reference`
/// nodes naming the `link-targets` entries the plugin writes.
#[tokio::test]
async fn references_name_link_targets() {
    let (out, targets) = unresolved(
        &[
            (
                "guide/a.md",
                "# A\n\n{doc}`b` {doc}`Home </index>` {term}`Thing`\n",
            ),
            ("guide/b.md", "---\ntitle: Bee\n---\n\n(here)=\n## There\n"),
            ("index.rst", ".. glossary::\n\n   Thing\n      It.\n"),
        ],
        &[],
        Value::Null,
        None,
    )
    .await;
    let t = tree(&out[0].0);
    let refs: Vec<_> = of_type(&t, "pending_reference")
        .into_iter()
        .map(|r| {
            json!([
                r["domain"],
                r["role"],
                r["target"],
                r.get("explicit"),
                plain(r)
            ])
        })
        .collect();
    assert_eq!(
        refs,
        [
            json!(["std", "doc", "guide/b", null, ""]),
            json!(["std", "doc", "index", true, "Home"]),
            json!(["std", "term", "thing", null, "Thing"]),
        ]
    );
    let has = |kind: &str, name: &str, document: &str, anchor: Option<&str>| {
        targets.iter().any(|e| {
            e.domain == "std"
                && e.kind == kind
                && e.name == name
                && e.target.0.document.as_deref() == Some(document)
                && e.target.0.anchor.as_deref() == anchor
        })
    };
    assert!(has("doc", "guide/b", "guide/b.md", None), "{targets:#?}");
    assert!(has("doc", "index", "index.rst", None));
    assert!(has("term", "thing", "index.rst", Some("term-Thing")));
    assert!(has("label", "here", "guide/b.md", Some("here")));
    let bee = targets
        .iter()
        .find(|e| e.kind == "doc" && e.name == "guide/b");
    assert_eq!(
        bee.and_then(|e| e.title.as_ref()).map(|t| plain_text(&t.0)),
        Some("Bee".to_owned())
    );
}

#[tokio::test]
async fn unknown_doc_is_a_pending_reference() {
    let out = build(&[("a.md", "{doc}`nope`\n")], Value::Null).await;
    let (a, d) = &out[0];
    assert!(d.is_empty(), "{d:?}");
    let t = tree(a);
    let refs = of_type(&t, "pending_reference");
    assert_eq!(
        (&refs[0]["role"], &refs[0]["target"]),
        (&json!("doc"), &json!("nope"))
    );
    assert_eq!(plain(refs[0]), "nope");
}

#[tokio::test]
async fn unknown_term_is_a_pending_reference() {
    let out = build(&[("a.md", "{term}`Nope`\n")], Value::Null).await;
    let (a, d) = &out[0];
    assert!(d.is_empty(), "{d:?}");
    let t = tree(a);
    let refs = of_type(&t, "pending_reference");
    assert_eq!(
        (&refs[0]["role"], &refs[0]["target"]),
        (&json!("term"), &json!("Nope"))
    );
}

#[tokio::test]
async fn option_directive_is_an_object_target() {
    let out = build(
        &[(
            "a.rst",
            ".. program:: git\n\n.. option:: -v, --verbose\n\n.. envvar:: HOME\n",
        )],
        Value::Null,
    )
    .await;
    let t = tree(&out[0].0);
    let targets: Vec<(Value, Value, Value)> = of_type(&t, "object_target")
        .into_iter()
        .map(|o| (o["id"].clone(), o["kind"].clone(), o["name"].clone()))
        .collect();
    assert_eq!(
        targets,
        [
            (
                json!("cmdoption-git-v"),
                json!("cmdoption"),
                json!("git -v")
            ),
            (
                json!("cmdoption-git-verbose"),
                json!("cmdoption"),
                json!("git --verbose")
            ),
            (json!("envvar-HOME"), json!("envvar"), json!("HOME")),
        ]
    );
    assert_eq!(of_type(&t, "object_target")[0]["domain"], "std");
}

#[tokio::test]
async fn glossary_term_is_an_object_target() {
    let out = build(
        &[(
            "a.rst",
            ".. glossary::\n\n   Sphinx Term\n      Its meaning.\n",
        )],
        Value::Null,
    )
    .await;
    let t = tree(&out[0].0);
    let targets = of_type(&t, "object_target");
    assert_eq!(targets.len(), 1, "{t:#}");
    assert_eq!(
        (&targets[0]["kind"], &targets[0]["name"]),
        (&json!("term"), &json!("Sphinx Term"))
    );
}

#[test]
fn extlinks_setting_is_unknown() {
    let err = Options::read(&json!({"extlinks": {}})).unwrap_err();
    assert!(err.message().contains("extlinks"), "{err}");
}

/// The directives the plugin defines, in order: their nodes (and the
/// roles') are what `collect` and `apply` read.
const DIRECTIVE_NAMES: &[&str] = &[
    "code-block",
    "sourcecode",
    "literalinclude",
    "highlight",
    "versionadded",
    "versionchanged",
    "deprecated",
    "versionremoved",
    "seealso",
    "todo",
    "todolist",
    "only",
    "centered",
    "hlist",
    "glossary",
    "toctree",
    "index",
    "math",
    "sectionauthor",
    "codeauthor",
    "acks",
    "rubric",
    "tabularcolumns",
    "program",
    "option",
    "cmdoption",
    "envvar",
    "describe",
    "object",
    "confval",
    "productionlist",
    "std:glossary",
    "std:program",
    "std:option",
    "std:cmdoption",
    "std:envvar",
    "std:confval",
    "std:productionlist",
    "rst:directive",
    "rst:directive:option",
    "rst:role",
];

/// The `rst` roles go to `link-roles`, once per project, with the
/// object types `rst` directives write to `link-targets`.
#[tokio::test]
async fn writes_rst_link_roles() {
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin(), InitializeParams::default());
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    let run = run(&plugin(), &ctx, vec![Document::new("index.md")])
        .await
        .unwrap();
    let roles: Vec<Value> = run
        .entries("link-roles")
        .into_iter()
        .map(|e| e.value)
        .collect();
    assert_eq!(
        roles,
        [
            json!({"domain": "rst", "role": "dir",
                   "kinds": ["directive", "directive:option"], "domains": ["rst"]}),
            json!({"domain": "rst", "role": "role", "kinds": ["role"], "domains": ["rst"]}),
        ]
    );
}

/// The declarations, as written down in the PR description.
/// `collect` and `titles` run late in `draft` (after the hooks that bring
/// content in, so they collect it), `site` after them, and `apply` early
/// in `edit`.
#[test]
fn pipeline_priorities() {
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin(), InitializeParams::default());
    let hooks = plugin().capabilities_for(&setup).hooks;
    let hook = |id: &str| hooks.iter().find(|h| h.id == id).unwrap();
    let (collect, titles, site, apply) =
        (hook("collect"), hook("titles"), hook("site"), hook("apply"));
    for h in [collect, titles, site] {
        assert_eq!(h.stage, Stage::Draft, "{}", h.id);
    }
    assert!(collect.priority > Priority::NORMAL);
    assert!(collect.priority < site.priority && titles.priority < site.priority);
    assert_eq!((apply.stage, apply.priority), (Stage::Edit, 300));
}

#[test]
fn declares_hooks() {
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin(), InitializeParams::default());
    let capabilities = plugin().capabilities_for(&setup);
    let syntax_items: Vec<Value> = DIRECTIVE_NAMES
        .iter()
        .map(|name| json!({"directive": name}))
        .chain(ROLE_NAMES.iter().map(|name| json!({"role": name})))
        .collect();
    let tree = [
        json!({"node": "section"}),
        json!({"node": "heading"}),
        json!({"node": "figure"}),
        json!({"node": "anchor"}),
        json!({"node": "object_target"}),
    ];
    let collection =
        |name: &str, shape: Value| json!({"collection": {"name": name, "shape": shape}});
    let link_targets = collection(
        "link-targets",
        json!({"record": {
            "domain": "string",
            "kind": "string",
            "name": "string",
            "target": "target",
            "title": {"optional": "inline"},
            "priority": {"optional": "integer"}
        }}),
    );
    let link_roles = collection(
        "link-roles",
        json!({"record": {
            "domain": "string",
            "role": "string",
            "kinds": {"list": "string"},
            "domains": {"list": "string"}
        }}),
    );
    let pages = collection("sphinx-addons-pages", json!("any"));
    let titles = collection(
        "sphinx-addons-titles",
        json!({"record": {"title": {"optional": "string"}}}),
    );
    let site = collection("sphinx-addons-site", json!("any"));
    let reads = |items: &[&[Value]]| Value::Array(items.concat());
    assert_eq!(
        serde_json::to_value(&capabilities.hooks).unwrap(),
        json!([
            {
                "id": "only",
                "scope": "document",
                "stage": "generate",
                "priority": 600,
                "reads": [{"directive": "only"}, {"format": {}}],
                "writes": [{"node": "*"}]
            },
            {
                "id": "collect",
                "scope": "document",
                "stage": "draft",
                "priority": 700,
                "reads": reads(&[
                    &syntax_items,
                    &tree,
                    &[json!({"metadata": "title"}), json!({"format": {}})],
                ]),
                "writes": [pages, link_targets]
            },
            {
                "id": "titles",
                "scope": "document",
                "stage": "draft",
                "priority": 700,
                "reads": [{"metadata": "title"}],
                "writes": [titles, link_targets]
            },
            {
                "id": "site",
                "scope": "project",
                "stage": "draft",
                "priority": 800,
                "reads": [pages, titles],
                "writes": [site, link_targets, link_roles, {"documents": {}}]
            },
            {
                "id": "apply",
                "scope": "document",
                "stage": "edit",
                "priority": 300,
                "reads": reads(&[
                    &syntax_items,
                    &[json!({"node": "code_block"})],
                    &tree,
                    &[
                        json!({"metadata": "nav_children"}),
                        json!({"format": {}}),
                        site.clone(),
                    ],
                ]),
                "writes": [{"node": "*"}, {"metadata": "nav_children"}]
            }
        ])
    );
    let defines = serde_json::to_value(&capabilities.defines).unwrap();
    assert_eq!(
        defines["nodes"],
        json!([
            {"name": "custom:abbr"},
            {"name": "custom:accelerator"},
            {"name": "custom:desc"},
            {"name": "custom:file"},
            {"name": "custom:guilabel"},
            {"name": "custom:kbd"},
            {"name": "custom:menuselection"},
            {"name": "custom:productions"},
            {"name": "custom:samp"}
        ])
    );
    // The directives and roles are `syntax()`; those replacing
    // reStructuredText's own directives are overrides.
    let names = |items: &Value| -> Vec<String> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&defines["directives"]), DIRECTIVE_NAMES);
    assert_eq!(names(&defines["roles"]), ROLE_NAMES);
    let overrides = |items: &Value| -> Vec<String> {
        items
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["override"] == true)
            .map(|d| d["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        overrides(&defines["directives"]),
        ["code-block", "sourcecode", "math", "rubric"]
    );
    assert_eq!(overrides(&defines["roles"]), Vec::<String>::new());
    let strip = |items: &Value| -> Value {
        let mut items = items.clone();
        for item in items.as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("override");
        }
        items
    };
    let syntax = serde_json::to_value(syntax()).unwrap();
    assert_eq!(strip(&defines["directives"]), syntax["directives"]);
    assert_eq!(strip(&defines["roles"]), syntax["roles"]);
}

/// The roles the plugin defines, in order.
const ROLE_NAMES: &[&str] = &[
    "ref",
    "doc",
    "numref",
    "term",
    "eq",
    "any",
    "download",
    "abbr",
    "command",
    "dfn",
    "file",
    "guilabel",
    "kbd",
    "mailheader",
    "makevar",
    "manpage",
    "menuselection",
    "mimetype",
    "newsgroup",
    "program",
    "regexp",
    "samp",
    "index",
    "option",
    "envvar",
    "confval",
    "token",
    "keyword",
    "std:option",
    "std:confval",
    "std:envvar",
    "std:token",
    "std:term",
    "std:ref",
    "std:numref",
    "std:keyword",
    "std:doc",
    "rst:dir",
    "rst:role",
];

/// A page with none of the nodes `collect` reads is not sent to it, and
/// still is one of the site's documents (`titles` records it), for `doc`
/// and `toctree`.
#[tokio::test]
async fn pages_collect_is_not_sent_still_count() {
    let plugin = plugin();
    let collect = plugin
        .hook_decls(&Default::default())
        .into_iter()
        .find(|d| d.id == "collect")
        .unwrap();
    let kinds = collect.node_filter();
    let out = build(
        &[
            (
                "index.rst",
                "Home\n====\n\n.. toctree::\n\n   plain\n   bare\n\n:doc:`plain` and :doc:`bare`.\n",
            ),
            ("plain.md", "---\ntitle: Plain page\n---\n\nJust text.\n"),
            ("bare.md", "Just text.\n"),
        ],
        Value::Null,
    )
    .await;
    for (doc, _) in &out[1..] {
        assert!(
            !doc.descendants()
                .any(|n| kinds.iter().any(|k| *k == n.kind())),
            "{} is sent to collect",
            doc.source
        );
    }
    let (index, diagnostics) = &out[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let index = tree(index);
    assert_eq!(
        urls(&index),
        ["plain.md", "bare.md", "plain.md", "bare.md"],
        "{index:#}"
    );
    assert_eq!(
        out[0].0.metadata["nav_children"],
        json!(["/plain.md", "/bare.md"])
    );
}

/// `highlight_language` reaches a page whose only node of interest is a
/// code block: `apply` reads code blocks.
#[tokio::test]
async fn highlight_language_reaches_pages_with_only_code() {
    let out = build(
        &[("a.md", "```\nfn main() {}\n```\n")],
        json!({"highlight_language": "rust"}),
    )
    .await;
    assert_eq!(
        tree(&out[0].0),
        json!([{"type": "code_block", "language": "rust", "value": "fn main() {}\n"}])
    );
}

/// Every directive and role the plugin declares, and every option of each
/// directive, has a description for editors' completion menus and hover.
#[test]
fn declarations_have_descriptions() {
    let setup = lsdocs_plugin_sdk::testing::setup(&plugin(), InitializeParams::default());
    let defines = plugin().capabilities_for(&setup).defines;
    let described = |d: &Option<String>| d.as_deref().is_some_and(|d| !d.trim().is_empty());
    let mut missing = Vec::new();
    for d in &defines.directives {
        if !described(&d.syntax.description) {
            missing.push(format!("directive {}", d.syntax.name));
        }
        for (name, option) in &d.syntax.options {
            if !described(&option.description) {
                missing.push(format!("option {}:{name}", d.syntax.name));
            }
        }
    }
    for r in &defines.roles {
        if !described(&r.syntax.description) {
            missing.push(format!("role {}", r.syntax.name));
        }
    }
    assert!(missing.is_empty(), "no description: {}", missing.join(", "));
}
