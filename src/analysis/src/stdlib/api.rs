//! Link qualified functions, methods and open-dispatch fallbacks to ordinary
//! .pt signatures. Only bundled bindings may request a checked slot write.
use super::{projection::Application, *};
use crate::{syntax::literal_rules, types::reduction::Kind};

#[derive(Default)]
pub(crate) enum Source<'a> {
    #[default]
    Declared,
    Instance,
    Json(usize, &'a str, Box<json::JsonTypes>),
    Method(usize, &'static Function),
}

pub(crate) struct Refinement<'a> {
    pub project: &'static Function,
    pub before: Vec<&'a str>,
}

pub(crate) struct Contract<'a> {
    pub refine: Option<Refinement<'a>>,
    pub paired: Vec<&'a str>,
    pub write: Option<(usize, Application, &'a str)>,
    pub source: Source<'a>,
    pub result: Option<Application>,
    pub sig: Sig,
    pub min: usize,
    pub max: Option<usize>,
    pub input_label: &'a str,
    pub effect_label: Option<&'a str>,
    pub effect: Option<Effects>,
    pub comparison: bool,
    pub class: Option<usize>,
}

impl<'a> Contract<'a> {
    fn link(&mut self, words: &[&'a str]) -> Result<(), String> {
        let index = |i: &str| {
            i.parse::<usize>()
                .ok()
                .filter(|n| (1..=self.min).contains(n))
                .map(|n| n - 1)
                .ok_or_else(|| format!("unavailable argument {i}"))
        };
        let unary = self.min == 1 && self.max == Some(1);
        let source = match words {
            ["effect", row] if self.effect.is_none() => {
                self.effect = Some(signature::contract::effect(row, &Names::new(), &[])?);
                return Ok(());
            }
            ["write", i, label, op, args @ ..] if self.write.is_none() => {
                self.write = Some((
                    index(i)?,
                    Application::link(op, args, self.min, Kind::Type)?,
                    label,
                ));
                return Ok(());
            }
            ["on_true", "numeric", op, before @ ..]
                if unary
                    && self.sig.ret == Ty::Bool
                    && self.refine.is_none()
                    && self.sig.effects.as_ref().is_some_and(Effects::is_empty) =>
            {
                self.refine = Some(Refinement {
                    project: projection::operator(op, &[Kind::Type], Kind::Type)?,
                    before: before.to_vec(),
                });
                return Ok(());
            }
            ["paired", ops @ ..] if unary && self.paired.is_empty() && !ops.is_empty() => {
                self.paired = ops.to_vec();
                return Ok(());
            }
            ["unknown_result"] if self.sig.ret == Ty::Any => {
                self.sig.ret = Ty::Unknown;
                return Ok(());
            }
            ["numeric_comparison"] if !self.comparison => {
                self.comparison = true;
                return Ok(());
            }
            ["receiver_class", i] if self.class.is_none() && self.sig.ret == Ty::Bool => {
                self.class = Some(index(i)?);
                return Ok(());
            }
            ["result", op, args @ ..] if self.result.is_none() => {
                self.result = Some(Application::link(op, args, self.min, Kind::Type)?);
                return Ok(());
            }
            ["instance"] => Source::Instance,
            ["method", i, op] => Source::Method(
                index(i)?,
                projection::operator(op, &[Kind::Type, Kind::Bool, Kind::Bool], Kind::Type)?,
            ),
            ["json_shape", i, message, types @ ..] => {
                Source::Json(index(i)?, message, Box::new(json::JsonTypes::link(types)?))
            }
            _ => return Err(format!("invalid API operation {words:?}")),
        };
        if !matches!(self.source, Source::Declared) {
            return Err("multiple result sources".into());
        }
        self.source = source;
        Ok(())
    }
}

type Namespace<'a> = BTreeMap<&'a str, &'a str>;
#[derive(Default)]
struct Api<'a> {
    contracts: BTreeMap<String, Contract<'a>>,
    functions: Namespace<'a>,
    prototypes: Namespace<'a>,
    methods: Namespace<'a>,
    fallback: BTreeMap<&'a str, BTreeMap<usize, &'a str>>,
}

