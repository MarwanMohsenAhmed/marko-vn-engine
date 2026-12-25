//! `Value` — every piece of game state is a value (vn-core).
//!
//! Null / Bool / Int / Float / Str (text) / List / Map. The game
//! layer above vn-core stores *all* state as values in a
//! [`Variables`] store, so saves, conditions and data packs share
//! one representation. `Str` keeps its historic name (the WTS game
//! layer and save format already use it); it is the architecture
//! doc's "Text".

use crate::error::{Error, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
}

// Manual equality: Float compares by total order (so NaN == NaN and
// -0.0 != 0.0), which keeps `Eq` sound for the program/VM types that
// embed expressions. Int/Float cross-compare numerically.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a.total_cmp(b) == std::cmp::Ordering::Equal,
            (Value::Int(a), Value::Float(b)) | (Value::Float(b), Value::Int(a)) => {
                (*a as f64).total_cmp(b) == std::cmp::Ordering::Equal
            }
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Map(a), Value::Map(b)) => a == b,
            _ => false,
        }
    }
}
impl Eq for Value {}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
            Value::List(_) => "list",
            Value::Map(_) => "map",
        }
    }

    pub fn as_int(&self) -> Result<i64> {
        match self {
            Value::Int(n) => Ok(*n),
            other => Err(Error::TypeMismatch { expected: "int", got: other.type_name() }),
        }
    }

    /// Numeric view: Int widens, Float as-is, Bool is 1/0
    /// (Python semantics the transpiled scripts rely on).
    pub fn as_float(&self) -> Result<f64> {
        match self {
            Value::Float(f) => Ok(*f),
            Value::Int(n) => Ok(*n as f64),
            Value::Bool(b) => Ok(*b as i64 as f64),
            other => Err(Error::TypeMismatch { expected: "float", got: other.type_name() }),
        }
    }

    pub fn as_list(&self) -> Result<&[Value]> {
        match self {
            Value::List(items) => Ok(items),
            other => Err(Error::TypeMismatch { expected: "list", got: other.type_name() }),
        }
    }

    pub fn as_map(&self) -> Result<&BTreeMap<String, Value>> {
        match self {
            Value::Map(map) => Ok(map),
            other => Err(Error::TypeMismatch { expected: "map", got: other.type_name() }),
        }
    }

    pub fn is_null(&self) -> bool { matches!(self, Value::Null) }

    /// Zero value of the same type (type-hint defaults for
    /// variables a script reads before writing).
    pub fn default_like(&self) -> Value {
        match self {
            Value::Null => Value::Null,
            Value::Bool(_) => Value::Bool(false),
            Value::Int(_) => Value::Int(0),
            Value::Float(_) => Value::Float(0.0),
            Value::Str(_) => Value::Str(String::new()),
            Value::List(_) => Value::List(Vec::new()),
            Value::Map(_) => Value::Map(BTreeMap::new()),
        }
    }

    pub fn as_bool(&self) -> Result<bool> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(Error::TypeMismatch { expected: "bool", got: other.type_name() }),
        }
    }

    pub fn as_str(&self) -> Result<&str> {
        match self {
            Value::Str(s) => Ok(s),
            other => Err(Error::TypeMismatch { expected: "string", got: other.type_name() }),
        }
    }

    /// Condition truthiness, Python-style: bools as-is, ints are
    /// true when non-zero, strings when non-empty (transpiled
    /// scripts test `if states.room:` / `if name:` routinely; the
    /// loader encodes collection literals as their repr string, so
    /// the empty-collection reprs are falsy too).
    pub fn truthy(&self) -> Result<bool> {
        match self {
            Value::Null => Ok(false),
            Value::Bool(b) => Ok(*b),
            Value::Int(n) => Ok(*n != 0),
            Value::Float(f) => Ok(*f != 0.0),
            Value::Str(s) => Ok(!s.is_empty() && !matches!(s.as_str(), "[]" | "{}" | "()")),
            Value::List(items) => Ok(!items.is_empty()),
            Value::Map(map) => Ok(!map.is_empty()),
        }
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Self { Value::Int(n) }
}
impl From<i32> for Value {
    fn from(n: i32) -> Self { Value::Int(n as i64) }
}
impl From<bool> for Value {
    fn from(b: bool) -> Self { Value::Bool(b) }
}
impl From<&str> for Value {
    fn from(s: &str) -> Self { Value::Str(s.to_string()) }
}
impl From<String> for Value {
    fn from(s: String) -> Self { Value::Str(s) }
}
impl From<f64> for Value {
    fn from(f: f64) -> Self { Value::Float(f) }
}
impl From<Vec<Value>> for Value {
    fn from(items: Vec<Value>) -> Self { Value::List(items) }
}
impl From<BTreeMap<String, Value>> for Value {
    fn from(map: BTreeMap<String, Value>) -> Self { Value::Map(map) }
}
impl From<()> for Value {
    fn from(_: ()) -> Self { Value::Null }
}

