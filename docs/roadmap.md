# typefever roadmap

Decisions taken so far, and what each one needs. The reasoning behind most of these is in [player-research.md](player-research.md).

Status: ✅ done · 🟡 partly done · ⬜ not started

---

## 1. Fonts, size and UI scale

Readable, steady text is what players care about most. Bad fonts and text that moves got other games negative reviews.

- 🟡 **Race text font picker.** Choosing a system font already works. Still to do:
  - Group the list: **Monospace** in its own category, separate from proportional fonts. fontdb reports this per face (`FaceInfo::monospaced`).
  - Preview each font in the list, or at least show a sample line in the race font under the picker.
- 🟡 **Race text size.** A slider exists (16–40). Keep it next to the font picker.
- 🟡 **Interface font picker.** Works. Use the same grouped list as the race font.
- ⬜ **UI scale** that affects everything (menus, stats, charts, race text). Use egui's zoom factor (`ctx.set_zoom_factor`) so it scales the whole UI evenly. Offer about 75%–200%, keyboard shortcuts Ctrl+= / Ctrl+- / Ctrl+0, and save it in settings.
- ✅ **Reduce motion** setting exists. Make sure it also turns off the mistake shake and the caret glide.

## 2. Caps Lock warning

In another game, a parent unplugged their keyboard because the game silently rejected keys while Caps Lock was on.

- ⬜ While racing, if Caps Lock is on, show a clear but calm notice near the passage, such as "Caps Lock is on". Keep it visible until it's turned off.
- egui doesn't report the Caps Lock state directly. Detect it from typed text instead: a capital letter typed without Shift held (or a lowercase one typed with Shift held) means Caps Lock is on. Clear the warning when a normal letter comes through.
- ⬜ Later: the same approach for a likely **wrong keyboard layout** (several mistakes in a row where the typed key is the expected key on another layout, such as y↔z or a↔q).

## 3. Mistake tracking and practice

The most-voted Monkeytype request (89 👍) is a list of the words and letters you mistype most.

- ✅ Most-missed keys on the results screen for each race.
- ⬜ **Track across all races:** save mistyped letters, letter pairs (such as "th" or "ei") and whole words to history, not only per race.
- ⬜ **"Your weak spots" stats page:** worst letters, worst words, and slowest letter pairs, with trends over time.
- ⬜ **Practice mode** that builds texts from your weakest words and letters:
  - Mix weak words into real-looking sentences or word lists, weighted by how often they're missed.
  - Words leave the drill once you type them correctly several times in a row.
  - Practice runs are tagged as practice and don't count toward rank or personal bests.

## 4. Match history and racing yourself

- 🟡 **Match history.** Every race is saved (WPM, accuracy, time, passage). Still to do:
  - A browsable history screen: list of races, filters (solo / casual / ranked, passage), and opening an old race to see its details.
  - Save the full **keystroke timeline** of each race (character + timestamp). That makes replays and ghosts possible and is also the data anti-cheat needs.
- ⬜ **Race yourself:** a ghost of your own run racing beside you, shown on the progress track and as a second caret.
  - Options: your personal best on this passage, your last run, or any race from history.
  - Show the live gap ("+1.2s ahead").
- ⬜ **Replays:** play back a past race keystroke by keystroke.

## 5. Multiplayer modes

Two queues from the start:

| | **Casual** | **Ranked** |
|---|---|---|
| Matchmaking | Anyone, no skill matching | Players of similar rating |
| Rating | Not affected | Gains and losses after each race |
| Friends / private lobbies | Yes | No (public queue only) |
| Bots / ghosts | Only if clearly labelled | Never counted as real opponents |

- ⬜ **Rating:** Elo/Glicko-style, based on finishing position, with WPM and accuracy as tiebreakers. Show a visible tier (such as Bronze → Diamond) plus the number.
- ⬜ **Placement races** for new ranked players, so a 120 WPM newcomer doesn't flatten beginners.
- ⬜ **Empty queues:** never secretly fill lobbies with bots, which was the top complaint about Final Sentence. When nobody is around, offer racing **ghosts of real players' recorded runs** near your rating, clearly labelled as ghosts (the approach players liked in Typers Combat). This reuses the keystroke timelines from section 4.
- ⬜ **Friends first:** Steam invites, private lobbies, a lobby list for casual play, and a quick "race again" with the same group.
- ⬜ **Anti-cheat before ranked leaderboards:** the host validates keystroke timing, accounts get flagged, and flagged players are matched against each other.
- Launch with **one main online mode**, so a small player base isn't split.

---

## Later / under consideration

- Typo handling setting: TypeRacer-style forced fixes (current) or Monkeytype-style typing through errors.
- Text packs: clean by default, custom text import, a code pack, and no repeats until the pool is used up.
- Daily goals, CSV stat export, percentile ("faster than 82% of players").
- Steam Cloud saves, achievements, rich presence.
- Measure input latency and keep it near one frame.
