//! Strictly typed runtime values, finite floats, exact numeric comparison,
//! and platform-independent deterministic state hashing.

use std::cmp::Ordering;
use std::fmt;

use crate::error::{Error, Result};
use crate::id::Id;

/// A finite IEEE 754 `f64` with `-0.0` canonicalized to `+0.0`.
///
/// Because `NaN` and infinities cannot be constructed, `FiniteF64` implements
/// total equality ([`Eq`]) and total ordering ([`Ord`]), and its bit pattern
/// is canonical across platforms.
#[derive(Debug, Clone, Copy)]
pub struct FiniteF64(f64);

impl FiniteF64 {
    /// Constructs a [`FiniteF64`], rejecting `NaN` and `±infinity` and
    /// normalizing `-0.0` to `+0.0`.
    pub fn new(value: f64) -> Result<Self> {
        if !value.is_finite() {
            return Err(Error::NonFiniteFloat);
        }
        if value == 0.0 {
            Ok(Self(0.0))
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the underlying finite `f64` (never `NaN`, infinite, or `-0.0`).
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }

    /// Returns the canonical IEEE 754 little-endian bit representation.
    #[must_use]
    pub const fn to_bits(self) -> u64 {
        self.0.to_bits()
    }
}

impl PartialEq for FiniteF64 {
    fn eq(&self, other: &Self) -> bool {
        // Safe because NaN is excluded and -0.0 is canonicalized to +0.0.
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for FiniteF64 {}

impl PartialOrd for FiniteF64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FiniteF64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl fmt::Display for FiniteF64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Strictly typed value used across simulation state and expression evaluation.
///
/// Rust-level [`PartialEq`] and [`Eq`] are **type-strict** (`Int(2) != Float(2.0)`),
/// preserving state identity and matching [`Value::state_hash`].
/// Expression-level cross-type numeric equality and ordering are provided by
/// [`Value::expr_eq`] and [`Value::expr_cmp`], using exact mathematical comparison
/// without lossy `i64 as f64` casts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Absence of a value.
    Null,
    /// Boolean value (`true` or `false`).
    Bool(bool),
    /// Signed 64-bit integer (used for money in minor units, counts, and indices).
    Int(i64),
    /// Canonical finite 64-bit float (used for ratios and multipliers).
    Float(FiniteF64),
    /// UTF-8 string.
    Str(String),
    /// Interned non-zero identifier handle.
    Id(Id),
}

impl Value {
    /// Constructs a [`Value::Float`], rejecting `NaN` and `±infinity` and normalizing `-0.0`.
    pub fn float(value: f64) -> Result<Self> {
        FiniteF64::new(value).map(Self::Float)
    }

    /// Constructs a [`Value::Id`], rejecting [`Id::INVALID`] (`0`).
    pub fn id(value: Id) -> Result<Self> {
        if !value.is_valid() {
            return Err(Error::InvalidArgument {
                message: "Value::Id cannot wrap Id::INVALID (0)".to_string(),
            });
        }
        Ok(Self::Id(value))
    }

    /// Returns a static human-readable type name for error diagnostics.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Bool(_) => "Bool",
            Self::Int(_) => "Int",
            Self::Float(_) => "Float",
            Self::Str(_) => "Str",
            Self::Id(_) => "Id",
        }
    }

    /// Returns the boolean if this value is [`Value::Bool`].
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns the integer if this value is [`Value::Int`].
    #[must_use]
    pub const fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// Returns the finite `f64` if this value is [`Value::Float`].
    #[must_use]
    pub const fn as_float(&self) -> Option<f64> {
        match self {
            Self::Float(f) => Some(f.get()),
            _ => None,
        }
    }

    /// Returns the string slice if this value is [`Value::Str`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Returns the identifier if this value is [`Value::Id`].
    #[must_use]
    pub const fn as_id(&self) -> Option<Id> {
        match self {
            Self::Id(id) => Some(*id),
            _ => None,
        }
    }

