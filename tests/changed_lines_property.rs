//! Formats every fixture once per line, and per pair of adjacent lines, taken
//! as the only changed lines.

use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use ktdelta::parser::parse;
use ktdelta::syntax::SyntaxKind::*;
use ktdelta::syntax::{NodeId, Tree};
use ktdelta::{Config, EditorConfigCache, format_changed};

fn inputs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let folders = |path: &Path| -> Vec<PathBuf> {
        fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect()
    };
    let mut found: Vec<PathBuf> = folders(&root)
        .iter()
        .flat_map(|rule| folders(rule))
        .map(|sample| sample.join("input.kt"))
        .collect();
    found.sort();
    found
}

/// What `trimIndent` returns for `content`.
fn trim_indent(content: &str) -> String {
    let indent = content
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.chars().take_while(|c| c.is_whitespace()).count())
        .min()
        .unwrap_or(0);
    reindented(content, |line| line.chars().skip(indent).collect())
}

/// What `trimMargin` returns for `content`.
fn trim_margin(content: &str) -> String {
    reindented(content, |line| {
        line.trim_start()
            .strip_prefix('|')
            .unwrap_or(line)
            .to_string()
    })
}

/// Drops a blank first and last line, as both functions do.
fn reindented(content: &str, line_of: impl Fn(&str) -> String) -> String {
    let lines: Vec<&str> = content.split('\n').collect();
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .filter(|&(index, line)| !((index == 0 || index == last) && line.trim().is_empty()))
        .map(|(_, line)| line_of(line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `${name}` and `${name.toString()}` mean the same as `$name`.
fn interpolation(text: &str) -> String {
    let code: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let code = code.strip_prefix('$').unwrap_or(&code);
    let code = code
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(code);
    format!("${{{}}}", code.strip_suffix(".toString()").unwrap_or(code))
}

fn raw_value(tree: &Tree, template: NodeId) -> String {
    let content: String = tree
        .children(template)
        .filter(|&n| !matches!(tree.kind(n), OPEN_QUOTE | CLOSING_QUOTE))
        .map(|n| match tree.kind(n) {
            LONG_STRING_TEMPLATE_ENTRY | SHORT_STRING_TEMPLATE_ENTRY => {
                interpolation(&tree.text(n))
            }
            _ => tree.text(n).into_owned(),
        })
        .collect();
    let call = tree
        .next_siblings(template)
        .find(|&n| tree.kind(n) == CALL_EXPRESSION)
        .map(|n| tree.text(n).into_owned());
    match call.as_deref() {
        Some("trimIndent()") => trim_indent(&content),
        Some("trimMargin()") => trim_margin(&content),
        _ => content,
    }
}

/// The values of the raw strings, in order.
fn raw_values(tree: &Tree) -> Vec<String> {
    tree.descendants(tree.root())
        .filter(|&n| {
            tree.kind(n) == STRING_TEMPLATE
                && tree
                    .first_child(n)
                    .is_some_and(|quote| tree.text(quote) == "\"\"\"")
        })
        .map(|n| raw_value(tree, n))
        .collect()
}

#[derive(Default)]
struct Code {
    tokens: Vec<String>,
    comments: Vec<String>,
    imports: Vec<String>,
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn statements(tree: &Tree, block: NodeId) -> Vec<NodeId> {
    tree.children(block)
        .filter(|&n| {
            !matches!(tree.kind(n), LBRACE | RBRACE)
                && !tree.is_white_space(n)
                && !is_comment(tree, n)
        })
        .collect()
}

fn is_comment(tree: &Tree, node: NodeId) -> bool {
    matches!(tree.kind(node), EOL_COMMENT | BLOCK_COMMENT | KDOC)
}

/// The node is one a rule may add or drop without changing what the code does.
fn is_optional(tree: &Tree, node: NodeId) -> bool {
    let parent = tree.parent(node).map(|parent| tree.kind(parent));
    match tree.kind(node) {
        // A class needs no empty primary constructor.
        PRIMARY_CONSTRUCTOR => squeezed(&tree.text(node)) == "()",
        // Braces around the single statement of a branch or loop body.
        LBRACE | RBRACE => tree.parent(node).is_some_and(|block| {
            let owner = tree.parent(block).map(|owner| tree.kind(owner));
            let braced_body =
                tree.kind(block) == BLOCK && matches!(owner, Some(THEN | ELSE | BODY | WHEN_ENTRY));
            let empty_class_body =
                tree.kind(block) == CLASS_BODY && statements(tree, block).is_empty();
            braced_body && statements(tree, block).len() <= 1 || empty_class_body
        }),
        // The arrow of a lambda without parameters.
        ARROW => {
            parent == Some(FUNCTION_LITERAL)
                && tree.parent(node).is_some_and(|lambda| {
                    tree.child_of_kind(lambda, VALUE_PARAMETER_LIST)
                        .is_none_or(|list| tree.text(list).is_empty())
                })
        }
        // The empty parentheses before a trailing lambda.
        VALUE_ARGUMENT_LIST => {
            squeezed(&tree.text(node)) == "()"
                && tree
                    .parent(node)
                    .is_some_and(|call| tree.child_of_kind(call, LAMBDA_ARGUMENT).is_some())
        }
        _ => false,
    }
}

/// The `: Unit` a function may declare or leave out.
fn is_unit_return_type(tree: &Tree, node: NodeId) -> bool {
    let unit = |n: NodeId| tree.kind(n) == TYPE_REFERENCE && tree.text(n) == "Unit";
    tree.parent_kind(node) == Some(FUN)
        && (unit(node) || tree.kind(node) == COLON && tree.next_siblings(node).any(unit))
}

/// The value of a function body that is one `return` or `throw`, which may be
/// written as `= value`.
fn body_value(tree: &Tree, block: NodeId) -> Option<NodeId> {
    if tree.kind(block) != BLOCK || tree.parent_kind(block) != Some(FUN) {
        return None;
    }
    match *statements(tree, block) {
        [only] if tree.kind(only) == THROW => Some(only),
        [only] if tree.kind(only) == RETURN => tree
            .children(only)
            .filter(|&n| !tree.is_white_space(n))
            .nth(1),
        _ => None,
    }
}

/// The comments around the `return` of a body written as `= value`.
fn collect_comments(tree: &Tree, block: NodeId, code: &mut Code) {
    let around_return = tree
        .children(block)
        .filter(|&n| tree.kind(n) == RETURN)
        .flat_map(|n| tree.children(n));
    for n in tree.children(block).chain(around_return) {
        if is_comment(tree, n) {
            collect(tree, n, code);
        }
    }
}

fn collect(tree: &Tree, node: NodeId, code: &mut Code) {
    let kind = tree.kind(node);
    if is_comment(tree, node) {
        let text = squeezed(&tree.text(node));
        let text = text
            .trim_start_matches(['/', '*'])
            .trim_end_matches(['/', '*']);
        // A ktlint directive becomes a `@Suppress` annotation.
        if !text.starts_with("ktlint-") {
            code.comments.push(text.replace('*', ""));
        }
    } else if kind == IMPORT_DIRECTIVE {
        code.imports.push(squeezed(&tree.text(node)));
    } else if matches!(kind, ANNOTATION | ANNOTATION_ENTRY) && tree.text(node).contains("\"ktlint")
    {
    } else if matches!(
        kind,
        SHORT_STRING_TEMPLATE_ENTRY | LONG_STRING_TEMPLATE_ENTRY
    ) {
        code.tokens.push(interpolation(&tree.text(node)));
    } else if is_optional(tree, node) || is_unit_return_type(tree, node) {
    } else if let Some(value) = body_value(tree, node) {
        code.tokens.push("=".to_string());
        collect_comments(tree, node, code);
        collect(tree, value, code);
    } else if kind == MODIFIER_LIST {
        // Modifiers and annotations have a fixed order to be put in.
        let mut modifiers: Vec<Code> = tree
            .children(node)
            .map(|child| {
                let mut modifier = Code::default();
                collect(tree, child, &mut modifier);
                modifier
            })
            .collect();
        modifiers.sort_by(|a, b| a.tokens.cmp(&b.tokens));
        for modifier in modifiers {
            code.tokens.extend(modifier.tokens);
            code.comments.extend(modifier.comments);
        }
    } else if tree.is_leaf(node) {
        let text = squeezed(&tree.text(node));
        if !text.is_empty() {
            code.tokens.push(text);
        }
    } else {
        for child in tree.children(node) {
            collect(tree, child, code);
        }
    }
}

fn code_of(tree: &Tree) -> Code {
    let mut code = Code::default();
    collect(tree, tree.root(), &mut code);
    // Trailing commas may be added and removed.
    let closes_list = |next: Option<&String>| {
        next.is_some_and(|next| matches!(next.as_str(), ")" | "]" | ">" | "}" | "->" | ";"))
    };
    code.tokens = code
        .tokens
        .iter()
        .enumerate()
        .filter(|&(at, token)| {
            token != ";" && (token != "," || !closes_list(code.tokens.get(at + 1)))
        })
        .map(|(_, token)| token.clone())
        .collect();
    code
}

fn changed_code(before: &Code, after: &Code) -> Option<String> {
    if before.tokens != after.tokens {
        let at = before
            .tokens
            .iter()
            .zip(&after.tokens)
            .take_while(|(a, b)| a == b)
            .count();
        let around = |tokens: &[String]| tokens[at..tokens.len().min(at + 5)].join(" ");
        return Some(format!(
            "tokens `{}` became `{}`",
            around(&before.tokens),
            around(&after.tokens)
        ));
    }
    let sorted = |texts: &[String]| {
        let mut texts = texts.to_vec();
        texts.sort();
        texts
    };
    if sorted(&before.comments) != sorted(&after.comments) {
        return Some(format!(
            "comments {:?} became {:?}",
            before.comments, after.comments
        ));
    }
    // Imports may be reordered and removed.
    let added = after.imports.iter().find(|&i| !before.imports.contains(i));
    added.map(|import| format!("new import {import}"))
}

/// Where `block` starts as whole lines of `text`, from `from` on.
fn find_lines(text: &str, block: &str, from: usize) -> Option<usize> {
    text[from..]
        .match_indices(block)
        .map(|(at, _)| from + at)
        .find(|&at| at == 0 || text[..at].ends_with('\n'))
}

/// Whether the lines around the `changed` ones are still there, each block of
/// them in one piece and in order.
fn keeps_other_lines(source: &str, output: &str, changed: &RangeInclusive<usize>) -> bool {
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    let prefix = lines[..changed.start() - 1].concat();
    let suffix = lines[(*changed.end()).min(lines.len())..].concat();
    find_lines(output, &prefix, 0)
        .and_then(|at| find_lines(output, &suffix, at + prefix.len()))
        .is_some()
}

fn failure(
    config: &Config,
    source: &str,
    changed: RangeInclusive<usize>,
    values: &[String],
    before: &Code,
) -> Option<String> {
    let output = match format_changed(source, config, std::slice::from_ref(&changed)) {
        Ok(result) => result.output,
        Err(error) => return Some(error.to_string()),
    };
    if output == source {
        return None;
    }
    if !keeps_other_lines(source, &output, &changed) {
        return Some(format!("an unchanged line was modified: {output:?}"));
    }
    let tree = match parse(&output) {
        Ok(tree) => tree,
        Err(error) => return Some(format!("{error} in {output:?}")),
    };
    if raw_values(&tree) != values {
        return Some(format!("a raw string value changed: {output:?}"));
    }
    changed_code(before, &code_of(&tree)).map(|change| format!("{change}: {output:?}"))
}

#[test]
fn formatting_any_line_or_two_keeps_the_code() {
    let cache = EditorConfigCache::default();
    let mut failures = Vec::new();
    for input in inputs() {
        let config = cache.config_for(&input).unwrap();
        let source = fs::read_to_string(&input).unwrap();
        let tree = parse(&source).unwrap();
        let (values, before) = (raw_values(&tree), code_of(&tree));
        let lines = source.split_inclusive('\n').count();
        for first in 1..=lines {
            for last in first..=(first + 1).min(lines) {
                if let Some(problem) = failure(&config, &source, first..=last, &values, &before) {
                    failures.push(format!("{} {first}..={last}: {problem}", input.display()));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n")
    );
}
