//! Writer-friendly `.mvn` prose DSL compiler producing canonical `story.json`.
//!
//! Designed to give narrative writers Ren'Py-like authoring speed while keeping
//! `story.json` / `graph.json` as the engine's strict deterministic interchange format.
//!
//! # Supported Syntax
//! ```text
//! # comment
//! label vs_d1_open:
//!     scene bg_cafe_day
//!     play bgm bgm_corniche
//!     actor.hosny.name "story.open.greeting"
//!     menu "story.open.prompt":
//!         "story.open.opt_market" -> vs_d1_market
//!         "story.open.opt_stay" -> vs_d1_end
//!     set visited_market = true
//!     add served_cups += 1
//!     call sub_serve_cup
//!     jump vs_d1_end
//!     jump_if visited_market == true -> vs_d1_market
//!     host grant_first_cup_bonus
//!     return
//!     end
//! ```

use std::collections::BTreeMap;

use crate::json::write_json_str;

/// Compiled output from [`compile_mvn_to_story_json`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MvnCompileOutput {
    /// Deterministic `story.json` UTF-8 source.
    pub story_json: String,
    /// Number of emitted labels.
    pub label_count: usize,
    /// Number of emitted nodes.
    pub node_count: usize,
}

/// Error produced when parsing an invalid `.mvn` script line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MvnParseError {
    /// 1-based line number.
    pub line: usize,
    /// Human-readable error description.
    pub message: String,
}

impl std::fmt::Display for MvnParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for MvnParseError {}

struct MvnNode {
    id: String,
    fields: BTreeMap<String, String>,
}

