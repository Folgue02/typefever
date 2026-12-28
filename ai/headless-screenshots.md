# Screenshots without opening windows

Notes for AI sessions working on typefever. Take screenshots of the game headless, never by launching it on the user's desktop: windows popping up interrupt the user.

## The tool

`tests/screens.rs` draws the real app offscreen with `egui_kittest` (wgpu) and saves PNGs. It's an ignored test:

```bash
TYPEFEVER_SHOTS=stats,compare TYPEFEVER_SHOT_SIZE=1300x860 cargo test --test screens -- --ignored
```

- Output: `target/screens/<screen>.png`, under the crate's own folder (`CARGO_MANIFEST_DIR`), even when `CARGO_TARGET_DIR` points elsewhere.
- Screens: the list `ALL` in `tests/screens.rs`, the same names as `TYPEFEVER_DEV_SCREEN` (`src/app/dev.rs`).
- It runs 60 frames at 1/60 s before the picture, so entrance animations settle.
- Sizes worth checking: `1300x860` (wide) and `470x860` (narrow, below `size::NARROW`). The user plays at `ui_scale` 1.7: use a settings copy with that scale (below) to see what they see.

## Use a copy of the settings, never the user's

The app reads its settings from `$XDG_DATA_HOME/typefever/settings.json`. Copy the user's `~/.local/share/typefever/settings.json` into a scratch folder (races on test screens are made up) and point `XDG_DATA_HOME` at it, so nothing of theirs changes. Set `TYPEFEVER_NO_STEAM=1` too.

To compare palettes, make one copy per palette and edit `palette` in each `settings.json` (the presets are in `src/settings.rs`, `Palette::presets`). Worst cases for the background: Graphite (near-white lines) and Lagoon (bright cyan).

```bash
for pal in Lagoon Graphite; do
  XDG_DATA_HOME=/path/to/scratch/xdg-$pal TYPEFEVER_NO_STEAM=1 TYPEFEVER_SHOTS=compare \
    cargo test -q --test screens -- --ignored
  mv target/screens/compare.png shots/compare-$pal.png
done
```

## Trying a change before deciding on it

For design experiments, work in a throwaway git worktree outside the repo (`git worktree add --detach /scratch/exp develop`) and don't commit there. Put the variants behind one environment variable (for example `TF_RX=none|fold|veil|both`), build once, and screenshot every variant. Then lay the PNGs out side by side (PIL) to compare. Remove the worktree when done (`git worktree remove`).

The background animation isn't fully deterministic between runs: line positions shift a little from one run to the next. Compare patterns across palettes, not single pixels.

## Don't

- Don't launch the game binary to take screenshots (no `hyprctl`/`grim` window tricks).
- Never kill a `typefever` process you didn't start: the user may be playing.
