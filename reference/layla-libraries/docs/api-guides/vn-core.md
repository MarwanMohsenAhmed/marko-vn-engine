# vn-core — API guide (for roast, no code)

Foundation crate. Zero external dependencies, std only. 1,325 lines, 17 tests.
Everything above it depends only on this crate; runtime orchestrates explicitly.

## Value / Variables (`value`)
- `Value`: `Null | Bool(bool) | Int(i64) | Float(f64) | Str(String) | List(Vec<Value>) | Map(BTreeMap<String,Value>)`. All game state is values, so saves/conditions/data packs share one representation.
- Equality: Float by total order (NaN == NaN, -0.0 != 0.0), Int/Float cross-compare numerically. `Eq` is sound.
- Accessors return `Result`: `as_int/as_float/as_bool/as_str/as_list/as_map`, plus `truthy()`, `type_name()`, `is_null()`, `default_like()`. Wrong type = `Error::TypeMismatch`, never panic.
- `Variables`: name→Value store. `set/get/require/get_int/get_bool/get_str/get_float/get_or_null/contains/remove/clear/len/iter`, `add_int(name,delta)->Result<i64>`. Missing var in `require` = `Error::UnknownVariable`.

## Expr (`expr`)
- AST as data (serializable, transpiler-emittable): Literal, Var, Not, Neg, And, Or, Eq/Ne/Lt/Le/Gt/Ge, Add/Sub/Mul/Mod/Div/Pow, BitAnd/Or/Xor, Shl/Shr, Max, Min, If (conditional), In.
- Builders: `Expr::int/bool_/str_/var`, chainable `not/and/or/eq/ne/lt/le/gt/ge/add/sub/mul/modulo/div`.
- `eval(&Variables)->Result<Value>`, `eval_bool(...)->Result<bool>`. Semantics deliberately Python-flavoured (existing content transpiled against it): bool is int, `and/or` return values, division by zero yields 0, checked integer arithmetic (`Error::Overflow`).
- `parse_expr(&str)->Result<Expr>`: small recursive-descent parser — literals, dotted vars (`states.env.day`), `not/-`, `and/or`, comparisons, `in`, `+ - * / % **`, bitwise, parens, `then if cond else otherwise`. **No function calls** — named systems are effects, not expression language.

## Effect — commands, NOT an event bus (`command`)
- **Boundary decision (roast target): the stage-1 generic `EventBus` was removed in stage 3.** It had no users outside vn-core and hid dependencies; pub/sub breaks exact rollback.
- `Effect::Set{name, expr}` — commanded variable write. `Effect::Host(String)` — named game-layer handler string (e.g. shop/inventory action); core only carries the string, runtime/VM dispatch explicitly via registered handler. Only UI/audio outputs leave a simulation step.
- Constructors: `Effect::set(name, expr)`, `Effect::host(name)`.

## Clock (`clock`)
- `Phase`: Dawn/Day/Dusk/Night, `ALL`, `next()`, `is_daytime()`, `name()/from_name()`.
- `Clock{day:i64, phase}`: `new`, `advance_phase()->bool` (day rolled), `advance_phases(n)->i64`, `advance_to(phase)->bool`, `advance_days(n)`, `write_vars/read_vars(vars, prefix)` — serializes into Variables so saves carry it for free. Game-specific calendar (day names, weather) lives above.

## Rng (`rng`)
- Seeded deterministic LCG, byte-compatible with the pre-extraction sequence so old saves keep their random stream. `DEFAULT_SEED`, `new(seed)`, `from_state/state()` (save/restore), `next_u64`, `range(low,high)`, `next_f64`, `chance(p)`, `pick_index(len)->Option`, `shuffle`.

## Error (`error`)
- One enum, `Result<T>` alias: DuplicateLabel, UnknownLabel, UnknownVariable, TypeMismatch{expected,got}, Overflow, NoVisibleOptions, InvalidChoice(usize), UnexpectedInput, StepLimitExceeded(usize), Ended, EmptyMenu, UnsupportedSaveVersion(i64), SaveProgramMismatch{expected,got}, InvalidSave(String), InvalidProgram(String), Parse(String). Shells show an error screen; no silent crash path.

## Invariants
- No game concepts, no filesystem, no rendering/audio types.
- Deterministic: same vars+expr = same result; RNG state fully in one u64.
- Builds for Android bionic API-23 symbol set, Windows, headless tests, std only.

## Known roast bait
- Python semantics in eval (bool-as-int, div-by-zero=0) — intentional for transpiled content, ugly for new authoring.
- `Str` name kept for save-format compatibility (architecture doc called it Text).
- Host effect is an untyped string; no registry/schema validation in core.
