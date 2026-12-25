//! Loop inputs are evaluated before the body, including statement modifiers.
//! Merge outer writes with the zero-iteration path. Iterators are localized.
use super::*;

impl Check<'_> {
    pub(super) fn iteration(&mut self, n: Expr<'_>) -> Ty {
        let before = self.env.clone();
        let facts = self.body.facts.clone();
        if let Some(init) = n.field("initialiser") {
            self.expr(init);
        }
        let list = n.field("list");
        let mut localized = None;
        if let Some(list) = list {
            let element = self.elements(Some(list));
            let var = n.field("variable");
            let key = var.map_or_else(|| Binding::Named("$_".into()), |v| self.program.binding(v));
            localized = Some(key.clone());
            if let Some(v) = var {
                self.define(v, None, element);
            } else {
                self.env.insert(
                    key.clone(),
                    Slot {
                        relation: Relation::None,
                        numeric: false,
                        origins: Default::default(),
                        def: n.span(),
                        current: element,
                    },
                );
            }
            let relation = self.iterator_relation(list);
            self.env.get_mut(&key).unwrap().relation = relation;
        }
        self.body.loop_exits.push(vec![]);
        let post_test = n.kind() == "postfix_loop_expression"
            && n.first().is_some_and(|x| x.kind() == "do_expression");
        if post_test {
            self.expr(n.first().unwrap());
        }
        if let Some(cond) = n.field("condition") {
            self.expr(cond);
            let truth = !n.text().starts_with("until");
            self.refine(cond, truth);
        }
        if let Some(block) = n.field("block") {
            self.block(block, false);
        } else if let Some(expr) = n.first().filter(|_| !post_test) {
            self.expr(expr);
        }
        if let Some(step) = n.field("iterator") {
            self.expr(step);
        }
        if let Some(key) = localized {
            self.env.remove(&key);
        }
        self.body.facts.common(&facts);
        self.merge(
            before.clone(),
            before.clone(),
            self.env.clone(),
            &Void,
            &Void,
        );
        for mut exit in self.body.loop_exits.pop().unwrap() {
            if let Some(var) = n.field("variable") {
                exit.remove(&self.program.binding(var));
            }
            self.merge(before.clone(), self.env.clone(), exit, &Void, &Void);
        }
        Unknown
    }
    pub(super) fn increment(&mut self, n: Expr<'_>) -> Ty {
        let Some(arg) = n.field("operand") else {
            return Unknown;
        };
        let old = self.expr(arg);
        if arg.kind() == "hash_element_expression" {
            self.body.counters.insert(arg.text().into());
        }
        let new = match old {
            Int | Undef | Bool => Int,
            Num => Num,
            Str if n.text().contains("++") => Str,
            _ => Unknown,
        };
        if arg.kind() == "scalar" {
            self.body.facts.invalidate(arg.text());
            let binding = self.program.binding(arg);
            self.forget(&binding);
            if let Some(bound) = self.binding_bound(&binding).cloned() {
                self.check_arg(arg, &bound, &new, "increment")
            }
            if let Some(slot) = self.env.get_mut(&binding) {
                slot.current = new.clone();
                self.body.writes.extend(&slot.origins);
            }
        }
        if n.kind() == "postinc_expression" {
            old
        } else {
            new
        }
    }
}
