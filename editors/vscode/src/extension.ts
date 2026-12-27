import { commands, ConfigurationTarget, window, workspace, type ExtensionContext } from "vscode";
import { LanguageClient } from "vscode-languageclient/node";

let client: LanguageClient | undefined;
let pending = Promise.resolve();

export function activate(context: ExtensionContext) {
  const sources = workspace.createFileSystemWatcher("**/*.{pl,pm,pt,t,psgi}");
  const settings = workspace.createFileSystemWatcher("**/kataron.{rules.json,interfaces.lock}");
  const output = window.createOutputChannel("Kataron");
  context.subscriptions.push(settings, sources, output);

  async function start() {
    const config = workspace.getConfiguration("kataron");
    const command = config.get<string>("server.path") || "kataron";
    const mode = config.get<string>("server.mode", "full");
    await client?.dispose();
    const next = new LanguageClient("kataron", "Kataron", { command, args: ["lsp"] }, {
      synchronize: { fileEvents: [settings, sources] },
      documentSelector: [
        { scheme: "file", language: "perl" },
        { scheme: "file", language: "kataron" },
      ],
      initializationOptions: { mode },
      outputChannel: output,
      initializationFailedHandler: () => false,
    });
    client = next;
    try {
      await next.start();
    } catch (error) {
      // A failed client may reject stop() because it never reached Running.
      // Do not let that prevent the next executable selection from starting.
      client = undefined;
      await next.dispose().catch(reason => output.appendLine(String(reason)));
      output.appendLine(String(error));
      void window.showErrorMessage(
        `Kataron could not start "${command} lsp". Choose a CLI built with LSP support.`,
        "Choose executable", "Show log",
      ).then(choice => {
        if (choice === "Choose executable") void commands.executeCommand("kataron.selectServer");
        if (choice === "Show log") output.show();
      });
    }
  }

  // Serialize restarts. VS Code can send a setting change during activation.
  function restart() {
    pending = pending.then(start, start);
    return pending;
  }

  context.subscriptions.push(
    commands.registerCommand("kataron.restart", restart),
    commands.registerCommand("kataron.selectServer", async () => {
      const files = await window.showOpenDialog({
        canSelectMany: false, canSelectFolders: false, openLabel: "Use Kataron executable",
      });
      if (!files?.length) return;
      const config = workspace.getConfiguration("kataron");
      if (files[0].fsPath === config.get<string>("server.path")) return restart();
      await config.update("server.path", files[0].fsPath, ConfigurationTarget.Global);
    }),
    workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration("kataron.server.path") ||
          event.affectsConfiguration("kataron.server.mode")) void restart();
    }),
  );
  return restart();
}

export async function deactivate() {
  await pending;
  await client?.dispose();
  client = undefined;
}
