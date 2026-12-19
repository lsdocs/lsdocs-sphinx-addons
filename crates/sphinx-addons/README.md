# lsdocs-sphinx-addons

First-party plugin for the directives and roles Sphinx adds to docutils, in reStructuredText and Markdown alike. A plugin of [lsdocs](https://lsdocs.github.io), the documentation processor: what it does and its settings are in [Built-in plugins](https://lsdocs.github.io/plugins/#sphinx-addons).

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

Source: https://github.com/lsdocs/lsdocs-sphinx-addons. License: Apache-2.0 OR MIT.
