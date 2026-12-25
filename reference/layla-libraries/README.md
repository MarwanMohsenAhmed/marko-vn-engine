# Layla's Libraries — Team Snapshot

Published 2026-12-25 with Marko's explicit permission («انشري دلوقتي»
followed by «ماشي ترخيص خاص زي مروان»): one team, this repo is the
project foundation and the single API-contract reference.

## Provenance

- Source: `vn-libraries.zip` sent by Layla (Marko's Muse), extracted
  from Marko's working Rust game.
- Verified before publication: 221,800 bytes, sha256
  `1884387412488ae82d4a9b96fc09ea92c69b06c92f3019cb80be9aa44c11c290`,
  55 entries, six crates (core/story/save/media/ui/i18n) plus API
  guides. No build scripts, no binaries, zero external dependencies,
  zero `unsafe`.
- Contents here are that snapshot as-is: `crates/` and `docs/` copied
  unchanged, original workspace manifest kept as
  `WORKSPACE-Cargo.toml.orig` because it lists an `engine` member that
  is not part of this snapshot.

## Status: snapshot, not yet integrated

These crates are **not workspace members** and are not built by
`cargo test --workspace`. They predate the roast fixes: `vn-media`
tests and `vn-i18n` production code include data files from
`engine/data/` outside the crates, and their `vn-core`/`vn-story`/
`vn-save` APIs differ from the clean contract crates in `../../crates/`.
Placing media/ui/i18n directly into `../../crates/` today would break
the workspace build, so the whole snapshot lives here until each crate
is adapted: data-pack injection, dependency direction reconciled with
the clean contract, clippy/fmt clean, and integration proof against the
repo crates through the native-shell bridge. Crates then move into
`../../crates/` one by one; Layla's core/story/save remain here as
reference and legacy-save migration source.

Review: `../../docs/reviews/layla-story-save-api-review.md` (main review
plus five addenda).

## License

No MIT/Apache grant. The team direction, agreed by Marwan and Marko on
2026-12-25, is custom source-available commercial terms: indie free
until a revenue threshold, royalty above it, large companies pay,
mandatory attribution. See `../../docs/licensing-proposal.md`. Until the
final license text exists, all rights are reserved; publication here is
for the team and for evaluation, not a commercial-use grant.
