//! Select positions in order. A fixed slice has known arity even when
//! the container has no known length.
use super::*;

fn selectors<'a>(n: Expr<'a>, source: Option<Expr<'a>>) -> impl Iterator<Item = Expr<'a>> {
    n.children()
        .into_iter()
        .filter(move |x| source.is_none_or(|s| s.id() != x.id()))
        .flat_map(Expr::list)
}
impl Check<'_> {
    pub(super) fn assign_slice(&mut self, l: Expr<'_>, r: Expr<'_>) -> Ty {
        let result = self.sequence(r.list());
        let array = l.field("array").or_else(|| l.field("arrayref"));
        let Some(base) = array
            .or_else(|| l.field("hash"))
            .or_else(|| l.field("hashref"))
        else {
            self.slice(l);
            return result;
        };
        let id = if base.kind() != "slice_container_variable" {
            self.program.binding(base)
        } else if let Some(var) = base.first().and_then(Expr::first) {
            if var.kind() == "block" {
                self.block(var, false);
                return result;
            }
            self.program.binding(var)
        } else {
            let sigil = if array.is_some() { "@" } else { "%" };
            Binding::Named(format!("{sigil}{}", base.text().trim_start_matches('@')))
        };
        let mut keys = vec![];
        let mut dynamic = false;
        for part in selectors(l, Some(base)) {
            if part.kind() == "quoted_word_list" {
                keys.extend(part.get("content").split_whitespace().map(|k| (part, k)));
                continue;
            }
            let key = if array.is_some() {
                aggregate::decimal_offset(part.text()).map(|_| part.text())
            } else {
                crate::extension::literal(part)
            };
            if let Some(key) = key {
                keys.push((part, key));
            } else {
                if self.list_value(part) == Never {
                    return Never;
                }
                dynamic = true;
            }
        }
        if dynamic {
            // Unknown selector counts can exhaust the replacement list. Invalidate
            // exact positions on every alias without analysing the target as a read.
            let value = match &result {
                Tuple(ts) => ts.iter().cloned().fold(Undef, Ty::join),
                Array(t) => t.as_ref().clone().nullable(),
                _ => Unknown,
            };
            self.write_binding(id, Some("$"), &value, true);
            self.out
                .emit(l.span(), "Unchecked", "dynamic slice assignment");
            return result;
        }
        for (i, (site, key)) in keys.into_iter().enumerate() {
            let offset = if array.is_some() {
                match (
                    aggregate::decimal_offset(key),
                    self.env.get(&id).map(|s| &s.current),
                ) {
                    (Some(n), Some(Tuple(ts) | TupleRef(ts))) if n < 0 => ts
                        .len()
                        .checked_sub(n.unsigned_abs())
                        .map(|i| i.to_string()),
                    _ => None,
                }
            } else {
                None
            };
            let key = offset.as_deref().unwrap_or(key);
            let item = match &result {
                Tuple(xs) => xs.get(i).cloned().unwrap_or(Undef),
                Array(t) => t.clone().nullable(),
                _ => Unknown,
            };
            match self.binding_bound(&id).cloned() {
                Some(ty @ (Tuple(_) | TupleRef(_))) if array.is_some() => self.check_arg(
                    r,
                    &aggregate::array_slot(ty, key, true),
                    &item,
                    "slice assignment",
                ),
                Some(Array(t)) if array.is_some() => {
                    self.check_arg(r, &t, &item, "slice assignment")
                }
                Some(Hash(t)) => self.check_arg(r, &t, &item, "slice assignment"),
                Some(Record(fs) | Open(fs, _)) => match fs.get(key) {
                    Some((t, _)) => self.check_arg(r, t, &item, "slice assignment"),
                    None => {
                        self.out
                            .emit(site.span(), "UnknownField", format!("unknown field {key}"))
                    }
                },
                _ => {}
            }
            self.write_binding(id.clone(), Some(key), &item, true);
        }
        result
    }

    pub(super) fn slice(&mut self, n: Expr<'_>) -> Ty {
        let array = n.field("array").or_else(|| n.field("arrayref"));
        let source = array
            .or_else(|| n.field("hashref"))
            .or_else(|| n.field("hash"));
        let t = match source {
            Some(v) if v.kind() == "slice_container_variable" => {
                match v.first().and_then(Expr::first) {
                    Some(block) if block.kind() == "block" => self.block(block, false),
                    Some(var) => self.expr(var),
                    None => {
                        let sigil = if array.is_some() { "@" } else { "%" };
                        let binding =
                            Binding::Named(format!("{sigil}{}", v.text().trim_start_matches('@')));
                        self.env
                            .get(&binding)
                            .map_or(Unknown, |s| s.current.clone())
                    }
                }
            }
            Some(v) => self.expr(v),
            None => Unknown,
        };
        let mut slots = vec![];
        let mut dynamic = source.is_none();
        for arg in selectors(n, source) {
            if arg.kind() == "quoted_word_list" {
                for name in arg.get("content").split_whitespace() {
                    slots.push(self.slice_slot(arg, &t, array.is_some(), name));
                }
                continue;
            }
            if lists::spread_node(arg) || arg.kind().ends_with("call_expression") {
                self.list_value(arg);
                dynamic = true;
                continue;
            }
            let actual = self.scalar(arg);
            if actual == Never {
                return Never;
            }
            if array.is_some() {
                if !self.numeric_text(arg) {
                    self.expect(arg, &Num, &actual, "index");
                }
                slots.push(self.slice_slot(arg, &t, true, arg.text()));
            } else if let Some(key) = crate::extension::literal(arg) {
                slots.push(self.slice_slot(arg, &t, false, key));
            } else if let Hash(elem) = &t {
                slots.push(elem.as_ref().clone().nullable());
            } else {
                dynamic = true;
            }
        }
        if dynamic {
            self.out.emit(n.span(), "Unchecked", "dynamic slice");
            return Unknown;
        }
        if slots.iter().any(Ty::uncertain) && n.child("quoted_word_list").is_none() {
            self.out
                .emit(n.span(), "Unchecked", "slice has unknown element types");
        }
        Tuple(slots)
    }
    fn slice_slot(&mut self, at: Expr<'_>, t: &Ty, array: bool, key: &str) -> Ty {
        match t {
            Array(_) | Tuple(_) | TupleRef(_) if array => {
                aggregate::array_slot(t.clone(), key, false)
            }
            Record(fs) | Open(fs, _) if !array => match fs.get(key) {
                Some((t, true)) => t.clone().nullable(),
                Some((t, false)) => t.clone(),
                None => {
                    self.out
                        .emit(at.span(), "UnknownField", format!("unknown field {key}"));
                    Unknown
                }
            },
            Hash(v) if !array => v.clone().nullable(),
            _ => Unknown,
        }
    }
}
