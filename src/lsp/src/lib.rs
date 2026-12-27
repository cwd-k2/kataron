mod capabilities;
mod navigation;
mod protocol;
mod queries;
mod session;
mod tokens;

use kataron::{Document, Span, Workspace, workspace::Snapshot};
use kataron_project::PerlPath;
use lsp_server::{Connection, Message, Response};
use protocol::{offset, path, position, range, uri};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, error::Error};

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
    interface_status: session::InterfaceStatus,
    watches: session::Watches,
    manifest: Option<std::path::PathBuf>,
    analysis: Snapshot,
    open: BTreeMap<String, Buffer>,
}

pub fn serve() -> Result<()> {
    let (c, threads) = Connection::stdio();
    let (id, init) = c.initialize_start()?;
    let profile = capabilities::Profile::from_options(&init["initializationOptions"]);
    c.initialize_finish(id, json!({"capabilities":profile.advertise()}))?;
    let mut server = Server::initialize(&c, &init)?;
    server.sync_client(&c)?;
    for msg in &c.receiver {
        match msg {
            Message::Request(r) => {
                if c.handle_shutdown(&r)? {
                    break;
                }
                let result = if profile.supports(&r.method) {
                    server.query(&r.method, &r.params)
                } else {
                    Err((-32601, "request disabled in companion mode"))
                };
                let response = match result {
                    Ok(result) => Response::new_ok(r.id, result),
                    Err((code, message)) => Response::new_err(r.id, code, message.to_owned()),
                };
                c.sender.send(response.into())?;
            }
            Message::Notification(n) => {
                server.notify(&c, n)?;
                server.sync_client(&c)?;
            }
            Message::Response(r) => server.watches.acknowledge(r),
        }
    }
    drop(c);
    threads.join()?;
    Ok(())
}
