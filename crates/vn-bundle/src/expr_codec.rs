//! Canonical deterministic encoding and decoding of [`vn_core::Expr`].

use vn_core::{BinOp, Expr, Interner, NodeId, NodeKind, UnaryOp, Value};

use crate::error::BundleError;
use crate::wire::{Reader, Writer};

const MAX_EXPR_SOURCE_LEN: usize = 64 * 1024;

/// Encodes an [`Expr`] into the binary stream as canonical expression source.
pub(crate) fn write_expr(
    w: &mut Writer,
    expr: &Expr,
    interner: &Interner,
    context: &'static str,
) -> Result<(), BundleError> {
    let source = expr_to_source(expr, interner, context)?;
    w.write_str(&source, context)
}

/// Decodes an [`Expr`] from the binary stream and validates it via [`Expr::parse`].
pub(crate) fn read_expr(
    r: &mut Reader<'_>,
    interner: &mut Interner,
    context: &'static str,
) -> Result<Expr, BundleError> {
    let source = r.read_str(MAX_EXPR_SOURCE_LEN, context)?;
    let before_len = interner.len();
    let expr = Expr::parse(&source, interner)?;
    if interner.len() != before_len {
        return Err(BundleError::InvalidData {
            context,
            message: "expression referenced an identifier not present in bundle interner"
                .to_string(),
        });
    }
    Ok(expr)
}

pub(crate) fn write_opt_expr(
    w: &mut Writer,
    expr: Option<&Expr>,
    interner: &Interner,
    context: &'static str,
) -> Result<(), BundleError> {
    match expr {
        None => {
            w.write_bool(false);
            Ok(())
        }
        Some(e) => {
            w.write_bool(true);
            write_expr(w, e, interner, context)
        }
    }
}

pub(crate) fn read_opt_expr(
    r: &mut Reader<'_>,
    interner: &mut Interner,
    context: &'static str,
) -> Result<Option<Expr>, BundleError> {
    if r.read_bool(context)? {
        Ok(Some(read_expr(r, interner, context)?))
    } else {
        Ok(None)
    }
}

fn binop_prec(op: BinOp) -> u8 {
    match op {
        BinOp::Or => 1,
        BinOp::And => 2,
        BinOp::Eq | BinOp::Ne => 3,
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 4,
        BinOp::Add | BinOp::Sub => 5,
        BinOp::Mul | BinOp::Div | BinOp::Rem => 6,
    }
}

fn binop_str(op: BinOp) -> &'static str {
    match op {
        BinOp::Or => "||",
        BinOp::And => "&&",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
    }
}

enum EmitStep {
    Node { id: NodeId, min_prec: u8 },
    Text(&'static str),
}

fn expr_to_source(
    expr: &Expr,
    interner: &Interner,
    context: &'static str,
) -> Result<String, BundleError> {
    let nodes = expr.nodes();
    let mut out = String::new();
    let mut stack = vec![EmitStep::Node {
        id: expr.root(),
        min_prec: 0,
    }];

    while let Some(step) = stack.pop() {
        match step {
            EmitStep::Text(s) => out.push_str(s),
            EmitStep::Node { id, min_prec } => {
                let node = nodes.get(id.0).ok_or_else(|| BundleError::InvalidData {
                    context,
                    message: format!("expression AST node index {} out of bounds", id.0),
                })?;
                match &node.kind {
                    NodeKind::Literal(val) => {
                        write_value_source(&mut out, val, interner, context)?;
                    }
                    NodeKind::SymbolLit(sym_id) => {
                        let name =
                            interner
                                .resolve(*sym_id)
                                .ok_or_else(|| BundleError::InvalidData {
                                    context,
                                    message: format!("unresolved symbol id {}", sym_id.raw()),
                                })?;
                        out.push('@');
                        out.push_str(name);
                    }
                    NodeKind::Var(var_id) => {
                        let name =
                            interner
                                .resolve(*var_id)
                                .ok_or_else(|| BundleError::InvalidData {
                                    context,
                                    message: format!("unresolved variable id {}", var_id.raw()),
                                })?;
                        out.push_str(name);
                    }
                    NodeKind::Unary { op, operand } => {
                        let prec = 7u8;
                        let need_parens = prec < min_prec;
                        if need_parens {
                            out.push('(');
                            stack.push(EmitStep::Text(")"));
                        }
                        match op {
                            UnaryOp::Not => out.push('!'),
                            UnaryOp::Neg => out.push('-'),
                        }
                        stack.push(EmitStep::Node {
                            id: *operand,
                            min_prec: prec,
                        });
                    }
                    NodeKind::Binary { op, left, right } => {
                        let prec = binop_prec(*op);
                        let need_parens = prec < min_prec;
                        if need_parens {
                            out.push('(');
                            stack.push(EmitStep::Text(")"));
                        }
                        // Push right, op, left in reverse order onto the LIFO stack.
                        stack.push(EmitStep::Node {
                            id: *right,
                            min_prec: prec.saturating_add(1),
                        });
                        stack.push(EmitStep::Text(" "));
                        stack.push(EmitStep::Text(binop_str(*op)));
                        stack.push(EmitStep::Text(" "));
                        stack.push(EmitStep::Node {
                            id: *left,
                            min_prec: prec,
                        });
                    }
                    NodeKind::Call { func, args } => {
                        out.push_str(func.name());
                        out.push('(');
                        stack.push(EmitStep::Text(")"));
                        for (idx, &arg_id) in args.iter().enumerate().rev() {
                            stack.push(EmitStep::Node {
                                id: arg_id,
                                min_prec: 0,
                            });
                            if idx > 0 {
                                stack.push(EmitStep::Text(", "));
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(out)
}

fn write_value_source(
    out: &mut String,
    val: &Value,
    interner: &Interner,
    context: &'static str,
) -> Result<(), BundleError> {
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(n) => {
            if *n == i64::MIN {
                out.push_str("(-9223372036854775807 - 1)");
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::Float(f) => {
            let s = f.get().to_string();
            out.push_str(&s);
            if !s.contains('.') && !s.contains('e') && !s.contains('E') {
                out.push_str(".0");
            }
        }
        Value::Str(s) => {
            out.push('"');
            for ch in s.chars() {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    other => out.push(other),
                }
            }
            out.push('"');
        }
        Value::Id(id) => {
            let name = interner
                .resolve(*id)
                .ok_or_else(|| BundleError::InvalidData {
                    context,
                    message: format!("unresolved Value::Id {}", id.raw()),
                })?;
            out.push('@');
            out.push_str(name);
        }
    }
    Ok(())
}
