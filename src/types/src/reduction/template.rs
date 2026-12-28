//! Typed slots insert individual atoms, never source fragments or new rows.
use super::{Result, Value};
use kataron_logic::{Clause, Row, Term};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Atom(String),
    Argument(usize),
    List(Vec<Pattern>),
}

impl Pattern {
    fn instantiate(&self, args: &[Value], remaining: &mut usize) -> Result<Term> {
        *remaining = remaining.checked_sub(1).ok_or("rule expansion limit")?;
        let text = match self {
            Self::Atom(text) => text,
            Self::Argument(index) => {
                let Some(Value::Str(text)) = args.get(*index) else {
                    return Err("expected a string atom".into());
                };
                text
            }
            Self::List(items) => {
                return Ok(Term::List(
                    items
                        .iter()
                        .map(|t| t.instantiate(args, remaining))
                        .collect::<Result<_>>()?,
                ));
            }
        };
        *remaining = remaining
            .checked_sub(text.len())
            .ok_or("rule expansion limit")?;
        Ok(Term::Atom(text.clone()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub goal: bool,
    pub label: String,
    pub rows: Vec<Vec<Pattern>>,
}
impl Template {
    pub(super) fn build(&self, args: &[Value]) -> Result<Value> {
        let mut rows = self.rows.iter().map(|row| {
            let mut remaining = kataron_logic::MAX_ROW_SIZE;
            row.iter()
                .map(|t| t.instantiate(args, &mut remaining))
                .collect::<Result<Row>>()
        });
        let head = rows.next().ok_or("missing rule head")??;
        if self.goal {
            kataron_logic::ground(&head)?;
            Ok(Value::Goal(head))
        } else {
            Ok(Value::Rule {
                owner: None,
                clause: Clause {
                    name: self.label.clone(),
                    head,
                    body: rows.collect::<Result<_>>()?,
                },
            })
        }
    }
}
