import { workspace, type ExtensionContext } from "vscode";
import { LanguageClient } from "vscode-languageclient/node";

let client: LanguageClient | undefined;

export async function activate(context: ExtensionContext) {
  const config = workspace.getConfiguration("kataron");
  const command = config.get<string>("server.path") || "kataron";
  const rules = workspace.createFileSystemWatcher("**/kataron.rules.json");
  const sources = workspace.createFileSystemWatcher("**/*.{pl,pm,pt,t,psgi}");
  context.subscriptions.push(rules, sources);
  client = new LanguageClient("kataron", "Kataron", { command, args: ["lsp"] }, {
    synchronize: { fileEvents: [rules, sources] },
    documentSelector: [{ scheme: "file", language: "perl" }],
  });
  context.subscriptions.push(client);
  await client.start();
}

export function deactivate() {
  return client?.stop();
}