/// The variable store. `BTreeMap` keeps iteration (and therefore save
/// files) in a deterministic, diff-friendly order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variables {
    map: BTreeMap<String, Value>,
}

impl Variables {
    pub fn new() -> Self { Self::default() }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<Value>) {
        self.map.insert(name.into(), value.into());
    }

    pub fn get(&self, name: &str) -> Option<&Value> { self.map.get(name) }

    pub fn require(&self, name: &str) -> Result<&Value> {
        self.map.get(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))
    }

    pub fn get_int(&self, name: &str) -> Result<i64> { self.require(name)?.as_int() }
    pub fn get_bool(&self, name: &str) -> Result<bool> { self.require(name)?.as_bool() }
    pub fn get_str(&self, name: &str) -> Result<&str> { self.require(name)?.as_str() }

    /// `name += delta`, treating an unset variable as 0 (the common
    /// counter/affection pattern). Errors if the variable holds a
    /// non-int.
    pub fn add_int(&mut self, name: &str, delta: i64) -> Result<i64> {
        let cur = match self.map.get(name) {
            None => 0,
            Some(v) => v.as_int()?,
        };
        let next = cur.checked_add(delta).ok_or(Error::Overflow)?;
        self.map.insert(name.to_string(), Value::Int(next));
        Ok(next)
    }

    pub fn get_float(&self, name: &str) -> Result<f64> { self.require(name)?.as_float() }

    /// Value or Null when unset (data-pack defaults pattern).
    pub fn get_or_null(&self, name: &str) -> Value {
        self.map.get(name).cloned().unwrap_or(Value::Null)
    }

    pub fn contains(&self, name: &str) -> bool { self.map.contains_key(name) }

    pub fn remove(&mut self, name: &str) -> Option<Value> { self.map.remove(name) }
    pub fn clear(&mut self) { self.map.clear() }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> { self.map.iter() }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_value_types() {
        assert_eq!(Value::Null.type_name(), "null");
        assert!(!Value::Null.truthy().unwrap());
        assert!(Value::Float(0.5).truthy().unwrap());
        assert!(!Value::Float(0.0).truthy().unwrap());
        assert_eq!(Value::Int(3).as_float().unwrap(), 3.0);
        assert_eq!(Value::Int(3), Value::Float(3.0));
        assert_eq!(Value::Float(f64::NAN), Value::Float(f64::NAN));
        let list = Value::from(vec![Value::Int(1), Value::Str("x".into())]);
        assert!(list.truthy().unwrap());
        assert_eq!(list.as_list().unwrap().len(), 2);
        assert!(!Value::List(vec![]).truthy().unwrap());
        let mut map = BTreeMap::new();
        map.insert("gold".to_string(), Value::Int(9));
        assert_eq!(Value::from(map).as_map().unwrap()["gold"], Value::Int(9));
        assert!(Value::Null.is_null());
    }

    #[test]
    fn variables_extended_helpers() {
        let mut vars = Variables::new();
        vars.set("ratio", 1.5f64);
        assert_eq!(vars.get_float("ratio").unwrap(), 1.5);
        assert_eq!(vars.get_or_null("missing"), Value::Null);
        assert!(vars.contains("ratio"));
        assert!(!vars.contains("missing"));
    }
}
