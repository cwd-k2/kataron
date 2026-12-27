//! Decode an edit without mutating session state. All offsets refer to
//! the draft from the preceding change in this notification.
use crate::{Buffer, Json, protocol::offset};
use kataron::Document;

pub(super) enum Edit {
    Open(Buffer),
    Change(Buffer),
    Close,
    Save,
}

pub(super) fn decode(method: &str, params: &Json, old: Option<&Buffer>) -> Option<Edit> {
    let td = &params["textDocument"];
    match method {
        "textDocument/didOpen" => Some(Edit::Open(Buffer {
            version: td["version"].as_i64().unwrap_or(0),
            doc: Document::new(td["text"].as_str()?.into()),
        })),
        "textDocument/didChange" => {
            let version = td["version"].as_i64()?;
            let old = old?;
            if old.version >= version {
                return None;
            }
            let mut doc = old.doc.clone();
            for change in params["contentChanges"].as_array()? {
                let text = change["text"].as_str()?;
                if let Some(range) = change.get("range") {
                    let start = offset(&doc, &range["start"])?;
                    let end = offset(&doc, &range["end"])?;
                    if start > end {
                        return None;
                    }
                    doc.replace(start..end, text);
                } else {
                    doc = Document::new(text.into());
                }
            }
            Some(Edit::Change(Buffer { version, doc }))
        }
        "textDocument/didClose" => Some(Edit::Close),
        "textDocument/didSave" => Some(Edit::Save),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn batch_edits_use_draft_offsets_and_commit_atomically() {
        let old = Buffer {
            version: 5,
            doc: Document::new("old".into()),
        };
        let mut params = json!({"textDocument":{"version":6}, "contentChanges":[
            {"text":"😀x"},
            {"range":{"start":{"line":0,"character":2},"end":{"line":0,"character":3}},"text":"y"}
        ]});
        let change = |p: &Json| decode("textDocument/didChange", p, Some(&old));
        let Some(Edit::Change(next)) = change(&params) else {
            panic!()
        };
        assert_eq!(next.doc.text, "😀y");
        params["contentChanges"][1]["range"]["start"]["character"] = json!(1); // Inside the surrogate pair.
        assert!(change(&params).is_none());
        assert_eq!(old.doc.text, "old");
        params["textDocument"]["version"] = json!(5);
        params["contentChanges"] = json!([{"text":"stale"}]);
        assert!(change(&params).is_none());
    }
}
