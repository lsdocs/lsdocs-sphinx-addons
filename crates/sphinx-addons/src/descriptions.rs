//! The descriptions of the directives, roles and options the plugin
//! declares (Markdown), for editors' completion menus and hover.

/// What the directive `name` does (without a `std:` prefix).
pub(crate) fn directive(name: &str) -> Option<&'static str> {
    Some(match name {
        "code-block" | "sourcecode" => {
            "Shows a block of code with syntax highlighting.\n\n\
             Argument: the language (optional); content: the code."
        }
        "literalinclude" => {
            "Shows the contents of a file as a code block.\n\nArgument: the file's path."
        }
        "highlight" => {
            "Sets the language of the literal blocks that follow.\n\nArgument: the language."
        }
        "versionadded" => {
            "Marks what a version added.\n\n\
             Argument: the version; content: what changed (optional)."
        }
        "versionchanged" => {
            "Marks what a version changed.\n\n\
             Argument: the version; content: what changed (optional)."
        }
        "deprecated" => {
            "Marks the version that deprecated something.\n\n\
             Argument: the version; content: what to use instead (optional)."
        }
        "versionremoved" => {
            "Marks the version that removed something.\n\n\
             Argument: the version; content: details (optional)."
        }
        "seealso" => {
            "A box pointing to related material.\n\n\
             Argument or content: the references."
        }
        "todo" => "A to-do note, shown only when the `todo_include_todos` setting is on.",
        "todolist" => {
            "Lists every to-do note of the project, when the `todo_include_todos` setting is on."
        }
        "only" => {
            "Keeps its content only when a tag expression holds.\n\n\
             Argument: the expression, e.g. `html and not draft`."
        }
        "centered" => "A centered, bold line of text.\n\nArgument: the text.",
        "hlist" => {
            "Lays out a bullet list compactly, over several columns.\n\n\
             Content: the bullet list."
        }
        "glossary" => {
            "A list of terms and their definitions, which the `term` role links to.\n\n\
             Content: each term, then its indented definition."
        }
        "toctree" => {
            "Links to other documents and puts them in the navigation tree.\n\n\
             Content: the documents, one per line."
        }
        "index" => "Adds entries to the index.\n\nArgument or content: the entries.",
        "math" => "A displayed math equation, in LaTeX.\n\nArgument or content: the equation.",
        "sectionauthor" => "Names the author of the current section.\n\nArgument: the author.",
        "codeauthor" => "Names the author of the code described.\n\nArgument: the author.",
        "acks" => "A compact list of acknowledgements.\n\nContent: a bullet list of names.",
        "rubric" => {
            "A heading that starts no section and is left out of the table of contents.\n\n\
             Argument: the heading's text."
        }
        "tabularcolumns" => {
            "Gives the LaTeX column spec of the next table.\n\nArgument: the spec, e.g. `|l|c|`."
        }
        "program" => {
            "Sets the program the `option` directives that follow describe.\n\n\
             Argument: the program's name."
        }
        "option" | "cmdoption" => {
            "Describes a command-line option.\n\n\
             Argument: the option with its value, e.g. `-o FILE`."
        }
        "envvar" => "Describes an environment variable.\n\nArgument: the variable's name.",
        "confval" => "Describes a configuration setting.\n\nArgument: the setting's name.",
        "describe" | "object" => {
            "Describes something with a signature of its own.\n\nArgument: the signature."
        }
        "productionlist" => {
            "A grammar, whose productions the `token` role links to.\n\n\
             Argument (reStructuredText) or content (Markdown): \
             the productions, one per line as `name: definition`."
        }
        "rst:directive" => {
            "Describes a reStructuredText directive.\n\nArgument: the directive's name."
        }
        "rst:directive:option" => {
            "Describes an option of the `rst:directive` above.\n\nArgument: the option's name."
        }
        "rst:role" => "Describes a reStructuredText role.\n\nArgument: the role's name.",
        _ => return None,
    })
}

