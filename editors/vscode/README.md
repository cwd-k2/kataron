# Kataron for VS Code

Install the [Kataron executable](https://github.com/cwd-k2/kataron/tree/main#install-and-run) and make `kataron` available on `PATH`. You can also set `kataron.server.path` to its absolute path. The client supplies the `lsp` argument. Use a build with the default `lsp` feature enabled.

Open a trusted folder containing Perl source. The client starts the server for the Perl language mode and recognizes adjacent `.pt` declarations. Hover over a field or a variable to see its inferred type. The server also reports diagnostics, resolves definitions and provides semantic highlighting.

The extension bundles the language client. The server runs as a separate process and does not require a Perl extension build.

## Local preview

From the repository root, with Node.js, npm and the CLI build prerequisites installed, run:

```sh
perl tools/bin/kataron-dev preview --vscode --output ../kataron-preview
code --install-extension ../kataron-preview/kataron.vsix
code ../kataron-preview/example/first
```

In the Command Palette run **Kataron: Choose Executable** and select the new `kataron` binary. This writes the user setting. The language server restarts on a path change. **Kataron: Restart Language Server** also retries a failed start. Open `show.pl`, change `42` to `'oops'` and undo the edit. If the server cannot start, open the Kataron output channel and check whether the executable was built with the default LSP feature. Rules, lockfiles and Perl sources are watched in trusted folders.