    /// Expression-language equality (`==`).
    ///
    /// - Rejects [`Value::Id`] wrapping [`Id::INVALID`] on either operand with
    ///   [`Error::InvalidArgument`] (checked before the `Null` branch).
    /// - `Null == Null` is `true`; `Null == <non-null>` is `false`.
    /// - `Bool == Bool` and `Str == Str` compare by value.
    /// - `Int` and `Float` compare with **exact** mathematical equality
    ///   (`Int(2) == Float(2.0)` is `true`, while `Int(9007199254740993) == Float(9007199254740992.0)`
    ///   is `false`).
    /// - Comparing incompatible non-null types (e.g., `Bool == Int`, `Str == Int`)
    ///   returns [`Error::TypeMismatch`].
    pub fn expr_eq(&self, other: &Self) -> Result<bool> {
        if matches!(self, Self::Id(id) if !id.is_valid())
            || matches!(other, Self::Id(id) if !id.is_valid())
        {
            return Err(Error::InvalidArgument {
                message: "Value::Id cannot wrap Id::INVALID (0)".to_string(),
            });
        }
        match (self, other) {
            (Self::Null, Self::Null) => Ok(true),
            (Self::Null, _) | (_, Self::Null) => Ok(false),
            (Self::Bool(a), Self::Bool(b)) => Ok(a == b),
            (Self::Str(a), Self::Str(b)) => Ok(a == b),
            (Self::Id(a), Self::Id(b)) => Ok(a == b),
            (Self::Int(a), Self::Int(b)) => Ok(a == b),
            (Self::Float(a), Self::Float(b)) => Ok(a == b),
            (Self::Int(i), Self::Float(f)) => Ok(cmp_i64_finite_f64(*i, *f) == Ordering::Equal),
            (Self::Float(f), Self::Int(i)) => Ok(cmp_i64_finite_f64(*i, *f) == Ordering::Equal),
            _ => Err(Error::TypeMismatch {
                expected: self.type_name(),
                found: other.type_name(),
                context: "equality comparison",
            }),
        }
    }

    /// Expression-language numeric ordering (`<`, `<=`, `>`, `>=`).
    ///
    /// Accepts only `Int` and `Float` operands and compares them with exact
    /// mathematical ordering across both types.
    pub fn expr_cmp(&self, other: &Self) -> Result<Ordering> {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => Ok(a.cmp(b)),
            (Self::Float(a), Self::Float(b)) => Ok(a.cmp(b)),
            (Self::Int(i), Self::Float(f)) => Ok(cmp_i64_finite_f64(*i, *f)),
            (Self::Float(f), Self::Int(i)) => Ok(cmp_i64_finite_f64(*i, *f).reverse()),
            (Self::Int(_) | Self::Float(_), rhs) => Err(Error::TypeMismatch {
                expected: "Int or Float",
                found: rhs.type_name(),
                context: "ordering comparison",
            }),
            (lhs, _) => Err(Error::TypeMismatch {
                expected: "Int or Float",
                found: lhs.type_name(),
                context: "ordering comparison",
            }),
        }
    }

    /// Computes a deterministic, platform-independent 64-bit hash of this value
    /// for simulation state hashing.
    ///
    /// Uses FNV-1a 64-bit with domain-separated type tags, little-endian byte
    /// encoding, length-prefixed UTF-8 strings (`u64` length, never `usize`),
    /// canonicalized float bits (`-0.0` normalized to `+0.0`), and a SplitMix64
    /// avalanche finalizer. Type tags ensure `Int(2)` and `Float(2.0)` produce
    /// distinct state hashes.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_value(self);
        hasher.finish()
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::Float(v) => write!(f, "{v}"),
            Self::Str(s) => write!(f, "{s:?}"),
            Self::Id(id) => write!(f, "{id}"),
        }
    }
}

/// Deterministic, platform-independent 64-bit state hasher.
///
/// Built on FNV-1a 64-bit with explicit little-endian encoding and a SplitMix64
/// avalanche finalizer so downstream crates (`vn-state`, `vn-save`) can hash
/// composite state deterministically across Android (32/64-bit) and Windows.
#[derive(Debug, Clone)]
pub struct StateHasher {
    state: u64,
}

