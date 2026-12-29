# FLM Release Notes

## flm 0.9.0

This is FLM, the [Flexible Latex-like Markup language](https://github.com/phfaist/flm).
You can install FLM as a command-line utility and as a Rust library. (FLM
existed earlier as a [python project](https://github.com/phfaist/flm/tree/main-py).)
Select a binary for your system below. (Binaries are not signed. On macOS,
you need to manually authorize the app in *System Settings > Privacy & Security >
Open Anyway*, or run `xattr -dr com.apple.quarantine /Applications/FLM.app`.
Or compile your own version, following the instructions in the README file in
this repository.)

- Improved handling of metadata; support for custom metadata fields (e.g. `abstract`)
- Better handling of footnotes and references headings (they can now be numbered)
- New template style `technical-record` for html and latex/pdf outputs
- Desktop app improvements
- Overall fixes (including in flm info, in templates, handling of key-val arguments)
- Better handling of placeholders in definition templates as content or data
- Simpler way of defining macros, environments, and placeholder functions in JS
- see [flm 0.8.0 release notes](https://github.com/phfaist/flm/releases/tag/v0.8.0)

## flm 0.8.0

This is FLM, the [Flexible Latex-like Markup language](https://github.com/phfaist/flm).
You can install FLM as a command-line utility and as a Rust library. (FLM
existed earlier as a [python project](https://github.com/phfaist/flm/tree/main-py).)

We got a new Desktop App! Download a binary below. (It's not signed on macOS, so
you need to manually authorize the app in *System Settings > Privacy & Security >
Open Anyway*, or run `xattr -dr com.apple.quarantine /Applications/FLM.app`.
Or compile your own version, following the instructions in the README file in
this repository.)

- A new ‘article’ HTML template loosely mirrors latex' "article" look
- Additional options to `latex-recomposed` output enable the generation of
  standard-looking latex without FLM-specific hooks
- The `flm` command-line tool used without an explicit command (`watch`,
  `render`) can serve as a shorthand to open the desktop app (`flm x.flm`), to
  enter in-browser preview mode (`flm x.flm` with a saved setting in your config
  file), or to render (`flm x.flm -o x.html -p html`).
- FLM's watch mode `flm watch` can now write output files to disk and
  continuously update them, while simultaneously serving them as a live preview
- Various bug fixes (including output formatting fixes)
- see [flm 0.7.1 release notes](https://github.com/phfaist/flm/releases/tag/v0.7.1)

## flm 0.7.1

This is FLM, the [Flexible Latex-like Markup
language](https://github.com/phfaist/flm). You can install FLM as a command-line
utility and as a Rust library. (FLM existed earlier as a [python
project](https://github.com/phfaist/flm/tree/main-py).)

- Improvements to the 'simple' templates for HTML and latex/pdf outputs.
- Improved handling of SVG graphics
- Improvements in some language machinery and interface ("movable" content,
  latex rendering interface)
- see [flm 0.7.0 release notes](https://github.com/phfaist/flm/releases/tag/v0.7.0)

## flm 0.7.0

Welcome to the new rust version of FLM, the Flexible Latex-like Markup language!
This rust-based version is a complete redesign of FLM, which existed earlier as
a [python project](https://github.com/phfaist/flm/tree/main-py).

Some improvements with respect to version 0.6.0:

- Improved integration for custom hosts, especially for Node/Browser
  environments (clock on wasm, stack size budget).
- Custom root parser settings: Parse fragments and documents with a special
  state loaded; return to standard state when descending into subparses.
- Some core language improvements and general fixes (weak declarations, text
  output improvements)


## flm 0.6.0

Welcome to the new rust version of FLM, the Flexible Latex-like Markup language!
This rust-based version is a complete redesign of FLM, which existed earlier as
a [python project](https://github.com/phfaist/flm/tree/main-py).

Skip the boilerplate and type content. FLM lets you typeset documents in a
language that looks like a simplified version of latex directly into outputs
such as HTML and PDF. You can also directly generate self-contained latex code
that latex will parse correctly. [Impatient? Get started with a simple
example.](https://github.com/phfaist/flm#getting-started)

Installation: If you have a rust toolchain set up, you can install flm by typing
`cargo install flm`. Otherwise, binaries are available for download on github's
release page. (Note: macOS won't let you run these binaries because they are not
signed; run `xattr -d com.apple.quarantine flm` to bypass macOS' quarantine.)

## flm <0.6

FLM existed earlier as a python project. You can find it here:
<https://github.com/phfaist/flm/tree/main-py>.
