# FLM for Neovim

This extension highlights [FLM](https://github.com/phfaist/flm) documents (files `*.flm`) and
shows their problems while you type. It also proposes completions, shows the documentation of
the commands, and finds the definition of a label and the references to it.

## Before you start

Install the program `flm`, as described in
[Install FLM](https://github.com/phfaist/flm#install-flm). To check it, run `flm --version` in a
terminal.

## Install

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

## If no problems are shown

Run `:checkhealth vim.lsp` in the document. The section "Active Clients" lists `flm` if the
server runs. Otherwise, Neovim may not find the program `flm`: specify its absolute path, as
shown below. The command `which flm` prints this path in a terminal.

## Update

Run `git pull` in the folder `flm` that you cloned. Keep this folder, because Neovim loads the
extension from it.

## Settings

To specify the program or its arguments, add the following line to your `init.lua`. Here, the
arguments keep the server off the network.

```lua
vim.lsp.config("flm", { cmd = { "/path/to/flm", "lsp", "--network", "never" } })
```

Only open documents that you trust: a document can load extensions of FLM from its folder, and
these can run code.

## Windows

In place of step 2, copy the folder `flm\tools\editors\neovim` to
`%LOCALAPPDATA%\nvim-data\site\pack\flm\start\flm`. After an update, copy it again.

## Vim

The highlighting also works in Vim. In place of step 2, run:

```bash
mkdir -p ~/.vim/pack/flm/start
ln -sfn "$PWD/flm/tools/editors/neovim" ~/.vim/pack/flm/start/flm
```

To use the language server in Vim, set up the command `flm lsp` in a plugin for language
servers.
