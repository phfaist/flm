# FLM for Visual Studio Code

This extension highlights [FLM](https://github.com/phfaist/flm) documents (files `*.flm`) and
shows their problems while you type. It also proposes completions, shows the documentation of
the commands, and finds the definition of a label and the references to it.

## Before you start

Install the program `flm`, as described in
[Install FLM](https://github.com/phfaist/flm#install-flm). To check it, run `flm --version` in a
terminal.

## Install

1. Download [`flm.vsix`](https://github.com/phfaist/flm/raw/main-rs/tools/editors/vscode/flm.vsix).
2. In VS Code, press Cmd+Shift+P (on Windows and Linux, Ctrl+Shift+P).
3. Type `install from vsix`, and choose "Extensions: Install from VSIX...".
4. Select the file `flm.vsix` that you downloaded.
5. Open a folder that contains FLM documents. If VS Code asks whether you trust the authors of
   the files, accept if you do. The problems of a document are shown only in a trusted folder.

The commands of the document are now in color, and its problems are underlined while you type.

## If no problems are shown

- If VS Code reports that it cannot start the server, it does not find the program `flm`. Open
  the settings (Cmd+, or Ctrl+,), search for `flm.path`, and enter the absolute path of the
  program. The command `which flm` (on Windows, `where flm`) prints this path in a terminal.
- If the window shows "Restricted Mode", the folder is not trusted. Click on "Restricted Mode"
  to trust it.

## Update

Download the new file `flm.vsix`, and install it with the same steps. After an update of the
program `flm`, run "FLM: Restart Language Server" with Cmd+Shift+P or Ctrl+Shift+P.

## Settings

| setting | value |
|---|---|
| `flm.path` | the program: `flm` by default, or an absolute path |
| `flm.arguments` | its arguments: `["lsp"]` by default. To keep the server off the network, for example: `["lsp", "--network", "never"]` |

## Alternative: install from a terminal

If the command `code` works in your terminal, you can run this command in the folder of the
downloaded file, in place of steps 2 to 4:

```bash
code --install-extension flm.vsix
```

On macOS, this command is usually not available until you run "Shell Command: Install 'code'
command in PATH" in VS Code, with Cmd+Shift+P.
