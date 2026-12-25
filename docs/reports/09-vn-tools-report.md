# `vn-tools` Design Report & Specification (Library 9)

`vn-tools` is the deterministic, headless content toolchain for the Marko VN Engine. It is `std`-only (depending exclusively on the eight verified engine crates: `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`), uses Rust edition 2021, `#![forbid(unsafe_code)]`, and `#![warn(missing_docs)]`.

---

## 1. Brief Critiques & Design Decisions

Where the Neon Brief left a decision open or contained a subtle gap against the verified engine crates, we evaluated the trade-offs and implemented the stronger design:

### 1.1 Keeping the JSON Parser `std`-Only (Agreement + Justification)
We kept the JSON parser strictly `std`-only (`src/json.rs`), matching the `vn-save` precedent.
- **Why not `serde_json` or another third-party parser**: `serde_json` silently overwrites duplicate object keys by default, does not attach byte spans / 1-based `(line, column)` locations to arbitrary parsed AST nodes, pulls in `serde` + `proc-macro` build overhead, and breaks offline/zero-dep guarantees.
- **What our `std`-only parser provides**: 1-based `(line, column)` spans via a precomputed `LineMap`, strict duplicate-key rejection (`JSON_DUPLICATE_KEY`), unknown-field rejection with JSON-path reporting (`SCHEMA_UNKNOWN_FIELD`), strict UTF-8 and UTF-16 surrogate-pair validation, exact `i64`/`u64` decoding (accepting decimal strings for integers exceeding IEEE-754 `2^53`), and explicit depth/size caps.

### 1.2 Critique: `vn-runtime` Startup Validation Gap on Story-Read Variables
The brief says: *"reuse runtime startup validation, do not duplicate its logic where calling it is possible."*
- **What we found in `vn-runtime/src/engine.rs`**: `validate_startup` inserts **all** of `bundle.program.referenced_vars()` into `known_vars`. Because `Program::referenced_vars()` returns the union of variables **read** AND **written** by the program, a typo in a story `jump_if` condition or menu option condition (e.g., `no_such_var > 0`) is automatically added to `known_vars` by `vn-runtime` and silently passes startup validation!
- **Better design implemented**: `vn-tools` **still constructs a real `vn_runtime::Engine`** via `Engine::new` to reuse all cross-catalog checks (owned-var collisions, schedule actors/locations, default actor locations, trigger host commands, achievement rewards/conditions) AND adds an explicit story-read variable check against `owned_vars ∪ story_set_vars ∪ external_vars` with exact source file/line/column spans (`VAR_UNDECLARED`).

### 1.3 Critique: i18n Parity Policy Across Locales
The brief asks us to decide whether missing non-default locale keys are errors or warnings.
- **Decision**:
  - Referenced key missing in `default_locale` → **`Error`** (`I18N_MISSING_KEY`).
  - Placeholder set mismatch between any non-default locale and `default_locale` → **`Error`** (`I18N_PLACEHOLDER_MISMATCH`), because mismatched placeholders break runtime interpolation.
  - Malformed `{...}` placeholder syntax in any locale → **`Error`** (`I18N_INVALID_PLACEHOLDER`).
  - Default-locale key missing from a non-default locale → **`Warning`** (`I18N_MISSING_TRANSLATION`).
  - Extra key in a non-default locale absent from `default_locale` → **`Warning`** (`I18N_EXTRA_TRANSLATION`).
  - Default-locale key never referenced anywhere → **`Warning`** (`I18N_UNUSED_KEY`).
- **Rationale**: Blocking compilation when translators lag behind writers creates severe authoring friction, whereas missing default-locale keys or broken placeholders are real runtime bugs that must fail compilation.

### 1.4 Critique: Node Graph Cycles, Merges, and Story Hash Parity
The brief asks us to decide cycle semantics precisely and requires that an equivalent node graph and linear story compile to the exact same `Program::content_hash()`.
- **Decision**:
  - Direct structural edges (`next` and `option`) **must form a DAG**. Any cycle over direct edges emits `GRAPH_CYCLE` (`Error`). Loops in a graph must use explicit `jump`, `jump_if`, or `call` nodes targeting a label — matching `vn-story` control-flow semantics directly.
  - Multiple `next` edges merging into the same node emit `GRAPH_MERGE_REQUIRES_JUMP` (`Error`). Merging branches must use an explicit `jump` node (or menu `option` `target_label`) so that linearizing the graph produces a unique 1-to-1 instruction sequence without synthesizing hidden jump nodes that would alter node IDs and break `Program::content_hash()` parity with `story.json`.
  - Linearization starts from `entry_label`, walks `next` chains deterministically, and queues `option` targets and remaining labels in canonical order while completely ignoring editor-only `x`, `y`, and `comment` fields.

