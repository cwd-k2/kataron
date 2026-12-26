use kataron_project::PerlPath;
mod navigation;
mod queries;
mod tokens;
use kataron::{Document, Span, Workspace, workspace::Snapshot};
use lsp_server::{Connection, Message, Response};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, error::Error};
mod protocol;
mod session;
use protocol::{offset, path, position, range, uri};
type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
// Keep editable text even if its interface is rejected by the project.
// Document clones share the same immutable revision.
struct Buffer {
    version: i64,
    doc: Document,
}
#[derive(Default)]
struct Server {
    ws: Workspace,
    inc: PerlPath,
    installed: kataron_project::Installed,
    interface_error: Option<String>,
    watches: session::Watches,
    manifest: Option<std::path::PathBuf>,
    analysis: Snapshot,
    open: BTreeMap<String, Buffer>,
}
pub fn serve() -> Result<()> {
    let (c, threads) = Connection::stdio();
    let init=c.initialize(json!({
        "documentFormattingProvider":true,
        "codeActionProvider":{"codeActionKinds":["quickfix"]},
        "semanticTokensProvider":tokens::capabilities(),
        "positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":2,"save":true},
        "hoverProvider":true,"definitionProvider":true,"referencesProvider":true,
        "documentSymbolProvider":true,"completionProvider":{"triggerCharacters":[":","{","<","|"]},"renameProvider":true,"inlayHintProvider":true,"signatureHelpProvider":{"triggerCharacters":["(",","]}
    }))?;
    let mut server = Server::initialize(&c, &init)?;
    server.sync_watches(&c)?;
    for msg in &c.receiver {
        match msg {
            Message::Request(r) => {
                if c.handle_shutdown(&r)? {
                    break;
                }
                let response = match server.query(&r.method, &r.params) {
                    Ok(result) => Response::new_ok(r.id, result),
                    Err((code, message)) => Response::new_err(r.id, code, message.to_owned()),
                };
                c.sender.send(response.into())?;
            }
            Message::Notification(n) => {
                server.notify(&c, n)?;
                server.sync_watches(&c)?;
            }
            Message::Response(r) => server.watches.acknowledge(r),
        }
    }
    drop(c);
    threads.join()?;
    Ok(())
}
