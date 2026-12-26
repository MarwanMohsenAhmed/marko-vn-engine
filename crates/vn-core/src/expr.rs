//! Pure, deterministic expression language for story conditions and management formulas.
//!
//! Expressions are compiled once into a flat-arena AST ([`Expr`]) with interned
//! variable [`Id`]s, and evaluated many times via an iterative stack machine
//! (zero call-stack recursion during evaluation or `Drop`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::error::{Error, LimitKind, Result, Span};
use crate::id::{Id, Interner};
use crate::value::{FiniteF64, Value};

/// Safety limits enforced while parsing an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum source length in bytes (default: 16 KiB).
    pub max_source_len: usize,
    /// Maximum number of AST nodes produced (default: 1024).
    pub max_ast_nodes: usize,
    /// Maximum nesting depth of parentheses, unary chains, and calls (default: 64).
    pub max_depth: usize,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_source_len: 16 * 1024,
            max_ast_nodes: 1024,
            max_depth: 64,
        }
    }
}

/// Variable lookup interface implemented by simulation state containers.
///
/// Returning `None` causes expression evaluation to fail with [`Error::UnknownVariable`];
/// missing variables never silently coerce to [`Value::Null`].
pub trait VarLookup {
    /// Looks up the value bound to `id`.
    fn get(&self, id: Id) -> Option<&Value>;
}

impl<T: VarLookup + ?Sized> VarLookup for &T {
    fn get(&self, id: Id) -> Option<&Value> {
        (**self).get(id)
    }
}

impl VarLookup for HashMap<Id, Value> {
    fn get(&self, id: Id) -> Option<&Value> {
        HashMap::get(self, &id)
    }
}

impl VarLookup for BTreeMap<Id, Value> {
    fn get(&self, id: Id) -> Option<&Value> {
        BTreeMap::get(self, &id)
    }
}

/// Index of a [`Node`] inside an [`Expr`]'s flat AST arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub usize);

/// Unary operators supported by the expression language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// Logical negation (`!`), requiring a `Bool` operand.
    Not,
    /// Arithmetic negation (`-`), requiring an `Int` or `Float` operand.
    Neg,
}

/// Binary operators supported by the expression language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    /// Short-circuit logical OR (`||`).
    Or,
    /// Short-circuit logical AND (`&&`).
    And,
    /// Equality (`==`).
    Eq,
    /// Inequality (`!=`).
    Ne,
    /// Less than (`<`).
    Lt,
    /// Less than or equal (`<=`).
    Le,
    /// Greater than (`>`).
    Gt,
    /// Greater than or equal (`>=`).
    Ge,
    /// Addition (`+`).
    Add,
    /// Subtraction (`-`).
    Sub,
    /// Multiplication (`*`).
    Mul,
    /// Division (`/`).
    Div,
    /// Remainder (`%`).
    Rem,
}

/// Whitelisted pure built-in functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinFn {
    /// `min(a, b)` — smaller of two numeric values.
    Min,
    /// `max(a, b)` — larger of two numeric values.
    Max,
    /// `clamp(x, lo, hi)` — clamps `x` into `[lo, hi]` (errors if `lo > hi`).
    Clamp,
    /// `abs(x)` — absolute value of a numeric value (checked for `i64::MIN`).
    Abs,
    /// `count_true(a, b, ...)` — counts how many boolean arguments are `true` (returns `Int`).
    CountTrue,
}

impl BuiltinFn {
    /// Returns the exact argument count for fixed-arity built-ins, or `None` for
    /// variadic built-ins such as [`BuiltinFn::CountTrue`].
    #[must_use]
    pub const fn arity(self) -> Option<usize> {
        match self {
            Self::Abs => Some(1),
            Self::Min | Self::Max => Some(2),
            Self::Clamp => Some(3),
            Self::CountTrue => None,
        }
    }

    /// Returns the minimum number of arguments required by this built-in function.
    #[must_use]
    pub const fn min_arity(self) -> usize {
        match self {
            Self::Abs | Self::CountTrue => 1,
            Self::Min | Self::Max => 2,
            Self::Clamp => 3,
        }
    }

    /// Returns the canonical function name in expression source.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
            Self::Clamp => "clamp",
            Self::Abs => "abs",
            Self::CountTrue => "count_true",
        }
    }
}

/// Payload of an AST [`Node`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    /// Constant literal value.
    Literal(Value),
    /// Interned symbol literal (`@name`), evaluating to [`Value::Id`].
    SymbolLit(Id),
    /// Variable reference resolved at parse time to an interned [`Id`].
    Var(Id),
    /// Unary operation.
    Unary {
        /// Unary operator.
        op: UnaryOp,
        /// Operand node index.
        operand: NodeId,
    },
    /// Binary operation.
    Binary {
        /// Binary operator.
        op: BinOp,
        /// Left-hand side node index.
        left: NodeId,
        /// Right-hand side node index.
        right: NodeId,
    },
    /// Built-in pure function call.
    Call {
        /// Whitelisted built-in function.
        func: BuiltinFn,
        /// Argument node indices.
        args: Vec<NodeId>,
    },
}

/// A single node in a compiled expression AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Semantic kind of this AST node.
    pub kind: NodeKind,
    /// Byte span in the original expression source.
    pub span: Span,
}

/// A compiled, immutable expression AST stored in a flat contiguous arena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    nodes: Vec<Node>,
    root: NodeId,
}

impl Expr {
    /// Parses `source` using [`ParseLimits::default()`], interning any variable
    /// identifiers into `interner`.
    pub fn parse(source: &str, interner: &mut Interner) -> Result<Self> {
        Self::parse_with_limits(source, interner, ParseLimits::default())
    }

