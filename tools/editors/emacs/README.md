# FLM for Emacs

This extension highlights [FLM](https://github.com/phfaist/flm) documents (files `*.flm`) and
shows their problems while you type. It also proposes completions, shows the documentation of
the commands, and finds the definition of a label and the references to it.

## Before you start

Install the program `flm`, as described in
[Install FLM](https://github.com/phfaist/flm#install-flm). To check it, run `flm --version` in a
terminal.

## Install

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

## If no problems are shown

- In Emacs 31, Eglot shows the problems of a document only if you have declared its folder as
  trusted. Add a line such as the following to your `init.el`:

  ```elisp
  (add-to-list 'trusted-content "~/Documents/notes/")
  ```
- If Emacs does not find the program `flm`, specify its absolute path, as shown below. The
  command `which flm` prints this path in a terminal.

## Update

Download the file again with the command of step 1, and start Emacs again.

## Settings

To specify the program or its arguments, set these variables in your `init.el`. Here, the
arguments keep the server off the network.

```elisp
(setq flm-program "/path/to/flm"
      flm-lsp-arguments '("lsp" "--network" "never"))
```

Only open documents that you trust: a document can load extensions of FLM from its folder, and
these can run code.

## Alternative: lsp-mode

The steps above use Eglot, which is part of Emacs. If you use the package `lsp-mode`, write
`#'lsp-deferred` in place of `#'eglot-ensure` in your `init.el`.
