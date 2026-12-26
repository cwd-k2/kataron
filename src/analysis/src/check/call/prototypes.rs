//! The Perl grammar cannot see imported prototypes. A trailing bare unary
//! call can own a whole comma tail in the parse tree, even across hash pairs.
use super::*;
use kataron_models::catalog::ScalarInput;

impl Check<'_> {
    pub(super) fn scalar_input(&self, key: &str) -> Option<ScalarInput> {
        let mode = self.catalog.scalar_input(key)?;
        if let Some(f) = self.idx.get(key)
            && !crate::source::is_interface(&f.def.file)
        {
            return None;
        }
        Some(mode)
    }

    // Each step follows a proper descendant. Keep the original call node
    // for source navigation, and evaluate the extracted operands only in
    // their enclosing list. Ordinary lists need no extra allocation.
    pub(in crate::check) fn expand_unary_tail<'s>(
        &mut self,
        nodes: &[Expr<'s>],
    ) -> Option<Vec<Expr<'s>>> {
        let mut last = *nodes.last()?;
        let mut output = None;
        loop {
            // A comma also escapes the right operand of a tighter infix
            // operator. Parentheses and explicit calls stop this walk.
            while matches!(
                last.kind(),
                "binary_expression" | "equality_expression" | "relational_expression"
            ) {
                let Some(rhs) = last.field("right") else {
                    return output;
                };
                last = rhs;
            }
            if last.kind() != "ambiguous_function_call_expression" {
                break;
            }
            let name = last.get("function");
            let key = self.imports.get(name).map_or(name, String::as_str);
            if self.scalar_input(key) != Some(ScalarInput::Unary) {
                break;
            }
            let Some(args) = last
                .field("arguments")
                .filter(|v| v.kind() == "list_expression")
            else {
                break;
            };
            let args = args.children();
            if args.len() < 2 {
                break;
            }
            self.unary_sites.insert(last.id());
            output
                .get_or_insert_with(|| nodes.to_vec())
                .extend_from_slice(&args[1..]);
            last = *args.last().unwrap();
        }
        output
    }
}