impl Default for StateHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHasher {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    /// Creates a new deterministic hasher with a fixed offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: Self::FNV_OFFSET_BASIS,
        }
    }

    /// Feeds raw bytes into the hasher.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(Self::FNV_PRIME);
        }
    }

    /// Feeds a `u8` tag into the hasher.
    pub fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    /// Feeds a `u32` in canonical little-endian byte order.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a `u64` in canonical little-endian byte order.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds an `i64` in canonical little-endian byte order.
    pub fn write_i64(&mut self, value: i64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a length-prefixed UTF-8 string (`u64` LE length + bytes).
    pub fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    /// Feeds a tagged [`Value`] into the hasher.
    pub fn write_value(&mut self, value: &Value) {
        match value {
            Value::Null => {
                self.write_u8(0);
            }
            Value::Bool(b) => {
                self.write_u8(1);
                self.write_u8(u8::from(*b));
            }
            Value::Int(i) => {
                self.write_u8(2);
                self.write_i64(*i);
            }
            Value::Float(f) => {
                self.write_u8(3);
                self.write_u64(f.to_bits());
            }
            Value::Str(s) => {
                self.write_u8(4);
                self.write_str(s);
            }
            Value::Id(id) => {
                self.write_u8(5);
                self.write_u32(id.raw());
            }
        }
    }

    /// Finalizes the hash with a SplitMix64 avalanche step.
    #[must_use]
    pub const fn finish(&self) -> u64 {
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Exact mathematical comparison between an `i64` and a finite `f64`.
///
/// Avoids lossy `i64 as f64` conversions that break transitivity above `2^53`.
pub(crate) fn cmp_i64_finite_f64(i: i64, f: FiniteF64) -> Ordering {
    // Exact IEEE 754 bounds for i64:
    // -2^63 = -9223372036854775808.0 (exact in f64, equals i64::MIN)
    // +2^63 =  9223372036854775808.0 (exact in f64, strictly greater than i64::MAX)
    const MIN_I64_F64: f64 = -9_223_372_036_854_775_808.0;
    const TWO_POW_63_F64: f64 = 9_223_372_036_854_775_808.0;

    let fv = f.get();
    if fv < MIN_I64_F64 {
        return Ordering::Greater;
    }
    if fv >= TWO_POW_63_F64 {
        return Ordering::Less;
    }

    // fv is now guaranteed to lie in [-2^63, 2^63), so fv.floor() is an exact
    // integer representable in i64 without overflow or saturation.
    let floor = fv.floor();
    let floor_i64 = floor as i64;
    if fv == floor {
        i.cmp(&floor_i64)
    } else if i <= floor_i64 {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_f64_rejects_nan_and_inf_and_normalizes_neg_zero() {
        assert_eq!(FiniteF64::new(f64::NAN), Err(Error::NonFiniteFloat));
        assert_eq!(FiniteF64::new(f64::INFINITY), Err(Error::NonFiniteFloat));
        assert_eq!(
            FiniteF64::new(f64::NEG_INFINITY),
            Err(Error::NonFiniteFloat)
        );

        let pos_zero = FiniteF64::new(0.0).unwrap();
        let neg_zero = FiniteF64::new(-0.0).unwrap();
        assert_eq!(pos_zero, neg_zero);
        assert_eq!(pos_zero.to_bits(), 0u64);
        assert_eq!(neg_zero.to_bits(), 0u64);
    }

    #[test]
    fn value_partial_eq_is_strict_while_expr_eq_is_exact_numeric() {
        let i2 = Value::Int(2);
        let f2 = Value::float(2.0).unwrap();

        // Rust-level equality is strict (preserves state type identity).
        assert_ne!(i2, f2);
        assert_ne!(i2.state_hash(), f2.state_hash());

        // Expression-level equality supports exact cross-type numeric equality.
        assert_eq!(i2.expr_eq(&f2), Ok(true));
        assert_eq!(f2.expr_eq(&i2), Ok(true));

        // Precision boundary above 2^53: no lossy i64-to-f64 conflation.
        let big_even = Value::Int(9_007_199_254_740_992); // 2^53
        let big_odd = Value::Int(9_007_199_254_740_993); // 2^53 + 1
        let big_f = Value::float(9_007_199_254_740_992.0).unwrap();

        assert_eq!(big_even.expr_eq(&big_f), Ok(true));
        assert_eq!(big_odd.expr_eq(&big_f), Ok(false));
        assert_eq!(big_odd.expr_cmp(&big_f), Ok(Ordering::Greater));
        assert_eq!(big_f.expr_cmp(&big_odd), Ok(Ordering::Less));

        // Extreme i64 bounds.
        let max_i = Value::Int(i64::MAX);
        let two_pow_63 = Value::float(9_223_372_036_854_775_808.0).unwrap();
        assert_eq!(max_i.expr_eq(&two_pow_63), Ok(false));
        assert_eq!(max_i.expr_cmp(&two_pow_63), Ok(Ordering::Less));

        let min_i = Value::Int(i64::MIN);
        let neg_two_pow_63 = Value::float(-9_223_372_036_854_775_808.0).unwrap();
        assert_eq!(min_i.expr_eq(&neg_two_pow_63), Ok(true));
        assert_eq!(min_i.expr_cmp(&neg_two_pow_63), Ok(Ordering::Equal));
    }

    #[test]
    fn expr_eq_and_cmp_type_rules() {
        let null = Value::Null;
        let b_true = Value::Bool(true);
        let i1 = Value::Int(1);
        let s1 = Value::Str("1".to_string());

        assert_eq!(null.expr_eq(&Value::Null), Ok(true));
        assert_eq!(null.expr_eq(&i1), Ok(false));
        assert_eq!(i1.expr_eq(&null), Ok(false));
        assert!(matches!(
            b_true.expr_eq(&i1),
            Err(Error::TypeMismatch { .. })
        ));
        assert!(matches!(s1.expr_eq(&i1), Err(Error::TypeMismatch { .. })));
        assert!(matches!(s1.expr_cmp(&s1), Err(Error::TypeMismatch { .. })));
        assert!(matches!(
            b_true.expr_cmp(&Value::Bool(false)),
            Err(Error::TypeMismatch { .. })
        ));
    }

    #[test]
    fn state_hash_is_stable_and_normalizes_neg_zero() {
        let f_pos = Value::float(0.0).unwrap();
        let f_neg = Value::float(-0.0).unwrap();
        assert_eq!(f_pos.state_hash(), f_neg.state_hash());

        // Pinned golden hashes to detect any accidental cross-version drift.
        assert_eq!(Value::Null.state_hash(), 0x25fc_6dd3_6ce0_4b20);
        assert_eq!(Value::Bool(true).state_hash(), 0xb031_1355_9970_6da3);
        assert_eq!(Value::Int(42).state_hash(), 0x61a9_bca9_ee17_99d4);
        assert_eq!(
            Value::float(1.5).unwrap().state_hash(),
            0x5ca0_52e2_1dd6_9dce
        );
        assert_eq!(
            Value::Str("marko".to_string()).state_hash(),
            0x3ee9_f240_febd_e9f3
        );
    }

    #[test]
    fn value_id_rejects_invalid_and_distinguishes_from_int() {
        assert!(matches!(
            Value::id(Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));

        let id1 = Id::from_raw(1).unwrap();
        let id2 = Id::from_raw(2).unwrap();
        let v1 = Value::id(id1).unwrap();
        let v2 = Value::id(id2).unwrap();
        let int1 = Value::Int(1);

        assert_eq!(v1.type_name(), "Id");
        assert_eq!(v1.as_id(), Some(id1));
        assert_eq!(int1.as_id(), None);
        assert_eq!(v1.to_string(), "Id(1)");

        // Strict Rust equality and distinct hash tag.
        assert_ne!(v1, int1);
        assert_ne!(v1.state_hash(), int1.state_hash());
        assert_ne!(v1.state_hash(), v2.state_hash());

        // Expression equality: Id == Id works, Id == Null is false, Id vs Int is TypeMismatch.
        assert_eq!(v1.expr_eq(&v1), Ok(true));
        assert_eq!(v1.expr_eq(&v2), Ok(false));
        assert_eq!(v1.expr_eq(&Value::Null), Ok(false));
        assert_eq!(Value::Null.expr_eq(&v1), Ok(false));
        assert!(matches!(
            v1.expr_eq(&int1),
            Err(Error::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            })
        ));
        assert!(matches!(
            int1.expr_eq(&v1),
            Err(Error::TypeMismatch {
                expected: "Int",
                found: "Id",
                ..
            })
        ));
        assert!(matches!(
            v1.expr_cmp(&v2),
            Err(Error::TypeMismatch {
                expected: "Int or Float",
                found: "Id",
                ..
            })
        ));
    }

    #[test]
    fn expr_eq_rejects_invalid_id_before_null_branch() {
        let invalid = Value::Id(Id::INVALID);
        let valid = Value::id(Id::from_raw(1).unwrap()).unwrap();

        for (lhs, rhs) in [
            (&invalid, &Value::Null),
            (&Value::Null, &invalid),
            (&invalid, &invalid),
            (&invalid, &valid),
            (&valid, &invalid),
            (&invalid, &Value::Int(0)),
            (&Value::Int(0), &invalid),
        ] {
            assert!(
                matches!(lhs.expr_eq(rhs), Err(Error::InvalidArgument { .. })),
                "expected InvalidArgument for {lhs:?} == {rhs:?}"
            );
        }
    }
}