/// What the option `option` of the directive `directive` does.
pub(crate) fn option(directive: &str, option: &str) -> Option<&'static str> {
    Some(match (directive, option) {
        ("highlight", "force") => "Highlights the blocks that follow even when they do not parse.",
        ("toctree", "caption") => "A caption above the tree.",
        ("confval", "type") => "The setting's type.",
        ("rst:directive:option", "type") => "What the option takes.",
        (_, "linenos") => "Numbers the lines.",
        (_, "lineno-start") => "The number of the first line; implies `linenos`.",
        (_, "emphasize-lines") => "Lines to highlight, e.g. `1,3-5`.",
        (_, "caption") => "A caption above the code.",
        (_, "name") => "A target name, for references to the element.",
        (
            "versionadded" | "versionchanged" | "deprecated" | "versionremoved" | "seealso"
            | "todo",
            "class",
        ) => "Accepted; ignored.",
        (_, "class") => "Classes to add to the element.",
        (_, "collapsible") => {
            "Lets the reader fold the admonition: `open` starts open, \
             `closed` (or any other value, or none) closed."
        }
        (_, "dedent") => {
            "Removes this many spaces of indentation from each line \
             (without a value, the indentation the lines share)."
        }
        (_, "force") => "Highlights the code even when it does not parse.",
        (_, "language") => "The language to highlight the file as.",
        (_, "lines") => "Lines of the file to include, e.g. `1,3-5`.",
        (_, "start-after") => "Includes what follows the first line containing this text.",
        (_, "start-at") => "Includes from the first line containing this text.",
        (_, "end-before") => "Stops before the next line containing this text.",
        (_, "end-at") => "Stops after the next line containing this text.",
        (_, "lineno-match") => "Numbers the lines as they are numbered in the file.",
        (_, "prepend") => "A line to add before the included text.",
        (_, "append") => "A line to add after the included text.",
        (_, "encoding") => "The file's text encoding.",
        (_, "tab-width") => "Expands tabs to this many spaces.",
        (_, "pyobject") => "Includes only this Python object's definition, e.g. `Class.method`.",
        (_, "diff") => "Shows the file as a diff against this other file.",
        (_, "linenothreshold") => "Numbers the lines only of blocks longer than this.",
        (_, "columns") => "The number of columns (2 by default).",
        (_, "sorted") => "Sorts the terms alphabetically.",
        (_, "maxdepth") => "How many heading levels deep the tree goes.",
        (_, "hidden") => "Puts the documents in the navigation without showing the tree here.",
        (_, "glob") => "Reads the entries as glob patterns matching documents.",
        (_, "titlesonly") => "Shows only each document's title, not its sections.",
        (_, "numbered") => "Numbers the sections; a value limits the depth.",
        (_, "reversed") => "Lists the entries in reverse order.",
        (_, "includehidden") => "Includes the entries of hidden trees below.",
        (_, "label") => "A label, for references to the equation with `eq`.",
        (_, "nowrap") => "Uses the LaTeX as it is, without wrapping it in a math environment.",
        (_, "heading-level") => "The level of the heading, 1 to 6.",
        (_, "no-index") => "Adds no index entry and no link target.",
        (_, "noindex") => "Older spelling of `no-index`.",
        (_, "no-index-entry") => "Adds no index entry, keeping the link target.",
        (_, "noindexentry") => "Older spelling of `no-index-entry`.",
        (_, "no-contents-entry") => "Leaves it out of the table of contents.",
        (_, "no-typesetting") => "Adds the index entry and link target only, showing nothing.",
        (_, "default") => "The setting's default value.",
        _ => return None,
    })
}

/// What the role `name` does (without a `std:` prefix).
pub(crate) fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "ref" => {
            "Links to a label, such as a section's.\n\n\
             Text: the label, or `title <label>`."
        }
        "doc" => {
            "Links to a document.\n\n\
             Text: its path without the extension, or `title <path>`."
        }
        "numref" => {
            "Links to a numbered figure, table, code block or section, showing its number.\n\n\
             Text: the label, or `title <label>` with `%s` for the number."
        }
        "term" => "Links to a term of a glossary.\n\nText: the term.",
        "eq" => "Links to a labeled equation, showing its number.\n\nText: the label.",
        "any" => "Links to a target of any kind, by name.\n\nText: the name.",
        "download" => "Links to a file to download.\n\nText: the file's path, or `title <path>`.",
        "abbr" => {
            "An abbreviation, with its explanation on hover.\n\n\
             Text: `ABBR (explanation)`."
        }
        "command" => "The name of an operating-system command.",
        "dfn" => "Marks the defining use of a term.",
        "file" => "A file path; `{...}` marks the variable parts.",
        "guilabel" => "A label of a user interface; `&` marks the accelerator key.",
        "kbd" => "A key or key sequence, e.g. `Ctrl+C`.",
        "mailheader" => "The name of an email header.",
        "makevar" => "The name of a make variable.",
        "manpage" => "A Unix manual page, e.g. `ls(1)`.",
        "menuselection" => "A path through menus, with `-->` between the items.",
        "mimetype" => "A MIME type.",
        "newsgroup" => "The name of a Usenet newsgroup.",
        "program" => "The name of a program.",
        "regexp" => "A regular expression.",
        "samp" => "Literal text; `{...}` marks the variable parts.",
        "index" => {
            "Adds an index entry where it stands.\n\n\
             Text: the entry, or `title <entry>`."
        }
        "option" => "Links to a command-line option described with `option`.",
        "envvar" => "Links to an environment variable described with `envvar`.",
        "confval" => "Links to a setting described with `confval`.",
        "token" => "Links to a production of a `productionlist`.",
        "keyword" => "Links to a keyword's label.",
        "rst:dir" => "Links to a directive described with `rst:directive`.",
        "rst:role" => "Links to a role described with `rst:role`.",
        _ => return None,
    })
}
