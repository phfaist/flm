// The VS Code extension for FLM documents: it starts the language server `flm lsp`. The
// highlighting is in `syntaxes/flm.tmLanguage.json`.

const { commands, workspace } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

// Starts the server with the current settings, in place of the one that runs, if any.
// If the program cannot be started, the library reports it to the user.
async function restart() {
  const previous = client;
  client = undefined;
  await previous?.dispose().catch(() => {});
  if (!workspace.isTrusted) return;
  const settings = workspace.getConfiguration("flm");
  // Without the field `transport`: with it, the library adds the argument `--stdio`, which
  // `flm lsp` refuses.
  const server = { command: settings.get("path"), args: settings.get("arguments") };
  client = new LanguageClient("flm", "FLM", server, {
    documentSelector: [{ scheme: "file", language: "flm" }],
  });
  await client.start().catch(() => {});
}

// The restarts asked for, one after the other.
let restarts = Promise.resolve();
const requestRestart = () => (restarts = restarts.then(restart));

exports.activate = function (context) {
  context.subscriptions.push(
    commands.registerCommand("flm.restartServer", requestRestart),
    workspace.onDidGrantWorkspaceTrust(requestRestart),
    workspace.onDidChangeConfiguration((change) => {
      if (change.affectsConfiguration("flm")) requestRestart();
    }),
  );
  requestRestart();
};

exports.deactivate = () => client?.dispose();
