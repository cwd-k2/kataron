//! Link distributed library facts. Project code cannot register new host
//! operations. Types and static projections use the ordinary checked parsers.
use super::*;
use crate::{
    syntax::literal_rules::{self, Clause, Words},
    types::{Names, reduction::Kind},
};

fn insert<T>(map: &mut BTreeMap<String, T>, key: &str, value: T) -> Result<(), String> {
    if key.is_empty() || map.insert(key.into(), value).is_some() {
        return Err(format!("empty or duplicate API key {key}"));
    }
    Ok(())
}

fn group<T: Clone>(
    map: &mut Packages<T>,
    pkg: &str,
    names: &[&str],
    value: T,
) -> Result<(), String> {
    if names.is_empty() || pkg.is_empty() {
        return Err("empty target group".into());
    }
    let members = map.entry(pkg.into()).or_default();
    for name in names {
        insert(members, name, value.clone())?;
    }
    Ok(())
}

fn position(s: &str) -> Result<usize, String> {
    s.parse().map_err(|_| format!("invalid position {s}"))
}

fn contract(words: &[&str], minimum: Option<usize>) -> Result<Contract, String> {
    let result = match words {
        ["result", ty] => Outcome::Value(signature::contract::interface_result(ty)?),
        ["unknown"] => Outcome::Value(Unknown),
        ["instance", cls] if kataron_models::providers::class_name(cls) => {
            Outcome::Instance((*cls).into())
        }
        ["receiver"] => Outcome::Invocant,
        ["raise", row] => Outcome::Raise(signature::contract::effect(row, &Names::new(), &[])?),
        ["project", op, args @ ..] => Outcome::Project(Application::link(
            op,
            args,
            minimum.unwrap_or_default(),
            Kind::Type,
        )?),
        _ => return Err(format!("invalid result {words:?}")),
    };
    Ok(Contract { result, minimum })
}

fn callback(position: usize, body: &[Words<'static>]) -> Result<Callback, String> {
    let mut inputs = vec![];
    for row in body {
        inputs.push(match row.as_slice() {
            ["value", rest @ ..] => Input::Value(contract(rest, None)?),
            ["code", rest @ ..] => Input::Code {
                returns: contract(rest, None)?,
            },
            _ => return Err(format!("invalid callback input {row:?}")),
        });
    }
    Ok(Callback { position, inputs })
}

fn postcondition(body: &[Words<'static>]) -> Result<Postcondition, String> {
    let mut input = None;
    let mut spec = Postcondition::default();
    for row in body {
        match row.as_slice() {
            ["input", i] if input.is_none() => input = Some(position(i)?),
            ["class", name] if spec.class.is_none() => spec.class = Some((*name).into()),
            ["producer", name] if spec.producer.is_none() => spec.producer = Some((*name).into()),
            _ => return Err(format!("invalid postcondition {row:?}")),
        }
    }
    spec.input = input.unwrap_or_default();
    Ok(spec)
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|&v| v.to_owned()).collect()
}

impl Catalog {
    fn add(&mut self, clause: Clause<'static>) -> Result<(), String> {
        let body = clause.body.as_slice();
        match clause.head.as_slice() {
            [
                kind @ ("function" | "method" | "guarded_field"),
                pkg,
                names @ ..,
            ] => {
                let (minimum, output) = match body {
                    [out] => (None, out),
                    [min, out] => {
                        let ["minimum", n] = min.as_slice() else {
                            return Err("expected minimum".into());
                        };
                        (Some(position(n)?), out)
                    }
                    _ => return Err("expected one result".into()),
                };
                let table = match *kind {
                    "function" => &mut self.functions,
                    "method" => &mut self.methods,
                    _ => &mut self.guarded_fields,
                };
                group(table, pkg, names, contract(output, minimum)?)
            }
            [kind @ ("callback_tables" | "listeners"), pkg, i, names @ ..] => {
                let map = if *kind == "listeners" {
                    &mut self.listeners
                } else {
                    &mut self.callback_tables
                };
                group(map, pkg, names, callback(position(i)?, body)?)
            }
            ["non_null", name] => insert(&mut self.non_null, name, postcondition(body)?),
            [kind, pkg, names @ ..] if body.len() == 1 => {
                let ["values", args @ ..] = body[0].as_slice() else {
                    return Err("missing values".into());
                };
                match (*kind, args) {
                    ("tags", _) => group(&mut self.tags, pkg, names, strings(args)),
                    ("parameters", _) => group(&mut self.parameters, pkg, names, strings(args)),
                    ("fields", [v]) => group(&mut self.fields, pkg, names, (*v).into()),
                    ("predicates", [v]) => group(&mut self.predicates, pkg, names, (*v).into()),
                    ("named", [v]) => group(&mut self.named, pkg, names, (*v).into()),
                    _ => Err(format!("invalid member rule {kind}")),
                }
            }
            _ if !body.is_empty() => Err(format!("unexpected premises {:?}", clause.head)),
            ["defaults", key, names @ ..] => insert(&mut self.defaults, key, strings(names)),
            ["required", key, indices @ ..] => insert(
                &mut self.required,
                key,
                indices
                    .iter()
                    .map(|i| position(i))
                    .collect::<Result<_, _>>()?,
            ),
            ["injects", key, v] => insert(&mut self.injects, key, (*v).into()),
            ["roles", key, v] => insert(&mut self.roles, key, (*v).into()),
            ["refines", key, v] => insert(&mut self.refines, key, (*v).into()),
            ["topic_blocks", mode, names @ ..] if !names.is_empty() => {
                let mode = match *mode {
                    "selected" => TopicBlock::Selected,
                    "predicate" => TopicBlock::Predicate,
                    _ => return Err("unknown callback role".into()),
                };
                for name in names {
                    insert(&mut self.topic_blocks, name, mode)?;
                }
                Ok(())
            }
            ["scalar_inputs", mode, names @ ..] if !names.is_empty() => {
                let mode = match *mode {
                    "first" => ScalarInput::First,
                    "unary" => ScalarInput::Unary,
                    _ => return Err("invalid scalar convention".into()),
                };
                for name in names {
                    insert(&mut self.scalar_inputs, name, mode)?;
                }
                Ok(())
            }
            _ => Err(format!("invalid catalog rule {:?}", clause.head)),
        }
    }
}

pub(super) fn catalog(sources: &[&'static str]) -> Result<Catalog, String> {
    let mut api = Catalog::default();
    for &source in sources {
        for clause in literal_rules::collect(source)? {
            api.add(clause)?;
        }
    }
    Ok(api)
}

#[test]
fn reject_invalid_interfaces_at_link_time() {
    for bad in [
        "package Demo; def a: Rule = rule(['method','Demo','bad'],['instance','Bad:']);",
        "package Demo; def a: Rule = rule(['method','Demo','bad'],['minimum','-1'],['result','Int']);",
        "package Demo; def a: Rule = rule(['method','Demo','bad'],['project','Kataron::Meta::Type::nullable','type:1']);",
        "package Demo; def a: Rule = rule(['method','Demo','bad','bad'],['result','Int']);",
        "package Demo; def a: Rule = rule(['method','Demo','bad'],['result','Missing']);",
    ] {
        assert!(catalog(&[bad]).is_err(), "{bad}");
    }
    let c=catalog(&["package Demo; def a: Rule = rule(['method','Demo','new'],['minimum','2'],['instance','Local::Object']);"]).unwrap();
    let spec = c.method("Demo", "new").unwrap();
    assert!(!spec.factory());
    assert!(!spec.accepts_count(1));
    assert!(spec.accepts_count(2));
}
