# ktdelta

A native command line tool that formats Kotlin files to the ktlint 1.8.0 standard, by default
only on the lines you changed. It does not use ktlint or a JVM.

## Install

On macOS (arm64 or x86_64) or Linux (x86_64, glibc 2.35 or newer):

```sh
curl -fsSL https://github.com/hungnb94/ktdelta/releases/latest/download/install.sh | sh
```

This checks the download against its checksum and puts `ktdelta` in `~/.local/bin`. It does not
edit your shell profile: when that folder is not on your `PATH`, it prints the line to add. Run
the same command again to update.

| Variable | Effect |
|---|---|
| `KTDELTA_VERSION` | Install this release, like `v0.1.1`, instead of the latest one |
| `KTDELTA_DIR` | Install into this folder instead of `~/.local/bin` |

Set them for `sh`, not for `curl`:

```sh
curl -fsSL https://github.com/hungnb94/ktdelta/releases/latest/download/install.sh | KTDELTA_VERSION=v0.1.1 sh
```

The archives and their `.sha256` files are also on the GitHub Releases page.

From source, with a Rust toolchain:

```sh
cargo install --path .
```

git must be installed for the changed-lines mode.

### Uninstall

```sh
ktdelta uninstall --yes
```

Then remove `ktdelta` from any `.claude/settings.json` and git hook that calls it. If you
installed it with cargo, run `cargo uninstall ktdelta` instead.

## Commands

| Command | Effect |
|---|---|
| `ktdelta format [PATH]...` | Format the lines that git reports as added or modified against HEAD: staged, unstaged and untracked |
| `ktdelta format --all [PATH]...` | Format whole files, tracked or not |
| `ktdelta check [PATH]...` | Print the violations `format` would fix and write nothing |
| `ktdelta check --all [PATH]...` | The same for whole files |
| `ktdelta check --staged [PATH]...` | Check the staged content instead of the working files |
| `ktdelta hook claude` | Format the file a Claude Code tool has edited |
| `ktdelta uninstall --yes` | Remove the program itself |
| `ktdelta --help`, `ktdelta --version` | |

A `PATH` is a `.kt` file or a folder; without one the current folder is used. Hidden folders are
skipped and `.kts` files are not handled. `format` only writes working files: the git index is
never changed and no git hook is installed.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Clean, formatted, or uninstalled |
| 1 | `check` found violations |
| 2 | Error: a syntax error, an unreadable file, changed-lines mode outside a git repository, or a program that was not uninstalled |

A file with a syntax error is left byte for byte as it is and reported as `file:line` on stderr.
The other files of the run are still processed.

## Configuration

`.editorconfig` files are read from the folder of each file and its parents; the nearest one
wins. The ktlint 1.8.0 properties are honoured: `ktlint_code_style`, `indent_style`,
`indent_size`, `max_line_length`, `end_of_line`, `insert_final_newline`, the `ij_kotlin_*` and
`ktlint_*` rule properties, the rule, rule set and experimental switches, and formatter tags.
Without an `.editorconfig` the style is `ktlint_official`.

## Changed lines and their limits

A line git does not report as changed stays byte for byte the same. A fix that would need such a
line is skipped as a whole: joining a changed line to an unchanged one, or re-indenting a block
of which only part changed. So a file formatted this way can still fail plain ktlint. Use
`format --all` when you want the whole file to pass.

`check` reports only what `format` would fix. Findings ktlint cannot correct by itself are not
printed, so a file that passes `ktdelta check --all` can still have ktlint findings.

## Claude Code

Add to `.claude/settings.json` to format after every edit:

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit",
        "hooks": [{ "type": "command", "command": "ktdelta hook claude" }]
      }
    ]
  }
}
```

For any file but a `.kt` file the hook does nothing.

## Pre-commit

Running `format` in a pre-commit hook does not change the commit being made, because the index
is left alone. Check the staged content instead, so the commit stops and you can format and
stage again:

```sh
#!/bin/sh
exec ktdelta check --staged
```

## Rules

The 82 standard rules of ktlint 1.8.0 that can correct what they find. `no-unused-imports` and
`expression-operand-wrapping` run only when enabled in `.editorconfig`.

- `annotation`
- `annotation-spacing`
- `argument-list-wrapping`
- `binary-expression-wrapping`
- `blank-line-before-declaration`
- `blank-line-between-when-conditions`
- `block-comment-initial-star-alignment`
- `chain-method-continuation`
- `chain-wrapping`
- `class-signature`
- `colon-spacing`
- `comma-spacing`
- `comment-spacing`
- `comment-wrapping`
- `context-receiver-list-wrapping`
- `context-receiver-wrapping`
- `curly-spacing`
- `dot-spacing`
- `double-colon-spacing`
- `enum-wrapping`
- `expression-operand-wrapping`
- `final-newline`
- `fun-keyword-spacing`
- `function-expression-body`
- `function-literal`
- `function-return-type-spacing`
- `function-signature`
- `function-start-of-body-spacing`
- `function-type-modifier-spacing`
- `function-type-reference-spacing`
- `if-else-bracing`
- `if-else-wrapping`
- `import-ordering`
- `indent`
- `kdoc-wrapping`
- `keyword-spacing`
- `modifier-list-spacing`
- `modifier-order`
- `multiline-expression-wrapping`
- `multiline-if-else`
- `multiline-loop`
- `no-blank-line-before-rbrace`
- `no-blank-line-in-list`
- `no-blank-lines-in-chained-method-calls`
- `no-consecutive-blank-lines`
- `no-empty-class-body`
- `no-empty-first-line-in-class-body`
- `no-empty-first-line-in-method-block`
- `no-line-break-after-else`
- `no-line-break-before-assignment`
- `no-multi-spaces`
- `no-semi`
- `no-single-line-block-comment`
- `no-trailing-spaces`
- `no-unit-return`
- `no-unused-imports`
- `nullable-type-spacing`
- `op-spacing`
- `parameter-list-spacing`
- `parameter-list-wrapping`
- `parameter-wrapping`
- `paren-spacing`
- `property-wrapping`
- `range-spacing`
- `spacing-around-angle-brackets`
- `spacing-between-declarations-with-annotations`
- `spacing-between-declarations-with-comments`
- `spacing-between-function-name-and-opening-parenthesis`
- `square-brackets-spacing`
- `statement-wrapping`
- `string-template`
- `string-template-indent`
- `then-spacing`
- `trailing-comma-on-call-site`
- `trailing-comma-on-declaration-site`
- `try-catch-finally-spacing`
- `type-argument-list-spacing`
- `type-parameter-list-spacing`
- `unary-op-spacing`
- `unnecessary-parentheses-before-trailing-lambda`
- `when-entry-bracing`
- `wrapping`

## Versions and releases

Every pull request raises the version, and merging it publishes that version. Its title follows
[Conventional Commits](https://www.conventionalcommits.org) and decides the next version:

| Title | From 0.1.1 | From 1.2.3 |
|---|---|---|
| `feat: ...` | 0.2.0 | 1.3.0 |
| `fix: ...`, or `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `style`, `chore`, `revert` | 0.1.2 | 1.2.4 |
| `feat!: ...`, or `!` after any other type: a breaking change | 0.2.0 or 1.0.0 | 2.0.0 |

A scope is optional, like `fix(cli): ...`. Set the version in `Cargo.toml`, then run
`cargo update --workspace` to copy it to `Cargo.lock`.

## License

MIT. See `LICENSE` and `NOTICE`.
