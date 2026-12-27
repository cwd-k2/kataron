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

impl Attributes {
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
        let mut seen = BTreeSet::new();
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
            match key {
                "is" => match literal? {
                    "ro" => {
                        a.reader.get_or_insert(name);
                    }
                    "rw" => {
                        a.reader.get_or_insert(name);
                        a.writer.get_or_insert(name);
                    }
                    "bare" => {}
                    _ => return None,
                },
                "isa" if self.named_constraints => {
                    a.constraint = Some(if text == "__PACKAGE__" {
                        text
                    } else {
                        literal?
                    });
                }
                "reader" => a.reader = Some(literal?),
                "writer" => a.writer = Some(literal?),
                "init_arg" => {
                    a.input = if text == "undef" {
                        None
                    } else {
                        Some(literal?)
                    }
                }
                "required" => {
                    a.required = match text {
                        "1" => true,
                        "0" => false,
                        _ => return None,
                    }
                }
                "builder" if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Builder(site))
                }
                "default" if a.initializer.is_none() => {
                    a.initializer = Some(Initializer::Default(site))
                }
                "lazy" if matches!(text, "0" | "1") => a.lazy = text == "1",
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
        let mut seen = BTreeSet::new();
        let mut methods = BTreeMap::new();
        let mut reader = None;
        for option in options {
            let option = option?;
            if !seen.insert(option.key) {
                return None;
            }
            match option.key {
                "is" => match option.literal? {
                    "ro" | "rw" => {
                        reader.get_or_insert(name);
                    }
                    "bare" => (),
                    _ => return None,
                },
                "reader" => reader = Some(option.literal?),
                "writer" | "predicate" | "clearer" => {
                    methods.insert(option.literal?, MemberShape::Opaque);
                }
                "isa" | "default" | "builder" | "required" | "lazy" | "init_arg" | "weak_ref"
                | "handles" | "trigger" | "coerce" => (),
                _ => return None,
            }
        }
        if let Some(name) = reader {
            methods.entry(name).or_insert(MemberShape::Reader);
        }
        Some(methods)
    }
}
