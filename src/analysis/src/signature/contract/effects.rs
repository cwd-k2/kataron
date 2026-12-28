//! Resolve effect names and rigid row variables. Compound terms use the
//! common expression parser and typed reducer.
use super::*;

pub(crate) fn effect(s: &str, names: &Names, vars: &[String]) -> Parse<Effects> {
    let mut p = parser(s, names, vars);
    let e = p.effect_union()?;
    p.end()?;
    Ok(e)
}

impl Parser<'_> {
    pub(super) fn effect_name(&self, name: &str) -> bool {
        use crate::types::reduction::Value;
        self.effect_atom(name, false).is_some()
            || matches!(self.names.get(name).and_then(|d|d.body.as_constant()),
                Some(Value::Function(f)) if f.output == Kind::Effect)
    }

    pub(super) fn effect_atom(&self, name: &str, labels: bool) -> Option<Effects> {
        if self.vars.contains(&format!("!{name}")) {
            return Some(Effects::variable(name.to_owned()));
        }
        if name == "Pure" {
            return Some(Effects::default());
        }
        if let Some(def) = self.names.get(name) {
            return match &def.body {
                EffectSet(e) if def.group_ends.is_empty() => Some(e.clone()),
                _ => None,
            };
        }
        (labels
            && !self.vars.iter().any(|v| v == name)
            && primitive(name).is_none()
            && name.starts_with(|c: char| c.is_ascii_uppercase()))
        .then(|| Effects::label(name))
    }
}
