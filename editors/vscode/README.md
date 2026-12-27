# Kataron for VS Code

Install the [Kataron executable](https://github.com/cwd-k2/kataron/tree/main#install-and-run) and make `kataron` available on `PATH`. You can also set `kataron.server.path` to its absolute path. The client supplies the `lsp` argument. Use a build with the default `lsp` feature enabled.

Open a trusted folder containing Perl source. The client starts the server for the Perl and Kataron language modes. Adjacent `.pt` declarations use the Kataron mode. Hover over a field or a variable to see its inferred type. The server also reports diagnostics, resolves definitions and provides semantic highlighting.

The extension bundles the language client. The server runs as a separate process and does not require a Perl extension build.

## Using Perl Navigator

Install matching versions of this extension and the Kataron executable. Set this in workspace settings and the extension restarts the server.

```json
{
  "kataron.server.mode": "companion"
}
```

The default `full` mode enables all features. In `companion` mode Kataron keeps type diagnostics, quick fixes, semantic tokens and inlay hints. [Perl Navigator](https://github.com/bscan/PerlNavigator) can provide navigation, hover, signature help, completion, Perl::Critic diagnostics and perltidy formatting. Kataron changes no settings in other extensions. Enable editor inlay hints to see inferred types.

Use ordinary Perl plus adjacent `.pt` declarations for the best coverage. The dedicated `kataron` language ID keeps interfaces out of Perl Navigator's Perl document selector. For files with inline contracts, choose **Kataron** in the language picker or set `"files.associations": { "**/lib/Typed/*.pm": "kataron" }`. The mode is connection-wide. In companion mode these files also forgo hover, completions and formatting. Use full mode when editing extended syntax needs those features. Project-level tools and files loaded by other Perl modules are unaffected by the selector.

Perl Navigator's compilation check can run compile-time code. Use trusted projects. See the [integration check](../../docs/ecosystem-ja.md).

## Local preview

From the repository root, with Node.js, npm and the CLI build prerequisites installed, run:

```sh
perl tools/bin/kataron-dev preview --vscode --output ../kataron-preview
code --install-extension ../kataron-preview/kataron.vsix
code ../kataron-preview/example/first
```

In the Command Palette run **Kataron: Choose Executable** and select the new `kataron` binary. This writes the user setting. The language server restarts on a path change. **Kataron: Restart Language Server** also retries a failed start. Open `show.pl`, change `42` to `'oops'` and undo the edit. If the server cannot start, open the Kataron output channel and check whether the executable was built with the default LSP feature. Rules, lockfiles and Perl sources are watched in trusted folders.