/// Compiles an indentation-based `.mvn` prose script into deterministic `story.json`.
pub fn compile_mvn_to_story_json(source: &str) -> Result<MvnCompileOutput, MvnParseError> {
    let mut labels: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut pending_labels: Vec<(String, Vec<String>)> = Vec::new();
    let mut nodes: Vec<MvnNode> = Vec::new();
    let mut in_menu: Option<Vec<(String, String)>> = None;

    let flush_menu = |in_menu: &mut Option<Vec<(String, String)>>, nodes: &mut Vec<MvnNode>| {
        if let Some(opts) = in_menu.take() {
            if let Some(last) = nodes.last_mut() {
                let mut arr = String::from("[");
                for (i, (label_key, target)) in opts.iter().enumerate() {
                    if i > 0 {
                        arr.push_str(", ");
                    }
                    arr.push_str("{\"label_key\": ");
                    write_json_str(&mut arr, label_key);
                    arr.push_str(", \"target\": ");
                    write_json_str(&mut arr, target);
                    arr.push('}');
                }
                arr.push(']');
                last.fields.insert("options".to_string(), arr);
            }
        }
    };

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        let is_indented = raw_line.starts_with(' ') || raw_line.starts_with('\t');

        // Menu option line (`"opt.key" -> target_label`).
        if let Some(opts) = in_menu.as_mut() {
            if is_indented && trimmed.starts_with('"') {
                let (opt_key, rest) = parse_quoted(trimmed, line_no)?;
                let arrow_rest = rest.trim();
                let target = arrow_rest
                    .strip_prefix("->")
                    .map(str::trim)
                    .ok_or_else(|| MvnParseError {
                        line: line_no,
                        message: "menu option must end with `-> target_label`".to_string(),
                    })?;
                if target.is_empty() {
                    return Err(MvnParseError {
                        line: line_no,
                        message: "menu option target label cannot be empty".to_string(),
                    });
                }
                opts.push((opt_key, target.to_string()));
                continue;
            }
            flush_menu(&mut in_menu, &mut nodes);
        }

        // Label header (`label name:` or `label name(a, b):`).
        if let Some(rest) = trimmed.strip_prefix("label ") {
            let header = rest.trim().strip_suffix(':').ok_or_else(|| MvnParseError {
                line: line_no,
                message: "label header must end with `:`".to_string(),
            })?;
            let (name, params) = if let Some(paren) = header.find('(') {
                let name_part = header[..paren].trim();
                if name_part.contains(')') {
                    return Err(MvnParseError {
                        line: line_no,
                        message: "unexpected `)` before `(` in label header".to_string(),
                    });
                }
                let after_open = &header[paren + 1..];
                let rel_end = after_open.find(')').ok_or_else(|| MvnParseError {
                    line: line_no,
                    message: "unclosed `(` in label params".to_string(),
                })?;
                let inside = &after_open[..rel_end];
                let trailing = after_open[rel_end + 1..].trim();
                if inside.contains('(') || !trailing.is_empty() {
                    return Err(MvnParseError {
                        line: line_no,
                        message: "malformed parameter parentheses in label header".to_string(),
                    });
                }
                let params: Vec<String> = inside
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                (name_part.to_string(), params)
            } else {
                if header.contains(')') {
                    return Err(MvnParseError {
                        line: line_no,
                        message: "unexpected `)` in label header".to_string(),
                    });
                }
                (header.trim().to_string(), Vec::new())
            };
            if name.is_empty() {
                return Err(MvnParseError {
                    line: line_no,
                    message: "label name cannot be empty".to_string(),
                });
            }
            pending_labels.push((name, params));
            continue;
        }

        // Build instruction node.
        let id = format!("mvn_{:04}", nodes.len() + 1);
        let mut fields = BTreeMap::new();

        if let Some(asset) = trimmed.strip_prefix("scene ") {
            fields.insert("kind".to_string(), q("cue"));
            fields.insert("cue_kind".to_string(), q("scene"));
            fields.insert("asset".to_string(), q(asset.trim()));
        } else if let Some(rest) = trimmed.strip_prefix("play ") {
            let mut parts = rest.split_whitespace();
            let ch = parts.next().ok_or_else(|| MvnParseError {
                line: line_no,
                message: "play requires `<channel> <cue>`".to_string(),
            })?;
            let cue = parts.next().ok_or_else(|| MvnParseError {
                line: line_no,
                message: "play requires `<channel> <cue>`".to_string(),
            })?;
            fields.insert("kind".to_string(), q("cue"));
            fields.insert("cue_kind".to_string(), q("audio"));
            fields.insert("channel".to_string(), q(ch));
            fields.insert("cue".to_string(), q(cue));
        } else if let Some(rest) = trimmed.strip_prefix("menu ") {
            let header = rest.trim().strip_suffix(':').ok_or_else(|| MvnParseError {
                line: line_no,
                message: "menu statement must end with `:`".to_string(),
            })?;
            let (text_key, _) = parse_quoted(header.trim(), line_no)?;
            fields.insert("kind".to_string(), q("menu"));
            fields.insert("text".to_string(), q(&text_key));
            fields.insert("options".to_string(), "[]".to_string());
            in_menu = Some(Vec::new());
        } else if let Some(rest) = trimmed.strip_prefix("set ") {
            let (name, expr) = rest.split_once('=').ok_or_else(|| MvnParseError {
                line: line_no,
                message: "set requires `name = expr`".to_string(),
            })?;
            fields.insert("kind".to_string(), q("set"));
            fields.insert("name".to_string(), q(name.trim()));
            fields.insert("expr".to_string(), q(expr.trim()));
        } else if let Some(rest) = trimmed.strip_prefix("let ") {
            let (name, expr) = rest.split_once('=').ok_or_else(|| MvnParseError {
                line: line_no,
                message: "let requires `name = expr`".to_string(),
            })?;
            fields.insert("kind".to_string(), q("let"));
            fields.insert("name".to_string(), q(name.trim()));
            fields.insert("expr".to_string(), q(expr.trim()));
        } else if let Some(rest) = trimmed.strip_prefix("add ") {
            let (name, delta) = rest.split_once("+=").ok_or_else(|| MvnParseError {
                line: line_no,
                message: "add requires `name += delta`".to_string(),
            })?;
            fields.insert("kind".to_string(), q("add_var"));
            fields.insert("name".to_string(), q(name.trim()));
            fields.insert("delta".to_string(), q(delta.trim()));
        } else if let Some(rest) = trimmed.strip_prefix("jump_if ") {
            let (cond, target) = rest.split_once("->").ok_or_else(|| MvnParseError {
                line: line_no,
                message: "jump_if requires `cond -> target`".to_string(),
            })?;
            fields.insert("kind".to_string(), q("jump_if"));
            fields.insert("condition".to_string(), q(cond.trim()));
            fields.insert("target".to_string(), q(target.trim()));
        } else if let Some(target) = trimmed.strip_prefix("jump ") {
            fields.insert("kind".to_string(), q("jump"));
            fields.insert("target".to_string(), q(target.trim()));
        } else if let Some(target) = trimmed.strip_prefix("call ") {
            fields.insert("kind".to_string(), q("call"));
            fields.insert("target".to_string(), q(target.trim()));
        } else if let Some(effect) = trimmed.strip_prefix("host ") {
            fields.insert("kind".to_string(), q("host"));
            fields.insert("effect".to_string(), q(effect.trim()));
        } else if trimmed == "return" {
            fields.insert("kind".to_string(), q("return"));
        } else if trimmed == "end" {
            fields.insert("kind".to_string(), q("end"));
        } else if trimmed.starts_with('"') {
            let (text_key, _) = parse_quoted(trimmed, line_no)?;
            fields.insert("kind".to_string(), q("say"));
            fields.insert("text".to_string(), q(&text_key));
        } else if let Some(quote_pos) = trimmed.find('"') {
            let speaker = trimmed[..quote_pos].trim();
            let (text_key, _) = parse_quoted(&trimmed[quote_pos..], line_no)?;
            fields.insert("kind".to_string(), q("say"));
            fields.insert("speaker".to_string(), q(speaker));
            fields.insert("text".to_string(), q(&text_key));
        } else {
            return Err(MvnParseError {
                line: line_no,
                message: format!("unrecognized .mvn statement: `{trimmed}`"),
            });
        }

        for (lname, params) in pending_labels.drain(..) {
            labels.insert(lname, (id.clone(), params));
        }
        nodes.push(MvnNode { id, fields });
    }

    flush_menu(&mut in_menu, &mut nodes);

    if !pending_labels.is_empty() {
        return Err(MvnParseError {
            line: source.lines().count(),
            message: "dangling label with no following instruction".to_string(),
        });
    }

    let mut out = String::from("{\n  \"labels\": {\n");
    for (i, (name, (target, params))) in labels.iter().enumerate() {
        out.push_str("    ");
        write_json_str(&mut out, name);
        out.push_str(": ");
        if params.is_empty() {
            write_json_str(&mut out, target);
        } else {
            out.push_str("{\"target\": ");
            write_json_str(&mut out, target);
            out.push_str(", \"params\": [");
            for (pi, p) in params.iter().enumerate() {
                if pi > 0 {
                    out.push_str(", ");
                }
                write_json_str(&mut out, p);
            }
            out.push_str("]}");
        }
        if i + 1 < labels.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  },\n  \"nodes\": [\n");
    for (i, node) in nodes.iter().enumerate() {
        out.push_str("    {\"id\": ");
        write_json_str(&mut out, &node.id);
        for (k, v) in &node.fields {
            out.push_str(", ");
            write_json_str(&mut out, k);
            out.push_str(": ");
            out.push_str(v);
        }
        out.push('}');
        if i + 1 < nodes.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");

    Ok(MvnCompileOutput {
        story_json: out,
        label_count: labels.len(),
        node_count: nodes.len(),
    })
}

fn q(s: &str) -> String {
    let mut out = String::new();
    write_json_str(&mut out, s);
    out
}

fn parse_quoted(s: &str, line_no: usize) -> Result<(String, &str), MvnParseError> {
    let rest = s.strip_prefix('"').ok_or_else(|| MvnParseError {
        line: line_no,
        message: "expected opening quote `\"`".to_string(),
    })?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '\\' => {
                if let Some((_, esc)) = chars.next() {
                    match esc {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        other => out.push(other),
                    }
                }
            }
            '"' => return Ok((out, &rest[idx + 1..])),
            other => out.push(other),
        }
    }
    Err(MvnParseError {
        line: line_no,
        message: "unterminated string literal".to_string(),
    })
}
