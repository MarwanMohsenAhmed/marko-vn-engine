# Licensing Proposal — Custom Source-Available Terms

Status: **direction agreed by Marwan and Marko, 2026-12-25** (Marko first
said MIT, then corrected himself: «ماشي ترخيص خاص زي مروان» — custom
license like Marwan). Numbers and final text still to be decided.
This document is not a license. No license is granted by it. The final
license text must be drafted or reviewed by a lawyer before any release
relies on it, and contributor ownership (Marko, Marwan, and code produced
with AI assistance) must be settled in writing, ideally with a contributor
license agreement, so the team can actually grant these terms.

## Direction

Not MIT/Apache. The engine is source-available under custom commercial
terms, closer to the Unreal model than the Godot model:

- Anyone may read, evaluate, and build with the engine.
- Small/indie titles pay nothing until they earn real money.
- Commercial success pays a percentage.
- Large companies pay from the start or by negotiated agreement.
- **Attribution is mandatory at every tier**: every shipped product must
  state clearly that it is built with this engine (splash screen and/or
  credits/about screen, with the engine name and logo as provided).
  Removing attribution is a separate paid white-label add-on, never a
  default right.

## Proposed tiers (numbers to be decided by the team)

### Indie — free until a revenue threshold

- Free for titles whose lifetime gross revenue stays under a threshold
  (candidates: USD 50,000 or USD 100,000 per title).
- Above the threshold, a royalty (candidate: 5%) applies **only to gross
  revenue above the threshold**, not retroactively to the first dollar.
  This avoids a cliff where crossing the line by one dollar creates a
  large bill, and keeps the deal obviously fair to small teams.
- Mandatory attribution as above.

### Commercial / large company

- A company above a size line (candidates: annual revenue or funding
  over USD 1,000,000, or a team-size line) does not get the free indie
  threshold: royalty from the first dollar, or a negotiated flat annual
  license, possibly with support terms.
- Mandatory attribution unless a white-label add-on is purchased.

### What counts as revenue

The final license must define this precisely, or the percentage is
unenforceable in practice:

- Gross receipts from sales, in-app purchases, DLC, subscriptions, and
  advertising attributable to the title.
- Whether platform/store fees, taxes collected for governments, refunds,
  and chargebacks are deducted before the percentage. (Recommendation:
  percentage on receipts after store fees and taxes, before the
  developer's own costs — simple to report from store dashboards.)
- Bundles, affiliate/related-party sales, and splitting one game into
  multiple titles or companies to stay under the threshold must be
  covered by anti-avoidance wording.
- Reporting cadence (candidate: quarterly self-report above the
  threshold), records retention, audit right, late-payment and
  termination terms, currency and payment method.

## Trademark and attribution

The license and the trademark are separate assets. The final terms should
grant a limited right to use the engine name/logo **only** for the
mandatory attribution, forbid implying endorsement, and keep the name
itself owned by the team. Registering the name/logo as a trademark in the
relevant markets is a separate decision with its own cost.

## Open questions for Marko and the team

1. Threshold: USD 50k or 100k lifetime gross per title, or another number?
2. Royalty rate above threshold: 3%, 5%, or tiered?
3. Large-company line and terms: royalty from first dollar, flat fee, or
   negotiated case by case?
4. White-label add-on: offered at all, and at what shape of price?
5. Who legally owns the engine (individuals, a company, percentages), and
   do all contributors sign a CLA so these terms can be granted and
   enforced?
6. Jurisdiction and governing law for the final license text.

## Why not MIT/Apache

Permissive open-source licenses would let a large company ship a
commercial product on this engine, remove attribution, and owe nothing —
the opposite of the team's intent. Source-available custom terms keep the
code public for trust, learning, and evaluation (the public repo remains
the project foundation and reference), while commercial value flows back
to the team once a title actually earns.
