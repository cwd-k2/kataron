//! Opt-in lowering of inline annotations. Source spans are the only edit
//! coordinates. Never execute a phase block during collection or analysis.
use super::schema::{descriptor, quote};
use kataron::{
    Document, Report, Workspace, source,
    syntax::Expr,
    types::{Names, Ty::*},
    workspace::Annotations,
    workspace::Checked,
};
use std::collections::BTreeMap;
mod native;
const BOUNDARY: &str = concat!(
    include_str!("../../../perl/lib/Kataron/Contract.pm"),
    include_str!("../../../perl/lib/Kataron/Boundary/Value.pm"),
    include_str!("../../../perl/lib/Kataron/Boundary/Matcher.pm"),
    include_str!("../../../perl/lib/Kataron/Boundary.pm"),
);

#[derive(Default)]
pub(super) struct Edits {
    insert: BTreeMap<usize, Insertions>,
    pub(super) erase: Vec<kataron::Span>,
}
// Nested expressions can add compile-time setup after an enclosing
// declaration was visited. Code at a shared byte offset must run between
// the preceding expression's closers and the next expression's openers.
#[derive(Default)]
struct Insertions {
    close: Vec<String>,
    prelude: Vec<String>,
    body: Vec<String>,
}

impl Edits {
    fn before_statement(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().prelude.push(s)
    }

    pub(super) fn at(&mut self, i: usize, s: String) {
        self.insert.entry(i).or_default().body.push(s)
    }
    fn wrap(&mut self, r: kataron::Span, before: String, after: &str) {
        self.at(r.start, before);
        self.insert
            .entry(r.end)
            .or_default()
            .close
            .push(after.to_owned());
    }
    pub(super) fn replace(&mut self, r: kataron::Span, text: String) {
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
            result.extend(edits.close.into_iter().rev());
            result.extend(edits.prelude);
            result.extend(edits.body);
            last = pos
        }
        result.push_str(&s[last..]);
        result
    }
}
pub fn emit_checked_perl(ws: &Workspace, path: &str, strict: bool) -> Result<String, String> {
    compile(ws, path, strict, false, false)
}
pub fn emit_native_perl(
    ws: &Workspace,
    path: &str,
    strict: bool,
    runtime_only: bool,
) -> Result<String, String> {
    compile(ws, path, strict, true, runtime_only)
}

fn compile(
    ws: &Workspace,
    path: &str,
    strict: bool,
    native: bool,
    runtime_only: bool,
) -> Result<String, String> {
    if source::is_interface(path) {
        return Err("a .pt interface cannot be emitted or run".into());
    }
    if !ws.docs.contains_key(path) {
        return Err("missing input".into());
    }
    ws.analyze_with(|checked| {
        let output = Output {
            checked,
            elide: true,
        };
        output.validate_emission(strict, runtime_only)?;
        output.bundle(path, native, runtime_only)
    })
    .1
}