### 1.5 Critique: Playthrough `save` and `load` Support
The brief leaves `save`/`load` in playthrough scripts open (*"if you support it — decide"*).
- **Decision**: **Supported** via an isolated, per-run RAII temporary `vn_save::SaveStore` (`TempSaveStore` in `src/play.rs`), constructed via `Engine::with_save_store` and cleaned up on drop.
- **Rationale**: Save/load round-trip determinism is a core engine invariant; supporting it in headless scripts lets CI verify that `save(slot)` followed by mutations and `load(slot)` restores the exact `state_hash` without ever writing inside the project directory.

### 1.6 Critique: Built-in Host Effect Binding in `project.json`
`vn-runtime` ships 28 `host::builtin::*` constructors (`give_item`, `add_currency_fixed`, `advance_quest_to`, `travel_to`, `grant_bundle`, etc.), while `ContentBundle` only stores `required_effects: BTreeMap<Id, ArgKind>`.
- **Decision**: Each `required_effects` entry in `project.json` accepts an optional `"builtin"` object specifying which `vn_runtime::host::builtin` constructor it maps to. During compilation, `vn-tools` validates that the `builtin` spec's expected `ArgKind` matches the declared `arg_kind` and that every referenced catalog entity (`item`, `currency`, `actor`, `stat`, `outfit`, `pose`, `location`, `quest`, `stage`, `shop`, `table`) exists (`MANIFEST_INVALID_BUILTIN_EFFECT`). During playthrough, built-in effects are registered automatically; custom effects without `"builtin"` emit `PLAY_UNBOUND_HOST_EFFECT` unless supplied programmatically via `PlayOptions::register_handler`.

### 1.7 Critique: Zero-Visible-Option Menu Detection
- **Decision**: A `menu` whose options all have statically constant `false` conditions (evaluated via `vn_core::Expr` with no variables) emits **`Error`** (`STORY_MENU_ALWAYS_EMPTY`). A `menu` where every option has a dynamic condition (no unconditional fallback) emits **`Warning`** (`STORY_MENU_ALL_CONDITIONAL`), alerting authors to a runtime empty-menu risk without breaking valid state-gated menus.

### 1.8 No Binary Bundle Format in v1
Following the brief, v1 emits structured JSON artifacts (`BundleReport` and `AssetManifest`) plus the in-memory `CompiledProject` (carrying `Interner`, `ContentBundle` parts, `I18nTables`, `AssetManifest`, and `BundleReport`). Binary serialization is deferred to a later distribution/media phase.

---

## 2. Project Format v1 Layout & Versioning

A project is a directory with `format_version: 1` in `project.json`:

```text
<project_dir>/
├── project.json               # Required: manifest, version, entry_label, story/graph source, locales, budgets
├── story.json                 # Linear story (mutually exclusive with graph_file)
├── graph.json                 # Editor node graph (mutually exclusive with story_file)
├── assets/
│   ├── assets.json            # Logical asset ID -> relative path + kind (background|doll_layer|audio|other)
│   └── ...                    # Asset files contained strictly inside project_dir
├── catalogs/
│   ├── actors.json            # Optional (defaults empty): actors, outfits/layers, poses, stats
│   ├── world.json             # Optional (defaults empty): locations, exits, schedules, quests, triggers
│   ├── sim.json               # Optional (defaults empty): currencies, items, shops, loot_tables
│   └── achievements.json      # Optional (defaults empty): achievements (id, title_key, condition, reward)
└── i18n/
    └── <locale>.json          # Required for each declared locale: flat key -> UTF-8 string map
```

### Versioning Policy
- `project.json` requires `"format_version": 1`. Any other value emits `MANIFEST_UNSUPPORTED_VERSION` (`Error`).
- `AssetManifest` and `BundleReport` both embed `"format_version": 1`.
- Unknown JSON fields in any schema file are rejected with `SCHEMA_UNKNOWN_FIELD` and their exact JSON path.

