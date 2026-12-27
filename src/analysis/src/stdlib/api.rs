//! Link qualified functions, methods and open-dispatch fallbacks to ordinary
//! .pt signatures. Only bundled bindings may request a checked slot write.
use super::{projection::Application, *};
use crate::{syntax::literal_rules, types::reduction::Kind};

#[derive(Default)]
pub(crate) enum ResultSource {
    #[default]
    Declared,
    Instance {
        optional: bool,
    },
    Json(usize, &'static str, Box<json::JsonTypes>),
    Method(usize),
    Compute(Application),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    #[default]
    None,
    Numeric,
    Identity,
}

pub(crate) struct Contract {
    pub guard: Guard,
    pub write: Option<(usize, &'static Function, &'static str)>,
    pub sig: Sig,
    pub min: usize,
    pub max: Option<usize>,
    pub input_label: &'static str,
    pub effect_label: Option<&'static str>,
    pub effect: Option<Effects>,
    pub result: ResultSource,
    pub comparison: bool,
    pub class: Option<usize>,
}

impl Contract {
    fn link(&mut self, words: &[&'static str]) -> Result<(), String> {
        let index = |i: &str| {
            i.parse::<usize>()
                .ok()
                .filter(|n| (1..=self.min).contains(n))
                .map(|n| n - 1)
                .ok_or_else(|| format!("unavailable argument {i}"))
        };
        let result = match words {
            ["effect", row] if self.effect.is_none() => {
                self.effect = Some(signature::contract::effect(row, &Names::new(), &[])?);
                return Ok(());
            }
            ["write", i, op, label] if self.write.is_none() => {
                self.write = Some((
                    index(i)?,
                    projection::operator(op, &[Kind::Type], Kind::Type)?,
                    label,
                ));
                return Ok(());
            }
            ["numeric_guard" | "identity_comparison"]
                if self.guard == Guard::None && self.min == 1 && self.max == Some(1) =>
            {
                self.guard = if words[0] == "numeric_guard" {
                    Guard::Numeric
                } else {
                    Guard::Identity
                };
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
            ["result", op, args @ ..] => {
                ResultSource::Compute(Application::link(op, args, self.min, Kind::Type)?)
            }
            ["instance", mode @ ("required" | "optional")] => ResultSource::Instance {
                optional: *mode == "optional",
            },
            ["json_shape", i, message, types @ ..] => {
                ResultSource::Json(index(i)?, message, Box::new(json::JsonTypes::link(types)?))
            }
            ["method_reference", i] => ResultSource::Method(index(i)?),
            _ => return Err(format!("invalid API operation {words:?}")),
        };
        if !matches!(self.result, ResultSource::Declared) {
            return Err("multiple result sources".into());
        }
        self.result = result;
        Ok(())
    }
}

type Namespace = BTreeMap<&'static str, &'static str>;
#[derive(Default)]
struct Api {
    contracts: BTreeMap<String, Contract>,
    functions: Namespace,
    prototypes: Namespace,
    methods: Namespace,
    fallback: BTreeMap<&'static str, BTreeMap<usize, &'static str>>,
}

fn link(source: &'static str, bindings: &'static str) -> Result<Api, String> {
    let mut declarations = Library::new();
    load(source, &mut declarations)?;
    let mut api = Api::default();
    for (name, b) in declarations {
        api.contracts.insert(
            name,
            Contract {
                sig: b.sig,
                guard: Guard::None,
                write: None,
                min: b.min,
                max: b.max,
                input_label: b.name,
                effect_label: None,
                effect: None,
                result: ResultSource::Declared,
                comparison: false,
                class: None,
            },
        );
    }
    for clause in literal_rules::collect(bindings)? {
        let [kind, id, names @ ..] = clause.head.as_slice() else {
            return Err("missing API target".into());
        };
        let get = |name: &str| format!("missing API declaration {name}");
        if *kind == "model" && names.is_empty() && !clause.body.is_empty() {
            let c = api.contracts.get_mut(*id).ok_or_else(|| get(id))?;
            for words in clause.body {
                c.link(&words)?
            }
            continue;
        }
        if names.is_empty() || !clause.body.is_empty() {
            return Err("expected a binding fact".into());
        }
        for &name in names {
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
    Ok(api)
}
static API: LazyLock<Api> = LazyLock::new(|| {
    link(kataron_models::API_SIGNATURES, kataron_models::API_BINDINGS).expect("invalid bundled API")
});
pub(crate) fn prototype(key: &str) -> Option<&'static Contract> {
    API.contracts.get(*API.prototypes.get(key)?)
}
pub(crate) fn lookup(key: &str, method: bool) -> Option<&'static Contract> {
    let table = if method { &API.methods } else { &API.functions };
    API.contracts.get(*table.get(key)?)
}
pub(crate) fn fallback(name: &str, arity: usize) -> Option<&'static Contract> {
    API.contracts.get(*API.fallback.get(name)?.get(&arity)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn namespaces_and_observations_are_checked_at_link_time() {
        let sig = "package Local; sub value[Pure]($x: Int): Int; sub open_call[AnyEffect](): Str;";
        let valid = "package Test; def f: Rule = rule(['function','value','A::x']); def m: Rule = rule(['method','open_call','A::x']);";
        let api = link(sig, valid).unwrap();
        assert_ne!(api.methods["A::x"], api.functions["A::x"]);
        for source in [
            "package Test; def bad: Rule = rule(['fallback','value','x']);",
            "package Test; def bad: Rule = rule(['method','missing','A::x']);",
            "package Test; def bad: Rule = rule(['model','value'],['method_reference','2']);",
            "package Test; def bad: Rule = rule(['model','value'],['result','Kataron::Operations::range','type:1']);",
        ] {
            assert!(link(sig, source).is_err(), "{source}");
        }
    }
}