    /// Parses `source` using explicit safety `limits`, interning any variable
    /// identifiers into `interner`.
    pub fn parse_with_limits(
        source: &str,
        interner: &mut Interner,
        limits: ParseLimits,
    ) -> Result<Self> {
        if source.len() > limits.max_source_len {
            return Err(Error::LimitExceeded {
                kind: LimitKind::SourceLength,
                limit: limits.max_source_len,
                span: Some(Span::new(limits.max_source_len, source.len())),
            });
        }

        let tokens = Lexer::new(source).tokenize()?;
        let mut parser = Parser {
            tokens,
            pos: 0,
            interner,
            limits,
            nodes: Vec::new(),
            depth: 0,
        };
        let root = parser.parse_or()?;
        let trailing = parser.peek();
        if trailing.kind != TokenKind::Eof {
            return Err(Error::Parse {
                span: trailing.span,
                message: format!("unexpected trailing token {}", trailing.kind.describe()),
            });
        }
        Ok(Self {
            nodes: parser.nodes,
            root,
        })
    }

    /// Returns all AST nodes in arena order for static inspection and validation.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Returns the root [`NodeId`] of the compiled expression.
    #[must_use]
    pub const fn root(&self) -> NodeId {
        self.root
    }

    /// Returns every distinct variable [`Id`] referenced by this expression,
    /// in deterministic order of first appearance.
    #[must_use]
    pub fn referenced_vars(&self) -> Vec<Id> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        for node in &self.nodes {
            if let NodeKind::Var(id) = node.kind {
                if seen.insert(id) {
                    ordered.push(id);
                }
            }
        }
        ordered
    }

    /// Returns every distinct symbol literal [`Id`] (`@name`) referenced by this
    /// expression, in deterministic order of first appearance.
    #[must_use]
    pub fn referenced_symbols(&self) -> Vec<Id> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        for node in &self.nodes {
            if let NodeKind::SymbolLit(id) = node.kind {
                if seen.insert(id) {
                    ordered.push(id);
                }
            }
        }
        ordered
    }

    /// Evaluates the expression against `vars` using an explicit iterative stack
    /// (never recurses on the native call stack).
    pub fn eval<V: VarLookup>(&self, vars: &V) -> Result<Value> {
        enum Frame {
            Eval(NodeId),
            ApplyUnary(UnaryOp),
            ShortCircuit { op: BinOp, right: NodeId },
            ExpectBool,
            ApplyBinary(BinOp),
            ApplyCall { func: BuiltinFn, arg_count: usize },
        }

        let mut work = Vec::with_capacity(16);
        let mut values: Vec<Value> = Vec::with_capacity(16);
        work.push(Frame::Eval(self.root));

        while let Some(frame) = work.pop() {
            match frame {
                Frame::Eval(node_id) => {
                    let node = &self.nodes[node_id.0];
                    match &node.kind {
                        NodeKind::Literal(val) => {
                            if let Value::Id(id) = val {
                                Value::id(*id)?;
                            }
                            values.push(val.clone());
                        }
                        NodeKind::SymbolLit(id) => values.push(Value::id(*id)?),
                        NodeKind::Var(id) => {
                            let val = vars.get(*id).ok_or(Error::UnknownVariable { id: *id })?;
                            if let Value::Id(val_id) = val {
                                Value::id(*val_id)?;
                            }
                            values.push(val.clone());
                        }
                        NodeKind::Unary { op, operand } => {
                            work.push(Frame::ApplyUnary(*op));
                            work.push(Frame::Eval(*operand));
                        }
                        NodeKind::Binary { op, left, right } => match op {
                            BinOp::And | BinOp::Or => {
                                work.push(Frame::ShortCircuit {
                                    op: *op,
                                    right: *right,
                                });
                                work.push(Frame::Eval(*left));
                            }
                            _ => {
                                work.push(Frame::ApplyBinary(*op));
                                work.push(Frame::Eval(*right));
                                work.push(Frame::Eval(*left));
                            }
                        },
                        NodeKind::Call { func, args } => {
                            work.push(Frame::ApplyCall {
                                func: *func,
                                arg_count: args.len(),
                            });
                            // Push arguments in reverse so they evaluate left-to-right.
                            for &arg in args.iter().rev() {
                                work.push(Frame::Eval(arg));
                            }
                        }
                    }
                }
                Frame::ApplyUnary(op) => {
                    let val = values.pop().ok_or_else(|| Error::InvalidArgument {
                        message: "internal evaluator stack underflow".to_string(),
                    })?;
                    values.push(eval_unary(op, val)?);
                }
                Frame::ShortCircuit { op, right } => {
                    let lhs = values.pop().ok_or_else(|| Error::InvalidArgument {
                        message: "internal evaluator stack underflow".to_string(),
                    })?;
                    let b = lhs.as_bool().ok_or(Error::TypeMismatch {
                        expected: "Bool",
                        found: lhs.type_name(),
                        context: match op {
                            BinOp::And => "logical &&",
                            BinOp::Or => "logical ||",
                            _ => "logical operator",
                        },
                    })?;
                    match (op, b) {
                        (BinOp::And, false) => values.push(Value::Bool(false)),
                        (BinOp::Or, true) => values.push(Value::Bool(true)),
                        _ => {
                            work.push(Frame::ExpectBool);
                            work.push(Frame::Eval(right));
                        }
                    }
                }
                Frame::ExpectBool => {
                    let rhs = values.pop().ok_or_else(|| Error::InvalidArgument {
                        message: "internal evaluator stack underflow".to_string(),
                    })?;
                    let b = rhs.as_bool().ok_or(Error::TypeMismatch {
                        expected: "Bool",
                        found: rhs.type_name(),
                        context: "logical operator",
                    })?;
                    values.push(Value::Bool(b));
                }
                Frame::ApplyBinary(op) => {
                    let rhs = values.pop().ok_or_else(|| Error::InvalidArgument {
                        message: "internal evaluator stack underflow".to_string(),
                    })?;
                    let lhs = values.pop().ok_or_else(|| Error::InvalidArgument {
                        message: "internal evaluator stack underflow".to_string(),
                    })?;
                    values.push(eval_binary(op, &lhs, &rhs)?);
                }
                Frame::ApplyCall { func, arg_count } => {
                    let start = values.len().checked_sub(arg_count).ok_or_else(|| {
                        Error::InvalidArgument {
                            message: "internal evaluator stack underflow".to_string(),
                        }
                    })?;
                    let result = eval_call(func, &values[start..])?;
                    values.truncate(start);
                    values.push(result);
                }
            }
        }

        values.pop().ok_or_else(|| Error::InvalidArgument {
            message: "internal evaluator produced no value".to_string(),
        })
    }

    /// Evaluates the expression as a strict boolean condition.
    ///
    /// Returns [`Error::TypeMismatch`] if the result is not [`Value::Bool`].
    pub fn eval_bool<V: VarLookup>(&self, vars: &V) -> Result<bool> {
        let val = self.eval(vars)?;
        val.as_bool().ok_or(Error::TypeMismatch {
            expected: "Bool",
            found: val.type_name(),
            context: "condition",
        })
    }
}

