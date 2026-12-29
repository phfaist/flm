# FLM for Zed

This extension highlights [FLM](https://github.com/phfaist/flm) documents (files `*.flm`) and
shows their problems while you type. It also proposes completions, shows the documentation of
the commands, and finds the definition of a label and the references to it.

## Before you start

Install the program `flm`, as described in
[Install FLM](https://github.com/phfaist/flm#install-flm). To check it, run `flm --version` in a
terminal.

## Install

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

## If no problems are shown

- If Zed reports that the program `flm` is not found, specify its absolute path in the settings,
  as shown below. The command `which flm` prints this path in a terminal.
- If the title bar shows "Restricted Mode", the folder is not trusted. Click on "Restricted
  Mode" to trust it.

## Update

Run `git pull` in the folder `flm` that you cloned, and start Zed again. Keep this folder,
because Zed loads the extension from it.

## Settings

To specify the program or its arguments, add the following to the settings of Zed. Both keys
are optional. Here, the arguments keep the server off the network.

```json
{
  "lsp": {
    "flm": { "binary": { "path": "/path/to/flm", "arguments": ["lsp", "--network", "never"] } }
  }
}
```

## Windows

In place of step 2, copy the folder `flm\tools\editors\zed` to
`%LOCALAPPDATA%\Zed\extensions\installed\flm`. After an update, copy it again.
