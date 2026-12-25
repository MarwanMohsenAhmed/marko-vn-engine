//! Expressions as data (vn-core): AST, evaluator, and a small
//! recursive-descent parser for the engine's own expression syntax.
//!
//! Expressions are data, not closures, so programs stay serializable
//! and a transpiler can emit them directly. Evaluation keeps the
//! Python-flavoured semantics the existing WTS content was
//! transpiled against (bool is an int, `and`/`or` return values,
//! division by zero yields 0) — documented per operator below.
//!
//! The parser accepts: literals (int, float, "str"/'str', true,
//! false, null/None), dotted variable names (`states.env.day`),
//! `not`/`-`, `and`/`or`, comparisons, `in`, arithmetic
//! `+ - * / % **`, bitwise `& | ^ << >>`, parentheses, and the
//! Python conditional `then if cond else otherwise`. The legacy
//! Ren'Py loader keeps its own wider Python-ish parser for now and
//! emits this same AST; new content should use [`parse`].

use crate::error::{Error, Result};
use crate::value::{Value, Variables};

/// A script expression. Deliberately small: literals, variables,
/// comparison, boolean logic and integer arithmetic (plus string
/// concatenation via `Add`). No function calls — named game systems
/// belong in plugins/effects, not in the condition language (the
/// loader turns unmodelled calls/subscripts into synthetic
/// variables with type-hinted defaults instead).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Literal(Value),
    Var(String),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
    Ne(Box<Expr>, Box<Expr>),
    Lt(Box<Expr>, Box<Expr>),
    Le(Box<Expr>, Box<Expr>),
    Gt(Box<Expr>, Box<Expr>),
    Ge(Box<Expr>, Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Mod(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    BitAnd(Box<Expr>, Box<Expr>),
    BitOr(Box<Expr>, Box<Expr>),
    BitXor(Box<Expr>, Box<Expr>),
    Shl(Box<Expr>, Box<Expr>),
    Shr(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    /// `then if cond else otherwise` (Python conditional expression)
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `needle in haystack`: substring / collection-repr membership
    In(Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn int(n: i64) -> Self { Expr::Literal(Value::Int(n)) }
    pub fn bool_(b: bool) -> Self { Expr::Literal(Value::Bool(b)) }
    pub fn str_(s: impl Into<String>) -> Self { Expr::Literal(Value::Str(s.into())) }
    pub fn var(name: impl Into<String>) -> Self { Expr::Var(name.into()) }

    pub fn not(self) -> Self { Expr::Not(Box::new(self)) }
    pub fn and(self, rhs: Expr) -> Self { Expr::And(Box::new(self), Box::new(rhs)) }
    pub fn or(self, rhs: Expr) -> Self { Expr::Or(Box::new(self), Box::new(rhs)) }
    pub fn eq(self, rhs: Expr) -> Self { Expr::Eq(Box::new(self), Box::new(rhs)) }
    pub fn ne(self, rhs: Expr) -> Self { Expr::Ne(Box::new(self), Box::new(rhs)) }
    pub fn lt(self, rhs: Expr) -> Self { Expr::Lt(Box::new(self), Box::new(rhs)) }
    pub fn le(self, rhs: Expr) -> Self { Expr::Le(Box::new(self), Box::new(rhs)) }
    pub fn gt(self, rhs: Expr) -> Self { Expr::Gt(Box::new(self), Box::new(rhs)) }
    pub fn ge(self, rhs: Expr) -> Self { Expr::Ge(Box::new(self), Box::new(rhs)) }
    pub fn add(self, rhs: Expr) -> Self { Expr::Add(Box::new(self), Box::new(rhs)) }
    pub fn sub(self, rhs: Expr) -> Self { Expr::Sub(Box::new(self), Box::new(rhs)) }
    pub fn mul(self, rhs: Expr) -> Self { Expr::Mul(Box::new(self), Box::new(rhs)) }
    pub fn modulo(self, rhs: Expr) -> Self { Expr::Mod(Box::new(self), Box::new(rhs)) }
    pub fn div(self, rhs: Expr) -> Self { Expr::Div(Box::new(self), Box::new(rhs)) }

    pub fn eval(&self, vars: &Variables) -> Result<Value> {
        match self {
            Expr::Literal(v) => Ok(v.clone()),
            Expr::Var(name) => Ok(vars.require(name)?.clone()),
            Expr::Not(e) => Ok(Value::Bool(!e.eval(vars)?.truthy()?)),
            Expr::Neg(e) => {
                let n = int_of(&e.eval(vars)?)?;
                Ok(Value::Int(n.checked_neg().ok_or(Error::Overflow)?))
            }
            // Short-circuiting with Python value semantics:
            // `a and b` is a when falsy else b; `a or b` is a when
            // truthy else b (so `x = name or "default"` works).
            // Condition contexts go through truthy() either way.
            Expr::And(a, b) => {
                let a = a.eval(vars)?;
                if !a.truthy()? {
                    return Ok(a);
                }
                b.eval(vars)
            }
            Expr::Or(a, b) => {
                let a = a.eval(vars)?;
                if a.truthy()? {
                    return Ok(a);
                }
                b.eval(vars)
            }
            Expr::Eq(a, b) => Ok(Value::Bool(values_eq(&a.eval(vars)?, &b.eval(vars)?))),
            Expr::Ne(a, b) => Ok(Value::Bool(!values_eq(&a.eval(vars)?, &b.eval(vars)?))),
            Expr::Lt(a, b) => Ok(Value::Bool(cmp(a, b, vars)? == std::cmp::Ordering::Less)),
            Expr::Le(a, b) => Ok(Value::Bool(cmp(a, b, vars)? != std::cmp::Ordering::Greater)),
            Expr::Gt(a, b) => Ok(Value::Bool(cmp(a, b, vars)? == std::cmp::Ordering::Greater)),
            Expr::Ge(a, b) => Ok(Value::Bool(cmp(a, b, vars)? != std::cmp::Ordering::Less)),
            Expr::Add(a, b) => {
                let (a, b) = (a.eval(vars)?, b.eval(vars)?);
                match (&a, &b) {
                    (Value::Str(x), Value::Str(y)) => Ok(Value::Str(format!("{x}{y}"))),
                    (Value::List(x), Value::List(y)) => {
                        let mut out = x.clone();
                        out.extend(y.iter().cloned());
                        Ok(Value::List(out))
                    }
                    (Value::Float(_), _) | (_, Value::Float(_)) => {
                        Ok(Value::Float(a.as_float()? + b.as_float()?))
                    }
                    _ => Ok(Value::Int(
                        int_of(&a)?
                            .checked_add(int_of(&b)?)
                            .ok_or(Error::Overflow)?,
                    )),
                }
            }
            Expr::Sub(a, b) => arith(a, b, vars, i64::checked_sub),
            Expr::Mul(a, b) => {
                // Python string/list repetition: "x" * 3
                let (a, b) = (a.eval(vars)?, b.eval(vars)?);
                match (&a, &b) {
                    (Value::Str(s), Value::Int(n)) | (Value::Int(n), Value::Str(s))
                        if *n >= 0 && *n <= 10_000 =>
                    {
                        Ok(Value::Str(s.repeat(*n as usize)))
                    }
                    _ => Ok(Value::Int(
                        int_of(&a)?
                            .checked_mul(int_of(&b)?)
                            .ok_or(Error::Overflow)?,
                    )),
                }
            }
            Expr::Max(a, b) => Ok(Value::Int(
                int_of(&a.eval(vars)?)?.max(int_of(&b.eval(vars)?)?),
            )),
            Expr::Min(a, b) => Ok(Value::Int(
                int_of(&a.eval(vars)?)?.min(int_of(&b.eval(vars)?)?),
            )),
            // Division/modulo by zero yield 0 rather than an error
            // frame: transpiled conditions divide by counters that
            // are still at their hinted default 0.
            Expr::Mod(a, b) => {
                let (x, y) = (int_of(&a.eval(vars)?)?, int_of(&b.eval(vars)?)?);
                if y == 0 { return Ok(Value::Int(0)); }
                Ok(Value::Int(x.rem_euclid(y)))
            }
            Expr::Div(a, b) => {
                let (x, y) = (int_of(&a.eval(vars)?)?, int_of(&b.eval(vars)?)?);
                if y == 0 { return Ok(Value::Int(0)); }
                Ok(Value::Int(x / y))
            }
            Expr::Pow(a, b) => {
                let (x, y) = (int_of(&a.eval(vars)?)?, int_of(&b.eval(vars)?)?);
                if y < 0 { return Ok(Value::Int(0)); }
                Ok(Value::Int(
                    x.checked_pow(y as u32).ok_or(Error::Overflow)?,
                ))
            }
            Expr::BitAnd(a, b) => arith(a, b, vars, |x, y| Some(x & y)),
            Expr::BitOr(a, b) => arith(a, b, vars, |x, y| Some(x | y)),
            Expr::BitXor(a, b) => arith(a, b, vars, |x, y| Some(x ^ y)),
            Expr::Shl(a, b) => arith(a, b, vars, |x, y| {
                u32::try_from(y).ok().and_then(|s| x.checked_shl(s))
            }),
            Expr::Shr(a, b) => arith(a, b, vars, |x, y| {
                u32::try_from(y).ok().and_then(|s| x.checked_shr(s))
            }),
            Expr::If(cond, then, otherwise) => {
                if cond.eval(vars)?.truthy()? {
                    then.eval(vars)
                } else {
                    otherwise.eval(vars)
                }
            }
            Expr::In(needle, haystack) => {
                let (needle, haystack) = (needle.eval(vars)?, haystack.eval(vars)?);
                Ok(Value::Bool(match (&needle, &haystack) {
                    (Value::Str(n), Value::Str(h)) => {
                        // plain substring, or element of a
                        // collection-repr string: ["a", "b"]
                        h.contains(n.as_str())
                            || h.contains(&format!("{:?}", n))
                    }
                    (Value::Int(n), Value::Str(h)) => {
                        h.split(|c: char| !c.is_ascii_digit() && c != '-')
                            .any(|part| part.parse::<i64>() == Ok(*n))
                    }
                    (_, Value::List(items)) => items.iter().any(|item| item == &needle),
                    (Value::Str(k), Value::Map(map)) => map.contains_key(k),
                    _ => false,
                }))
            }
        }
    }

    pub fn eval_bool(&self, vars: &Variables) -> Result<bool> {
        self.eval(vars)?.truthy()
    }
}

/// Python bool is an int subtype: True == 1, True + 1 == 2.
fn int_of(v: &Value) -> Result<i64> {
    match v {
        Value::Int(n) => Ok(*n),
        Value::Float(f) => Ok(*f as i64),
        Value::Bool(b) => Ok(*b as i64),
        other => Err(Error::TypeMismatch { expected: "int", got: other.type_name() }),
    }
}

fn values_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(x), Value::Int(y)) | (Value::Int(y), Value::Bool(x)) => {
            *x as i64 == *y
        }
        _ => a == b,
    }
}