fn eval_unary(op: UnaryOp, val: Value) -> Result<Value> {
    match op {
        UnaryOp::Not => match val {
            Value::Bool(b) => Ok(Value::Bool(!b)),
            other => Err(Error::TypeMismatch {
                expected: "Bool",
                found: other.type_name(),
                context: "unary !",
            }),
        },
        UnaryOp::Neg => match val {
            Value::Int(i) => i
                .checked_neg()
                .map(Value::Int)
                .ok_or(Error::IntegerOverflow),
            Value::Float(f) => Value::float(-f.get()),
            other => Err(Error::TypeMismatch {
                expected: "Int or Float",
                found: other.type_name(),
                context: "unary -",
            }),
        },
    }
}

fn eval_binary(op: BinOp, lhs: &Value, rhs: &Value) -> Result<Value> {
    match op {
        BinOp::Eq => Ok(Value::Bool(lhs.expr_eq(rhs)?)),
        BinOp::Ne => Ok(Value::Bool(!lhs.expr_eq(rhs)?)),
        BinOp::Lt => Ok(Value::Bool(lhs.expr_cmp(rhs)? == Ordering::Less)),
        BinOp::Le => Ok(Value::Bool(lhs.expr_cmp(rhs)? != Ordering::Greater)),
        BinOp::Gt => Ok(Value::Bool(lhs.expr_cmp(rhs)? == Ordering::Greater)),
        BinOp::Ge => Ok(Value::Bool(lhs.expr_cmp(rhs)? != Ordering::Less)),
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
            eval_arithmetic(op, lhs, rhs)
        }
        BinOp::And | BinOp::Or => Err(Error::InvalidArgument {
            message: "logical operators are handled by short-circuit evaluation".to_string(),
        }),
    }
}

fn eval_arithmetic(op: BinOp, lhs: &Value, rhs: &Value) -> Result<Value> {
    match (lhs, rhs) {
        (Value::Int(a), Value::Int(b)) => {
            let res = match op {
                BinOp::Add => a.checked_add(*b).ok_or(Error::IntegerOverflow)?,
                BinOp::Sub => a.checked_sub(*b).ok_or(Error::IntegerOverflow)?,
                BinOp::Mul => a.checked_mul(*b).ok_or(Error::IntegerOverflow)?,
                BinOp::Div => {
                    if *b == 0 {
                        return Err(Error::DivisionByZero);
                    }
                    a.checked_div(*b).ok_or(Error::IntegerOverflow)?
                }
                BinOp::Rem => {
                    if *b == 0 {
                        return Err(Error::DivisionByZero);
                    }
                    a.checked_rem(*b).ok_or(Error::IntegerOverflow)?
                }
                _ => unreachable!(),
            };
            Ok(Value::Int(res))
        }
        (Value::Float(a), Value::Float(b)) => eval_float_arithmetic(op, a.get(), b.get()),
        (Value::Int(a), Value::Float(b)) => eval_float_arithmetic(op, *a as f64, b.get()),
        (Value::Float(a), Value::Int(b)) => eval_float_arithmetic(op, a.get(), *b as f64),
        (Value::Int(_) | Value::Float(_), other) => Err(Error::TypeMismatch {
            expected: "Int or Float",
            found: other.type_name(),
            context: "arithmetic operator",
        }),
        (other, _) => Err(Error::TypeMismatch {
            expected: "Int or Float",
            found: other.type_name(),
            context: "arithmetic operator",
        }),
    }
}

fn eval_float_arithmetic(op: BinOp, a: f64, b: f64) -> Result<Value> {
    let raw = match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => {
            if b == 0.0 {
                return Err(Error::DivisionByZero);
            }
            a / b
        }
        BinOp::Rem => {
            if b == 0.0 {
                return Err(Error::DivisionByZero);
            }
            a % b
        }
        _ => unreachable!(),
    };
    Value::float(raw)
}

fn promote_to_float(val: &Value) -> Result<Value> {
    match val {
        Value::Float(f) => Ok(Value::Float(*f)),
        Value::Int(i) => Value::float(*i as f64),
        other => Err(Error::TypeMismatch {
            expected: "Int or Float",
            found: other.type_name(),
            context: "numeric function",
        }),
    }
}

