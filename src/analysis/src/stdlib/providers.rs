//! Resolve declaration conventions once. The index only supplies observed
//! keys, literals and source handles to the selected class model.
use crate::syntax::literal_rules::{self, Clause, Words};
use attributes::{Access, Role, Vocabulary};
pub(crate) use kataron_models::providers::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};

pub(crate) static PROVIDERS: LazyLock<Providers> =
    LazyLock::new(|| link(kataron_models::DECLARATIONS).expect("invalid provider declarations"));

fn vocabulary(rows: &[Words<'static>]) -> Result<Vocabulary, String> {
    let mut v = Vocabulary::default();
    for row in rows {
        match row.as_slice() {
            ["literals", no, yes, disabled, package] if no != yes && v.flags.is_empty() => {
                v.flags.insert(no, false);
                v.flags.insert(yes, true);
                v.disabled_input = Some(disabled);
                v.self_type = Some(package);
            }
            ["access", key, mode] => {
                let access = match *mode {
                    "read" => Access::Read,
                    "both" => Access::Both,
                    "none" => Access::None,
                    _ => return Err(format!("invalid access {mode}")),
                };
                if v.access.insert(key, access).is_some() {
                    return Err(format!("duplicate access {key}"));
                }
            }
            [role, keys @ ..] if !keys.is_empty() => {
                let role = match *role {
                    "mode" => Role::Mode,
                    "constraint" => Role::Constraint,
                    "reader" => Role::Reader,
                    "writer" => Role::Writer,
                    "input" => Role::Input,
                    "required" => Role::Required,
                    "lazy" => Role::Lazy,
                    "builder" => Role::Builder,
                    "default" => Role::Default,
                    "opaque_method" => Role::OpaqueMethod,
                    "opaque" => Role::Opaque,
                    _ => return Err(format!("invalid option role {role}")),
                };
                for &key in keys {
                    if v.options.insert(key, role).is_some() {
                        return Err(format!("duplicate option {key}"));
                    }
                }
            }
            _ => return Err("invalid vocabulary".into()),
        }
    }
    Ok(v)
}

fn attributes(vocabulary: Arc<Vocabulary>, rows: &[Words<'static>]) -> Result<Attributes, String> {
    let mut declarations = None;
    let mut construction = None;
    let mut role_options = None;
    let mut named_constraints = false;
    let mut modifiers = BTreeMap::new();
    for row in rows {
        match row.as_slice() {
            ["declarations", attr, parent, compose, require] if declarations.is_none() => {
                declarations = Some((*attr, *parent, *compose, *require))
            }
            ["construction", initializer, builder] if construction.is_none() => {
                construction = Some((*initializer, *builder))
            }
            ["role_options", alias, excludes] if role_options.is_none() && alias != excludes => {
                role_options = Some(RoleOptions {
                    alias: (*alias).into(),
                    excludes: (*excludes).into(),
                })
            }
            ["named_constraints"] if !named_constraints => named_constraints = true,
            [mode @ ("observe" | "replace"), names @ ..] if !names.is_empty() => {
                for &name in names {
                    if modifiers.insert(name.into(), *mode == "replace").is_some() {
                        return Err(format!("duplicate modifier {name}"));
                    }
                }
            }
            _ => return Err(format!("invalid attribute clause {row:?}")),
        }
    }
    let (declaration, parent, compose, require) = declarations.ok_or("missing declarations")?;
    let (initializer, builder) = construction.ok_or("missing construction")?;
    Ok(Attributes {
        vocabulary,
        role_options,
        modifiers,
        named_constraints,
        role: false,
        declaration: declaration.into(),
        parent: parent.into(),
        compose: compose.into(),
        require: require.into(),
        initializer: initializer.into(),
        argument_builder: builder.into(),
    })
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

fn link(source: &'static str) -> Result<Providers, String> {
    let clauses = literal_rules::collect(source)?;
    let mut vocab = BTreeMap::new();
    for Clause { head, body, .. } in &clauses {
        if let ["vocabulary", id] = head.as_slice()
            && vocab.insert(*id, Arc::new(vocabulary(body)?)).is_some()
        {
            return Err(format!("duplicate vocabulary {id}"));
        }
    }
    let mut providers = Providers::default();
    for Clause { head, body, .. } in clauses {
        match head.as_slice() {
            ["vocabulary", _] => (),
            ["attributes", class, role, id] => {
                let v = vocab
                    .get(id)
                    .ok_or_else(|| format!("unknown vocabulary {id}"))?;
                let model = attributes(v.clone(), &body)?;
                for (name, role) in [(*class, false), (*role, true)] {
                    if !class_name(name)
                        || providers
                            .attributes
                            .insert(
                                name.into(),
                                Attributes {
                                    role,
                                    ..model.clone()
                                },
                            )
                            .is_some()
                    {
                        return Err(format!("invalid attribute provider {name}"));
                    }
                }
            }
            ["object", pkg, base, accessor] => {
                let mut model = Provider {
                    base: (*base).into(),
                    accessor: (*accessor).into(),
                    options: vec![],
                    payload_options: vec![],
                };
                for row in body {
                    match row.as_slice() {
                        ["options", args @ ..] if model.options.is_empty() && !args.is_empty() => {
                            model.options = strings(args)
                        }
                        ["payload", args @ ..]
                            if model.payload_options.is_empty() && !args.is_empty() =>
                        {
                            model.payload_options = strings(args)
                        }
                        _ => return Err(format!("invalid object option {row:?}")),
                    }
                }
                if providers.objects.insert((*pkg).into(), model).is_some() {
                    return Err(format!("duplicate provider {pkg}"));
                }
            }
            _ if !body.is_empty() => return Err("unexpected provider premises".into()),
            ["configured_defaults", keys @ ..] => {
                providers.configured_defaults.extend(strings(keys))
            }
            ["hash_base", keys @ ..] => providers.hash_base.extend(strings(keys)),
            ["accessors", keys @ ..] => providers.accessors.extend(strings(keys)),
            ["builder", pkg, position, methods @ ..] if !methods.is_empty() => {
                let names = match *position {
                    "first" => Names::First,
                    "after_group" => Names::AfterGroup,
                    _ => return Err("invalid builder start".into()),
                };
                providers.builders.push(Builder {
                    provider: (*pkg).into(),
                    names,
                    methods: strings(methods),
                });
            }
            _ => return Err(format!("invalid provider {head:?}")),
        }
    }
    Ok(providers)
}

#[test]
fn discovery_and_types_share_the_selected_vocabulary() {
    use attributes::{MemberShape, OptionValue};
    let data=link("package Sample;
        def a: Rule = rule(['attributes','Custom','Custom::Role','v'], ['declarations','attr','parent','include','need'], ['construction','make','args']);
        def v: Rule = rule(['vocabulary','v'], ['mode','permission'], ['access','public','both'], ['literals','no','yes','off','this'], ['lazy','delayed'], ['constraint','validator']);
    ").unwrap();
    let model = &data.attributes["Custom"];
    let option = |key| {
        Some(OptionValue {
            key,
            text: "'public'",
            literal: Some("public"),
            site: (),
        })
    };
    let interpretation = model.interpret("x", [option("permission")]).unwrap();
    assert!(matches!(
        interpretation.methods.get("x"),
        Some(MemberShape::Reader)
    ));
    let delayed = Some(OptionValue {
        key: "delayed",
        text: "yes",
        literal: None,
        site: (),
    });
    let named = model
        .interpret("x", [option("permission"), delayed])
        .unwrap();
    assert!(named.contract.unwrap().lazy);
    let partial = model
        .interpret("x", [option("permission"), option("validator")])
        .unwrap();
    assert!(matches!(
        partial.methods.get("x"),
        Some(MemberShape::Reader)
    ));
    assert!(partial.contract.is_none());
    let p = interpretation.contract.unwrap();
    assert_eq!((p.reader, p.writer), (Some("x"), Some("x")));
    assert!(model.interpret("x", [option("is")]).is_none());
    assert!(
        model
            .interpret("x", [option("permission"), option("permission")])
            .is_none()
    );
    assert!(
        link("package Sample; def a: Rule = rule(['vocabulary','v'],['mode','x'],['input','x']);")
            .is_err()
    );
}
