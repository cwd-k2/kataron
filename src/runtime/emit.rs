//! Opt-in lowering of inline annotations. Source spans are the only edit
//! coordinates. Never execute a phase block during collection or analysis.
use super::schema::{descriptor, quote};
use crate::{
    Document, Report, Workspace,
    index::{self, Index},
    signature::contract,
    syntax::Expr,
    types::{Names, Ty::*},
};
use std::collections::BTreeMap;
mod native;
const BOUNDARY: &str = include_str!("../../lib/Kataron/Boundary.pm");
const RT: &str = "Kataron::Boundary";
#[derive(Default)]
pub(super) struct Edits {
    insert: BTreeMap<usize, Vec<String>>,
    pub(super) erase: Vec<crate::Span>,
}
impl Edits {
    pub(super) fn at(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().push(s)
    }
    fn wrap(&mut self, r: crate::Span, before: String, after: &str) {
        self.at(r.start, before);
        self.insert
            .entry(r.end)
            .or_default()
            .insert(0, after.to_owned());
    }
    pub(super) fn replace(&mut self, r: crate::Span, text: String) {
        self.at(r.start, text);
        self.erase.push(r);
    }
    pub(super) fn apply(self, src: &str) -> String {
        let mut buf = src.as_bytes().to_vec();
        for r in self.erase {
            for b in &mut buf[r] {
                if !matches!(*b, b'\n' | b'\r') {
                    *b = b' '
                }
            }
        }
        let s = String::from_utf8(buf).expect("complete syntax spans");
        let mut result = String::new();
        let mut last = 0;
        for (pos, edits) in self.insert {
            result.push_str(&s[last..pos]);
            result.extend(edits);
            last = pos
        }
        result.push_str(&s[last..]);
        result
    }
}
impl Workspace {
    pub fn emit_perl(&self, path: &str) -> Result<String, String> {
        self.emit_checked_perl(path, false)
    }
    pub fn emit_checked_perl(&self, path: &str, strict: bool) -> Result<String, String> {
        self.compile_perl(path, strict, false, false)
    }
    pub fn emit_native_perl(
        &self,
        path: &str,
        strict: bool,
        runtime_only: bool,
    ) -> Result<String, String> {
        self.compile_perl(path, strict, true, runtime_only)
    }
    fn compile_perl(
        &self,
        path: &str,
        strict: bool,
        native: bool,
        runtime_only: bool,
    ) -> Result<String, String> {
        if !self.docs.contains_key(path) {
            return Err("missing input".into());
        }
        let (snap, proofs) = if native && !runtime_only {
            self.runtime_snapshot()
        } else {
            (self.snapshot(), vec![])
        };
        self.validate_emission(&snap, strict, runtime_only)?;
        let mut modules = BTreeMap::new();
        for (file, doc) in &self.docs {
            if file == path || !file.ends_with(".pm") {
                continue;
            }
            if let Some(node) = doc
                .root()
                .children()
                .into_iter()
                .find(|n| n.kind() == "package_statement")
            {
                let name = node.get("name");
                if modules.insert(name, file.as_str()).is_some() {
                    return Err(format!("duplicate module {name}"));
                }
            }
        }
        // Follow literal use edges only. Loading happens in the target Perl
        // process and preserves Perl's ordinary require/import ordering.
        let mut pending = vec![path];
        let mut visited = std::collections::BTreeSet::new();
        let mut sources = vec![];
        while let Some(file) = pending.pop() {
            if !visited.insert(file) {
                continue;
            }
            for node in self.docs[file].root().children() {
                if node.kind() != "use_statement" {
                    continue;
                }
                let key = node.get("module");
                if let Some(&p) = modules.get(key) {
                    if !visited.contains(p) && !pending.contains(&p) {
                        pending.push(p);
                        sources.push(format!(
                            "{}=>{}",
                            quote(&format!("{}.pm", key.replace("::", "/"))),
                            quote(&self.perl_unit(p, &snap, native)?)
                        ));
                    }
                }
            }
        }
        let loader = if sources.is_empty() {
            String::new()
        } else {
            format!(
                "BEGIN {{ my %units=({}); unshift @INC, sub ($hook,$name) {{ return unless exists $units{{$name}}; return \\$units{{$name}} }} }}",
                sources.join(",")
            )
        };
        let body = self.perl_unit(path, &snap, native)?;
        if native {
            let mut prelude = String::from("use v5.40; use Kataron::Runtime;\n");
            prelude += &self.proof_prelude(proofs)?;
            return Ok(format!("{prelude}{loader}\n{body}"));
        }
        Ok(format!(
            "use v5.40;\n{{\n{BOUNDARY}\n}}\n{loader}\n#line 1\n{body}"
        ))
    }
    fn perl_unit(
        &self,
        path: &str,
        snap: &crate::workspace::Snapshot,
        native: bool,
    ) -> Result<String, String> {
        let module = self.docs.keys().position(|s| s == path).unwrap();
        let body = self.perl_body(path, snap, native, module, 0)?;
        if native {
            if path.contains(['\n', '\r', '"']) {
                return Err("invalid native source path".into());
            }
            return Ok(format!(
                "use v5.40; use Kataron::Runtime;\n#line 1 \"{path}\"\n{body}"
            ));
        }
        Ok(format!("use v5.40;\n#line 1\n{body}"))
    }
    pub(crate) fn validate_emission(
        &self,
        snap: &crate::workspace::Snapshot,
        strict: bool,
        runtime_only: bool,
    ) -> Result<(), String> {
        for (file, r) in &snap.reports {
            if let Some(d) = r.issues.iter().find(|d| {
                strict
                    || if runtime_only {
                        matches!(
                            d.code,
                            "InvalidSignature" | "InvalidType" | "Syntax" | "DuplicateDefinition"
                        )
                    } else {
                        d.code != "Unchecked"
                    }
            }) {
                return Err(format!(
                    "{file}:{} [{}] {}",
                    self.docs[file].position(d.span.start).0 + 1,
                    d.code,
                    d.message
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn proof_prelude(&self, proofs: Vec<crate::RuntimeProof>) -> Result<String, String> {
        let mut prelude = String::new();
        if !proofs.is_empty() {
            let records =
                serde_json::to_string(&serde_json::json!({"version":2,"functions":proofs}))
                    .map_err(|e| e.to_string())?;
            let files = self
                .docs
                .keys()
                .map(|k| format!("{}=>1", quote(k)))
                .collect::<Vec<_>>()
                .join(",");
            prelude += &format!(
                "use Kataron::RuntimeProof (); CHECK {{ Kataron::RuntimeProof::install({},+{{{files}}}) }}\n",
                quote(&records)
            );
        }
        Ok(prelude)
    }

    pub(crate) fn perl_body(
        &self,
        path: &str,
        snap: &crate::workspace::Snapshot,
        native: bool,
        module: usize,
        start: usize,
    ) -> Result<String, String> {
        let doc = &self.docs[path];
        let root = doc.root();
        let scope = index::collect(
            path,
            root,
            &mut Index::new(),
            &mut Report::default(),
            &snap.libraries,
            &self.rules,
        );
        let mut edits = Edits::default();
        if let Some(c) = root.contracts() {
            edits.erase.extend(c.erasures.clone());
        }
        let mut pkg = "main";
        let mut dictionaries = BTreeMap::new();
        let mut callees = BTreeMap::new();
        for node in root.children() {
            if node.kind() == "package_statement" && node.child("block").is_none() {
                pkg = node.get("name");
                if node.span().end <= start {
                    continue;
                }
                if native && node.field("body").is_none() {
                    edits.at(node.span().end, " use Kataron::Runtime; ".into());
                }
            }
            if node.kind() == "use_statement" && node.get("module") == "Kataron" {
                edits.erase.push(node.span());
                continue;
            }
            if node.kind() == "use_statement" {
                let module = node.get("module");
                if let Some(q) = node.child("quoted_word_list") {
                    let keys = q.get("content").split_whitespace().collect::<Vec<_>>();
                    let values = keys
                        .iter()
                        .filter(|k| {
                            let qualified = index::qualify(module, k);
                            !scope.packages[pkg].contains_key(&qualified)
                                || snap.resolved.contains_key(&qualified)
                        })
                        .copied()
                        .collect::<Vec<_>>();
                    if keys.len() != values.len() {
                        edits.replace(
                            q.span(),
                            if values.is_empty() {
                                "()".into()
                            } else {
                                format!("qw({})", values.join(" "))
                            },
                        );
                    }
                }
            }
            let mut emitter = Emitter {
                native,
                statement: node.span().start,
                module,
                edits: &mut edits,
                idx: &snap.resolved,
                report: &snap.reports[path],
                names: &scope.packages[pkg],
                pkg,
                dictionaries: &mut dictionaries,
                callees: &mut callees,
            };
            emitter.walk(node, &[], 0, "+{}")?;
        }
        let mut body = edits.apply(&doc.text);
        body.drain(..start);
        Ok(body)
    }
}
struct Emitter<'a> {
    native: bool,
    statement: usize,
    module: usize,
    edits: &'a mut Edits,
    idx: &'a Index,
    report: &'a Report,
    names: &'a Names,
    pkg: &'a str,
    callees: &'a mut BTreeMap<String, (String, crate::types::Ty)>,
    dictionaries: &'a mut BTreeMap<(String, String), String>,
}
impl Emitter<'_> {
    fn walk(
        &mut self,
        n: Expr<'_>,
        outer: &[String],
        depth: u16,
        inherited: &str,
    ) -> Result<(), String> {
        if depth > 180 {
            return Err("executable nesting limit".into());
        }
        let start = n.span().start;
        if let Some((_, text, h)) = n.contracts().and_then(|c| c.terms.get(&start)) {
            if n.kind() == "expression_statement" {
                let code = self.term(text, h, start)?;
                self.edits.at(start, code);
                return Ok(());
            }
        }
        // Perl accepts a forward declaration without a signature. Retain
        // the static signature in the index and emit only the Perl name.
        if n.header().is_some() && n.field("body").is_none() {
            if let Some(name) = n.field("name") {
                self.edits
                    .replace(n.span(), format!("sub {};", name.text()));
                return Ok(());
            }
        }
        let mut vars = outer.to_vec();
        let mut env = inherited.to_owned();
        if let (Some(h), Some(body)) = (n.header(), n.field("body")) {
            let sig = contract::signature(h, self.names, outer)?;
            vars.extend(sig.vars.clone());
            let name = n.field("name").map_or("closure", Expr::text);
            if self.native && native::eligible(n, body, &sig) {
                self.bind_native(n, name, &sig)?;
                env = "($Kataron::Runtime::current // +{})".into();
            } else {
                env = format!("$__kataron_{start}");
                let mut before = format!(" my {env}=+{{}}; ");
                for (param, t) in index::params(n).into_iter().zip(&sig.args) {
                    if matches!(t, Unknown | Any) {
                        continue;
                    }
                    let v = param
                        .child("scalar")
                        .ok_or("expected scalar parameter")?
                        .text();
                    if let Fn(_) = t {
                        before += &format!(
                            "{v}={RT}::checked({},{env},'{name} argument {v}',{v}); ",
                            descriptor(t, self.idx)?
                        );
                        continue;
                    }
                    before += &format!(
                        "{RT}::check({},{v},{env},'{} argument {v}'); ",
                        descriptor(t, self.idx)?,
                        name
                    );
                }
                for g in &sig.requires {
                    if let crate::types::Judgment::Condition(p) = g {
                        before += &format!("die 'Kataron: {name} precondition' unless ({p}); ")
                    }
                }
                let range = body.span();
                if h.result.is_some() && !self.projection(n, body, &sig) {
                    if let Some(fast) = self.forward(n, body, &sig) {
                        before += &fast
                    }
                    before += &format!(
                        "return {RT}::invoke({},{env},'{name} return',sub {{ ",
                        descriptor(&sig.ret, self.idx)?
                    );
                    self.edits
                        .wrap(range.start + 1..range.end - 1, before, " }); ")
                } else {
                    self.edits.at(range.start + 1, before)
                }
                if n.top_level()
                    && n.field("name").is_some()
                    && h.result.is_some()
                    && sig.vars.is_empty()
                    && matches!(
                        sig.ret,
                        Int | Num
                            | Bool
                            | Str
                            | Undef
                            | Array(_)
                            | Hash(_)
                            | Record(_)
                            | TupleRef(_)
                            | Tuple(_)
                    )
                {
                    let key = index::qualify(self.pkg, name);
                    let slot = format!("$__kataron_cv_{start}");
                    self.edits.at(
                        n.span().end,
                        format!(" my {slot}; BEGIN {{ {slot}=\\&{key} }} "),
                    );
                    self.callees.insert(key, (slot, sig.ret));
                }
            }
        }
        if self.native && n.kind() == "variable_declaration" {
            if let Some(v) = n
                .field("variable")
                .filter(|v| v.kind() == "scalar" && v.contract().is_some())
            {
                let t = contract::value(v.contract().unwrap(), self.names, &vars)?;
                self.guard_native(v, &t)?;
            }
        }
        if n.kind() == "assignment_expression" && n.get("operator") == "=" {
            if let (Some(lhs), Some(rhs)) = (n.field("left"), n.field("right")) {
                let var = lhs.field("variable").unwrap_or(lhs);
                if let Some(t) = self.report.writes.get(&lhs.span().start) {
                    if !matches!(t, Unknown | Any) {
                        self.edits.wrap(
                            rhs.span(),
                            format!(
                                "{RT}::checked({},{env},'element assignment',scalar(",
                                descriptor(t, self.idx)?
                            ),
                            "))",
                        );
                    }
                } else if let Some(s) = self.report.at(var.span().start) {
                    if let Some(t) = self.report.storage.get(&s.def.span.start) {
                        if !(self.native && var.kind() == "scalar" && !matches!(t, Fn(_)))
                            && !matches!(t, Unknown | Any)
                            && matches!(var.kind(), "scalar" | "hash" | "array")
                        {
                            let desc = descriptor(t, self.idx)?;
                            let (open, close) = match var.kind() {
                                "hash" => ("%{", "+{"),
                                "array" => ("@{", "["),
                                _ => ("", ""),
                            };
                            let end = match var.kind() {
                                "hash" => "} )}",
                                "array" => "] )}",
                                _ => "))",
                            };
                            self.edits.wrap(
                                rhs.span(),
                                format!(
                                    "{open}{RT}::checked({desc},{env},'{} assignment',{}",
                                    var.text(),
                                    if close.is_empty() { "scalar(" } else { close }
                                ),
                                end,
                            );
                        }
                    }
                }
            }
        }
        if let Some(f) = n.field("function") {
            let name = f.text();
            if name == "match" {
                self.edits.replace(f.span(), format!("{RT}::dispatch"))
            }
            if name == "decide" {
                self.edits.replace(f.span(), "scalar".to_string())
            }
            if let Some(raw) = n.contracts().and_then(|c| c.validations.get(&start)) {
                let ty = contract::value(raw, self.names, &vars)?;
                if name == "resolve" {
                    let (key, _) = index::dictionary::resolve(self.names, &ty)?;
                    let value = self
                        .dictionaries
                        .get(&(self.pkg.to_owned(), key.to_owned()))
                        .ok_or("dictionary must precede use")?;
                    self.edits.replace(n.span(), value.clone());
                    return Ok(());
                }
                if name == "validate" {
                    let arg = n.field("arguments").ok_or("missing validation subject")?;
                    self.edits.replace(f.span(), format!("{RT}::validate"));
                    self.edits.at(
                        arg.span().start,
                        format!("{},\\&Ok,\\&Err,", descriptor(&ty, self.idx)?),
                    )
                }
            }
        }
        for child in n.children() {
            self.walk(child, &vars, depth + 1, &env)?
        }
        Ok(())
    }
    // Only the exact, already guarded CV may discharge a forwarding result.
    // Calling through the captured reference prevents a second symbol lookup.
    fn forward(&self, n: Expr<'_>, body: Expr<'_>, sig: &crate::types::Sig) -> Option<String> {
        let call = single_value(body)?;
        if call.kind() != "function_call_expression" {
            return None;
        }
        let name = call.get("function");
        let key = index::qualify(self.pkg, name);
        let (cv, ret) = self.callees.get(&key)?;
        if ret != &sig.ret || !sig.vars.is_empty() {
            return None;
        }
        let params = index::params(n);
        let args = call.field("arguments").map(Expr::list).unwrap_or_default();
        if !args.iter().all(|a| {
            a.kind() == "scalar"
                && params.iter().any(|p| {
                    p.get("scalar") == a.text()
                        || p.child("scalar").is_some_and(|v| v.text() == a.text())
                })
        }) {
            return None;
        }
        let args = args.iter().map(|a| a.text()).collect::<Vec<_>>().join(",");
        Some(format!(
            "return {cv}->({args}) if defined({cv}) && {cv} == \\&{key}; "
        ))
    }
    fn projection(&self, n: Expr<'_>, block: Expr<'_>, sig: &crate::types::Sig) -> bool {
        let Some(item) = single_value(block) else {
            return false;
        };
        // Immutable projection of the checked input. A mutation, capture,
        // further call, or even another statement keeps result validation.
        item.kind() == "scalar"
            && index::params(n).iter().zip(&sig.args).any(|(p, t)| {
                *t == sig.ret && p.child("scalar").is_some_and(|v| v.text() == item.text())
            })
    }
    fn term(&mut self, s: &str, h: &crate::syntax::Header, start: usize) -> Result<String, String> {
        let (lhs, rhs) = s.split_once('=').ok_or("missing static body")?;
        let rhs = rhs.trim();
        if let Some(raw) = lhs.strip_prefix("data") {
            let (name, _, _) = index::contract::head(raw.trim(), h)?;
            let id = index::qualify(self.pkg, name);
            let prefix = format!("#{id}::");
            if self.native && self.idx.keys().filter(|k| k.starts_with(&prefix)).count() == 1 {
                if let Some(f) = self.idx.get(&format!("{prefix}{name}")) {
                    if let [t @ (Int | Str)] = f.sig.args.as_slice() {
                        return Ok(format!(
                            "BEGIN {{ Kataron::Runtime::scalar_variant({},'{t}') }} ",
                            quote(&id)
                        ));
                    }
                }
            }
            let mut code = String::new();
            for (key, f) in self.idx {
                let Some(tag) = key.strip_prefix(&prefix) else {
                    continue;
                };
                if let Some(t) = f.sig.args.first() {
                    code += &format!(
                        "sub {tag} ($v) {{ {RT}::check({},$v,+{{}},'{tag} payload'); bless ['{tag}',$v],{} }} ",
                        descriptor(t, self.idx)?,
                        quote(&id)
                    );
                } else {
                    code += &format!("sub {tag} () {{ bless ['{tag}'],{} }} ", quote(&id))
                }
            }
            return Ok(code);
        }
        if let Some(raw) = lhs.strip_prefix("def") {
            let (name, _, _) = index::contract::head(raw.trim(), h)?;
            if name.is_empty() {
                return Err("computed definitions require materialization".into());
            }
            if let Some(Static(term)) = self.names.get(name).map(|d| &d.body) {
                if let crate::types::Static::Predicate(_, p) = term.as_ref() {
                    return Ok(format!("sub {name} ($v) {{local $_=$v; scalar({p})}}"));
                }
            }
            if rhs.starts_with("+{")
                && matches!(self.names.get(name).map(|d| &d.body), Some(Static(_)))
            {
                return Ok(format!("sub {name} () {{ {} }}", erase_inline(rhs)));
            }
        }
        if let Some(raw) = lhs.strip_prefix("impl") {
            let (_, params, target) = index::contract::head(raw, h)?;
            if let Ok(t) = contract::value(target.trim(), self.names, &params) {
                let key = index::dictionary_key(&t);
                let var = format!("$__kataron_dict_{start}");
                self.dictionaries
                    .insert((self.pkg.to_owned(), key), var.clone());
                return Ok(format!("my {var} = {}", erase_inline(rhs)));
            }
        }
        Ok(String::new())
    }
}
fn single_value(block: Expr<'_>) -> Option<Expr<'_>> {
    let statements = block.children();
    let [stmt] = statements.as_slice() else {
        return None;
    };
    if stmt.kind() != "expression_statement" || stmt.children().len() != 1 {
        return None;
    }
    let item = stmt.first()?;
    if item.kind() == "return_expression" {
        if item.children().len() != 1 {
            return None;
        }
        return item.first();
    }
    Some(item)
}
fn erase_inline(raw: &str) -> String {
    let d = Document::new(format!("{raw};"));
    let mut e = Edits::default();
    if let Some(c) = d.root().contracts() {
        e.erase.extend(c.erasures.clone())
    }
    e.apply(raw)
}
