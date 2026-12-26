//! Context and mutation rules for Perl operations. User declarations and
//! configured signatures take precedence over the built-in fallback.
use super::*;

pub(in crate::check) use crate::types::contexts;

impl Check<'_> {
    // keys, values and each consume a container, not a flattened key/value
    // list. In particular, evaluate the operand of %{...} in scalar context.
    fn iteration_types(&mut self, item: Expr<'_>) -> (Ty, Ty) {
        if matches!(item.kind(), "hash" | "hash_deref_expression") {
            let base = aggregate_base(item);
            let ty = if base.id() == item.id() {
                self.read(item)
            } else {
                self.scalar(base)
            };
            return (Str, self.hash_values(item, ty));
        }
        match self.list_value(item) {
            ty @ (Hash(_) | Record(_)) => (Str, self.hash_values(item, ty)),
            Tuple(xs) => (Int, xs.into_iter().fold(Never, Ty::join)),
            Array(t) => (Int, *t),
            _ if matches!(item.kind(), "array" | "array_deref_expression") => (Int, Unknown),
            _ => (Unknown, Unknown),
        }
    }

    fn hash_values(&mut self, item: Expr<'_>, ty: Ty) -> Ty {
        match ty {
            Hash(t) => *t,
            Record(fields) => fields.into_values().map(|(v, _)| v).fold(Never, Ty::join),
            Union(arms) => arms
                .into_iter()
                .map(|t| self.hash_values(item, t))
                .fold(Never, Ty::join),
            Unknown | Object(_) | Open(..) => Unknown,
            Never => Never,
            other => {
                self.out.emit(
                    item.span(),
                    "Unchecked",
                    format!("cannot establish hash reference from {other}"),
                );
                Unknown
            }
        }
    }

    // Only genuine scalar lvalues can be tracked across destructive operations.
    fn remove_item(&mut self, n: Expr<'_>, array: Option<Expr<'_>>, front: bool) -> Ty {
        let key = array.map_or_else(
            || Binding::Named(if n.inside_subroutine() { "@_" } else { "@ARGV" }.into()),
            |arg| self.program.binding(aggregate_base(arg)),
        );
        if front && key == Binding::Named("@_".into()) {
            self.body
                .params
                .change_arguments(Arguments::Shifted(n.span().start, n.span().end));
        }
        let ty = if let Some(arg) = array {
            let (ty, flexible) = self.array_target(arg);
            // Destructive array dereference vivifies a writable undef
            // lexical. A fixed storage contract still bounds that write.
            let base = aggregate_base(arg);
            if ty == Undef && flexible && base.kind() == "scalar" && base.id() != arg.id() {
                self.mutate_slot(
                    base,
                    key,
                    Mutation::Replace(TupleRef(Vec::new())),
                    "array autovivification",
                );
                return Undef;
            }
            if let TupleRef(items) = &ty
                && flexible
                && !self.env.contains_key(&key)
            {
                return items.iter().cloned().fold(Undef, Ty::join);
            }
            ty
        } else {
            self.incoming(&key)
        };
        let available = self.env.get(&key).map_or(0, Slot::minimum_length);
        let numeric = self.env.get(&key).is_some_and(|s| s.numeric);
        // Removing through an alias invalidates all previous size proofs.
        if let Some(slot) = self.env.get(&key) {
            let ids = slot.origins.clone();
            self.body.flow.writes.extend(&ids);
            for other in self
                .env
                .values_mut()
                .filter(|s| !s.origins.is_disjoint(&ids))
            {
                other.relation = Relation::None;
            }
        }
        self.forget(&key);
        if let Some(s) = self.env.get_mut(&key) {
            s.numeric = numeric;
        }
        match ty {
            Tuple(mut items) => {
                if self.binding_bound(&key).is_some() {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                    return Unknown;
                }
                if items.is_empty() {
                    return if self.body.params.open && array.is_none_or(crate::ir::is_arguments) {
                        Unknown
                    } else {
                        Undef
                    };
                }
                let item = items.remove(if front { 0 } else { items.len() - 1 });
                if let Some(slot) = self.env.get_mut(&key) {
                    // The inferred @_ tuple describes only the consumed
                    // prefix. The remainder may still feed a loop or map.
                    slot.current = if self.body.params.open
                        && items.is_empty()
                        && matches!(&key, Binding::Named(name) if name == "@_")
                    {
                        Unknown.array()
                    } else {
                        Tuple(items)
                    }
                }
                item
            }
            TupleRef(mut items)
                if self.binding_bound(&key).is_none() && self.env.contains_key(&key) =>
            {
                if items.is_empty() {
                    return Undef;
                }
                let item = items.remove(if front { 0 } else { items.len() - 1 });
                let ids = self.env[&key].origins.clone();
                for slot in self
                    .env
                    .values_mut()
                    .filter(|s| !s.origins.is_disjoint(&ids))
                {
                    slot.current = TupleRef(items.clone());
                }
                item
            }
            TupleRef(_) => {
                self.out
                    .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple");
                Unknown
            }
            Union(alternatives)
                if alternatives
                    .iter()
                    .all(|t| matches!(t, Tuple(_) | Array(_))) =>
            {
                let mut result = Never;
                let mut remaining = Never;
                for t in alternatives {
                    if let Array(item) = t {
                        result = result.join(item.clone().nullable());
                        remaining = remaining.join(Array(item));
                        continue;
                    }
                    let Tuple(mut items) = t else { unreachable!() };
                    result = result.join(if items.is_empty() {
                        Undef
                    } else {
                        items.remove(if front { 0 } else { items.len() - 1 })
                    });
                    remaining = remaining.join(Tuple(items));
                }
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.current = remaining;
                }
                result
            }
            Array(t) if available > 0 => {
                if let Some(slot) = self.env.get_mut(&key) {
                    slot.require_length(available - 1);
                }
                *t
            }
            Array(t) => t.nullable(),
            Unknown if array.is_none_or(crate::ir::is_arguments) => Unknown,
            Unknown => {
                self.out
                    .emit(n.span(), "Unchecked", "cannot establish array for removal");
                Unknown
            }
            t => {
                self.out.emit(
                    n.span(),
                    "TypeMismatch",
                    format!("cannot remove an item from {t}"),
                );
                Unknown
            }
        }
    }
    pub(in crate::check) fn builtin(
        &mut self,
        n: Expr<'_>,
        name: &str,
        args: &[Expr<'_>],
    ) -> Option<Ty> {
        if let Some(ty) = self.io_call(n, name, args) {
            return Some(ty);
        }
        let first = args.first().copied();
        match name {
            "scalar" if args.len() == 1 => Some(self.scalar(args[0])),
            "pack" | "unpack" if !args.is_empty() => Some(self.binary_template(n, name, args)),
            "splice"
                if !args.is_empty()
                    && matches!(args[0].kind(), "array" | "array_deref_expression") =>
            {
                Some(self.splice(n, args))
            }
            "chomp" | "chop"
                if args.iter().all(|v| {
                    matches!(
                        v.kind(),
                        "scalar"
                            | "assignment_expression"
                            | "array"
                            | "hash_element_expression"
                            | "array_element_expression"
                    )
                }) =>
            {
                if args.is_empty() {
                    self.edit_string(n, Binding::Named("$_".into()));
                }
                for arg in args {
                    let before = self.scalar(*arg);
                    let target = arg.field("left").unwrap_or(*arg);
                    let target = target.field("variable").unwrap_or(target);
                    let key = self.program.binding(target);
                    if target.kind() == "array" {
                        self.forget(&key);
                        if let Some(slot) = self.env.get_mut(&key) {
                            self.body.flow.writes.extend(&slot.origins);
                            if let Array(item) = &mut slot.current {
                                **item = item.as_ref().clone().join(Str);
                            }
                        }
                    } else if target.kind() == "scalar" {
                        self.edit_string(target, key);
                    } else if matches!(
                        target.kind(),
                        "hash_element_expression" | "array_element_expression"
                    ) {
                        self.store_element(target, &before.join(Str));
                    } else {
                        self.out.emit(
                            target.span(),
                            "Unchecked",
                            "cannot track string mutation destination",
                        );
                    }
                }
                Some(if name == "chomp" { Int } else { Str })
            }
            "shift" | "pop" if args.len() <= 1 => Some(self.remove_item(n, first, name == "shift")),
            "__PACKAGE__" if args.is_empty() => Some(Str),
            "bless"
                if (1..=2).contains(&args.len())
                    && !args.iter().any(|x| lists::spread_node(*x)) =>
            {
                let target = if args[0].kind() == "autoquoted_bareword"
                    && args[0].text().starts_with(r"\%")
                {
                    self.env
                        .get(&Binding::Named(args[0].text()[1..].into()))
                        .map_or(Hash(Box::new(Unknown)), |s| s.current.clone())
                } else {
                    self.scalar(args[0])
                };
                if let Some(class) = args.get(1) {
                    self.scalar(*class);
                }
                if matches!(target, Str | Num | Int | Bool | Undef) {
                    self.out
                        .emit(args[0].span(), "TypeMismatch", "bless needs a reference");
                }
                self.bless(n, args);
                if let Some(identity) = self.instance(n) {
                    let pkg = match &identity {
                        index::Instance::Fixed(name) => name.as_str(),
                        index::Instance::Invocant => &self.pkg,
                    };
                    self.idx.read_class(pkg);
                    if let Some(layout) = self.layouts.hash_layout(pkg) {
                        let (instance, fields) = layout.construct(&target);
                        if let Some(fields) = fields {
                            self.check_arg(args[0], &fields, &target, "blessed fields");
                        }
                        return Some(instance);
                    }
                }
                Some(target)
            }
            "scalar" if args.len() == 1 => Some(self.scalar(args[0])),
            "caller" => {
                for arg in args {
                    self.scalar(*arg);
                }
                let mut fields = vec![Str, Str, Int];
                if !args.is_empty() {
                    fields.extend([
                        Str,
                        Bool,
                        Bool,
                        Str,
                        Bool,
                        Int,
                        Str,
                        Hash(Box::new(Unknown)),
                    ]);
                }
                Some(contexts(
                    Str.nullable(),
                    if args.is_empty()
                        && (self.body.params.open
                            || self.env.contains_key(&Binding::Named("@_".into())))
                    {
                        Tuple(fields)
                    } else {
                        Tuple(fields.into_iter().map(Ty::nullable).collect())
                    },
                ))
            }
            "keys" | "values" | "each" if args.len() == 1 => {
                let (key, value) = self.iteration_types(args[0]);
                Some(match name {
                    "keys" => contexts(Int, key.array()),
                    "values" => {
                        if matches!(value, Record(_))
                            && self.contracted_container(aggregate_base(args[0]))
                        {
                            self.body.values.record_results.insert(n.id());
                        }
                        contexts(Int, value.array())
                    }
                    _ => {
                        let defined = value.definitely_defined();
                        self.body
                            .tests
                            .each_value_defined
                            .insert(n.span().start, defined);
                        contexts(
                            key.clone().nullable(),
                            Tuple(vec![key.nullable(), value.nullable()]),
                        )
                    }
                })
            }
            // The text operand is scalar even when split returns a list.
            // Project before distinguishing an array reference from lines.
            "split" => {
                for (i, &arg) in args.iter().enumerate() {
                    let value = self.scalar(arg);
                    if i == 1 {
                        self.text_operand(arg, &value, index::TextUse::Split);
                    }
                }
                Some(contexts(Int, Str.array()))
            }
            "localtime" | "gmtime" | "stat" | "lstat" | "substr" | "lcfirst" | "ucfirst"
            | "quotemeta" | "chr" | "hex" | "oct" | "abs" | "rindex" | "sprintf" | "join"
            | "reverse" => {
                let mut types = vec![];
                for arg in args {
                    types.push(self.list_value(*arg));
                }
                Some(match name {
                    "reverse" => contexts(
                        Str,
                        match types.as_slice() {
                            [Tuple(xs)] => Tuple(xs.iter().cloned().rev().collect()),
                            [Array(t)] if lists::spread_node(args[0]) => Array(t.clone()),
                            _ => types.into_iter().fold(Never, Ty::join).array(),
                        },
                    ),
                    "stat" | "lstat" => {
                        self.observe(n, name, &Effects::label("IO"));
                        let cached = args.first().is_some_and(|a| a.text() == "_")
                            && self.body.flow.facts.stat_cache;
                        self.body.flow.facts.stat_cache = cached;
                        contexts(
                            Bool,
                            Tuple(vec![if cached { Int } else { Int.nullable() }; 13]),
                        )
                    }
                    "localtime" | "gmtime" => {
                        if args.is_empty() {
                            self.observe(n, name, &Effects::label("IO"));
                        }
                        contexts(Str, Tuple(vec![Int; 9]))
                    }
                    "substr" => {
                        if args.len() == 4 {
                            self.escaped(args[0], true);
                        }
                        // Offset zero is in bounds even for the empty string.
                        // Perl clips the requested length to the available text.
                        if args.get(1).is_some_and(|v| v.text() == "0") {
                            Str
                        } else {
                            Str.nullable()
                        }
                    }
                    "hex" | "oct" | "rindex" => Int,
                    "abs" => Num,
                    _ => Str,
                })
            }
            _ => None,
        }
    }
}