fn cmp(a: &Expr, b: &Expr, vars: &Variables) -> Result<std::cmp::Ordering> {
    let (a, b) = (a.eval(vars)?, b.eval(vars)?);
    match (&a, &b) {
        (Value::Str(x), Value::Str(y)) => Ok(x.cmp(y)),
        (Value::Float(_), _) | (_, Value::Float(_)) => {
            Ok(a.as_float()?.total_cmp(&b.as_float()?))
        }
        _ => Ok(int_of(&a)?.cmp(&int_of(&b)?)),
    }
}

fn arith(
    a: &Expr,
    b: &Expr,
    vars: &Variables,
    op: fn(i64, i64) -> Option<i64>,
) -> Result<Value> {
    let x = int_of(&a.eval(vars)?)?;
    let y = int_of(&b.eval(vars)?)?;
    Ok(Value::Int(op(x, y).ok_or(Error::Overflow)?))
}


// ------------------------------------------------------------------ parser

/// Parse one expression in the engine's own syntax (see module docs).
/// Returns [`Error::Parse`] with the byte offset on failure; never
/// panics on malformed input.
pub fn parse(src: &str) -> Result<Expr> {
    let mut p = Parser { chars: src.chars().collect(), pos: 0 };
    let expr = p.conditional()?;
    p.skip_ws();
    if p.pos != p.chars.len() {
        return Err(p.err("trailing input"));
    }
    Ok(expr)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn err(&self, what: &str) -> Error {
        Error::Parse(format!("{what} at offset {}", self.pos))
    }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).copied() }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() { self.pos += 1; }
        c
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) { self.pos += 1; }
    }
    /// Consume a keyword if it stands alone (not part of an identifier).
    fn keyword(&mut self, kw: &str) -> bool {
        self.skip_ws();
        let rest: String = self.chars[self.pos..].iter().collect();
        if let Some(tail) = rest.strip_prefix(kw) {
            if tail.chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_')) {
                self.pos += kw.len();
                return true;
            }
        }
        false
    }
    fn eat(&mut self, s: &str) -> bool {
        self.skip_ws();
        let rest: String = self.chars[self.pos..].iter().collect();
        if rest.starts_with(s) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }

    fn conditional(&mut self) -> Result<Expr> {
        let then = self.or_expr()?;
        if self.keyword("if") {
            let cond = self.or_expr()?;
            if !self.keyword("else") {
                return Err(self.err("expected else in conditional"));
            }
            let otherwise = self.conditional()?;
            return Ok(Expr::If(Box::new(cond), Box::new(then), Box::new(otherwise)));
        }
        Ok(then)
    }
    fn or_expr(&mut self) -> Result<Expr> {
        let mut lhs = self.and_expr()?;
        while self.keyword("or") {
            lhs = lhs.or(self.and_expr()?);
        }
        Ok(lhs)
    }
    fn and_expr(&mut self) -> Result<Expr> {
        let mut lhs = self.not_expr()?;
        while self.keyword("and") {
            lhs = lhs.and(self.not_expr()?);
        }
        Ok(lhs)
    }
    fn not_expr(&mut self) -> Result<Expr> {
        if self.keyword("not") {
            // `x not in y` is handled in comparison(); a leading
            // `not` here is plain negation.
            return Ok(self.not_expr()?.not());
        }
        self.comparison()
    }
    fn comparison(&mut self) -> Result<Expr> {
        let lhs = self.bitwise()?;
        for (op, make) in [
            ("==", Expr::eq as fn(Expr, Expr) -> Expr),
            ("!=", Expr::ne),
            ("<=", Expr::le),
            (">=", Expr::ge),
            ("<", Expr::lt),
            (">", Expr::gt),
        ] {
            if self.eat(op) {
                return Ok(make(lhs, self.bitwise()?));
            }
        }
        if self.keyword("in") {
            return Ok(Expr::In(Box::new(lhs), Box::new(self.bitwise()?)));
        }
        Ok(lhs)
    }
    fn bitwise(&mut self) -> Result<Expr> {
        let mut lhs = self.additive()?;
        loop {
            if self.eat("<<") {
                lhs = Expr::Shl(Box::new(lhs), Box::new(self.additive()?));
            } else if self.eat(">>") {
                lhs = Expr::Shr(Box::new(lhs), Box::new(self.additive()?));
            } else if self.eat("&") {
                lhs = Expr::BitAnd(Box::new(lhs), Box::new(self.additive()?));
            } else if self.eat("|") {
                lhs = Expr::BitOr(Box::new(lhs), Box::new(self.additive()?));
            } else if self.eat("^") {
                lhs = Expr::BitXor(Box::new(lhs), Box::new(self.additive()?));
            } else {
                return Ok(lhs);
            }
        }
    }
    fn additive(&mut self) -> Result<Expr> {
        let mut lhs = self.term()?;
        loop {
            if self.eat("+") {
                lhs = lhs.add(self.term()?);
            } else if self.eat("-") {
                lhs = lhs.sub(self.term()?);
            } else {
                return Ok(lhs);
            }
        }
    }
    fn term(&mut self) -> Result<Expr> {
        let mut lhs = self.power()?;
        loop {
            if self.eat("**") {
                lhs = Expr::Pow(Box::new(lhs), Box::new(self.power()?));
            } else if self.eat("*") {
                lhs = lhs.mul(self.power()?);
            } else if self.eat("//") || self.eat("/") {
                lhs = lhs.div(self.power()?);
            } else if self.eat("%") {
                lhs = lhs.modulo(self.power()?);
            } else {
                return Ok(lhs);
            }
        }
    }
    fn power(&mut self) -> Result<Expr> {
        self.unary()
    }
    fn unary(&mut self) -> Result<Expr> {
        if self.eat("-") {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        self.atom()
    }
    fn atom(&mut self) -> Result<Expr> {
        self.skip_ws();
        match self.peek() {
            Some('(') => {
                self.bump();
                let inner = self.conditional()?;
                if !self.eat(")") {
                    return Err(self.err("expected )"));
                }
                Ok(inner)
            }
            Some('"' | '\'') => Ok(Expr::str_(self.string()?)),
            Some(c) if c.is_ascii_digit() => self.number(),
            Some(c) if c.is_alphabetic() || c == '_' => {
                let name = self.ident_path();
                match name.as_str() {
                    "true" | "True" => Ok(Expr::bool_(true)),
                    "false" | "False" => Ok(Expr::bool_(false)),
                    "null" | "None" => Ok(Expr::Literal(Value::Null)),
                    _ => Ok(Expr::var(name)),
                }
            }
            _ => Err(self.err("expected expression")),
        }
    }
    fn ident_path(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' || c == '.' {
                name.push(c);
                self.bump();
            } else {
                break;
            }
        }
        name.trim_end_matches('.').to_string()
    }
    fn number(&mut self) -> Result<Expr> {
        let start = self.pos;
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.bump();
            } else if c == '.' && self.chars.get(self.pos + 1).is_some_and(|n| n.is_ascii_digit()) {
                is_float = true;
                self.bump();
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect::<String>().replace('_', "");
        if is_float {
            text.parse::<f64>()
                .map(|f| Expr::Literal(Value::Float(f)))
                .map_err(|_| self.err("bad float literal"))
        } else {
            text.parse::<i64>()
                .map(Expr::int)
                .map_err(|_| self.err("bad int literal"))
        }
    }
    fn string(&mut self) -> Result<String> {
        let quote = self.bump().unwrap();
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(self.err("unterminated string")),
                Some(c) if c == quote => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some(other) => out.push(other),
                    None => return Err(self.err("unterminated escape")),
                },
                Some(c) => out.push(c),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Variables {
        let mut v = Variables::new();
        v.set("gold", 30i64);
        v.set("met", true);
        v.set("name", "Ada");
        v
    }

    #[test]
    fn typed_variables() {
        let v = vars();
        assert_eq!(v.get_int("gold").unwrap(), 30);
        assert!(v.get_bool("met").unwrap());
        assert_eq!(v.get_str("name").unwrap(), "Ada");
        assert_eq!(
            v.get_int("name"),
            Err(Error::TypeMismatch { expected: "int", got: "string" })
        );
        assert_eq!(v.get_int("missing"), Err(Error::UnknownVariable("missing".into())));
    }

    #[test]
    fn add_int_defaults_unset_to_zero() {
        let mut v = Variables::new();
        assert_eq!(v.add_int("score", 5).unwrap(), 5);
        assert_eq!(v.add_int("score", -2).unwrap(), 3);
        v.set("flag", true);
        assert!(v.add_int("flag", 1).is_err());
    }

    #[test]
    fn expressions() {
        let v = vars();
        assert!(Expr::var("gold").ge(Expr::int(30)).eval_bool(&v).unwrap());
        assert!(Expr::var("met").and(Expr::var("name").eq(Expr::str_("Ada"))).eval_bool(&v).unwrap());
        assert_eq!(
            Expr::var("gold").add(Expr::int(12)).eval(&v).unwrap(),
            Value::Int(42)
        );
        assert_eq!(
            Expr::str_("Hi ").add(Expr::var("name")).eval(&v).unwrap(),
            Value::Str("Hi Ada".into())
        );
        // Short-circuit: the unknown variable is never read.
        assert!(!Expr::bool_(false).and(Expr::var("nope")).eval_bool(&v).unwrap());
        assert!(Expr::bool_(true).or(Expr::var("nope")).eval_bool(&v).unwrap());
        assert!(Expr::var("nope").eval(&v).is_err());
        assert!(Expr::int(i64::MAX).add(Expr::int(1)).eval(&v).is_err());
    }

    #[test]
    fn python_semantics() {
        let v = vars();
        // string truthiness + and/or value semantics
        assert!(Expr::var("name").eval_bool(&v).unwrap());
        assert!(!Expr::str_("").eval_bool(&v).unwrap());
        assert!(!Expr::str_("[]").eval_bool(&v).unwrap());
        assert_eq!(
            Expr::str_("").or(Expr::str_("default")).eval(&v).unwrap(),
            Value::Str("default".into())
        );
        assert_eq!(
            Expr::var("name").and(Expr::int(7)).eval(&v).unwrap(),
            Value::Int(7)
        );
        // bool is an int subtype
        assert!(Expr::var("met").eq(Expr::int(1)).eval_bool(&v).unwrap());
        assert_eq!(
            Expr::var("met").add(Expr::int(1)).eval(&v).unwrap(),
            Value::Int(2)
        );
        // division/modulo by zero yield 0, not an error frame
        assert_eq!(Expr::int(5).div(Expr::int(0)).eval(&v).unwrap(), Value::Int(0));
        assert_eq!(
            Expr::int(5).modulo(Expr::int(0)).eval(&v).unwrap(),
            Value::Int(0)
        );
        // conditional expression + membership
        let if_expr = Expr::If(
            Box::new(Expr::var("met")),
            Box::new(Expr::str_("star")),
            Box::new(Expr::str_("")),
        );
        assert_eq!(if_expr.eval(&v).unwrap(), Value::Str("star".into()));
        let in_expr = Expr::In(
            Box::new(Expr::str_("top")),
            Box::new(Expr::str_("[\"top\", \"bra\"]")),
        );
        assert!(in_expr.eval_bool(&v).unwrap());
    }
}