### i18n Placeholder Syntax
- Placeholders use `{identifier}` where `identifier` matches `[A-Za-z_][A-Za-z0-9_]*`.
- Literal braces are escaped as `{{` and `}}`.
- Unclosed `{`, stray `}`, empty `{}`, or invalid characters inside `{...}` emit `I18N_INVALID_PLACEHOLDER` (`Error`).

---

## 3. Canonical Interning Order

`vn-tools` uses **two-pass sorted canonical interning**:
1. **Pass 1 (Collection)**: Walk all semantic identifiers across `project.json`, story/graph (after linearizing graph, excluding editor-only `x`/`y`/`comment`), catalogs (`actors`, `world`, `sim`, `achievements`), and parsed `vn_core::Expr` variable references (extracted via a scratch `Interner`) into a single `BTreeSet<String>`.
2. **Pass 2 (Interning)**: Intern every string from the `BTreeSet` in ascending UTF-8 lexicographical order into a fresh `vn_core::Interner`.

Because `BTreeSet` order is independent of JSON object key order, whitespace, filesystem enumeration order, and whether the story was authored in `story.json` or `graph.json`, every symbol receives the exact same `Id` across OSes and authoring representations.

---

## 4. Diagnostic Code List & Severity Policy

Every diagnostic has shape `{ severity, code, file, line, column, path, message }` and is sorted deterministically by `(file, line, column, code, path, message)`. Errors fail compilation (`exit 1`); warnings never fail compilation (`exit 0`).

