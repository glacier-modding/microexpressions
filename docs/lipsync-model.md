# Where the lip-sync model comes from

You may see all the code in the lipsync crate, and understandably wonder: how did we get here?

The answer is through a combination of statistical modeling and hand-tweaking.

First, let's talk about the source material, the game's 200,000+ animsets:

- The lines were made with FaceFX's event templates and then baked down to plain curves.
- Seven lines were left unbaked as of Steam build 27284921 (macOS, checked on 29/12/2026). They still carry the events they were built from, which are one per phoneme, plus stress, silence, tempo, gaze and phrase events.
- The mouth curves, `Adams_Apple` and `Nostril_Dilate` follow the phonemes.
- Every other curve is a fixed template fired by one of those events.
- There are no presets for different kinds of dialogue. Lines ending in `.`, `!` or `?`, and lines from different folders, actors or packages, all show the same gesture statistics once their length is matched.

## The mouth

Each sound pulls each speech target towards a value, with a per-target strength. The weight a target ends up with is given by this formula:

```
weight(t) = sum(strength * nearness * value) / (rest + sum(strength * nearness))
```

- `nearness` is 1 at the sound and fades over about 0.04s on either side. The peak is rounded over 0.035s so curves get no corner at each sound.
- The mouth runs 0.017s ahead of the sound.
- A pause counts as a sound that pulls everything to zero. That pull repeats every 0.05s through any stretch of >= 0.08s that is quieter than 1/10 of the line's loud level (its 90th-percentile loudness), starting 0.05s in from each end.

### Why strengths per target?

4 of the unbaked lines have real speech in them (415 phonemes total with the game's exact timings).
Giving each phoneme one shape and easing between them reproduces ~64% of the variance in the game's mouth curves for those lines. Letting each phoneme pull each target with its own strength reproduces ~83%. Much closer!

Both numbers are fits to those same 4 lines, and the second model has twice as many numbers to fit, so the gap flatters it. They also rely on the game's exact timings, which the tool doesn't have. See [how close it gets](#how-close-does-it-get) for what it manages from audio alone.

The strengths that come out do make physical sense: `p`, `b`, `m`, `f` and `v` force `open` shut, while `t`, `d`, `n`, `k` and `g` barely touch it.

### How was the table fitted?

1. I ran 942 of the game's lines through the same phoneme recognizer the tool uses.
2. I fitted a value and a strength for each of 28 sound groups on each of 11 targets by gradient descent, against the game's curves sampled at 60 FPS. Strengths were kept between 0.1 and 30.
3. I held back half the lines while picking the shape of the pull. A pull with long tails explained ~64% of the variance on the held-back half, beating a bell curve at ~62%. (Different lines and different timings from the 4 above, so these don't compare with the numbers there.) Rounding its peak didn't meaningfully change the fit, and cut the keys written by 1/5, so I kept the rounded one. The final fit uses all the lines.
4. A fit like this under-reaches. The recognizer's timings are a bit off, so the fit hedges towards the average and peaks come out about 1/5 too low. To fix that, I widened each target's values around its average while speaking until the top of its range (99th percentile) matched the game's. That costs about 3 points of fit (65% down to 62%), but gets the range right.
5. I dropped values under 0.05.

### Held / wordless sounds

When the voice carries on with no new sound, the game keeps most of the last sound's shape while the voice is loud, and ~1/2 of it when quiet. Where there are no words at all (grunting/laughing/etc.), the game opens the mouth about 1/2 the time, to roughly 0.35 on `open` and `wide`.

### How close does it get?

Running the tool itself on those 942 lines, with the recognizer's timings, the mouth curves reproduce ~61% of the variance in the game's. The previous blend, which gave each sound a single shape, managed ~57% on the 400 of those lines I ran both on, vs. ~61% for the new one on the same 400.

## Gestures

For each gesture curve, I measured about 4,900 of the game's lines to see:

- How often does it appear at all? (grouped by line length)
- How many movements are there per second, and when does the first one start?
- How big is each movement, and how long does it last?
- Which shapes repeat? (could I find a template?)

The fixed shapes (glances, blinks, swallows) are copied exactly as measured. Head nods and leans vary too much for that, so they're drawn from ranges that match what I measured. Some examples:

- Eye glances up or down are always 1.12, 1.68 or 2.8 in size. There in 0.2s, held until 0.32s, back by 1.05s.
- The head dips 0.37s after the voice starts in about 70% of lines, and lifts just ahead of it in about 1/4.
- After its last nod the head eases to 1/5 of that nod around the end of the voice, then takes 1-2s to come to rest.
- A swallow always lasts 0.83s.

Which movements happen, when and how big is left to RNG. I tweaked those chances until the generated lines were close to the game's on presence, rate and size. Most presence figures are within a few points, but three are still 10-16 points off: head roll is too rare in lines under 1.5s (36% vs. 52%), while swallows in 1.5-3s lines (69% vs. 56%) and squints in lines over 6s (94% vs. 84%) are too common.

## What it does not capture

- The table was fitted on lines by male actors, each under 20 seconds.
- The game places its gestures on stressed syllables found by FaceFX's analysis of the line. In the 4 unbaked speech lines, every stress event starts exactly on a phoneme, almost always a vowel. The tool uses peaks in loudness instead, so gestures match the game's in kind and frequency, but not moment for moment.
- The recognizer gives one moment per sound and no length, so full closures in the middle of speech are placed less exactly than in the game.
- The tool writes about 1/3 more mouth keys than the game does (74/s, vs. 55/s).
- I didn't find anything in the audio that tells a wordless sound the game opens the mouth for apart from one it doesn't. Snoring is a pretty big miss.
- The game also has separate mood overlays (`Moods`, `HM_Moods`), which I haven't looked into yet.
