//! Declarative attribute conventions. The caller owns syntax and type resolution.
//! Opaque site handles let the provider refer to expressions without evaluating them.
use super::Attributes;
use std::collections::{BTreeMap, BTreeSet};

/// Shape evidence survives an unknown validator. It supplies no type,
/// initialization, or effect contract.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MemberShape {
    Reader,
    Opaque,
}

pub struct OptionValue<'a, T> {
    pub key: &'a str,
    pub text: &'a str,
    pub literal: Option<&'a str>,
    pub site: T,
}

#[derive(Clone, Copy)]
pub enum Initializer<T> {
    Default(T),
    Builder(T),
}

pub struct Projection<'a, T> {
    pub input: Option<&'a str>,
    pub reader: Option<&'a str>,
    pub writer: Option<&'a str>,
    pub constraint: Option<&'a str>,
    pub required: bool,
    pub lazy: bool,
    pub initializer: Option<Initializer<T>>,
}

#[derive(Clone, Copy, Debug)]
pub enum Role {
    Mode,
    Constraint,
    Reader,
    Writer,
    Input,
    Required,
    Lazy,
    Builder,
    Default,
    OpaqueMethod,
    Opaque,
}

#[derive(Clone, Copy)]
pub enum Access {
    None,
    Read,
    Both,
}

#[derive(Default)]
pub struct Vocabulary {
    pub options: BTreeMap<&'static str, Role>,
    pub flags: BTreeMap<&'static str, bool>,
    pub disabled_input: Option<&'static str>,
    pub self_type: Option<&'static str>,
    pub access: BTreeMap<&'static str, Access>,
}

pub struct Interpretation<'a, T> {
    pub methods: BTreeMap<&'a str, MemberShape>,
    pub contract: Option<Projection<'a, T>>,
}

impl Attributes {
    // A dynamic validator or a conflicting initializer invalidates the full
    // contract. Known names remain useful for dispatch and editor lookup.
    pub fn interpret<'a, T>(
        &self,
        name: &'a str,
        options: impl IntoIterator<Item = Option<OptionValue<'a, T>>>,
    ) -> Option<Interpretation<'a, T>> {
        let mut seen = BTreeSet::new();
        let mut methods = BTreeMap::new();
        let mut precise = true;
        let mut a = Projection {
            input: Some(name),
            reader: None,
            writer: None,
            constraint: None,
            required: false,
            lazy: false,
            initializer: None,
        };
        let vocabulary = &self.vocabulary;
        for option in options {
            let OptionValue {
                key,
                text,
                literal,
                site,
            } = option?;
            if !seen.insert(key) {
                return None;
            }
            match *vocabulary.options.get(key)? {
                Role::Mode => match vocabulary.access.get(literal?)? {
                    Access::None => (),
                    Access::Read => {
                        a.reader.get_or_insert(name);
                    }
                    Access::Both => {
                        a.reader.get_or_insert(name);
                        a.writer.get_or_insert(name);
                    }
                },
                Role::Reader => a.reader = Some(literal?),
                Role::Writer => {
                    a.writer = Some(literal?);
                    methods.insert(literal?, MemberShape::Opaque);
                }
                Role::OpaqueMethod => {
                    methods.insert(literal?, MemberShape::Opaque);
                    precise = false;
                }
                Role::Constraint if self.named_constraints => {
                    a.constraint = if Some(text) == vocabulary.self_type {
                        Some(text)
                    } else {
                        literal
                    };
                    precise &= a.constraint.is_some();
                }
                Role::Input if Some(text) == vocabulary.disabled_input => a.input = None,
                Role::Input => {
                    a.input = literal;
                    precise &= literal.is_some();
                }
                role @ (Role::Required | Role::Lazy) => {
                    if let Some(&flag) = vocabulary.flags.get(text) {
                        if matches!(role, Role::Lazy) {
                            a.lazy = flag
                        } else {
                            a.required = flag
                        }
                    } else {
                        precise = false
                    }
                }
                Role::Builder if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Builder(site))
                }
                Role::Default if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Default(site))
                }
                _ => precise = false,
            }
        }
        if let Some(name) = a.reader {
            methods.entry(name).or_insert(MemberShape::Reader);
        }
        Some(Interpretation {
            methods,
            contract: precise.then_some(a),
        })
    }
}