| Code | Severity | Meaning |
|---|---|---|
| `IO_READ_ERROR` | Error | Required project file could not be read or does not exist |
| `JSON_SIZE_LIMIT` | Error | Input file exceeded `MAX_JSON_BYTES` (16 MiB) |
| `JSON_INVALID_UTF8` | Error | Input file is not valid UTF-8 |
| `JSON_SYNTAX` | Error | Malformed JSON syntax, invalid escape, lone UTF-16 surrogate, or trailing data |
| `JSON_DUPLICATE_KEY` | Error | Duplicate key in a JSON object |
| `JSON_DEPTH_LIMIT` | Error | Container nesting exceeded `MAX_JSON_DEPTH` (64) |
| `JSON_NUMBER_INVALID` | Error | Number overflowed `i64`/`u64`, was non-finite, or lost precision |
| `SCHEMA_TYPE_MISMATCH` | Error | Unexpected JSON value type for schema field |
| `SCHEMA_MISSING_FIELD` | Error | Required schema field omitted |
| `SCHEMA_UNKNOWN_FIELD` | Error | Unrecognized field in JSON object (typo catcher) |
| `SCHEMA_INVALID_VALUE` | Error | Domain constraint violated (empty ID, invalid enum, negative count, etc.) |
| `MANIFEST_UNSUPPORTED_VERSION` | Error | `format_version` is not `1` |
| `MANIFEST_AMBIGUOUS_STORY_SOURCE` | Error | Both `story_file` and `graph_file` specified (or neither) |
| `MANIFEST_INVALID_DEFAULT_LOCALE` | Error | `default_locale` not present in `locales` |
| `MANIFEST_DUPLICATE_ENTRY` | Error | Duplicate locale, external var, or required host effect |
| `MANIFEST_INVALID_BUILTIN_EFFECT` | Error | Built-in host effect mismatches `arg_kind` or references unknown catalog entity |
| `EXPR_PARSE_ERROR` | Error | Expression failed `vn_core::Expr::parse` |
| `VAR_UNDECLARED` | Error | Read variable is not owned, story-set, or declared external |
| `VAR_OWNED_COLLISION` | Error | Multiple catalogs claim ownership of the same variable |
| `VAR_UNUSED_EXTERNAL` | Warning | Declared external variable is never referenced |
| `HOST_UNDECLARED_EFFECT` | Error | Story, graph, or trigger uses undeclared host effect |
| `HOST_ARG_MISMATCH` | Error | Host effect call argument incompatible with declared `ArgKind` |
| `HOST_UNUSED_EFFECT` | Warning | Declared required host effect is never used |
| `STORY_EMPTY` | Error | Story has zero nodes |
| `STORY_DUPLICATE_NODE` | Error | Duplicate stable node ID in story |
| `STORY_DUPLICATE_LABEL` | Error | Duplicate label in story |
| `STORY_DANGLING_LABEL` | Error | Jump, jump_if, call, menu option, or `entry_label` targets unknown label |
| `STORY_DANGLING_LABEL_TARGET` | Error | Label maps to unknown node ID |
| `STORY_EMPTY_MENU` | Error | Menu has zero options |
| `STORY_MENU_ALWAYS_EMPTY` | Error | All menu options have statically `false` conditions |
| `STORY_MENU_ALL_CONDITIONAL` | Warning | Menu has only conditional options (no unconditional fallback) |
| `STORY_UNREACHABLE_NODE` | Warning | Story node unreachable from `entry_label` |
| `STORY_BUILD_ERROR` | Error | `vn_story::ProgramBuilder::build` rejected program |
| `GRAPH_DUPLICATE_NODE` | Error | Duplicate node ID in graph |
| `GRAPH_DANGLING_EDGE` | Error | Graph edge references unknown source or target node |
| `GRAPH_INVALID_PORT` | Error | Edge uses invalid port kind for source or target node |
| `GRAPH_MISSING_OR_DUPLICATE_EDGE` | Error | Missing required `next`/`option` edge or duplicate `next` edge |
| `GRAPH_CYCLE` | Error | Direct `next`/`option` edges form a cycle |
| `GRAPH_UNREACHABLE_NODE` | Warning | Graph node unreachable from `entry_label` |
| `GRAPH_MERGE_REQUIRES_JUMP` | Error | Multiple `next` edges merge into one node without an explicit `jump` |
| `CATALOG_ACTOR_ERROR` | Error | `ActorCatalogBuilder::build` error |
| `CATALOG_WORLD_ERROR` | Error | `WorldCatalogBuilder::build` error |
| `CATALOG_SIM_ERROR` | Error | `SimCatalogBuilder::build` error |
| `WORLD_UNREACHABLE_QUEST_STAGE` | Warning | Quest stage unreachable from `entry_stage` |
| `RUNTIME_STARTUP_ISSUE` | Error | `vn_runtime::Engine::new` cross-catalog startup validation issue |
| `I18N_MISSING_KEY` | Error | Referenced i18n key missing from `default_locale` |
| `I18N_MISSING_TRANSLATION` | Warning | Default-locale key missing from non-default locale |
| `I18N_EXTRA_TRANSLATION` | Warning | Extra key in non-default locale absent from `default_locale` |
| `I18N_PLACEHOLDER_MISMATCH` | Error | Placeholders in non-default locale do not match `default_locale` |
| `I18N_INVALID_PLACEHOLDER` | Error | Malformed `{...}` placeholder syntax |
| `I18N_UNUSED_KEY` | Warning | Default-locale key never referenced |
| `ASSET_UNKNOWN_ID` | Error | Referenced asset ID not declared in `assets/assets.json` |
| `ASSET_DUPLICATE_ID` | Error | Duplicate logical asset ID in `assets/assets.json` |
| `ASSET_MISSING_FILE` | Error | Asset file does not exist or is not a regular file |
| `ASSET_PATH_ESCAPE` | Error | Asset path uses `..`, absolute path, backslash, or symlink escaping project root |
| `ASSET_BUDGET_EXCEEDED` | Error or Warning | Asset total or per-kind bytes exceeded budget (severity per `asset_budgets.policy`) |
| `ASSET_DUPLICATE_CONTENT` | Warning | Multiple asset IDs share identical file bytes (content hash) |
| `ASSET_UNUSED` | Warning | Declared asset ID is never referenced |
| `PLAY_UNBOUND_HOST_EFFECT` | Error | Playthrough uses custom host effect with no registered handler |
| `PLAY_EXPECTATION_MISMATCH` | Error | Playthrough step expectation did not match engine output |
| `PLAY_UNKNOWN_SYMBOL` | Error | Playthrough command references unknown symbol ID |

---

## 5. Bundle Hash & Asset Packer Hash Algorithm