fn eval_call(func: BuiltinFn, args: &[Value]) -> Result<Value> {
    match func {
        BuiltinFn::Abs => match &args[0] {
            Value::Int(i) => i
                .checked_abs()
                .map(Value::Int)
                .ok_or(Error::IntegerOverflow),
            Value::Float(f) => Value::float(f.get().abs()),
            other => Err(Error::TypeMismatch {
                expected: "Int or Float",
                found: other.type_name(),
                context: "abs()",
            }),
        },
        BuiltinFn::Min => {
            let ord = args[0].expr_cmp(&args[1])?;
            let winner = if ord != Ordering::Greater {
                &args[0]
            } else {
                &args[1]
            };
            if matches!((&args[0], &args[1]), (Value::Int(_), Value::Int(_))) {
                Ok(winner.clone())
            } else {
                promote_to_float(winner)
            }
        }
        BuiltinFn::Max => {
            let ord = args[0].expr_cmp(&args[1])?;
            let winner = if ord != Ordering::Less {
                &args[0]
            } else {
                &args[1]
            };
            if matches!((&args[0], &args[1]), (Value::Int(_), Value::Int(_))) {
                Ok(winner.clone())
            } else {
                promote_to_float(winner)
            }
        }
        BuiltinFn::Clamp => {
            let (x, lo, hi) = (&args[0], &args[1], &args[2]);
            // Verify all three arguments are numeric and lo <= hi.
            let _ = x.expr_cmp(lo)?;
            if lo.expr_cmp(hi)? == Ordering::Greater {
                return Err(Error::InvalidArgument {
                    message: "clamp lower bound exceeds upper bound".to_string(),
                });
            }
            let winner = if x.expr_cmp(lo)? == Ordering::Less {
                lo
            } else if x.expr_cmp(hi)? == Ordering::Greater {
                hi
            } else {
                x
            };
            if matches!((x, lo, hi), (Value::Int(_), Value::Int(_), Value::Int(_))) {
                Ok(winner.clone())
            } else {
                promote_to_float(winner)
            }
        }
        BuiltinFn::CountTrue => {
            let mut count: i64 = 0;
            for arg in args {
                let b = arg.as_bool().ok_or(Error::TypeMismatch {
                    expected: "Bool",
                    found: arg.type_name(),
                    context: "count_true()",
                })?;
                if b {
                    count += 1;
                }
            }
            Ok(Value::Int(count))
        }
    }
}

// ---------------------------------------------------------------------------
// Lexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum TokenKind<'a> {
    Int(&'a str),
    Float(FiniteF64),
    Bool(bool),
    Null,
    Str(String),
    Symbol(&'a str),
    Ident(&'a str),
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    LParen,
    RParen,
    Comma,
    Eof,
}

impl TokenKind<'_> {
    const fn describe(&self) -> &'static str {
        match self {
            Self::Int(_) => "integer literal",
            Self::Float(_) => "float literal",
            Self::Bool(_) => "boolean literal",
            Self::Null => "'null'",
            Self::Str(_) => "string literal",
            Self::Symbol(_) => "symbol literal",
            Self::Ident(_) => "identifier",
            Self::Or => "'||'",
            Self::And => "'&&'",
            Self::Eq => "'=='",
            Self::Ne => "'!='",
            Self::Lt => "'<'",
            Self::Le => "'<='",
            Self::Gt => "'>'",
            Self::Ge => "'>='",
            Self::Plus => "'+'",
            Self::Minus => "'-'",
            Self::Star => "'*'",
            Self::Slash => "'/'",
            Self::Percent => "'%'",
            Self::Bang => "'!'",
            Self::LParen => "'('",
            Self::RParen => "')'",
            Self::Comma => "','",
            Self::Eof => "end of input",
        }
    }
}

