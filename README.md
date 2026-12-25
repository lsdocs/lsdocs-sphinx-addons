# lsdocs-sphinx-addons

Part of [lsdocs](https://github.com/lsdocs), a documentation processor
built on an LSP-style protocol, whose parsers, transformers and renderers
are plugins.

`crates/sphinx-addons` (`lsdocs-sphinx-addons`, builtin `sphinx-addons`):
the directives and roles Sphinx adds to docutils (code blocks and
`literalinclude`, version notes, `seealso`, `todo`, `only`, `glossary`,
`toctree`, `math` labels, the index, the cross-reference roles: `ref`,
`doc`, `numref`, `term`, ..., and the rest of the standard domain:
`program`, `option`, `envvar`, `confval`, `productionlist`, `describe`
and their roles; and the reStructuredText domain: `rst:directive`,
`rst:directive:option`, `rst:role`, `rst:dir` and `rst:role`), in
reStructuredText and in Markdown (MyST's syntax) alike, declared as syntax
extensions. Its tests parse with lsdocs-parser-rst and
lsdocs-parser-markdown (its MyST dialect).

Its settings and behavior are described in the lsdocs documentation
(https://lsdocs.github.io, "sphinx-addons").

## The executable

lsdocs has the plugin built in. The `lsdocs-sphinx-addons` executable is the
same plugin on its own, for a version other than the one built into
lsdocs: install it with `cargo binstall lsdocs-sphinx-addons`,
`pip install lsdocs-sphinx-addons` or `npm install -g @lsdocs/sphinx-addons`,
then use it in place of the built-in with

```toml
[[plugins]]
name = "sphinx-addons"
command = ["lsdocs-sphinx-addons", "run-plugin"]
```

It has no commands of its own. `--version` prints the plugin's version and
protocol version.

## Known limitations

- `doc` and `toctree` know the documents the plugin collected from: the
  files parsers took, whatever their extension. A document the plugin's
  `files` patterns leave out is not one of them, so it cannot be named.
- Not supported: `literalinclude`'s `:pyobject:` and `:diff:`, encodings
  other than UTF-8; `conf.py` settings that change parsing
  (`default_role`, `rst_prolog` / `rst_epilog`, the `|version|` and
  `|release|` substitutions).
- Standard domain: references to an object described twice go to the
  first description (Sphinx takes the last, and warns); ids drop
  characters outside ASCII (Sphinx first decomposes them, so `e` with an
  accent is `e`). A `productionlist` is drawn like a code block (`pre`
  and `code`, through `html_tag`) where the renderer takes a block
  `html_tag` of `pre` (render-html does); elsewhere it is a container
  whose spaces may not be kept.
- `confval`'s `:type:` and `:default:`, and a glossary's terms and
  definitions, are parsed by the site's parser for the document's
  extension (`host/parse`); a document no parser answers for keeps them
  as text. What it parses has the directive's span, not its own.
- A glossary term's classifier (`term : key`) is not used as its index
  key (Sphinx groups the entry under it): the index has no keys.
- Hook declarations: `apply` writes every node kind (`{"node": "*"}`,
  and the metadata key `nav_children`), since the
  glossary's terms and definitions, `confval`'s `:type:` and
  `:default:` (parsed by the document's parser) and `todolist`'s copies
  of the todos can hold any node kind. It runs early in `edit`
  (priority 300), before the hooks that read what it writes.
- `collect`, `titles` (both at priority 700) and `site` (800) run in the
  `draft` stage: after every generated page, and after the hooks that
  bring content in at a lower priority (apidoc's doc comments at 500,
  extras' tab sets and buttons at 600), so all of it is collected and in
  `genindex.md`. What a later hook adds is not. `collect` sees pages
  before any `edit` hook: a `todolist` copies a todo's content before an
  `edit` hook that rewrites nodes inside it (#25; roles of this plugin
  and links are resolved in the copy, links in raw HTML are not), and titles and section
  trees take heading text before such hooks rewrite it (#26).
- In a `todolist`, a to-do's figures have no numbers (`numfig`), its
  footnotes keep their labels (two to-dos that use the same one clash),
  and a plain link to a missing page or anchor is reported on the list's
  page as well.
- `genindex.md` is a late page, generated in `draft` at 800: a hook in
  `generate`, or earlier in `draft`, does not see it.
- The collections `sphinx-addons-pages`, `sphinx-addons-titles` and
  `sphinx-addons-site` are global to the project, so two configured
  instances of the plugin both write them.
- Cross-references are resolved by `transform-links` (against the
  `link-targets` collection, which this plugin writes for documents,
  labels, the standard domain's objects and the reStructuredText
  domain's, and the `link-roles` collection, to which it publishes the
  reStructuredText domain's roles `rst:dir` and `rst:role`): without it
  in the config, they stay pending references and the host reports
  them. `std:label` entries are named by anchor id; labels written
  with other case or spaces are found through the parsers' label
  object targets, which `transform-links` writes.
- reStructuredText domain: as in the standard domain, references to an
  object described twice go to the first description, and ids drop
  characters outside ASCII.

## TODO

- [ ] `literalinclude`'s `:pyobject:` and `:diff:`; other encodings.
- [ ] Index keys (a glossary term's classifier) in the generated index.
- [ ] The parsing settings of `conf.py` (`default_role`, `rst_prolog` /
      `rst_epilog`, `|version|` / `|release|`).