### Bundle Hash Construction
`BundleReport` computes a domain-separated 64-bit hash (`vn_core::StateHasher`, FNV-1a64) over:
1. Domain tag `b"vn-tools:bundle:v1"`
2. `format_version`, `game_id`, `entry_label`
3. Per-part content hashes from the engine crates and toolchain:
   - `program_hash` (`vn_story::Program::content_hash()`)
   - `actors_hash` (`vn_actor::ActorCatalog::content_hash()`)
   - `world_hash` (`vn_world::WorldCatalog::content_hash()`)
   - `sim_hash` (`vn_sim::SimCatalog::content_hash()`)
   - `achievements_hash` (domain-tagged hash over sorted achievement IDs, title keys, condition ASTs, and rewards)
   - `i18n_hash` (`I18nTables::content_hash()`, sorted by locale and key)
   - `assets_hash` (`AssetManifest::manifest_hash`, sorted by logical asset ID)
4. Sorted `external_vars` and `required_effects` (`id`, `arg_kind`).

### Packer Hash Algorithm (`fnv1a-64-statehasher-v1`)
- `pack_assets` hashes each asset's raw bytes with `vn_core::StateHasher` (domain tag `b"vn-tools:asset-content:v1"` + byte length + raw bytes).
- **Security caveat**: FNV-1a64 is **non-cryptographic**. It is used strictly for deterministic accidental-corruption detection and duplicate-content grouping, never as a cryptographic integrity or tamper-resistance guarantee.
- Writing the manifest to disk is **atomic**: write to a unique sibling temporary file, call `sync_all()`, atomically `rename` into place, and `fsync` the parent directory on Unix.

---

## 6. Playthrough Script Format

A playthrough script is a strict JSON object:

```json
{
  "seed": 42,
  "steps": [
    {
      "command": "continue",
      "expect": {
        "mode": "story",
        "frame_kind": "say",
        "frame_node": "n_intro_say",
        "events": ["AchievementUnlocked"],
        "state_hash": "1234567890123456789"
      }
    }
  ]
}
```

- **`seed`**: `u64` (JSON integer or exact decimal string).
- **Supported commands (19)**: `continue`, `choose` (`index`), `travel` (`to`), `buy` (`shop`, `item`, `qty`), `sell` (`shop`, `item`, `qty`), `transact` (`shop`, `lines: [{kind: "buy"|"sell", item, qty}]`), `grant` (`grants`), `roll_loot` (`table`), `restock` (`shop`), `advance_quest` (`quest`, `to_stage`), `set_outfit` (`actor`, `outfit`), `set_pose` (`actor`, `pose`), `open_screen` (`screen`), `close_screen`, `save` (`slot`), `load` (`slot`), `undo`, `redo`, `new_game` (`seed`).
- **Optional `expect` fields**: `mode` (`story` / `screen` / `minigame`), `frame_kind` (`say` / `menu` / `screen` / `end`), `frame_node` (stable node ID string), `events` (list of event kind names that must be present), `state_hash` (exact `u64` as decimal string, `0x...` hex string, or JSON integer). First mismatch stops execution immediately with `PLAY_EXPECTATION_MISMATCH`.

---

## 7. CLI & Exit Codes

```text
vn-tools validate <project_dir> [--json]
vn-tools compile  <project_dir> [--out <report.json>] [--json]
vn-tools pack     <project_dir> [--out <manifest.json>] [--json]
vn-tools play     <project_dir> --script <script.json> [--out <trace.json>] [--json]
```

| Exit Code | Constant | Meaning |
|---|---|---|
| `0` | `EXIT_SUCCESS` | Success (warnings allowed) |
| `1` | `EXIT_VALIDATION_FAILURE` | Validation error, compilation failure, playthrough expectation mismatch, or runtime error |
| `2` | `EXIT_USAGE_OR_IO` | CLI argument/usage error or filesystem I/O error |

---

## 8. Safety Caps & Hardening

- `MAX_JSON_DEPTH = 64` (matches `vn-save` precedent)
- `MAX_JSON_BYTES = 16 * 1024 * 1024` (16 MiB per JSON file)
- Strict path containment: rejects `..`, absolute paths, backslashes, NUL bytes, and symlinks whose `canonicalize()` target escapes `project_dir`.
- Zero panics on hostile inputs; zero `unsafe` (`#![forbid(unsafe_code)]`).

---

## 9. Out of Scope

- Editor/GUI, Ren'Py importer, binary bundle format/compression/delta/OTA, texture/audio transcoding, i18n runtime formatting/RTL shaping, platform packaging, dynamic custom host handler loading, network access, and hot-reload file-watcher daemon (the pure, stateless library API `validate_project` / `compile_project` / `pack_assets` / `run_playthrough` is ready to be wrapped by a future editor or file watcher).