#[derive(Debug, Clone)]
struct Token<'a> {
    kind: TokenKind<'a>,
    span: Span,
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    const fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn tokenize(mut self) -> Result<Vec<Token<'a>>> {
        let mut tokens = Vec::new();
        loop {
            self.skip_whitespace();
            let start = self.pos;
            let Some(b) = self.peek() else {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::point(self.pos),
                });
                return Ok(tokens);
            };

            let token = match b {
                b'(' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::LParen,
                        span: Span::new(start, self.pos),
                    }
                }
                b')' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::RParen,
                        span: Span::new(start, self.pos),
                    }
                }
                b',' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Comma,
                        span: Span::new(start, self.pos),
                    }
                }
                b'+' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Plus,
                        span: Span::new(start, self.pos),
                    }
                }
                b'-' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Minus,
                        span: Span::new(start, self.pos),
                    }
                }
                b'*' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Star,
                        span: Span::new(start, self.pos),
                    }
                }
                b'/' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Slash,
                        span: Span::new(start, self.pos),
                    }
                }
                b'%' => {
                    self.pos += 1;
                    Token {
                        kind: TokenKind::Percent,
                        span: Span::new(start, self.pos),
                    }
                }
                b'!' => {
                    if self.peek_next() == Some(b'=') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::Ne,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        self.pos += 1;
                        Token {
                            kind: TokenKind::Bang,
                            span: Span::new(start, self.pos),
                        }
                    }
                }
                b'=' => {
                    if self.peek_next() == Some(b'=') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::Eq,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        return Err(Error::Parse {
                            span: Span::new(start, start + 1),
                            message: "unexpected '='; use '==' for equality (assignment is not supported)".to_string(),
                        });
                    }
                }
                b'<' => {
                    if self.peek_next() == Some(b'=') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::Le,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        self.pos += 1;
                        Token {
                            kind: TokenKind::Lt,
                            span: Span::new(start, self.pos),
                        }
                    }
                }
                b'>' => {
                    if self.peek_next() == Some(b'=') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::Ge,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        self.pos += 1;
                        Token {
                            kind: TokenKind::Gt,
                            span: Span::new(start, self.pos),
                        }
                    }
                }
                b'&' => {
                    if self.peek_next() == Some(b'&') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::And,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        return Err(Error::Parse {
                            span: Span::new(start, start + 1),
                            message: "unexpected '&'; use '&&' for logical AND".to_string(),
                        });
                    }
                }
                b'|' => {
                    if self.peek_next() == Some(b'|') {
                        self.pos += 2;
                        Token {
                            kind: TokenKind::Or,
                            span: Span::new(start, self.pos),
                        }
                    } else {
                        return Err(Error::Parse {
                            span: Span::new(start, start + 1),
                            message: "unexpected '|'; use '||' for logical OR".to_string(),
                        });
                    }
                }
                b'"' => self.lex_string()?,
                b'@' => self.lex_symbol()?,
                b'0'..=b'9' => self.lex_number()?,
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.lex_ident(),
                _ => {
                    let ch_len = self.source[start..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                    return Err(Error::Parse {
                        span: Span::new(start, start + ch_len),
                        message: format!(
                            "unexpected character {:?}",
                            &self.source[start..start + ch_len]
                        ),
                    });
                }
            };
            tokens.push(token);
        }
    }

    fn lex_string(&mut self) -> Result<Token<'a>> {
        let start = self.pos;
        self.pos += 1; // consume opening '"'
        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(Token {
                        kind: TokenKind::Str(out),
                        span: Span::new(start, self.pos),
                    });
                }
                b'\\' => {
                    let esc_start = self.pos;
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(Error::Parse {
                            span: Span::new(start, self.pos),
                            message: "unterminated string literal".to_string(),
                        });
                    };
                    let decoded = match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        _ => {
                            let ch_len = self.source[self.pos..]
                                .chars()
                                .next()
                                .map_or(1, char::len_utf8);
                            return Err(Error::Parse {
                                span: Span::new(esc_start, self.pos + ch_len),
                                message: format!(
                                    "unsupported escape sequence '\\{}'",
                                    &self.source[self.pos..self.pos + ch_len]
                                ),
                            });
                        }
                    };
                    self.pos += 1;
                    out.push(decoded);
                }
                b'\n' | b'\r' => {
                    return Err(Error::Parse {
                        span: Span::new(start, self.pos),
                        message: "unterminated string literal before newline".to_string(),
                    });
                }
                _ => {
                    let Some(ch) = self.source[self.pos..].chars().next() else {
                        break;
                    };
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }
        Err(Error::Parse {
            span: Span::new(start, self.pos),
            message: "unterminated string literal".to_string(),
        })
    }

    fn lex_number(&mut self) -> Result<Token<'a>> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let mut is_float = false;

        if self.peek() == Some(b'.') && matches!(self.peek_next(), Some(b'0'..=b'9')) {
            is_float = true;
            self.pos += 1; // consume '.'
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_digits_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_digits_start {
                return Err(Error::Parse {
                    span: Span::new(start, self.pos),
                    message: "expected digits in float exponent".to_string(),
                });
            }
        }

        if matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'.')) {
            return Err(Error::Parse {
                span: Span::new(start, self.pos + 1),
                message: "invalid numeric literal".to_string(),
            });
        }

        let slice = &self.source[start..self.pos];
        let span = Span::new(start, self.pos);
        if is_float {
            let parsed = slice.parse::<f64>().map_err(|_| Error::Parse {
                span,
                message: format!("invalid float literal '{slice}'"),
            })?;
            let finite = FiniteF64::new(parsed).map_err(|_| Error::Parse {
                span,
                message: format!("float literal '{slice}' overflows finite 64-bit range"),
            })?;
            Ok(Token {
                kind: TokenKind::Float(finite),
                span,
            })
        } else {
            Ok(Token {
                kind: TokenKind::Int(slice),
                span,
            })
        }
    }

    fn lex_symbol(&mut self) -> Result<Token<'a>> {
        let start = self.pos;
        self.pos += 1; // consume '@'
        let ident_start = self.pos;
        if !matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')) {
            return Err(Error::Parse {
                span: Span::new(start, self.pos),
                message: "expected identifier after '@' in symbol literal".to_string(),
            });
        }
        while matches!(
            self.peek(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        let slice = &self.source[ident_start..self.pos];
        Ok(Token {
            kind: TokenKind::Symbol(slice),
            span: Span::new(start, self.pos),
        })
    }

    fn lex_ident(&mut self) -> Token<'a> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        let slice = &self.source[start..self.pos];
        let kind = match slice {
            "true" => TokenKind::Bool(true),
            "false" => TokenKind::Bool(false),
            "null" => TokenKind::Null,
            _ => TokenKind::Ident(slice),
        };
        Token {
            kind,
            span: Span::new(start, self.pos),
        }
    }
}

// ---------------------------------------------------------------------------
// Recursive-descent parser (bounded by ParseLimits)
// ---------------------------------------------------------------------------

struct Parser<'a, 'i> {
    tokens: Vec<Token<'a>>,
    pos: usize,
    interner: &'i mut Interner,
    limits: ParseLimits,
    nodes: Vec<Node>,
    depth: usize,
}

