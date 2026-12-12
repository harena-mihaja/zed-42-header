# 42 Header for Zed

Insert and automatically update the [42 school](https://42.fr) file header in
[Zed](https://zed.dev). C, C++, Makefile, the 79-column flake8-compliant Python
header, and 30+ other languages are supported.

This is a port of the VS Code extension
[42Next Header](https://github.com/npons971/42Next_Header) (`nopons.42next-header` 1.2.0),
itself based on [vscode-42header](https://github.com/kube/vscode-42header).
Headers are byte-for-byte identical to the ones it generates.

```c
/* ************************************************************************** */
/*                                                                            */
/*                                                        :::      ::::::::   */
/*   main.c                                             :+:      :+:    :+:   */
/*                                                    +:+ +:+         +:+     */
/*   By: jdoe <jdoe@student.42.fr>                  +#+  +:+       +#+        */
/*                                                +#+#+#+#+#+   +#+           */
/*   Created: 2026/01/27 10:00:00 by jdoe              #+#    #+#             */
/*   Updated: 2026/01/27 12:00:00 by jdoe             ###   ########.fr       */
/*                                                                            */
/* ************************************************************************** */
```

## How it works

Zed extensions cannot edit buffers directly, so the work is done by a small
language server, `header42-lsp`, which the extension starts for every supported
language. The server offers two code actions:

| Code action        | Kind                     | When                                            |
| ------------------ | ------------------------ | ----------------------------------------------- |
| `Insert 42 header` | `source.header42.insert` | the file has no header                          |
| `Update 42 header` | `source.header42.update` | the header is outdated; runs on save (see below) |

## Installation

### 1. Install the language server

The extension looks for `header42-lsp` in this order:

1. the path in `lsp.header42.binary.path` in your Zed settings;
2. `header42-lsp` on your `$PATH`;
3. the release of this repository that matches the extension's version,
   downloaded from GitHub automatically.

To build it from source (needs [Rust](https://rustup.rs) 1.88 or later):

```sh
cargo install --locked --path crates/header42-lsp
```

### 2. Install the extension

1. Open Zed's command palette (`ctrl-shift-p`, or `cmd-shift-p` on macOS).
2. Run `zed: install dev extension`.
3. Select this repository's folder.

Zed compiles the extension to WebAssembly. Rust must be installed through
`rustup`; Zed adds the `wasm32-wasip2` target itself if it is missing.

## Configuration

Open your settings (`zed: open settings file`) and merge in:

```jsonc
{
  // Your identity. Defaults: $USER and <login>@student.42.fr.
  "lsp": {
    "header42": {
      "settings": {
        "username": "jdoe",
        "email": "jdoe@student.42.fr"
      }
    }
  },

  // Update the header on save.
  "format_on_save": "on",
  "code_actions_on_format": {
    "source.header42.update": true
  }
}
```

> [!IMPORTANT]
> Enable `source.header42.update`, **not** `source.header42` or `source`. Code
> action kinds match hierarchically, so those broader kinds would also select
> `source.header42.insert` and add a header to *every* file you save.

### Update the header without reformatting the code

Zed only runs `code_actions_on_format` when `format_on_save` is on, which also
runs your formatter (for example clangd's). If your code must stay exactly as
written (Norminette), disable the formatter for those languages. The header
update still runs:

```jsonc
{
  "languages": {
    "C": { "formatter": "none" },
    "C++": { "formatter": "none" },
    "Make": { "formatter": "none" }
  }
}
```

### Keyboard shortcut

The VS Code extension inserted the header with `ctrl-alt-h` (`cmd-alt-h` on macOS).
To get the same shortcut, add this to your keymap (`zed: open keymap file`):

```jsonc
[
  {
    "context": "Editor",
    "bindings": {
      // Jump to the top of the file, then open code actions.
      // macOS: use "cmd-alt-h".
      "ctrl-alt-h": ["action::Sequence", ["editor::MoveToBeginning", "editor::ToggleCodeActions"]]
    }
  }
]
```

Then press `enter` to pick **Insert 42 header**. Zed has no keymap action that
applies a code action directly, so this last step cannot be skipped. On Linux
this replaces Zed's default `ctrl-alt-h` binding (delete to previous subword
start).

## Usage

- **Insert:** with the cursor on the first line of a file, open code actions
  (`ctrl-.` / `cmd-.`, or the shortcut above) and choose **Insert 42 header**.
  `Created:` is the file's creation date on disk, or the current date for
  unsaved files and file systems that do not record it.
- **Update:** save the file. The `Updated:` line, the author and the file name
  are refreshed. The `Created:` line is preserved.

The actions only appear in the menu while the cursor is in the header area at
the top of the file. Otherwise, the editor's code action indicator would show
on every line of every file.

### Python shebang

The Python header carries a `shebang` field on its second line:

| Value        | Effect                                                              |
| ------------ | ------------------------------------------------------------------- |
| `shebang: 1` | Keep the file's shebang, or add `#!/usr/bin/env python3` (default). |
| `shebang: 0` | Remove the shebang.                                                 |

Edit the value in the header and save: the shebang is added or removed.

```python
#!/usr/bin/env python3

# ########################################################################### #
#   shebang: 1                                                                #
#                                                          :::      ::::::::  #
#   script.py                                            :+:      :+:    :+:  #
#                                                      +:+ +:+         +:+    #
#   By: jdoe <jdoe@student.42.fr>                    +#+  +:+       +#+       #
#                                                  +#+#+#+#+#+   +#+          #
#   Created: 2026/01/27 10:00:00 by jdoe                #+#    #+#            #
#   Updated: 2026/01/27 12:00:00 by jdoe               ###   ########.fr      #
#                                                                             #
# ########################################################################### #
```

A Python file that still carries an older 80-column `#` header is migrated to
the Python header on its next update. Its creation date is kept.

## Supported languages

| Comment style | Zed languages                                                                                                       |
| ------------- | ------------------------------------------------------------------------------------------------------------------- |
| `/* … */`     | C, C++, CSS, Go, Groovy, Java, JavaScript, LESS, PHP, Rust, SCSS, Swift, TSX, TypeScript                            |
| `# … #`       | CoffeeScript, Dockerfile, Make, Perl, PowerShell, R, Ruby, Shell Script, SQL, YAML                                  |
| Python (79)   | Python                                                                                                              |
| `(* … *)`     | FSharp, OCaml, OCaml Interface                                                                                      |
| `-- … --`     | Haskell, Lua                                                                                                        |
| `;; … ;;`     | ini                                                                                                                 |
| `%% … %%`     | LaTeX                                                                                                               |

Languages other than C, C++, CSS, Go, JavaScript, Python, Rust, Shell Script,
TSX, TypeScript and YAML come from their own Zed extensions, which must be
installed.

## Differences from the VS Code extension

Insertion and updates produce the same headers, except that a newly inserted
header is dated from the file's creation on disk instead of the moment of
insertion. These bugs are fixed:

- Updating a header that is not followed by a blank line no longer deletes the
  first line of code. The original always replaced 12 lines.
- Inserting a header into a file that starts with a shebang no longer
  duplicates the shebang.
- Files whose first lines happen to be 79 or 80 characters wide are no longer
  mistaken for a header. The frame and borders must match.
- The blank line between the shebang and the header is kept consistently.
- Files with CRLF line endings keep them.
- A malformed `Created:` date is replaced by the file's creation date instead
  of being written as `Invalid date`.

## Development

```text
.
├── extension.toml          Zed extension manifest
├── src/                    Zed extension (WebAssembly): locates and starts the server
└── crates/
    ├── header42/           Core library: styles, templates, parsing, edit planning
    └── header42-lsp/       Language server exposing the core as code actions
```

The core library is editor-agnostic and does no I/O. The server is a thin
protocol adapter, and the extension only resolves the server binary and
forwards settings.

```sh
cargo test --workspace                                      # all tests
cargo clippy --workspace --all-targets -- -D warnings       # lints
cargo build --release --target wasm32-wasip2                # what Zed builds
```

`crates/header42/tests/fixtures/reference` holds headers rendered by the
original extension for every language. `reference_parity.rs` compares them
byte for byte.

When debugging, run `zed: open language server logs` and pick `42 Header`. The
server writes its diagnostics to stderr, which Zed displays there.

### Releasing

The extension downloads the server release tagged with its own version.

1. Bump `version` in both `Cargo.toml` (workspace) and `extension.toml`. A test
   checks that they match.
2. Tag the commit `v<version>` and push the tag. The release workflow builds
   `header42-lsp` for Linux, macOS and Windows (x86_64 and aarch64) and publishes
   the GitHub release.

## License

[MIT](LICENSE). Based on work by Christophe Feijoo (kube) and nopons.
