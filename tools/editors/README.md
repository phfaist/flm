# Editor extensions for FLM

This folder contains extensions that add support for FLM documents (files `*.flm`) to four
text editors: Visual Studio Code, Zed, Neovim and Emacs. Each extension provides:

- **Syntax highlighting**, which is part of the extension.
- **The functions of the language server `flm lsp`**: the problems of the document while you
  type, completion, the documentation of commands, definitions, references, and the outline.
  The extension starts the server, and the program `flm` computes the results. The chapter
  [The flm command-line tool](https://docs.rs/flm-core/latest/flm_core/guide/command_line/index.html)
  of the guide describes these functions and the options of the server.

The extensions are ready to use: you do not have to compile anything. They are not
published in the marketplaces of the editors, and you install them as described below.

## Before you start

Install the program `flm`, as described in
[Install FLM](https://github.com/phfaist/flm#install-flm). To check it, run `flm --version` in a
terminal.

Only open documents that you trust: a document can load extensions of FLM from its folder, and
these can run code.

## Visual Studio Code

1. Download [`flm.vsix`](https://github.com/phfaist/flm/raw/main-rs/tools/editors/vscode/flm.vsix).
2. In VS Code, press Cmd+Shift+P (on Windows and Linux, Ctrl+Shift+P).
3. Type `install from vsix`, and choose "Extensions: Install from VSIX...".
4. Select the file `flm.vsix` that you downloaded.
5. Open a folder that contains FLM documents. If VS Code asks whether you trust the authors of
   the files, accept if you do. The problems of a document are shown only in a trusted folder.

The commands of the document are now in color, and its problems are underlined while you type.

For help, updates and settings, see [FLM for Visual Studio Code](vscode/README.md).

## Zed

1. In a terminal, go to the folder where you want to keep the extension, and get a copy of the
   repository of FLM:

   ```bash
   git clone --depth 1 https://github.com/phfaist/flm
   ```
2. Link the extension into the folder of the installed extensions of Zed. On macOS:

   ```bash
   mkdir -p ~/Library/Application\ Support/Zed/extensions/installed
   ln -sfn "$PWD/flm/tools/editors/zed" ~/Library/Application\ Support/Zed/extensions/installed/flm
   ```

   On Linux:

   ```bash
   mkdir -p ~/.local/share/zed/extensions/installed
   ln -sfn "$PWD/flm/tools/editors/zed" ~/.local/share/zed/extensions/installed/flm
   ```
3. Quit Zed and start it again.
4. Open a folder that contains FLM documents. If Zed shows the message "Unrecognized Project",
   choose "Trust and Continue" if you trust the files. The problems of a document are shown
   only in a trusted folder.

The commands of the document are now in color, and its problems are underlined while you type.

For help, updates and settings, see [FLM for Zed](zed/README.md).

## Neovim

You need Neovim 0.11 or later.

1. In a terminal, go to the folder where you want to keep the extension, and get a copy of the
   repository of FLM:

   ```bash
   git clone --depth 1 https://github.com/phfaist/flm
   ```
2. Link the extension into the folder of the packages of Neovim:

   ```bash
   mkdir -p ~/.local/share/nvim/site/pack/flm/start
   ln -sfn "$PWD/flm/tools/editors/neovim" ~/.local/share/nvim/site/pack/flm/start/flm
   ```
3. Quit Neovim, and open an FLM document with it.

The commands of the document are now in color, and its problems are underlined while you type.

For help, updates and settings, see [FLM for Neovim](neovim/README.md).

## Emacs

You need Emacs 29 or later.

1. Download the extension, which is one file:

   ```bash
   curl -L --create-dirs -o ~/.emacs.d/lisp/flm-mode.el https://github.com/phfaist/flm/raw/main-rs/tools/editors/emacs/flm-mode.el
   ```
2. Add these lines to your `init.el`:

   ```elisp
   (add-to-list 'load-path "~/.emacs.d/lisp/")
   (require 'flm-mode)
   (add-hook 'flm-mode-hook #'eglot-ensure)
   ```
3. Quit Emacs, and open an FLM document with it.

The commands of the document are now in color, and its problems are underlined while you type.

For help, updates and settings, see [FLM for Emacs](emacs/README.md).

## Limits of the highlighting

The highlighting follows the default syntax of FLM. In particular:

- Documents that change the parsing settings (`flm.parsing` in the front matter) are
  highlighted as if they had the default ones: comments start with `%%`, and `$` is an ordinary
  character.
- The content of the standard verbatim commands and environments, such as `\verbcode`, is
  highlighted as verbatim. The verbatim commands that an extension of FLM defines are not
  recognized.

These limits do not apply to the functions of the language server.

## Changing the extensions

The files `vscode/flm.vsix`, `zed/extension.wasm` and `zed/grammars/flm.wasm` are compiled from
the sources beside them, and `zed/grammar/src/parser.c` is generated from
`zed/grammar/grammar.js`. After a change of the sources, build these files again and commit
them with the change:

```bash
tools/editors/build.sh vscode
```

```bash
tools/editors/build.sh zed
```

The comment at the top of `build.sh` lists the programs that the builds require. For a new
version of an extension, change its version number in `vscode/package.json` and
`vscode/package-lock.json`, in `zed/extension.toml`, or at the top of `emacs/flm-mode.el`.

The syntax is described once for each editor, since each has its own format:

| editor | file |
|---|---|
| Visual Studio Code | `vscode/syntaxes/flm.tmLanguage.json` |
| Zed | `zed/grammar/grammar.js`, `zed/grammar/src/scanner.c`, `zed/languages/flm/*.scm` |
| Neovim, Vim | `neovim/syntax/flm.vim` |
| Emacs | `emacs/flm-mode.el` |
