//! Source-level control edges shared by presence and expression analysis.
//! Facts about values in the environment belong to each analysis.
use super::Expr;

#[derive(Clone, Copy)]
pub(crate) struct Iteration<'a> {
    pub site: usize,
    pub body: Expr<'a>,
    pub init: Option<Expr<'a>>,
    pub test: Option<Expr<'a>>,
    pub step: Option<Expr<'a>>,
    pub list: Option<Expr<'a>>,
    pub variable: Option<Expr<'a>>,
    pub post_test: bool,
    pub until: bool,
    pub bare: bool,
}

impl<'a> Iteration<'a> {
    pub fn read(n: Expr<'a>) -> Option<Self> {
        let bare = n.kind() == "block_statement";
        let body = match n.kind() {
            "block_statement" => n,
            "loop_statement" | "for_statement" | "cstyle_for_statement" => n.field("block")?,
            "postfix_loop_expression" | "postfix_for_expression" => n.first()?,
            _ => return None,
        };
        let until = n
            .text()
            .strip_prefix(body.text())
            .unwrap_or(n.text())
            .trim_start()
            .starts_with("until");
        let post_test = n.kind() == "postfix_loop_expression" && body.kind() == "do_expression";
        Some(Self {
            site: n.id(),
            body,
            bare,
            post_test,
            until,
            init: n.field("initialiser").filter(|v| v.text() != ";"),
            test: n.field("condition").filter(|v| v.text() != ";"),
            step: n.field("iterator").or_else(|| n.field("continue")),
            list: n.field("list"),
            variable: n.field("variable"),
        })
    }

    pub fn nonempty(&self) -> bool {
        self.list.is_some_and(|list| {
            list.list().iter().any(|item| match item.kind() {
                "number" | "string_literal" | "undef_expression" => true,
                "quoted_word_list" => !item.get("content").trim().is_empty(),
                _ => false,
            })
        })
    }

    // None means both edges are possible. A missing C-style condition is true.
    pub fn repeats(&self) -> Option<bool> {
        if self.bare {
            return Some(false);
        }
        if self.list.is_some() {
            return None;
        }
        let Some(test) = self.test else {
            return Some(true);
        };
        let test = if test.kind() == "expression_statement" {
            test.first()?
        } else {
            test
        };
        match test.text() {
            "0" => Some(self.until),
            "1" => Some(!self.until),
            _ => None,
        }
    }
}
