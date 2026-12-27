use super::*;

pub(super) use crate::syntax::decimal_offset;

// Prefix, braced and postfix aggregate dereferences share the same operand shape.
pub(super) fn aggregate_base(n: Expr<'_>) -> Expr<'_> {
    if matches!(
        n.kind(),
        "array_deref_expression" | "hash_deref_expression" | "arraylen_deref_expression"
    ) {
        return n.first().unwrap_or(n);
    }
    let Some(base) = n.child("varname").and_then(Expr::first) else {
        return n;
    };
    match base.kind() {
        "scalar" => base,
        "block" => match base.children().as_slice() {
            [stmt] if stmt.kind() == "expression_statement" && stmt.children().len() == 1 => {
                stmt.first().unwrap_or(base)
            }
            _ => base,
        },
        _ => n,
    }
}

pub(super) fn array_slot(container: Ty, index: &str, write: bool) -> Ty {
    match container {
        Tuple(xs) | TupleRef(xs) => {
            if let Some(i) = decimal_offset(index) {
                let offset = if i < 0 {
                    xs.len().checked_sub(i.unsigned_abs())
                } else {
                    Some(i as usize)
                };
                offset.and_then(|i| xs.get(i).cloned()).unwrap_or(Undef)
            } else {
                xs.into_iter().fold(Undef, Ty::join)
            }
        }
        Array(t) if write => *t,
        Array(t) => t.nullable(),
        _ => unreachable!("array slot requires an array or tuple"),
    }
}

impl Check<'_> {
    // The grammar distinguishes $x{...} from $x->{...}, including
    // nested subscripts and method calls inside a key.
    pub(super) fn element_binding(&self, n: Expr<'_>, base: Expr<'_>) -> Binding {
        if base.kind() == "container_variable"
            && let Some(name) = base.text().strip_prefix('$')
        {
            let sigil = if n.kind() == "array_element_expression" {
                "@"
            } else {
                "%"
            };
            return Binding::Named(format!("{sigil}{name}"));
        }
        self.program.binding(base)
    }
    // Materialize a nested write once, after checking the path. Rebuild
    // concrete record fields from the leaf and update all root aliases.
    pub(super) fn store_element(&mut self, n: Expr<'_>, value: &Ty) {
        self.body.flow.facts.fields.clear();
        let mut path = vec![n];
        let mut node = n;
        while let Some(base) = node.first() {
            if !matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            ) {
                let binding = self.element_binding(node, base);
                if self.env.get(&binding).is_some_and(|s| {
                    s.origins
                        .iter()
                        .any(|id| self.body.params.input_position(id).is_some())
                }) {
                    self.observe(n, "argument element write", &Effects::label("State"));
                }
                let key = node
                    .field("key")
                    .or_else(|| node.field("index"))
                    .map(|v| v.text());
                if path.len() == 1 {
                    self.write_binding(binding, key, value, true);
                    return;
                }
                if self.binding_bound(&binding).is_some() {
                    return;
                }
                let Some(slot) = self.env.get(&binding) else {
                    return;
                };
                let Some(index) = node.field("key") else {
                    return;
                };
                let keys = if let Some(key) = crate::extension::literal(index) {
                    Some(vec![key.to_owned()])
                } else {
                    match self
                        .env
                        .get(&self.program.binding(index))
                        .and_then(|v| v.shape.as_deref())
                    {
                        Some(relations::Shape::Words(keys)) => Some(keys.clone()),
                        _ => None,
                    }
                };
                let ids = slot.origins.clone();
                let identity = slot.identity;
                self.body.flow.writes.extend(&ids);
                for (other, slot) in &mut self.env {
                    if *other != binding && slot.origins.is_disjoint(&ids) {
                        continue;
                    }
                    // Rebuild each root from its own fields. A selected
                    // reference can have a wider type than either source.
                    let weak = *other != binding && !slot.shares_target(identity);
                    let mut updated = slot.current.clone();
                    match &mut updated {
                        Hash(_) => {
                            if !update_path(&mut updated, &path, value, weak) {
                                continue;
                            }
                        }
                        Record(fields) => {
                            let Some(keys) = &keys else { continue };
                            if !keys.iter().all(|key| {
                                let (child, optional) =
                                    fields.entry(key.clone()).or_insert((Undef, weak));
                                *optional &= weak;
                                update_path(child, &path[..path.len() - 1], value, weak)
                            }) {
                                continue;
                            }
                        }
                        _ => continue,
                    }
                    slot.current = updated;
                    self.body.flow.record_store(slot.def.start, &slot.current);
                    if !matches!(slot.shape.as_deref(), Some(relations::Shape::Instance(_))) {
                        slot.shape = None;
                    }
                }
                return;
            }
            path.push(base);
            node = base;
        }
    }
    pub(super) fn aggregate_root(&self, n: Expr<'_>) -> Binding {
        let Some(base) = n.first() else {
            return self.program.binding(n);
        };
        let mut root = self.element_binding(n, base);
        let mut node = base;
        while matches!(
            node.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            let Some(owner) = node.first() else {
                break;
            };
            root = self.element_binding(node, owner);
            node = owner;
        }
        root
    }

    pub(super) fn contracted_container(&self, n: Expr<'_>) -> bool {
        let key = match n.kind() {
            "hash_element_expression" | "array_element_expression" => self.aggregate_root(n),
            _ => self.program.binding(n),
        };
        self.binding_bound(&key).is_some()
    }

    pub(super) fn element(&mut self, n: Expr<'_>, write: bool) -> Ty {
        self.subscript(n, write, false)
    }

    // A probe changes the treatment of missing keys, not the origin of
    // the value. Guard and interface evidence also applies to probes.
    pub(super) fn subscript(&mut self, n: Expr<'_>, write: bool, probe: bool) -> Ty {
        let t = self.slot_type(n, write, probe);
        if !write && t == Unknown && n.kind() == "hash_element_expression" {
            if let Some(key) = self.field_identity(n)
                && let Some(ty) = self.body.flow.facts.fields.get(&key)
            {
                return ty.clone();
            }
            if let Some(index::Instance::Fixed(class)) = self.field_class(n) {
                return Object(class);
            }
        }
        t
    }
    pub(super) fn hash_read_value(&self, container: &Ty) -> Option<Ty> {
        let name = container.class_name()?;
        self.idx.read_class(name);
        self.layouts.hash_layout(name)?.read_value(match container {
            Generic(_, args) => args,
            _ => &[],
        })
    }

    pub(super) fn check_slot_write(&mut self, site: Expr<'_>) {
        if self.body.values.readonly_slots.contains(&site.id()) {
            self.out.emit(
                site.span(),
                "TypeMismatch",
                "cannot modify a readonly hash index",
            );
        }
    }

    pub(super) fn receiver_layout(&self, container: &Ty) -> Option<Ty> {
        if container.class_name() != Some(self.pkg.as_str()) {
            return None;
        }
        self.layouts
            .hash_layout(&self.pkg)?
            .specialize(match container {
                Generic(_, args) => args,
                _ => &[],
            })
    }

    fn slot_type(&mut self, n: Expr<'_>, write: bool, probe: bool) -> Ty {
        let Some(base) = n.first() else {
            return Unknown;
        };
        let binding = self.element_binding(n, base);
        let direct = binding != self.program.binding(base);
        let bound = self
            .binding_bound(&binding)
            .filter(|t| {
                matches!(
                    t,
                    Record(_) | Open(..) | Array(_) | Hash(_) | TupleRef(_) | Tuple(_)
                )
            })
            .cloned();
        let root = self.aggregate_root(n);
        let flexible = self.binding_bound(&root).is_none() && self.env.contains_key(&root);
        let mut container = if let Some(ambient) = self.ambient_hash(&binding, write) {
            ambient
        } else if direct {
            self.incoming(&binding)
        } else if write
            && matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            )
        {
            // The intermediate subscript is itself an lvalue in Perl.
            let parent = if flexible {
                self.probe_element(base)
            } else {
                self.element(base, true)
            };
            if flexible && matches!(parent, Undef | Unknown) {
                if n.kind() == "array_element_expression" {
                    Unknown.array()
                } else {
                    Record(Default::default())
                }
            } else {
                parent
            }
        } else if flexible && base.kind() == "hash_element_expression" {
            self.probe_element(base)
        } else {
            self.scalar(base)
        };
        if let Some(key) = n.field("key")
            && let Some(value) = self.hash_read_value(&container)
        {
            // A view grants no storage rights or presence proof. Evaluate
            // the key here exactly once, including calls with side effects.
            let index = self.scalar(key);
            if index == Never {
                return Never;
            }
            self.check_arg(key, &Str, &index, "hash index");
            self.body.values.readonly_slots.insert(n.id());
            if write {
                self.check_slot_write(n);
                return Unknown;
            }
            return value.nullable();
        }
        if let Some(fields) = self.receiver_layout(&container) {
            container = fields;
        }
        if (flexible || base.kind() == "array_element_expression" && !self.env.contains_key(&root))
            && !direct
            && container != Undef
            && container.defined() != container
        {
            let defined = container.defined();
            if matches!(defined, Record(_) | Array(_) | Hash(_) | TupleRef(_))
                || matches!(&defined, Union(ts) if ts.iter().all(|t| matches!(t, Array(_) | TupleRef(_) | Record(_) | Hash(_))))
            {
                container = defined;
            }
        }
        if flexible && container == Undef && !direct {
            // Only unbounded lvalues can acquire their first reference.
            container = if n.kind() == "array_element_expression" {
                Never.array()
            } else if (write || probe)
                && n.field("key").and_then(crate::extension::literal).is_some()
            {
                Record(Default::default())
            } else {
                // A computed first store starts an empty hash. The
                // write joins its value into the element type below.
                Hash(Box::new(if write { Never } else { Unknown }))
            };
            if let Some(slot) = self.env.get_mut(&binding) {
                slot.current = container.clone();
            }
        }
        if let Union(arms) = &container
            && arms.iter().all(|t| matches!(t, Record(_) | Hash(_)))
        {
            let mut fields = crate::types::Fields::new();
            let mut all = Never;
            for t in arms {
                match t {
                    Record(fs) => {
                        for (key, (v, _)) in fs {
                            all = all.join(v.clone());
                            let entry = fields.entry(key.clone()).or_insert((Never, true));
                            entry.0 = entry.0.clone().join(v.clone());
                        }
                    }
                    Hash(v) => all = all.join(*v.clone()),
                    _ => unreachable!(),
                }
            }
            container = if arms.iter().any(|t| matches!(t, Hash(_))) {
                Hash(Box::new(all))
            } else {
                Record(fields)
            };
        }
        let extend = write && self.binding_bound(&root).is_none() && matches!(container, Record(_));
        let container = if write {
            bound.unwrap_or(container)
        } else {
            container
        };
        if let Some(i) = n.field("index") {
            let t = self.expr(i);
            if !self.numeric_text(i) {
                self.expect(i, &Num, &t, "index")
            }
        }
        if !write
            && let Some(row) = self.env.get(&binding).and_then(Slot::argument_row)
            && let Ok(i) = n.get("index").parse::<usize>()
        {
            return row.at(i);
        }
        if binding == Binding::Named("@_".into())
            && self.body.params.open
            && let Tuple(xs) = &container
            && n.get("index")
                .parse::<usize>()
                .ok()
                .is_none_or(|idx| idx >= xs.len())
        {
            return Unknown;
        }
        if write
            && flexible
            && (matches!(&container, Array(_) | Tuple(_) | TupleRef(_) | Hash(_))
                || matches!(&container, Union(arms) if arms.iter().all(|t| matches!(t, Array(_) | TupleRef(_) | Tuple(_)))))
        {
            return Unknown;
        }
        if let (Some(index), Array(elem)) = (n.field("index"), &container) {
            let proven = match self.env.get(&binding).map(|s| s.relation) {
                Some(Relation::MinLength(_, Some(offset))) => {
                    decimal_offset(index.text()) == Some(offset)
                }
                Some(Relation::PresentAt(id)) => self
                    .env
                    .get(&self.program.binding(index))
                    .is_some_and(|s| s.def.start == id),
                _ => false,
            };
            if proven {
                return elem.defined();
            }
        }
        if n.field("index").is_some_and(|index| {
            self.in_range(&binding, index)
                || decimal_offset(index.text())
                    .is_some_and(|i| self.env.get(&binding).is_some_and(|s| s.contains_offset(i)))
        }) && let Array(t) = container
        {
            return *t;
        }
        match container {
            Never => Never,
            Union(arms)
                if n.kind() == "array_element_expression"
                    && arms
                        .iter()
                        .all(|arm| matches!(arm, Tuple(_) | TupleRef(_) | Array(_))) =>
            {
                let items = arms
                    .into_iter()
                    .map(|arm| array_slot(arm, n.get("index"), write));
                if write {
                    // A write has to satisfy every possible array shape.
                    Intersection(items.collect())
                } else {
                    items.fold(Never, Ty::join)
                }
            }
            t @ (Tuple(_) | TupleRef(_) | Array(_)) => array_slot(t, n.get("index"), write),
            Hash(t) => {
                if !write {
                    if !self.env.contains_key(&binding)
                        && let Some(keys) = self.body.flow.facts.ambient.get(&binding)
                        && n.field("key")
                            .and_then(crate::extension::literal)
                            .is_some_and(|k| keys.contains(k))
                    {
                        return t.defined();
                    }
                    if let Some(Relation::Lookup(id, defined)) =
                        self.env.get(&binding).map(|s| s.relation)
                        && n.field("key")
                            .is_some_and(|k| k.kind() == "scalar" && self.id_of(k) == Some(id))
                    {
                        return if defined { t.defined() } else { *t };
                    }
                    if let Some(relations::Shape::Fields(fields)) =
                        self.env.get(&binding).and_then(|s| s.shape.as_deref())
                        && let Some(ty) = n
                            .field("key")
                            .and_then(crate::extension::literal)
                            .and_then(|key| fields.get(key))
                    {
                        return ty.clone();
                    }
                }
                if write
                    || n.field("key")
                        .is_some_and(|k| self.key_of(k, &binding, base))
                {
                    *t
                } else {
                    t.nullable()
                }
            }
            Open(fs, _) | Record(fs) => {
                let Some(key) = n.field("key") else {
                    return Unknown;
                };
                let literal = matches!(
                    key.kind(),
                    "autoquoted_bareword" | "bareword" | "string_literal"
                ) || key.kind() == "interpolated_string_literal"
                    && !key.text().contains(['$', '@', '\\']);
                if !literal {
                    self.expr(key);
                    if flexible && write {
                        return Unknown;
                    }
                    if probe && flexible {
                        return fs.values().map(|(t, _)| t.clone()).fold(Undef, Ty::join);
                    }
                    self.out.emit(key.span(), "Unchecked", "dynamic record key");
                    return Unknown;
                }
                let site = key;
                let key = key.text().trim_matches(['\'', '"']);
                if write && let Some(ty) = self.record_write_type(&binding, site, key) {
                    return ty;
                }
                match fs.get(key) {
                    Some((Undef, _) | (Never, true)) if write && flexible => Unknown,
                    Some((Int, _)) if write && flexible => Num,
                    Some((t, opt)) => {
                        if *opt && !write {
                            t.clone().nullable()
                        } else {
                            t.clone()
                        }
                    }
                    None if probe && flexible => Undef,
                    None if extend => Unknown,
                    None => {
                        self.out.unknown_field(n.span(), site, key, &fs);
                        Unknown
                    }
                }
            }
            Unknown | Object(_) => Unknown,
            Union(arms)
                if arms.iter().any(|a| matches!(a, Object(_)))
                    && arms.iter().all(|a| {
                        matches!(a, Object(_) | Unknown | Undef)
                            || if n.field("index").is_some() {
                                matches!(a, Array(_) | TupleRef(_))
                            } else {
                                matches!(a, Record(_) | Open(..) | Hash(_))
                            }
                    }) =>
            {
                Unknown
            }
            t => {
                self.out
                    .emit(n.span(), "TypeMismatch", format!("cannot index {t}"));
                Unknown
            }
        }
    }
}