fn link<'a>(source: &'static str, bindings: &'a str, at: &mut &'a str) -> Result<Api<'a>, String> {
    let mut declarations = Library::new();
    load(source, &mut declarations)?;
    let mut api = Api::default();
    for (name, b) in declarations {
        api.contracts.insert(
            name,
            Contract {
                sig: b.sig,
                refine: None,
                paired: vec![],
                write: None,
                min: b.min,
                max: b.max,
                input_label: b.name,
                effect_label: None,
                effect: None,
                source: Source::Declared,
                result: None,
                comparison: false,
                class: None,
            },
        );
    }
    let mut models = std::collections::BTreeSet::new();
    for clause in literal_rules::collect(bindings)? {
        *at = clause.name;
        let [kind, id, names @ ..] = clause.head.as_slice() else {
            return Err("missing API target".into());
        };
        let get = |name: &str| format!("missing API declaration {name}");
        if *kind == "model" && names.is_empty() && !clause.body.is_empty() {
            models.insert(*id);
            let c = api.contracts.get_mut(*id).ok_or_else(|| get(id))?;
            for words in clause.body {
                *at = words.first().copied().unwrap_or(clause.name);
                c.link(&words)?
            }
            continue;
        }
        if names.is_empty() || !clause.body.is_empty() {
            return Err("expected a binding fact".into());
        }
        for &name in names {
            *at = name;
            match *kind {
                "input_label" | "effect_label" => {
                    let c = api.contracts.get_mut(name).ok_or_else(|| get(name))?;
                    if *kind == "input_label" {
                        c.input_label = id
                    } else {
                        c.effect_label = Some(id)
                    }
                }
                "function" | "method" | "prototype"
                    if source::module_name(name) && name.contains("::") =>
                {
                    if !api.contracts.contains_key(*id) {
                        return Err(get(id));
                    }
                    let table = match *kind {
                        "method" => &mut api.methods,
                        "prototype" => &mut api.prototypes,
                        _ => &mut api.functions,
                    };
                    if table.insert(name, id).is_some() {
                        return Err(format!("duplicate {kind} {name}"));
                    }
                }
                "fallback" if source::identifier(name) => {
                    let c = api.contracts.get(*id).ok_or_else(|| get(id))?;
                    if c.max != Some(c.min)
                        || c.sig.effects.is_some()
                        || api
                            .fallback
                            .entry(name)
                            .or_default()
                            .insert(c.min, id)
                            .is_some()
                    {
                        return Err(format!("ambiguous or closed fallback {name}"));
                    }
                }
                _ => return Err(format!("invalid API binding {kind} {name}")),
            }
        }
    }
    // Binding order must not affect the capabilities of a model.
    for id in models {
        *at = id;
        let contract = &api.contracts[id];
        if (contract.refine.is_some() || !contract.paired.is_empty())
            && (!api.prototypes.values().any(|key| *key == id)
                || contract.effect.is_some()
                || contract.write.is_some())
        {
            return Err(format!("invalid unary prototype {id}"));
        }
    }
    for (key, id) in api.functions.iter().chain(&api.prototypes) {
        if matches!(
            api.contracts[*id].source,
            Source::Method(..) | Source::Instance
        ) {
            *at = key;
            return Err(format!("receiver unavailable for {key}"));
        }
    }
    Ok(api)
}

pub(super) fn validate<'a>(source: &'a str, at: &mut &'a str) -> Result<(), String> {
    link(kataron_models::API_SIGNATURES, source, at).map(drop)
}

static API: LazyLock<Result<Api<'static>, String>> = LazyLock::new(|| {
    link(
        kataron_models::API_SIGNATURES,
        kataron_models::API_BINDINGS,
        &mut "",
    )
});
pub(super) fn error() -> Option<&'static str> {
    API.as_ref().err().map(String::as_str)
}
pub(crate) fn prototype(key: &str) -> Option<&'static Contract<'static>> {
    let api = API.as_ref().ok()?;
    api.contracts.get(*api.prototypes.get(key)?)
}
pub(crate) fn lookup(key: &str, method: bool) -> Option<&'static Contract<'static>> {
    let api = API.as_ref().ok()?;
    let table = if method { &api.methods } else { &api.functions };
    api.contracts.get(*table.get(key)?)
}
pub(crate) fn fallback(name: &str, arity: usize) -> Option<&'static Contract<'static>> {
    let api = API.as_ref().ok()?;
    api.contracts.get(*api.fallback.get(name)?.get(&arity)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn namespaces_and_observations_are_checked_at_link_time() {
        let sig = "package Local; sub value[Pure]($x: Int): Int; sub open_call[AnyEffect](): Str;";
        let valid = "package Test; def f: Rule = rule(['function','value','A::x']); def m: Rule = rule(['method','open_call','A::x']);";
        let api = link(sig, valid, &mut "").unwrap();
        assert_ne!(api.methods["A::x"], api.functions["A::x"]);
        for source in [
            "package Test; def bad: Rule = rule(['fallback','value','x']);",
            "package Test; def bad: Rule = rule(['method','missing','A::x']);",
            "package Test; def bad: Rule = rule(['model','value'],['method','2','Kataron::Provider::Projection::method_result']);",
            "package Test; def bad: Rule = rule(['model','value'],['result','Kataron::Meta::Seq::range','type:1']);",
        ] {
            assert!(link(sig, source, &mut "").is_err(), "{source}");
        }
    }
}
