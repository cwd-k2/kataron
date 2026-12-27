//! Constants are package symbols. A later package statement changes
//! unqualified lookup without discarding already declared values.
use super::*;

fn constant_name(pkg: &str, name: &str) -> String {
    if name.starts_with("::") {
        format!("main{name}")
    } else {
        qualify(pkg, name)
    }
}

impl Check<'_> {
    pub(super) fn constant(&self, name: &str) -> Option<&Ty> {
        if self.constants.is_empty() {
            return None;
        }
        self.constants.get(&constant_name(&self.pkg, name))
    }

    pub(in crate::check) fn constants(&mut self, n: Expr<'_>) {
        let Some(arg) = n.children().into_iter().nth(1) else {
            return;
        };
        let arg = arg.without_hashref_plus();
        if arg.kind() == "anonymous_hash_expression" {
            for pair in arg
                .first()
                .map_or_else(Vec::new, Expr::list)
                .as_chunks::<2>()
                .0
            {
                self.declare_constant(pair[0], &pair[1..]);
            }
        } else if let Some((key, values)) = arg.list().split_first() {
            // The comma-separated tail belongs to one constant. Only the
            // hash form above introduces several independent names.
            self.declare_constant(*key, values);
        }
    }

    fn declare_constant(&mut self, key: Expr<'_>, values: &[Expr<'_>]) {
        let Some(name) = crate::extension::literal(key) else {
            return;
        };
        let id = constant_name(&self.pkg, name);
        self.constants.remove(&id);
        if !values.iter().all(|v| self.closed_constant(*v)) {
            // The import installs a known symbol even when computing its
            // value requires arbitrary BEGIN code. Keep that boundary visible.
            self.constants.insert(id, Unknown);
            self.out.emit(
                key.span(),
                "Unchecked",
                "constant initializer requires evaluation",
            );
            return;
        }
        let Tuple(mut items) = self.sequence(values.to_vec()) else {
            return;
        };
        let value = match items.len() {
            0 => builtins::contexts(Undef, Tuple(items)),
            1 => items.remove(0),
            _ => builtins::contexts(Int, Tuple(items)),
        };
        self.constants.insert(id, value);
    }

    // Only pass expressions over previously known scalar constants to
    // ordinary expression inference. Do not evaluate arbitrary BEGIN code.
    fn closed_constant(&self, expr: Expr<'_>) -> bool {
        let mut stack = vec![expr];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "number"
                | "boolean"
                | "string_literal"
                | "interpolated_string_literal"
                | "undef_expression" => (),
                "bareword" if self.constant(node.text()).is_some() => (),
                "quoted_word_list" => (),
                "scalar"
                    if self
                        .ambient(&self.program.binding(node))
                        .is_some_and(|s| s.constant) => {}
                "hash_element_expression"
                    if self.ambient_map(node).is_some_and(|s| s.constant)
                        && node
                            .field("key")
                            .and_then(crate::extension::literal)
                            .is_some() => {}
                "logical_not_expression" | "unary_expression"
                    if matches!(node.get("operator"), "+" | "-" | "!" | "not") =>
                {
                    stack.extend(node.children())
                }
                "conditional_expression" => stack.extend(node.children()),
                "list_expression" | "parenthesized_expression" => stack.extend(node.children()),
                "binary_expression"
                | "equality_expression"
                | "relational_expression"
                | "lowprec_logical_expression"
                    if matches!(
                        node.get("operator"),
                        "+" | "-"
                            | "*"
                            | "."
                            | "<<"
                            | ">>"
                            | "|"
                            | "&"
                            | "^"
                            | "||"
                            | "//"
                            | "&&"
                            | "eq"
                            | "ne"
                            | "=="
                            | "!="
                            | "<"
                            | "<="
                            | ">"
                            | ">="
                    ) =>
                {
                    stack.extend(node.children())
                }
                _ => return false,
            }
        }
        true
    }
}
