# Reference Game Art Pipeline — Google Flow / Nano Banana 3

Decision (Marwan, 2026-12-25): characters for the reference game
(«مقهى آخر الليل», design in progress with Neon) will be generated in
Google Flow with the Nano Banana 3 model, using its PNG output with
transparent (no-background) images for character sprites.

## Order of work

1. Neon design returns (cast, outfits, poses, schedules). Marwan +
   Marko approve cast and art direction before any generation spend.
2. One sample character first (approval gate): neutral full-body
   transparent PNG, one expression variant, one outfit variant, one
   background plate. Verify before batching:
   - Real alpha channel (not a baked checkerboard or white matte):
     inspect PNG color type/alpha and composite over dark + light.
   - Edge quality: no white/colored halo fringe on dark backgrounds.
   - Identity consistency across expression/outfit variants.
   - Canvas alignment: same canvas size, character scale, feet
     baseline, and anchor across variants so sprites swap without
     jumping. Target sprite canvas 1024x1536 or 1080x1920 (decide on
     sample), backgrounds 1920x1080.
3. Only after sample approval: generate the cast in parallel batches
   of 4, reporting Flow credit/limit use after each batch. Verify the
   active Flow account and credits before every session.

## Sprite strategy

- DECIDED (Marwan 2026-12-25 15:18 EET, Marko approved Full Sprite 15:19 EET):
  Full-Sprite-Per-Variant sparse matrix — one full-character
  transparent sprite per outfit x expression actually used by the
  script (56 sprites, see docs/reference-game/reference-sheets/).
  Generative paper-doll layer separation is rejected (alignment
  drift, 6x alpha overdraw); vn-actor layer IDs stay logical with
  full-sprite files behind them.
- Mini Doll / chibi tier rejected for Season 1 (Marwan, same
  decision): map/trust/dialogue icons are zero-generation 128x128
  circular portrait crops from approved masters; mini-dolls only as
  an optional post-launch sticker pack.
- Naming: `char_<id>_<outfit>_<pose>_<expr>.png`,
  `bg_<location>_<time>.png`, logical IDs match vn-tools asset IDs.
- Keep the approved master reference image per character in the
  project; every variant generation references it for identity lock.
- PNG masters archived; shipping format/tiers (KTX2/WebP, weak-Android
  budgets) decided in the media phase, not during generation.

## Fallbacks

- If alpha is fake or fringed: regenerate on flat chroma background
  and key it out, or run background removal, then re-verify edges.
- If identity drifts: tighten reference usage and prompt identity
  descriptors; reject and regenerate rather than accept near-misses.
