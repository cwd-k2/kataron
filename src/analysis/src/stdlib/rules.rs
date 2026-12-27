//! Lower a closed set of literal Kataron::Rules facts to evaluation plans.
use super::*;

// Read only literal Kataron::Rules facts. A computed expression must never
// silently change the set of rules between the CLI and the Perl adapter.
pub(super) fn lower(source: &'static str, lib: &mut Library) -> Result<(), String> {
    let doc = Document::new(source.into());
    let mut errors = vec![];
    doc.root().report_errors(|_, e| errors.push(e.to_owned()));
    if !errors.is_empty() {
        return Err(errors.join(", "));
    }
    let mut seen = std::collections::BTreeSet::new();
    for stmt in doc.root().children() {
        match stmt.kind() {
            "package_statement" | "use_version_statement" | "use_statement" => continue,
            "expression_statement" if stmt.text() == "1" => continue,
            "phaser_statement" if stmt.text().starts_with("BEGIN") => {}
            _ => return Err(format!("unexpected rule statement {}", stmt.text())),
        }
        for item in stmt.child("block").ok_or("missing BEGIN block")?.children() {
            let call = item
                .first()
                .filter(|v| v.get("function") == "add_fact")
                .ok_or("expected add_fact")?;
            let args = call.field("arguments").ok_or("missing fact")?.list();
            let [id, head] = args.as_slice() else {
                return Err("expected a fact name and head".into());
            };
            if id.kind() != "string_literal" || !seen.insert(id.text()) {
                return Err(format!("invalid or duplicate fact {}", id.text()));
            }
            let list = head
                .first()
                .filter(|v| {
                    v.kind() == "quoted_word_list"
                        && head.kind() == "anonymous_array_expression"
                        && head.children().len() == 1
                })
                .ok_or("expected [qw(...)]")?;
            let content = list.first().ok_or("empty fact")?;
            let (rule, words) = source[content.span()]
                .split_once(char::is_whitespace)
                .ok_or("missing fact operands")?;
            apply_rule(lib, rule, words)?;
        }
    }
    Ok(())
}

fn positive(text: &str) -> Result<usize, String> {
    text.parse::<usize>()
        .ok()
        .filter(|&i| i > 0 && i <= 256)
        .ok_or_else(|| format!("invalid rule operand {text}"))
}

fn apply_rule(lib: &mut Library, rule: &str, words: &'static str) -> Result<(), String> {
    use Evaluation::*;
    let mut args = words.split_whitespace();
    let mut next = || {
        args.next()
            .ok_or_else(|| format!("missing operand for {rule}"))
    };
    let names = Names::new();
    let effect = |text: &str| signature::contract::effect(text, &names, &[]);
    // Parameters precede the list of builtins to which the rule applies.
    let mut fields = None;
    let eval = match rule {
        "file_tests" => {
            let row = effect(next()?)?;
            let ret = signature::value(next()?, &names)?.nullable();
            fields = Some(Sig {
                implicit_args: false,
                requires: vec![],
                vars: vec![],
                args: vec![Ty::Any],
                ret,
                effects: Some(row),
            });
            FileTest
        }
        "stack_frame" => StackFrame(positive(next()?)?),
        "probe_slot" | "probe_defined" => Probe {
            defined: rule == "probe_defined",
        },
        "reference_kind" => ReferenceKind,
        "attach_class" => AttachClass,
        "text_list" => TextList,
        "edit_text" => EditText,
        "decode_layout" => DecodeLayout,
        "reverse_list" => ReverseList,
        "project_keys" => Keys,
        "project_values" => Values,
        "next_pair" => Pair,
        "remove_slot" => Delete,
        "insert_front" | "insert_back" => Insert {
            front: rule == "insert_front",
        },
        "remove_front" | "remove_back" => Remove {
            front: rule == "remove_front",
        },
        "replace_range" => ReplaceRange,
        "open_handle" => Open(positive(next()?)?, next()?),
        "write_buffer" => Buffer(positive(next()?)? - 1),
        "stat_fields" => Stat(positive(next()?)?),
        _ => Arguments,
    };
    let mut row = None;
    let mut pos = None;
    let mut arity = 0;
    match rule {
        "write_at" => {
            row = Some(effect(next()?)?);
            arity = positive(next()?)?;
            pos = Some(positive(next()?)? - 1);
        }
        "text_at" | "defined_at_zero" => pos = Some(positive(next()?)? - 1),
        "effect_if_empty" => row = Some(effect(next()?)?),
        _ => {}
    }
    if args.clone().next().is_none() {
        return Err(format!("empty rule {rule}"));
    }
    for name in args {
        if let Some(sig) = &fields {
            insert(lib, name, sig.clone(), 0, Some(1))?;
        }
        let b = lib
            .get_mut(name)
            .ok_or_else(|| format!("unknown builtin {name}"))?;
        let valid = match eval {
            Keys | Values => b.sig.vars.len() == 1,
            Pair => b.sig.vars.len() == 2,
            Buffer(i) => i < b.min,
            Open(count, _) => count <= b.min,
            Stat(_) | StackFrame(_) => matches!(b.sig.ret, Ty::Context(..)),
            _ => true,
        };
        if !valid || pos.is_some_and(|i| i >= b.sig.args.len()) || arity > b.sig.args.len() {
            return Err(format!("invalid {rule} operand for {name}"));
        }
        if eval != Arguments {
            if b.eval != Arguments {
                return Err(format!("conflicting evaluation rules for {name}"));
            }
            b.eval = eval;
            continue;
        }
        match rule {
            "local_args" => b.local_args = true,
            "local_fresh" => b.local_fresh = true,
            "maybe_code" => b.sig.ret = Ty::open_code().nullable(),
            "no_cache" => b.cache = false,
            "handle_operand" => b.handle = true,
            "terminate" => b.terminate = true,
            "propagate_undef" => b.propagate_undef = true,
            "effect_if_empty" => b.empty_effect = row.clone(),
            "text_at" => b.text = pos,
            "defined_at_zero" => b.defined_at_zero = pos,
            "write_at" => b.write = Some((arity, pos.unwrap(), row.clone().unwrap())),
            _ => return Err(format!("unknown standard library rule {rule}")),
        }
    }
    Ok(())
}
