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
    pub access: BTreeMap<&'static str, Access>,
}

impl Attributes {
    // Both levels of evidence use the same keys, modes and duplicate checks.
    fn classify<'a, T>(
        &self,
        options: impl IntoIterator<Item = Option<OptionValue<'a, T>>>,
    ) -> Option<Vec<(Role, OptionValue<'a, T>)>> {
        let mut seen = BTreeSet::new();
        options
            .into_iter()
            .map(|v| {
                let v = v?;
                if !seen.insert(v.key) {
                    return None;
                }
                Some((*self.vocabulary.options.get(v.key)?, v))
            })
            .collect()
    }

    pub fn project<'a, T>(
        &self,
        name: &'a str,
        options: impl IntoIterator<Item = Option<OptionValue<'a, T>>>,
    ) -> Option<Projection<'a, T>> {
        let mut a = Projection {
            input: Some(name),
            reader: None,
            writer: None,
            constraint: None,
            required: false,
            lazy: false,
            initializer: None,
        };
        for (role, v) in self.classify(options)? {
            let OptionValue {
                site,
                text,
                literal,
                ..
            } = v;
            match role {
                Role::Mode => match self.vocabulary.access.get(literal?)? {
                    Access::Read => {
                        a.reader.get_or_insert(name);
                    }
                    Access::Both => {
                        a.reader.get_or_insert(name);
                        a.writer.get_or_insert(name);
                    }
                    Access::None => {}
                },
                Role::Constraint if self.named_constraints => {
                    a.constraint = Some(if text == "__PACKAGE__" {
                        text
                    } else {
                        literal?
                    });
                }
                Role::Reader => a.reader = Some(literal?),
                Role::Writer => a.writer = Some(literal?),
                Role::Input => {
                    a.input = if text == "undef" {
                        None
                    } else {
                        Some(literal?)
                    }
                }
                Role::Required => {
                    a.required = match text {
                        "1" => true,
                        "0" => false,
                        _ => return None,
                    }
                }
                Role::Builder if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Builder(site))
                }
                Role::Default if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Default(site))
                }
                Role::Lazy if matches!(text, "0" | "1") => a.lazy = text == "1",
                _ => return None,
            }
        }
        Some(a)
    }
}

impl Attributes {
    /// Method existence does not imply any result type, purity or guarantee
    /// that the storage was initialized. A validator may be opaque here.
    pub fn method_names<'a, T>(
        &self,
        name: &'a str,
        options: impl IntoIterator<Item = Option<OptionValue<'a, T>>>,
    ) -> Option<BTreeMap<&'a str, MemberShape>> {
        let mut methods = BTreeMap::new();
        let mut reader = None;
        for (role, option) in self.classify(options)? {
            match role {
                Role::Mode => match self.vocabulary.access.get(option.literal?)? {
                    Access::Read | Access::Both => {
                        reader.get_or_insert(name);
                    }
                    Access::None => {}
                },
                Role::Reader => reader = Some(option.literal?),
                Role::Writer | Role::OpaqueMethod => {
                    methods.insert(option.literal?, MemberShape::Opaque);
                }
                _ => {}
            }
        }
        if let Some(name) = reader {
            methods.entry(name).or_insert(MemberShape::Reader);
        }
        Some(methods)
    }
}