pub(super) struct Output<'a> {
    pub(super) elide: bool,
    pub(super) checked: &'a Checked<'a>,
}
impl Output<'_> {
    fn bundle(&self, path: &str, native: bool, runtime_only: bool) -> Result<String, String> {
        let mut modules = BTreeMap::new();
        for (file, doc) in self.checked.docs {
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
            for node in self.checked.docs[file].root().children() {
                if node.kind() != "use_statement" {
                    continue;
                }
                let key = node.get("module");
                if let Some(&p) = modules.get(key)
                    && !visited.contains(p)
                    && !pending.contains(&p)
                {
                    pending.push(p);
                    sources.push(format!(
                        "{}=>{}",
                        quote(&format!("{}.pm", key.replace("::", "/"))),
                        quote(&self.perl_unit(p, native)?)
                    ));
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
        let body = self.perl_unit(path, native)?;
        if native {
            let mut prelude = format!("use v5.40; {}", super::schema::runtime_import(true));
            if !runtime_only {
                prelude += &self.proof_prelude(super::collect(self.checked))?;
            }
            return Ok(format!("{prelude}{loader}\n{body}"));
        }
        Ok(format!(
            "use v5.40;\n{{\n{BOUNDARY}\n}}\n{loader}\n#line 1\n{body}"
        ))
    }
    fn perl_unit(&self, path: &str, native: bool) -> Result<String, String> {
        let module = self.checked.docs.keys().position(|s| s == path).unwrap();
        let body = self.perl_body(path, native, module, 0)?;
        if native {
            if path.contains(['\n', '\r', '"']) {
                return Err("invalid native source path".into());
            }
            return Ok(format!(
                "use v5.40; {}#line 1 \"{path}\"\n{body}",
                super::schema::runtime_import(true)
            ));
        }
        Ok(format!("use v5.40;\n#line 1\n{body}"))
    }
    pub(crate) fn validate_emission(&self, strict: bool, runtime_only: bool) -> Result<(), String> {
        for (file, r) in self.checked.reports {
            if let Some(d) = r.issues().iter().find(|d| {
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
                    self.checked.docs[file].position(d.span.start).0 + 1,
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
                .checked
                .docs
                .keys()
                .map(|k| format!("{}=>1", quote(k)))
                .collect::<Vec<_>>()
                .join(",");
            prelude += &format!(
                "use Kataron::Runtime::Proof (); CHECK {{ Kataron::Runtime::Proof::install({},+{{{files}}}) }}\n",
                quote(&records)
            );
        }
        Ok(prelude)
    }

    pub(crate) fn perl_body(
        &self,
        path: &str,
        native: bool,
        module: usize,
        start: usize,
    ) -> Result<String, String> {
        let doc = self.checked.docs.get(path).ok_or("missing input")?;
        if !doc.text.is_char_boundary(start) {
            return Err("invalid source offset".into());
        }
        let root = doc.root();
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
            let package_names = self
                .checked
                .names(path, pkg)
                .ok_or_else(|| format!("missing scope for {pkg} in {path}"))?;
            if node.kind() == "use_statement" {
                let module = node.get("module");
                if let Some(source::ImportArguments {
                    names,
                    replaceable: Some(span),
                }) = source::import_arguments(node)
                {
                    let values = names
                        .iter()
                        .filter_map(|(name, _)| {
                            let qualified = source::qualify(module, name);
                            (!package_names.contains_key(&qualified)
                                || self.checked.has_function(&qualified))
                            .then(|| quote(name))
                        })
                        .collect::<Vec<_>>();
                    if names.len() != values.len() {
                        edits.replace(span, format!("({})", values.join(", ")));
                    }
                }
            }
            let mut emitter = Emitter {
                elide: self.elide,
                native,
                statement: node.span().start,
                module,
                edits: &mut edits,
                checked: self.checked,
                report: &self.checked.reports[path],
                annotations: self.checked.annotations(path),
                names: package_names,
                pkg,
                dictionaries: &mut dictionaries,
                callees: &mut callees,
            };
            emitter.walk(node, 0, "+{}")?;
        }
        let mut body = edits.apply(&doc.text);
        body.drain(..start);
        Ok(body)
    }
}
struct Emitter<'a> {
    elide: bool,
    native: bool,
    statement: usize,
    module: usize,
    edits: &'a mut Edits,
    checked: &'a Checked<'a>,
    report: &'a Report,
    annotations: &'a Annotations,
    names: &'a Names,
    pkg: &'a str,
    callees: &'a mut BTreeMap<String, (String, kataron::types::Ty)>,
    dictionaries: &'a mut BTreeMap<(String, String), String>,
}
impl Emitter<'_> {
    fn boundary(&self) -> &'static str {
        if self.native {
            "Kataron::Runtime::Boundary"
        } else {
            "Kataron::Boundary"
        }
    }

    fn walk(&mut self, n: Expr<'_>, depth: u16, inherited: &str) -> Result<(), String> {
        let rt = self.boundary();
        if depth > 180 {
            return Err("executable nesting limit".into());
        }
        let start = n.span().start;
        if let Some((span, text, _)) = n.contracts().and_then(|c| c.terms.get(&start))
            && n.kind() == "expression_statement"
        {
            let code = self.term(text, span.start)?;
            self.edits.at(start, code);
            return Ok(());
        }
        // Perl accepts a forward declaration without a signature. Retain
        // the static signature in the index and emit only the Perl name.
        if n.header().is_some()
            && n.field("body").is_none()
            && let Some(name) = n.field("name")
        {
            self.edits
                .replace(n.span(), format!("sub {};", name.text()));
            return Ok(());
        }

        let mut env = inherited.to_owned();
        if let (Some(h), Some(body)) = (n.header(), n.field("body")) {
            let sig = self.annotations.signature(start)?;
            let name = n.field("name").map_or("closure", Expr::text);
            if self.native && native::eligible(n, body, &sig) {
                self.bind_native(n, name, &sig)?;
                env = "($Kataron::Runtime::current // +{})".into();
            } else {
                env = format!("$__kataron_{start}");
                let mut before = format!(" my {env}=+{{}}; ");
                for (param, t) in source::params(n).into_iter().zip(&sig.args) {
                    if matches!(t, Unknown | Any) {
                        continue;
                    }
                    let v = param
                        .child("scalar")
                        .ok_or("expected scalar parameter")?
                        .text();
                    if let Fn(_) = t {
                        before += &format!(
                            "{v}={rt}->checked({},{env},'{name} argument {v}',{v}); ",
                            descriptor(t, self.checked)?
                        );
                        continue;
                    }
                    before += &format!(
                        "{rt}->check({},{v},{env},'{} argument {v}'); ",
                        descriptor(t, self.checked)?,
                        name
                    );
                }
                for g in &sig.requires {
                    if let kataron::types::Judgment::Condition(p) = g {
                        before += &format!("die 'Kataron: {name} precondition' unless ({p}); ")
                    }
                }
                let range = body.span();
                if h.result.is_some() && !(self.elide && self.projection(n, body, &sig)) {
                    if self.elide
                        && let Some(fast) = self.forward(n, body, &sig)
                    {
                        before += &fast
                    }
                    before += &format!(
                        "return {rt}->invoke({},{env},'{name} return',sub {{ ",
                        descriptor(&sig.ret, self.checked)?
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
                    let key = source::qualify(self.pkg, name);
                    let slot = format!("$__kataron_cv_{start}");
                    self.edits.at(
                        n.span().end,
                        format!(" my {slot}; BEGIN {{ {slot}=\\&{key} }} "),
                    );
                    self.callees.insert(key, (slot, sig.ret));
                }
            }
        }
        if self.native
            && n.kind() == "variable_declaration"
            && let Some(v) = n
                .field("variable")
                .filter(|v| v.kind() == "scalar" && v.contract().is_some())
        {
            let t = self.annotations.variable(v.span().start)?;
            self.guard_native(n, v, &t, &env)?;
        }
        if n.kind() == "assignment_expression"
            && n.get("operator") == "="
            && let (Some(lhs), Some(rhs)) = (n.field("left"), n.field("right"))
        {
            let var = lhs.field("variable").unwrap_or(lhs);
            if let Some(t) = self.report.write_type(lhs.span().start) {
                if !matches!(t, Unknown | Any) {
                    self.edits.wrap(
                        rhs.span(),
                        format!(
                            "{rt}->checked({},{env},'element assignment',scalar(",
                            descriptor(t, self.checked)?
                        ),
                        "))",
                    );
                }
            } else if let Some(s) = self.report.at(var.span().start)
                && let Some(t) = self.report.storage_types().get(&s.def.span.start)
                && !(self.native && var.kind() == "scalar" && !matches!(t, Fn(_)))
                && !matches!(t, Unknown | Any)
                && matches!(var.kind(), "scalar" | "hash" | "array")
            {
                let desc = descriptor(t, self.checked)?;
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
                        "{open}{rt}->checked({desc},{env},'{} assignment',{}",
                        var.text(),
                        if close.is_empty() { "scalar(" } else { close }
                    ),
                    end,
                );
            }
        }
        if let Some(f) = n.field("function") {
            let name = f.text();
            if name == "match" {
                self.edits.replace(f.span(), format!("{rt}->dispatch"))
            }
            if name == "decide" {
                self.edits.replace(f.span(), "scalar".to_string())
            }
            if n.contracts()
                .is_some_and(|c| c.validations.contains_key(&start))
            {
                if name == "resolve" {
                    let (key, _) = self.annotations.dictionary(start)?;
                    let value = self
                        .dictionaries
                        .get(&(self.pkg.to_owned(), key.to_owned()))
                        .ok_or("dictionary must precede use")?;
                    self.edits.replace(n.span(), value.clone());
                    return Ok(());
                }
                if name == "validate" {
                    let ty = self.annotations.validation(start)?;
                    let arg = n.field("arguments").ok_or("missing validation subject")?;
                    self.edits.replace(f.span(), format!("{rt}->validate"));
                    self.edits.at(
                        arg.span().start,
                        format!("{},\\&Ok,\\&Err,", descriptor(&ty, self.checked)?),
                    )
                }
            }
        }
        for child in n.children() {
            self.walk(child, depth + 1, &env)?
        }
        Ok(())
    }
    // Only the exact, already guarded CV may discharge a forwarding result.
    // Calling through the captured reference prevents a second symbol lookup.
    fn forward(&self, n: Expr<'_>, body: Expr<'_>, sig: &kataron::types::Sig) -> Option<String> {
        let call = single_value(body)?;
        if call.kind() != "function_call_expression" {
            return None;
        }
        let name = call.get("function");
        let key = source::qualify(self.pkg, name);
        let (cv, ret) = self.callees.get(&key)?;
        if ret != &sig.ret || !sig.vars.is_empty() {
            return None;
        }
        let params = source::params(n);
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
    fn projection(&self, n: Expr<'_>, block: Expr<'_>, sig: &kataron::types::Sig) -> bool {
        let Some(item) = single_value(block) else {
            return false;
        };
        // Immutable projection of the checked input. A mutation, capture,
        // further call, or even another statement keeps result validation.
        item.kind() == "scalar"
            && source::params(n).iter().zip(&sig.args).any(|(p, t)| {
                *t == sig.ret && p.child("scalar").is_some_and(|v| v.text() == item.text())
            })
    }
    fn term(&mut self, s: &str, start: usize) -> Result<String, String> {
        let rt = self.boundary();
        let (lhs, rhs) = s.split_once('=').ok_or("missing static body")?;
        let rhs = rhs.trim();
        if lhs.starts_with("data") {
            let name = self.report.static_head(start).ok_or("missing data head")?;
            let id = source::qualify(self.pkg, name);
            let mut variants = self.checked.variants(&id);
            let mut code = String::new();
            if let Some((tag, sig)) = variants.next()
                && tag == name
                && variants.next().is_none()
                && let [t] = sig.args.as_slice()
            {
                if self.native && matches!(t, Int | Str) {
                    return Ok(format!(
                        "BEGIN {{ Kataron::Runtime::scalar_variant({},'{t}') }} ",
                        quote(&id)
                    ));
                }
                code += &format!(
                    "sub {id}::unwrap ($v) {{ {rt}->check({},$v,+{{}},'{tag} unwrap'); $v->[1] }} ",
                    descriptor(&sig.ret, self.checked)?
                );
            }
            for (tag, sig) in self.checked.variants(&id) {
                if let Some(t) = sig.args.first() {
                    code += &format!(
                        "sub {tag} ($v) {{ {rt}->check({},$v,+{{}},'{tag} payload'); bless ['{tag}',$v],{} }} ",
                        descriptor(t, self.checked)?,
                        quote(&id)
                    );
                } else {
                    code += &format!("sub {tag} () {{ bless ['{tag}'],{} }} ", quote(&id))
                }
            }
            return Ok(code);
        }
        if lhs.starts_with("def") {
            let name = self.report.static_head(start).unwrap_or_default();
            if name.is_empty() {
                return Err("computed definitions require materialization".into());
            }
            if let Some(Static(term)) = self.names.get(name).map(|d| &d.body)
                && let kataron::types::Static::Predicate(_, p) = term.as_ref()
            {
                return Ok(format!("sub {name} ($v) {{local $_=$v; scalar({p})}}"));
            }
            if rhs.starts_with("+{")
                && matches!(self.names.get(name).map(|d| &d.body), Some(Static(_)))
            {
                return Ok(format!("sub {name} () {{ {} }}", erase_inline(rhs)));
            }
        }
        if lhs.starts_with("impl")
            && let Some(key) = self.report.static_head(start)
        {
            let var = format!("$__kataron_dict_{start}");
            self.dictionaries
                .insert((self.pkg.to_owned(), key.into()), var.clone());
            return Ok(format!("my {var} = {}", erase_inline(rhs)));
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