#[cfg(test)]
mod parser_tests {
    use super::*;

    fn eval(src: &str) -> Value {
        let mut vars = Variables::new();
        vars.set("gold", 30i64);
        vars.set("states.env.day", 14i64);
        vars.set("name", "Ada");
        vars.set("met", true);
        parse(src).unwrap().eval(&vars).unwrap()
    }

    #[test]
    fn parses_arithmetic_and_precedence() {
        assert_eq!(eval("1 + 2 * 3"), Value::Int(7));
        assert_eq!(eval("(1 + 2) * 3"), Value::Int(9));
        assert_eq!(eval("gold - 5 * 2"), Value::Int(20));
        assert_eq!(eval("-gold + 1"), Value::Int(-29));
        assert_eq!(eval("2 ** 10"), Value::Int(1024));
        assert_eq!(eval("17 % 5"), Value::Int(2));
        assert_eq!(eval("1.5 + 1"), Value::Float(2.5));
    }

    #[test]
    fn parses_logic_comparison_and_dotted_vars() {
        assert_eq!(eval("states.env.day >= 14 and met"), Value::Bool(true));
        assert_eq!(eval("not met or gold < 10"), Value::Bool(false));
        assert_eq!(eval("name == 'Ada'"), Value::Bool(true));
        assert_eq!(eval("\"top\" in \"[\\\"top\\\", \\\"bra\\\"]\""), Value::Bool(true));
        assert_eq!(eval("'star' if met else ''"), Value::Str("star".into()));
        assert_eq!(eval("null"), Value::Null);
        assert_eq!(eval("True and not False"), Value::Bool(true));
    }

    #[test]
    fn parse_errors_are_errors_not_panics() {
        for bad in ["", "1 +", "(1", "gold ==", "1 2", "'unterminated", "and gold", "1 if gold"] {
            assert!(parse(bad).is_err(), "expected parse error for {bad:?}");
        }
    }
}