impl<'a> Parser<'a, '_> {
    fn peek(&self) -> &Token<'a> {
        &self.tokens[self.pos]
    }

    fn advance(&mut self) -> Token<'a> {
        let tok = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn push_node(&mut self, kind: NodeKind, span: Span) -> Result<NodeId> {
        if self.nodes.len() >= self.limits.max_ast_nodes {
            return Err(Error::LimitExceeded {
                kind: LimitKind::AstNodes,
                limit: self.limits.max_ast_nodes,
                span: Some(span),
            });
        }
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node { kind, span });
        Ok(id)
    }

    fn enter_depth(&mut self, span: Span) -> Result<()> {
        self.depth += 1;
        if self.depth > self.limits.max_depth {
            return Err(Error::LimitExceeded {
                kind: LimitKind::NestingDepth,
                limit: self.limits.max_depth,
                span: Some(span),
            });
        }
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth -= 1;
    }

    fn parse_or(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_and()?;
        while self.peek().kind == TokenKind::Or {
            self.advance();
            let rhs = self.parse_and()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op: BinOp::Or,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_equality()?;
        while self.peek().kind == TokenKind::And {
            self.advance();
            let rhs = self.parse_equality()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op: BinOp::And,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_equality(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_comparison()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Eq => BinOp::Eq,
                TokenKind::Ne => BinOp::Ne,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_comparison()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_comparison(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_term()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Le => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::Ge => BinOp::Ge,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_term()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_factor()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_factor()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_factor(&mut self) -> Result<NodeId> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            let span = Span::new(self.nodes[lhs.0].span.start, self.nodes[rhs.0].span.end);
            lhs = self.push_node(
                NodeKind::Binary {
                    op,
                    left: lhs,
                    right: rhs,
                },
                span,
            )?;
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<NodeId> {
        match self.peek().kind {
            TokenKind::Bang => {
                let op_tok = self.advance();
                self.enter_depth(op_tok.span)?;
                let operand = self.parse_unary();
                self.leave_depth();
                let operand = operand?;
                let span = Span::new(op_tok.span.start, self.nodes[operand.0].span.end);
                self.push_node(
                    NodeKind::Unary {
                        op: UnaryOp::Not,
                        operand,
                    },
                    span,
                )
            }
            TokenKind::Minus => {
                let op_tok = self.advance();
                // Allow exact i64::MIN literal (-9223372036854775808) without
                // overflowing intermediate positive i64 parsing.
                if let TokenKind::Int("9223372036854775808") = self.peek().kind {
                    let num_tok = self.advance();
                    let span = Span::new(op_tok.span.start, num_tok.span.end);
                    return self.push_node(NodeKind::Literal(Value::Int(i64::MIN)), span);
                }
                self.enter_depth(op_tok.span)?;
                let operand = self.parse_unary();
                self.leave_depth();
                let operand = operand?;
                let span = Span::new(op_tok.span.start, self.nodes[operand.0].span.end);
                self.push_node(
                    NodeKind::Unary {
                        op: UnaryOp::Neg,
                        operand,
                    },
                    span,
                )
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<NodeId> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Null => self.push_node(NodeKind::Literal(Value::Null), tok.span),
            TokenKind::Bool(b) => self.push_node(NodeKind::Literal(Value::Bool(b)), tok.span),
            TokenKind::Int(raw) => {
                let value = raw.parse::<i64>().map_err(|_| Error::Parse {
                    span: tok.span,
                    message: format!("integer literal '{raw}' out of 64-bit signed range"),
                })?;
                self.push_node(NodeKind::Literal(Value::Int(value)), tok.span)
            }
            TokenKind::Float(f) => self.push_node(NodeKind::Literal(Value::Float(f)), tok.span),
            TokenKind::Str(s) => self.push_node(NodeKind::Literal(Value::Str(s)), tok.span),
            TokenKind::Symbol(name) => {
                let id = self.interner.try_intern(name)?;
                self.push_node(NodeKind::SymbolLit(id), tok.span)
            }
            TokenKind::LParen => {
                self.enter_depth(tok.span)?;
                let inner = self.parse_or();
                self.leave_depth();
                let inner = inner?;
                if self.peek().kind != TokenKind::RParen {
                    return Err(Error::Parse {
                        span: self.peek().span,
                        message: format!(
                            "expected ')' to close parenthesized expression, found {}",
                            self.peek().kind.describe()
                        ),
                    });
                }
                self.advance();
                Ok(inner)
            }
            TokenKind::Ident(name) => {
                if self.peek().kind == TokenKind::LParen {
                    self.parse_call(name, tok.span)
                } else {
                    let id = self.interner.try_intern(name)?;
                    self.push_node(NodeKind::Var(id), tok.span)
                }
            }
            other => Err(Error::Parse {
                span: tok.span,
                message: format!("expected expression, found {}", other.describe()),
            }),
        }
    }

    fn parse_call(&mut self, name: &str, name_span: Span) -> Result<NodeId> {
        let func = match name {
            "min" => BuiltinFn::Min,
            "max" => BuiltinFn::Max,
            "clamp" => BuiltinFn::Clamp,
            "abs" => BuiltinFn::Abs,
            "count_true" => BuiltinFn::CountTrue,
            _ => {
                return Err(Error::Parse {
                    span: name_span,
                    message: format!(
                        "unknown function '{name}'; only min, max, clamp, abs, count_true are allowed"
                    ),
                });
            }
        };

        let lparen = self.advance();
        self.enter_depth(lparen.span)?;
        let mut args = Vec::new();
        let result = (|| {
            if self.peek().kind != TokenKind::RParen {
                loop {
                    args.push(self.parse_or()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            if self.peek().kind != TokenKind::RParen {
                return Err(Error::Parse {
                    span: self.peek().span,
                    message: format!(
                        "expected ')' or ',' in call to '{}', found {}",
                        func.name(),
                        self.peek().kind.describe()
                    ),
                });
            }
            let rparen = self.advance();
            Ok(rparen.span)
        })();
        self.leave_depth();
        let close_span = result?;

        let call_span = Span::new(name_span.start, close_span.end);
        if let Some(expected) = func.arity() {
            if args.len() != expected {
                return Err(Error::Parse {
                    span: call_span,
                    message: format!(
                        "function '{}' expects {} argument(s), found {}",
                        func.name(),
                        expected,
                        args.len()
                    ),
                });
            }
        } else if args.len() < func.min_arity() {
            return Err(Error::Parse {
                span: call_span,
                message: format!(
                    "function '{}' expects at least {} argument(s), found {}",
                    func.name(),
                    func.min_arity(),
                    args.len()
                ),
            });
        }
        self.push_node(NodeKind::Call { func, args }, call_span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval_str(src: &str, vars: &[(&str, Value)]) -> Result<Value> {
        let mut interner = Interner::new();
        let mut map = HashMap::new();
        for (name, val) in vars {
            let id = interner.intern(name);
            map.insert(id, val.clone());
        }
        let expr = Expr::parse(src, &mut interner)?;
        expr.eval(&map)
    }

    #[test]
    fn precedence_and_parentheses() {
        assert_eq!(eval_str("2 + 3 * 4", &[]), Ok(Value::Int(14)));
        assert_eq!(eval_str("(2 + 3) * 4", &[]), Ok(Value::Int(20)));
        assert_eq!(eval_str("10 - 3 - 2", &[]), Ok(Value::Int(5)));
        assert_eq!(
            eval_str("true || false && false", &[]),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            eval_str("(true || false) && false", &[]),
            Ok(Value::Bool(false))
        );
        // Equality binds looser than ordering so `true == 1 < 2` works.
        assert_eq!(eval_str("true == 1 < 2", &[]), Ok(Value::Bool(true)));
        assert_eq!(eval_str("1 < 2 == true", &[]), Ok(Value::Bool(true)));
        assert_eq!(
            eval_str("!false && -3 + 5 == 2", &[]),
            Ok(Value::Bool(true))
        );
    }

    #[test]
    fn negative_integer_division_and_remainder_truncate_toward_zero() {
        assert_eq!(eval_str("-7 / 2", &[]), Ok(Value::Int(-3)));
        assert_eq!(eval_str("-7 % 2", &[]), Ok(Value::Int(-1)));
        assert_eq!(eval_str("7 / -2", &[]), Ok(Value::Int(-3)));
        assert_eq!(eval_str("7 % -2", &[]), Ok(Value::Int(1)));
        assert_eq!(eval_str("-7 / -2", &[]), Ok(Value::Int(3)));
        assert_eq!(eval_str("-7 % -2", &[]), Ok(Value::Int(-1)));
    }

    #[test]
    fn checked_overflow_and_division_by_zero() {
        assert_eq!(eval_str("10 / 0", &[]), Err(Error::DivisionByZero));
        assert_eq!(eval_str("10 % 0", &[]), Err(Error::DivisionByZero));
        assert_eq!(eval_str("10.0 / 0.0", &[]), Err(Error::DivisionByZero));
        assert_eq!(eval_str("10.0 % 0", &[]), Err(Error::DivisionByZero));

        assert_eq!(
            eval_str("9223372036854775807 + 1", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(
            eval_str("-9223372036854775808 - 1", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(
            eval_str("-9223372036854775808 / -1", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(
            eval_str("-9223372036854775808 % -1", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(
            eval_str("-(-9223372036854775808)", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(
            eval_str("abs(-9223372036854775808)", &[]),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(eval_str("1e308 * 10.0", &[]), Err(Error::NonFiniteFloat));
    }

    #[test]
    fn strict_typing_and_short_circuit() {
        assert_eq!(
            eval_str("false && unknown_var", &[]),
            Ok(Value::Bool(false))
        );
        assert_eq!(eval_str("true || unknown_var", &[]), Ok(Value::Bool(true)));
        assert!(matches!(
            eval_str("true && unknown_var", &[]),
            Err(Error::UnknownVariable { .. })
        ));
        assert!(matches!(
            eval_str("1 && true", &[]),
            Err(Error::TypeMismatch { .. })
        ));
        assert!(matches!(
            eval_str("!1", &[]),
            Err(Error::TypeMismatch { .. })
        ));
        assert!(matches!(
            eval_str("\"a\" + \"b\"", &[]),
            Err(Error::TypeMismatch { .. })
        ));
        assert_eq!(
            eval_str("\"hello\\nworld\" == \"hello\\nworld\"", &[]),
            Ok(Value::Bool(true))
        );
        assert_eq!(eval_str("2 == 2.0", &[]), Ok(Value::Bool(true)));
        assert_eq!(eval_str("2 < 2.5", &[]), Ok(Value::Bool(true)));
        assert_eq!(eval_str("100 * 1.5", &[]), Ok(Value::float(150.0).unwrap()));
    }

    #[test]
    fn builtins_and_clamp_validation() {
        assert_eq!(eval_str("abs(-42)", &[]), Ok(Value::Int(42)));
        assert_eq!(eval_str("abs(-2.5)", &[]), Ok(Value::float(2.5).unwrap()));
        assert_eq!(eval_str("min(3, 7)", &[]), Ok(Value::Int(3)));
        assert_eq!(eval_str("max(3, 7.5)", &[]), Ok(Value::float(7.5).unwrap()));
        assert_eq!(eval_str("clamp(15, 0, 10)", &[]), Ok(Value::Int(10)));
        assert_eq!(eval_str("clamp(-5, 0, 10)", &[]), Ok(Value::Int(0)));
        assert_eq!(eval_str("clamp(5, 0, 10)", &[]), Ok(Value::Int(5)));
        assert_eq!(
            eval_str("clamp(5, 0.0, 10)", &[]),
            Ok(Value::float(5.0).unwrap())
        );
        assert!(matches!(
            eval_str("clamp(5, 10, 0)", &[]),
            Err(Error::InvalidArgument { .. })
        ));
    }

    #[test]
    fn ast_inspection_lists_unique_referenced_vars_in_order() {
        let mut interner = Interner::new();
        let expr = Expr::parse(
            "gold >= cost && (morale > 50 || gold > 1000)",
            &mut interner,
        )
        .unwrap();
        let vars = expr.referenced_vars();
        let resolved: Vec<&str> = vars
            .iter()
            .map(|id| interner.resolve(*id).unwrap())
            .collect();
        assert_eq!(resolved, vec!["gold", "cost", "morale"]);
        assert!(!expr.nodes().is_empty());
    }

    #[test]
    fn eval_bool_enforces_strict_bool() {
        let mut interner = Interner::new();
        let map: HashMap<Id, Value> = HashMap::new();
        let ok_expr = Expr::parse("1 < 2", &mut interner).unwrap();
        assert_eq!(ok_expr.eval_bool(&map), Ok(true));

        let bad_expr = Expr::parse("1 + 2", &mut interner).unwrap();
        assert!(matches!(
            bad_expr.eval_bool(&map),
            Err(Error::TypeMismatch { .. })
        ));
    }

    #[test]
    fn neg_zero_normalization_utf8_strings_and_short_circuit_div_zero() {
        let neg_zero = eval_str("-0.0", &[]).unwrap();
        let pos_zero = eval_str("0.0", &[]).unwrap();
        assert_eq!(neg_zero, pos_zero);
        assert_eq!(neg_zero.state_hash(), pos_zero.state_hash());

        assert_eq!(
            eval_str(r#""caf\t\r\n\"\\""#, &[]),
            Ok(Value::Str("caf\t\r\n\"\\".to_string()))
        );
        assert_eq!(eval_str(r#""café" == "café""#, &[]), Ok(Value::Bool(true)));
        assert_eq!(
            eval_str("false && (1 / 0 == 0)", &[]),
            Ok(Value::Bool(false))
        );
        assert_eq!(eval_str("true || (1 / 0 == 0)", &[]), Ok(Value::Bool(true)));
    }

    #[test]
    fn count_true_and_symbol_literals() {
        assert_eq!(eval_str("count_true(true)", &[]), Ok(Value::Int(1)));
        assert_eq!(eval_str("count_true(false)", &[]), Ok(Value::Int(0)));
        assert_eq!(
            eval_str("count_true(true, false, 1 < 2, 3 == 4, !false)", &[]),
            Ok(Value::Int(3))
        );
        assert!(matches!(
            eval_str("count_true()", &[]),
            Err(Error::Parse { .. })
        ));
        assert!(matches!(
            eval_str("count_true(true, 1)", &[]),
            Err(Error::TypeMismatch {
                expected: "Bool",
                found: "Int",
                ..
            })
        ));

        let mut interner = Interner::new();
        let loc_var = interner.intern("location");
        let market_id = interner.intern("market");
        let harbor_id = interner.intern("harbor");

        let expr =
            Expr::parse("location == @market && location != @harbor", &mut interner).unwrap();
        assert_eq!(expr.referenced_vars(), vec![loc_var]);
        assert_eq!(expr.referenced_symbols(), vec![market_id, harbor_id]);

        let mut vars = HashMap::new();
        vars.insert(loc_var, Value::id(market_id).unwrap());
        assert_eq!(expr.eval_bool(&vars), Ok(true));

        // Comparing Id variable against Int literal is TypeMismatch.
        let bad_cmp = Expr::parse("location == 1", &mut interner).unwrap();
        assert!(matches!(
            bad_cmp.eval(&vars),
            Err(Error::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            })
        ));

        // Comparing @market against Int literal is TypeMismatch.
        let bad_sym_cmp = Expr::parse("@market == 1", &mut interner).unwrap();
        assert!(matches!(
            bad_sym_cmp.eval(&vars),
            Err(Error::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            })
        ));
    }

    #[test]
    fn eval_rejects_invalid_id_in_literal_and_var_branches() {
        let empty: HashMap<Id, Value> = HashMap::new();

        // Crafted AST with NodeKind::Literal(Value::Id(Id::INVALID)) standalone.
        let lit_invalid = Expr {
            nodes: vec![Node {
                kind: NodeKind::Literal(Value::Id(Id::INVALID)),
                span: Span::point(0),
            }],
            root: NodeId(0),
        };
        assert!(matches!(
            lit_invalid.eval(&empty),
            Err(Error::InvalidArgument { .. })
        ));

        // Crafted AST comparing Literal(Value::Id(Id::INVALID)) == Null.
        let lit_invalid_eq_null = Expr {
            nodes: vec![
                Node {
                    kind: NodeKind::Literal(Value::Id(Id::INVALID)),
                    span: Span::point(0),
                },
                Node {
                    kind: NodeKind::Literal(Value::Null),
                    span: Span::point(0),
                },
                Node {
                    kind: NodeKind::Binary {
                        op: BinOp::Eq,
                        left: NodeId(0),
                        right: NodeId(1),
                    },
                    span: Span::point(0),
                },
            ],
            root: NodeId(2),
        };
        assert!(matches!(
            lit_invalid_eq_null.eval(&empty),
            Err(Error::InvalidArgument { .. })
        ));

        // NodeKind::Var resolving to Value::Id(Id::INVALID).
        let mut interner = Interner::new();
        let var_id = interner.intern("bad_loc");
        let mut vars = HashMap::new();
        vars.insert(var_id, Value::Id(Id::INVALID));

        for src in [
            "bad_loc",
            "bad_loc == null",
            "null == bad_loc",
            "bad_loc == @market",
        ] {
            let expr = Expr::parse(src, &mut interner).unwrap();
            assert!(
                matches!(expr.eval(&vars), Err(Error::InvalidArgument { .. })),
                "expected InvalidArgument for {src:?}"
            );
        }
    }
}
