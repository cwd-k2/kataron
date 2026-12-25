# Kataron for VS Code

Install the [Kataron executable](https://github.com/cwd-k2/typist/tree/develop#install-and-run) and make `kataron` available on `PATH`. You can also set `kataron.server.path` to its absolute path. The client supplies the `lsp` argument. Use a build with the default `lsp` feature enabled.

Open a trusted folder containing Perl source. The client starts the server for the Perl language mode and recognizes adjacent `.pt` declarations. Hover over a field or a variable to see its inferred type. The server also reports diagnostics, resolves definitions and provides semantic highlighting.

The extension bundles the language client. The server runs as a separate process and does not require a Perl extension build.
