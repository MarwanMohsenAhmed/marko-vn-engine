# Flow Sample Pack — Last Night Café (Approval Gate)

Status: Marwan approved direction + cast 2026-12-25 15:00 EET.
Marko approval still pending via Layla. No batch generation before
this sample passes verification and Marwan approves the look.

Tool: Google Flow, Nano Banana 3, PNG with transparent background.
Verify active Flow account + credits before the session, report
credit/limit use after the sample (4 generations max).

Sample character: Amm Hosny (عم حسني), 64, veteran Raml Blue Tram
driver. Chosen because he is Core tier (3 outfits), appears Night 1,
and his uniform + cap + grey moustache make identity drift easy to
spot across variants.

## Style lock (prepend to every character prompt)

Warm hand-painted 2D visual-novel character sprite, soft gouache and
ink outlines, cozy Mediterranean night palette (deep teal, warm amber,
muted cream), gentle storybook realism, clean readable silhouette for
mobile, no photorealism, no anime chibi proportions, no text, no
watermark, no logo.

## Identity lock — Amm Hosny (repeat verbatim in every variant)

The same 64-year-old Egyptian man from Alexandria: warm medium-brown
skin, kind tired eyes with soft crow's feet, thick grey moustache,
short grey hair at the sides, slightly stooped shoulders, gentle
nostalgic smile lines, average height, soft belly, large work-worn
hands.

## Generation 1 — Master sprite (identity reference)

File: `char_hosny_tram_uniform_standing_neutral.png`
Canvas: portrait, target 1024x1536. Transparent background, real
alpha channel, no checkerboard, no white matte, no floor shadow.

Prompt:

> Warm hand-painted 2D visual-novel character sprite, soft gouache
> and ink outlines, cozy Mediterranean night palette (deep teal, warm
> amber, muted cream), gentle storybook realism, clean readable
> silhouette for mobile, no photorealism, no anime chibi proportions,
> no text, no watermark, no logo. Full body standing three-quarter
> view of the same 64-year-old Egyptian man from Alexandria: warm
> medium-brown skin, kind tired eyes with soft crow's feet, thick
> grey moustache, short grey hair at the sides, slightly stooped
> shoulders, gentle nostalgic smile lines, average height, soft
> belly, large work-worn hands. He wears a faded navy-blue Raml tram
> driver uniform jacket with brass buttons, a matching peaked tram
> cap, cream shirt, dark trousers, worn brown shoes, holding a small
> brass pocket watch in one hand. Neutral warm expression, looking
> slightly toward the viewer. Entire character centered, feet at the
> bottom edge baseline, generous empty margin above the head,
> transparent background PNG with real alpha, no background, no
> floor, no shadow, no checkerboard pattern.

## Generation 2 — Expression variant (identity consistency test)

File: `char_hosny_tram_uniform_standing_warm.png`
Use Generation 1 as the reference/ingredient image.

Prompt:

> Same character, same face, same navy tram uniform and cap, same
> full-body pose, same canvas framing, same feet baseline as the
> reference image. Change only the expression: warm laughing smile,
> eyes crinkled with joy, head tilted slightly, one hand raised in a
> friendly greeting. Warm hand-painted 2D visual-novel sprite, soft
> gouache and ink outlines, transparent background PNG with real
> alpha, no background, no floor, no shadow, no checkerboard, no
> text, no watermark.

## Generation 3 — Outfit variant (alignment test)

File: `char_hosny_casual_cardigan_standing_neutral.png`
Use Generation 1 as the reference/ingredient image.

Prompt:

> Same character, same face, same grey moustache, same full-body
> standing pose, same canvas framing, same feet baseline as the
> reference image. Change only the clothes: remove the tram cap
> showing short grey hair, replace the uniform with a worn olive
> knitted cardigan over a cream galabeya-style shirt, dark trousers,
> worn brown shoes, holding a small glass of koshary tea. Neutral
> warm expression. Warm hand-painted 2D visual-novel sprite, soft
> gouache and ink outlines, transparent background PNG with real
> alpha, no background, no floor, no shadow, no checkerboard, no
> text, no watermark.

## Generation 4 — Background plate

File: `bg_cafe_floor_night.png`
Canvas: landscape 1920x1080. No characters.

Prompt:

> Warm hand-painted 2D visual-novel background plate, soft gouache
> and ink outlines, cozy Mediterranean night palette. Interior of a
> tiny six-table Alexandrian seaside ahwa cafe at 1 AM: worn marble
> tables, bentwood chairs, a brass kanaka coffee pot on a small gas
> burner behind a wooden counter, shelves of tea glasses and spice
> tins, a wall clock, framed black-and-white photos of old Raml
> trams, one empty table by the window with a small brass plaque,
> through the open window the dark Corniche and the sea with a
> distant lighthouse glow, warm amber lamplight against deep teal
> night, empty of people, no characters, no text, no signs with
> readable words, no watermark, wide 16:9 composition with clear
> floor space in the lower third for character sprites.

## Verification checklist (before any batch)

- [ ] PNG has a real alpha channel (check color type + alpha stats);
      composite over pure black and pure white — no checkerboard,
      no white matte box.
- [ ] No white/colored halo fringe on the dark composite, especially
      around cap, moustache, hands.
- [ ] Generations 1–3 are recognizably the same man (face, moustache,
      build); reject and regenerate on drift, do not accept near-miss.
- [ ] Same canvas size, character scale, and feet baseline across
      1–3 (overlay at 50% opacity; head/feet anchors within a few px).
- [ ] Sprite reads clearly at phone size over the Generation 4 plate.
- [ ] Report Flow account used + credits consumed for the 4 gens.
- [ ] Marwan approves the look; Marko approval recorded.

If alpha is fake/fringed: regenerate on flat chroma green and key
out, or background-remove, then re-verify. If alignment drifts:
full-sprite-per-variant strategy stands (already the default);
paper-doll layer separation only if pixel-stable.
