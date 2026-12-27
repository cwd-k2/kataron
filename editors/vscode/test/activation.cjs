const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { transformSync } = require("esbuild");
const { runInNewContext } = require("node:vm");

test("a missing executable can be replaced and restarts never overlap", async () => {
  const actions = new Map(), watches = [], starts = [], output = [];
  let configured = "", changed, selection, running = 0;
  const config = {
    get() { return configured; },
    async update(key, value, scope) {
      assert.equal(key, "server.path");
      assert.equal(scope, "global");
      configured = value;
      changed({ affectsConfiguration: name => name === "kataron.server.path" });
    },
  };
  const vscode = {
    ConfigurationTarget: { Global: "global" },
    commands: { registerCommand: (id, fn) => actions.set(id, fn) },
    workspace: {
      createFileSystemWatcher: glob => watches.push(glob),
      getConfiguration: () => config,
      onDidChangeConfiguration: fn => { changed = fn; },
    },
    window: {
      createOutputChannel: () => ({ appendLine: line => output.push(line) }),
      showOpenDialog: async () => selection,
      showErrorMessage: async () => undefined,
    },
  };
  class LanguageClient {
    constructor(id, name, server) { this.server = server; }
    async start() {
      starts.push(this.server.command);
      if (!configured) throw new Error("ENOENT");
      running++;
      assert.equal(running, 1);
    }
    async dispose() {
      if (!running) throw new Error("not running");
      running--;
    }
  }
  const code = transformSync(readFileSync("src/extension.ts", "utf8"), {
    format: "cjs", loader: "ts",
  }).code;
  const module = { exports: {} };
  runInNewContext(code, {
    module,
    require: name => name === "vscode" ? vscode : { LanguageClient },
  });
  await module.exports.activate({ subscriptions: [] });
  assert.ok(output.some(line => line.includes("ENOENT")));
  assert.ok(watches.some(glob => glob.includes("interfaces.lock")));
  await actions.get("kataron.selectServer")();
  assert.deepEqual(starts, ["kataron"]);
  selection = [{ fsPath: "/tools with spaces/kataron" }];
  await actions.get("kataron.selectServer")();
  await Promise.all([actions.get("kataron.restart")(), actions.get("kataron.restart")()]);
  assert.deepEqual(starts, ["kataron", configured, configured, configured]);
  assert.equal(running, 1);
  await module.exports.deactivate();
  assert.equal(running, 0);
});
