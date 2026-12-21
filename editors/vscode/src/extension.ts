import { workspace, type ExtensionContext } from "vscode";
import { LanguageClient } from "vscode-languageclient/node";

let client: LanguageClient | undefined;

export async function activate(context: ExtensionContext) {
  const config = workspace.getConfiguration("kataron");
  const command = config.get<string>("server.path") || "kataron-lsp";
  const rules = workspace.createFileSystemWatcher("**/kataron.rules.json");
  context.subscriptions.push(rules);
  client = new LanguageClient("kataron", "Kataron", { command }, {
    synchronize: { fileEvents: rules },
    documentSelector: [{ scheme: "file", language: "perl" }],
  });
  context.subscriptions.push(client);
  await client.start();
}

export function deactivate() {
  return client?.stop();
}