fn update_path(current: &mut Ty, path: &[Expr<'_>], value: &Ty, weak: bool) -> bool {
    let Some((node, path)) = path.split_last() else {
        *current = if weak {
            current.clone().join(value.clone())
        } else {
            value.clone()
        };
        return true;
    };
    if node.field("key").is_some() {
        // A computed store may create a new key. Preserve earlier entries
        // and add the shape this path can introduce, without claiming every
        // other entry now has that field.
        if *current == Undef
            && node
                .field("key")
                .and_then(crate::extension::literal)
                .is_none()
        {
            *current = Hash(Box::new(Never));
        }
        if let Hash(item) = current {
            let mut child = Undef;
            if !update_path(&mut child, path, value, false) {
                return false;
            }
            **item = item.as_ref().clone().join(child);
            return true;
        }
    }
    if let Some(name) = node.field("key").and_then(crate::extension::literal) {
        if *current == Undef {
            *current = Record(Default::default());
        }
        if let Record(fs) = current {
            let field = fs.entry(name.into()).or_insert((Undef, weak));
            field.1 &= weak;
            return update_path(&mut field.0, path, value, weak);
        }
    }
    if node.field("index").is_some() && path.is_empty() {
        if *current == Undef {
            *current = value.clone().array();
            return true;
        }
        if let Array(elem) = current {
            **elem = elem.as_ref().clone().join(value.clone());
            return true;
        }
    }
    false
}
