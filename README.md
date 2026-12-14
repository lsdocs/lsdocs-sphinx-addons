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
and their roles), in reStructuredText and in Markdown (MyST's syntax)
alike, declared as syntax extensions. Its tests parse with
lsdocs-parser-rst and lsdocs-parser-markdown (its MyST dialect).

Its settings and behavior are described in the lsdocs documentation
(https://lsdocs.github.io, "sphinx-addons").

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
  of the todos can hold any node kind; it is ordered against every hook
  of its stage. `collect` copies a todo's content whole into its
  collection (for `todolist`) but declares only the `todo` directive: a hook unrelated to
  it that rewrites nodes inside a todo (extras' buttons, say) may run
  before or after it, so a `todolist` may copy that content either way.
  Heading text (for titles and section trees) is declared as `heading`.
- `collect` and `titles` read `documents`, so other plugins' generated
  pages are collected. The hooks run in `edit`, so pages generated in
  `draft` (where generators belong) always come before `genindex.md` and
  are in the index. A generator in `edit` that is listed after this
  plugin is also ordered before `collect`, by data flow.
- The collections `sphinx-addons-pages`, `sphinx-addons-titles` and
  `sphinx-addons-site` are global to the project, so two configured
  instances of the plugin both write them.
- Cross-references are resolved by `transform-links` (against the
  `link-targets` collection, which this plugin writes for documents,
  labels and the standard domain's objects): without it in the config,
  they stay pending references and the host reports them. `std:label`
  entries are named by anchor id; labels written with other case or
  spaces are found through the parsers' label object targets, which
  `transform-links` writes.

## TODO

- [ ] `literalinclude`'s `:pyobject:` and `:diff:`; other encodings.
- [ ] Index keys (a glossary term's classifier) in the generated index.
- [ ] The parsing settings of `conf.py` (`default_role`, `rst_prolog` /
      `rst_epilog`, `|version|` / `|release|`).
