//! Feature ownership is negotiated once per connection. Both profiles
//! use the same workspace, document sync and diagnostic publisher.
use super::{Json, json, tokens};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Profile {
    Full,
    Companion,
}

impl Profile {
    pub(super) fn from_options(options: &Json) -> Self {
        match options["mode"].as_str() {
            Some("companion") => Self::Companion,
            _ => Self::Full,
        }
    }

    pub(super) fn advertise(self) -> Json {
        let mut capabilities = json!({
            "positionEncoding": "utf-16",
            "textDocumentSync": {"openClose":true, "change":2, "save":true},
            "inlayHintProvider": true,
            "codeActionProvider": {"codeActionKinds":["quickfix"]},
            "semanticTokensProvider": tokens::capabilities(),
        });
        if self == Self::Full {
            capabilities["documentFormattingProvider"] = json!(true);
            capabilities["hoverProvider"] = json!(true);
            capabilities["definitionProvider"] = json!(true);
            capabilities["referencesProvider"] = json!(true);
            capabilities["documentSymbolProvider"] = json!(true);
            capabilities["completionProvider"] = json!({"triggerCharacters":[":","{","<","|"]});
            capabilities["renameProvider"] = json!(true);
            capabilities["signatureHelpProvider"] = json!({"triggerCharacters":["(",","]});
        }
        capabilities
    }

    pub(super) fn supports(self, method: &str) -> bool {
        self == Self::Full
            || matches!(
                method,
                "textDocument/inlayHint"
                    | "textDocument/codeAction"
                    | "textDocument/semanticTokens/full"
                    | "textDocument/semanticTokens/range"
            )
    }
}
