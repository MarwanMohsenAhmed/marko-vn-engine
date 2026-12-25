# vn-save — API guide (for roast, no code)

Save sub-engine. 1,907 lines, 18 tests. Depends on vn-core + vn-story only. Zero external crates; JSON is a small hand-written parser (integer-oriented) shared by slots/profile/settings.

## Two lifetimes
- **Run**: one playthrough slot = versioned JSON of full `VmSnapshot`.
- **Profile**: survives runs = `Settings` + `PersistentStore` (achievements, `persistent.*` vars). Loading/deleting a run never touches profile; new run seeds from profile and harvests back.

## Run format (`save`, `SAVE_VERSION=1`)
Trait `RunSave` on `Vm` (orphan rule: VM in vn-story, format here):
- `vm.save_to_string()->String`, `Vm::load_from_string(program, &str)->Result<Vm>`.
```json
{"version":1,"program":"demo","pc":4,"call_stack":[9],"ended":false,
 "vars":{"gold":{"t":"int","v":5},"name":{"t":"str","v":"Ada"}},
 "stage":{"bg":"room.webp","sprites":[{"id":"ada","image":"ada.webp","rest":"","layer":0,"x":500,"y":1000}]},
 "history":[{"who":"Ada","text":"Hello.","pc":4}],
 "audio":[{cue}],"audio_now":[{looping cues only}],"seen":[4,7]}
```
- Vars type-tagged `{"t":...,"v":...}`: historic `int/bool/str`, plus `null/float/list/map` (float stored as string to round-trip exactly). `5`, `"5"`, `true` stay distinct.
- Load validation: version must equal 1 (`UnsupportedSaveVersion` otherwise — **no migration framework yet, roast bait**); program id mismatch rejected when both non-empty; pc/call_stack bounds-checked; unknown extra fields ignored (minor additions stay readable).
- Backward tolerance within v1: missing `seen` derives from history pcs; missing `history`/`audio_now`/sprite `rest` default empty; out-of-bounds history/seen entries dropped; non-looping `audio_now` entries dropped, not replayed; sounding loops re-queued as play on load, deduplicated against pending queue.
- History capped at 250 on load (newest kept).

## PersistentStore (`PERSISTENT_VERSION=1`)
- Unlocked achievement ids (BTreeSet) + `persistent.*` vars. `new/is_empty/unlocked_count/is_unlocked/unlocked_ids/var/unlock/clear/merge_vars/merge_store/apply_to_vars/to_json/from_json`.
- Merge is monotonic for achievements: an old slot can never re-lock an unlock. Only explicit clear empties it.

## Settings (`SETTINGS_VERSION=1`)
- Language, volumes, text speed, etc. `with_language`, `clamped()` (range-sanitizes), `to_json/from_json`, `sync_to_vars/sync_from_vars` (vars under `settings.` prefix), `initial_vars()`.

## Profile (`PROFILE_VERSION=1`)
- `Profile{settings, persistent}`, `new/to_json/from_json`.
- Combined form embeds each half's own JSON verbatim: `{"version":1,"settings":{…},"persistent":{…}}`.
- Tolerant parse: also accepts bare split-file payloads (settings-only or persistent-only, other half defaults); empty string = first launch defaults; newer version = error (shell keeps defaults instead of clobbering a future format).

## Atomic store (`store`) — the one file-persistence implementation
- Envelope: `vn-save1 fnv1a64:<16 hex>\n<payload>`. FNV-1a 64-bit checksum — corruption check (truncation/bit rot), explicitly not security.
- `checksum(payload)->u64`, `wrap(payload)->String`, `unwrap(text)->Result<&str,String>`: plain pre-envelope payloads pass through unchanged; present-but-malformed/mismatching header = error.
- `write_atomic(path, payload)->io::Result<()>`: write `.tmp` sibling → fsync → copy current to `.bak` (best-effort, failure doesn't block saving) → rename over. Crash mid-write leaves old file or `.bak`, never a torn payload at `path`.
- `read_with_backup(path)->Result<String,String>`: primary, else `.bak`; error names both paths/reasons only when both fail.
- **Roast bait:** no directory fsync after rename (durability on power loss is best-effort); `.bak` copy is not itself atomic; checksum is non-cryptographic by design.

## Migration stance (honest)
- No versioned migration chain exists. Compatibility so far = tolerant v1 parsing (missing fields derive/default, unknown fields ignored) + plain-payload pass-through + split-file profile acceptance. A v2 will need pure migration functions + old-version fixtures; the format is documented here so that stays possible.
