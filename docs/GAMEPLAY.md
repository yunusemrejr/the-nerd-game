# Gameplay: how the pieces become a game

One loop, repeated forever: the island poses a situation, the player acts on it, an explanation arrives after the action, and the tutor net decides what the island poses next.

## The loop

1. **Explore.** Yunoko walks Kelvin Island in third person. Zones (docs/WORLD.md) light up the HUD zone banner when entered.
2. **Offer.** The tutor picks the next concept (see "Choosing the next concept"). Rust spawns one *offer* in the player's zone or a neighbouring one: a point of interest (POI) with a short in-world cue (a lit window, a creature pacing, a person waving a notebook). The quest card says what was noticed ("Mika is stuck at the pier"), never "learn X".
3. **Engage.** E near a POI opens its encounter (`content/<field>/encounters*.json`). The encounter kind decides the surface: `margin` opens the Margin overlay, `npc` opens dialogue, `device` opens a calibration panel, `creature` opens the Margin with the creature's observed path, `discovery` shows a short found-object scene, `explore` is a destination the player walks to.
4. **Act.** The player sketches, chooses, calibrates or walks. The simulation shows a physical consequence (bridge holds or sags, creature falls in step or out of it), never a red cross.
5. **Explain.** On success the Eureka card for the encounter's concept unlocks (toast, bell, notebook entry). On failure the character offers the next hint level (the three hints in the encounter) and the player may retry or walk away; walking away is a recorded soft failure, never a block.
6. **Record.** `PlayerModel::record` updates BKT mastery, stability and hint counts. The Genius Ladder tier of the field recomputes. The tutor picks again.

## Choosing the next concept (nerd-tutor + nerd-brain)

Inputs: the concept graph, `PlayerModel` (mastery, forgetting, attempts, hints), the last few outcomes, the time of day and a seeded RNG. Candidates are the unlocked concepts (all prerequisites above the mastery threshold) plus due reviews (forgetting curve below its threshold). A small policy net scores each candidate from: expected mastery gain, difficulty fit against recent success rate (aim for about 70 percent success), field balance (math, physics, cs interleaved), novelty, and zone fit. The net output is sampled with a temperature, so the order is random but steered; Before the net picks, a few hard rules narrow the candidates, each only while it leaves a choice (`Director::pace`): never something the player has just shown to know; every third offer is a review when one is due, taken from the lowest unfinished step of the ladder; new concepts lie at most three tiers above the ladder; and offers stay in one zone for up to four in a row, starting with the zone the player walks to on their own.

Learning runs on the island's clock, one day for twenty minutes of play. Forgetting asks for a review and marks the note as fading. It never closes a door again: prerequisites and the ladder count what was learned, not what is remembered today. A concept with several encounters takes turns between them, so a review is a different scene. The net is a few hundred weights; one decision costs microseconds.

## Characters

- Each named character and each resident has a brain: a steering net (movement through the crowd and around obstacles, from `nerd-brain::crowd`) and a speech net (`nerd-brain::speech`: act, topic and tone from the context, then the grammar candidates ranked by the ranker). The speech context uses the real mastery and time of day, so what Mika says changes with what the player has learned.
- Daily routines follow the hour: breakfast in the canteen, lab hours, a walk at dusk, bed at night. The steering goal changes with the hour; the speech act changes with the situation.
- Residents with no encounter still talk: overheard lines, greetings, gossip. Lines come from `content/dialogue/*.json`; no line is longer than 140 characters; the player never sees a template placeholder.
- Teaching characters carry encounters. A character never quizzes; they wonder aloud, ask for help, or challenge.

## The Margin in play

The Margin overlay (docs/BRIDGE.md) gives the player a gridded page. The puzzle (`nerd-margin::generate_puzzle(goal, seed, difficulty)`) supplies the given curves (blue), the target and obstacles. The player's stroke is fitted to a line, parabola, circle, sine or exponential (`fit.rs`); the fit is drawn in red, its equation shown, and Submit runs the sandbox simulation: the world object follows the fitted law and the result is shown in the 3D world behind the overlay. Verified solutions draw in green. Hints are yellow and cost nothing but are counted by the tutor.

## Infinite parts

- The island is bounded and hand-shaped. Beyond the shoreline the Floe Sea is an endless seeded plain of ice floes: chunk contents come from a hash of (world seed, chunk coordinates), so any distance is valid and identical on every visit; nothing is stored.
- Each floe chunk may hold a *find* (a discovery encounter). The concept behind it is chosen by the tutor, not by the chunk, so the same place can teach different things in different saves.
- The tutor never runs out: the graph is a few hundred concepts, reviews recur through the forgetting curve, and parameters of every encounter are drawn from ranges with the seed, so the same concept is met in new numbers.

## State and saving

One save blob: world seed, player position, clock, the learner (`PlayerModel`), unlocked cards, the director's place in the offer sequence and the standing offer; an open encounter is saved as its offer. Anything that points into content is stored by id, and ids the build no longer has are skipped, so a content update never invalidates a save. Three slots, plus an autosave after every recorded encounter, on zone change and when the tab is hidden. Saves are validated on load and rejected, never half applied.

## Surfaces owned by Rust, drawn by JS

- 3D world, characters, weather, sky: frame packet (docs/ABI.md).
- HUD, dialogue, Margin canvas, notebook, menus: UI bridge messages (docs/BRIDGE.md). Rust sends state changes only; JS never invents game state.
- Sound: `AudioEvent`s from Rust; zone, weather and mood change the music.

## Budgets

The whole gameplay layer (tutor decision, 64 steering agents, speech selection) stays under 1 ms per frame on the target laptop; tutor and speech decisions run on interaction, not every frame; the crowd updates on a fixed 30 Hz step and renders interpolated.
