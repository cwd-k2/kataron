//! Explicit opt-in compilation of a trusted generator. The editor and the
//! ordinary analysis path cannot enter this module. Splices are data only.
use super::emit::Edits;
use crate::Document;
use std::{
    io::Write,
    process::{Command, Stdio},
};

impl Document {
    pub fn materialize(&self) -> Result<String, String> {
        let root = self.root();
        let Some(c) = root.contracts() else {
            return Ok(self.text.clone());
        };
        let mut plan = Edits::default();
        plan.erase.extend(c.erasures.clone());
        for n in root.children() {
            if n.kind() == "use_statement" && n.get("module") == "Kataron" {
                plan.erase.push(n.span())
            }
        }
        let mut templates = vec![];
        for (site, text, _) in c.terms.values() {
            if !(text.starts_with("def $")
                || text.starts_with("impl") && text.contains("axiom()") && text.contains('$'))
            {
                continue;
            }
            let mut rest = text.as_str();
            let mut vars = vec![];
            let mut parts = vec![];
            while let Some((head, tail)) = rest.split_once('$') {
                let size = tail
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if !crate::rules::identifier(&tail[..size]) {
                    return Err("expected a scalar splice".into());
                }
                parts.push(head);
                vars.push(format!("${}", &tail[..size]));
                rest = &tail[size..]
            }
            parts.push(rest);
            plan.at(
                site.start,
                format!(
                    "push @Kataron::Build::values,[{},{}]",
                    templates.len(),
                    vars.join(",")
                ),
            );
            templates.push((site, parts))
        }
        if templates.is_empty() {
            return Ok(self.text.clone());
        }
        let source = format!(
            "use v5.40; use JSON::PP (); CHECK {{print qq(\\nKATARON-BUILD:),JSON::PP::encode_json(\\@Kataron::Build::values),qq(\\n)}}\n#line 1\n{}",
            plan.apply(&self.text)
        );
        let mut child = Command::new("perl")
            .args(["-c", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let sent = child.stdin.take().unwrap().write_all(source.as_bytes());
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        sent.map_err(|e| e.to_string())?;
        let bytes = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
        let trace = bytes
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("KATARON-BUILD:"))
            .ok_or("generator did not finish")?;
        let events: Vec<Vec<serde_json::Value>> =
            serde_json::from_str(trace).map_err(|e| e.to_string())?;
        let mut values = vec![Vec::new(); templates.len()];
        for event in events {
            let i = event
                .first()
                .and_then(|x| x.as_u64())
                .ok_or("invalid splice site")? as usize;
            let (_, parts) = templates.get(i).ok_or("invalid splice index")?;
            if parts.len() != event.len() {
                return Err("wrong splice count".into());
            }
            let mut literal = parts[0].to_owned();
            for (suffix, value) in parts.iter().skip(1).zip(event.iter().skip(1)) {
                let atom = value.as_str().ok_or("splices must be strings")?;
                if atom.is_empty()
                    || !atom
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "_ ,:<>|&?[]".contains(c))
                {
                    return Err("invalid characters in generated name or type".into());
                }
                literal.push_str(atom);
                literal.push_str(suffix);
            }
            values[i].push(literal)
        }
        let mut out = Edits::default();
        for ((site, _), group) in templates.into_iter().zip(values) {
            if group.is_empty() {
                return Err("no compile-time values for declaration".into());
            }
            out.replace(site.clone(), group.join("; "));
        }
        Ok(out.apply(&self.text))
    }
}
