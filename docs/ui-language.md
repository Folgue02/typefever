# typefever UI language

The rules every screen follows, so the game feels like one thing. When a new
screen or widget does something different, either it follows these rules or
this file changes first.

## Where you are: pages and breadcrumbs

- **Home** is the root. Everything else is a **page** one or more levels below it.
- Every page except the race itself and its results starts with **breadcrumbs**
  at the top left: `Home › Singleplayer › Training`.
  - The current page is the last crumb: accent icon, bright and bold.
  - Earlier crumbs are dim and clickable, and take you back to that level.
  - On the right of the same line: an `esc` badge and where Esc goes ("home",
    "singleplayer", "back").
- There are **no "Back" buttons**. Going up is always Esc or a crumb.
- Menu pages (Play, Stats, Settings) share one max width (`PAGE_WIDTH`), so
  their breadcrumbs sit in the same place.

## Moving around: keyboard first

| Key | Meaning |
| --- | --- |
| `h j k l` / arrows | Move between items. Lists move with `j k`, tile rows with `h l`. |
| `l` / → | Open the selected item (in lists). |
| `Enter` / `Space` | Activate the selected item. |
| `Esc` / `Backspace` | Up one level, everywhere except while typing (a race, a text field). |
| `1`…`9` | Jump straight to the n-th item and activate it. |
| Letters | Shortcuts on Home only (`p` singleplayer, `m` multiplayer, `s` stats, `,` settings, `q` quit). |

- Right after typing (the results screen), input is ignored for a second, so
  a last Backspace from finishing the race doesn't leave the results.
- Holding a movement key repeats it on the game's own clock: after 250 ms,
  then 25 steps a second, whatever the system's key repeat is.
- Every page shows its keys: as `key hints` under the content, or as badges on
  the items themselves.

## Interactive items

- One look for every clickable thing (`widgets::highlight`):
  - **Hover**: a soft light fill.
  - **Selected / keyboard focus**: a stronger fill plus the accent outline.
  - Buttons get the outline on hover too.
- Hovering an item also selects it, so mouse and keyboard never disagree.
- Item anatomy, left to right: icon (accent when selected), label, one-line
  hint in dim text, then on the right a status icon (lock, `›` for sub-menus)
  and its key badge.
- **Lists** for choosing among modes or options, with a detail panel on the
  right describing the selected item. **Tiles** only when a page just splits
  into a few big branches (Multiplayer → Casual / Ranked).
- Not available yet: still shown, with a lock icon and the reason ("Coming
  soon", "Coming with online play"). Activating it shows a toast, never
  nothing.

## Look

- Sizes come from `widgets::size`: caption 12, small 13, body 14, label 16,
  heading 18, title 22, breadcrumbs 28, display 38. No other font sizes.
- Rows are 56 px (40 px for compact rows and buttons). Corners: 12 for items,
  16 for cards.
- Content sits on translucent cards over the animated background. Colors only
  from the palette: `text`, `text_dim`, `accent`, `error`, `card`, `background`.
- Text is sentence case. Hints and key hints are short and lowercase
  ("choose", "open", "esc home").

## Motion and sound

- Changing page: the old page slides out and fades, the new one slides in from
  the direction you went (deeper = from the right). About 0.1 s out, 0.3 s in.
- Moving inside a page: selection fill and outline animate over ~0.12 s.
- "Reduce motion" turns slides, shakes and fills-up into instant changes.
- UI sounds: hover, move, select, back, adjust. Typing makes no sound; only a
  mistake does.
