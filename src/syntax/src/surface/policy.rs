//! Trusted lexical imports and operator forms. The syntax frontend can
//! read these literal terms without loading the semantic checker.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Default)]
struct Policy {
    handlers: BTreeMap<&'static str, (&'static str, &'static str)>,
    retired: BTreeSet<&'static str>,
    hash_operands: BTreeSet<&'static str>,
}
static POLICY: LazyLock<Policy> = LazyLock::new(|| {
    let source = include_str!("../../../../ext/syntax/Kataron/Perl/Syntax.pt");
    let mut policy = Policy::default();
    for rule in crate::literal_rules::collect(source).expect("syntax policy") {
        assert!(rule.body.is_empty());
        match rule.head.as_slice() {
            ["handler_import", module, entry, handler] => {
                assert!(policy.handlers.insert(module, (entry, handler)).is_none());
            }
            ["retired_declaration", names @ ..] if !names.is_empty() => {
                for &name in names {
                    assert!(policy.retired.insert(name));
                }
            }
            ["hash_operand", names @ ..] if !names.is_empty() => {
                for &name in names {
                    assert!(policy.hash_operands.insert(name));
                }
            }
            _ => panic!("invalid syntax rule {:?}", rule.head),
        }
    }
    policy
});

pub(super) fn has_handlers(src: &str) -> bool {
    POLICY.handlers.keys().any(|m| src.contains(m))
}

pub(super) fn hash_operand(name: &str) -> bool {
    POLICY.hash_operands.contains(name)
}

pub(super) fn needs_operand_recovery(src: &str) -> bool {
    src.contains('+') && POLICY.hash_operands.iter().any(|name| src.contains(name))
}

/// Perl 5.40 bundles native try syntax. Resolve literal imports and feature
/// toggles in statement order without carrying settings out of a block.
#[derive(Clone, Copy, Default)]
pub(super) struct TryScope {
    pub imported: bool,
    pub handler: bool,
    pub native: bool,
}
impl TryScope {
    pub fn observe(&mut self, src: &str, n: tree_sitter::Node<'_>) {
        if n.kind() == "use_version_statement" {
            if let Some(v) = n
                .child_by_field_name("version")
                .and_then(|node| crate::PerlVersion::parse(&src[node.byte_range()]))
            {
                self.native = v >= crate::PerlVersion::parse("v5.40").unwrap();
            }
            return;
        }
        if n.kind() != "use_statement" {
            return;
        }
        let Some(module) = n.child_by_field_name("module") else {
            return;
        };
        let name = &src[module.byte_range()];
        if name != "feature" && !POLICY.handlers.contains_key(name) {
            return;
        }
        let enable = src[n.byte_range()].starts_with("use");
        let version = n.child_by_field_name("version");
        let args = n
            .named_children(&mut n.walk())
            .filter(|v| {
                v.start_byte() >= module.end_byte() && v.kind() != "comment" && Some(*v) != version
            })
            .collect::<Vec<_>>();
        let has = |word: &str| {
            args.iter().any(|v| {
                matches!(v.kind(), "string_literal" | "quoted_word_list")
                    && v.child_by_field_name("content").is_some_and(|body| {
                        src[body.byte_range()].split_whitespace().any(|w| w == word)
                    })
            })
        };
        match name {
            "feature" if has("try") => self.native = enable,
            _ => {
                if let Some(&(entry, handler)) = POLICY.handlers.get(name) {
                    self.imported = enable && (args.is_empty() || has(entry));
                    self.handler = enable && (args.is_empty() || has(handler));
                }
            }
        }
    }
}

pub fn retired_declaration(name: &str, text: &str) -> bool {
    POLICY.retired.contains(name)
        && text.strip_prefix(name).is_some_and(|tail| {
            tail.starts_with(char::is_whitespace) && !tail.trim_start().starts_with('(')
        })
}
