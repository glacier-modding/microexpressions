# microexpressions

A Glacier 2 FaceFX editor.

## Prerequisites

You will need to download a model for lip-syncing to output IPA phonemes. I recommend [wav2vec2-lv-60-espeak-cv-ft (ONNX)](https://huggingface.co/onnx-community/wav2vec2-lv-60-espeak-cv-ft-ONNX), specifically `model_q4f16.onnx` (the 4-bit quantized one with 16-bit floats, ~197 MB).

## Usage

The GUI is very much a work in progress. I recommend using the CLI.

*The following commands assume you use Git Bash as your shell, or are on a Unix (macOS, Linux, etc.) system.*

Setup (Or pass `--game` and `--speech-model` on each command.):

```bash
export MX_GAME_DIR="<the game's install folder>"
export MX_SPEECH_MODEL="<folder holding model.onnx and vocab.json>"
```

If you have a mod folder you want to bulk convert (needs to contain `.dlge.json` files, and a **already decoded audio file**, WWES can't directly be used):

```bash
mx dialogue <mod folder>
```

Animate a single audio file:

```bash
mx generate take.wav --new-line mymod/guard/Greeting_001 --into <mod content folder>

mx generate take.wav --replaces <line id or path> --into <mod content folder>
```

## Things Worth Knowing

You **MUST** generate the animations with the actor in mind. If you generate it for 47, it won't look right on a male or female NPC.

(Control with `--actor Agent47`, or leave blank for an NPC.)

*Articulation* controls how much the mouth moves. `1.0` is the value the game uses.

*Liveliness* allows you to turn down head, eye, and brow movement (or turn it off with a value of `0`).

*Seed* controls the RNG seed. If you're animating a bunch of files from the same actor, I'd recommend keeping it the same across all that actor's lines so that they appear visually consistent.

## Tech Stack

It's the stock Atampy26 stack.

## Credits

- [OpenFaceFX](https://github.com/OpenFaceFX/OpenFaceFX)
- Anthony Fuller
- Dafitius
- Atampy26
- Notex
- Pavle
- AtomicForce
