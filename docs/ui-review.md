# typefever UI review

A critique of the screens as they render on `develop` (762d8b8), multiplayer first, with mockups of better layouts and a small layout system every screen can follow. Nothing in the game code changed. This is for choosing a direction.

- **Screenshots of the current game:** `docs/ui-review/shots/`. Each screen is shot at 1300 × 860 and at 470 × 860 (`-narrow`), at UI scale 1.0 with your palette (Lagoon) and UI font (Adwaita Mono). `*-scale17.png` are at your real `ui_scale` of 1.7, where a 1300 px window is only about 765 logical px wide.
- **Mockups:** open `docs/mockups/index.html` (serve `docs/` over HTTP, e.g. `python3 -m http.server -d docs`, so the icon font loads). It shows every mockup at both widths, with a palette switcher. Static renders are in `docs/mockups/png/`.
- **Layout system:** `docs/mockups/layout-system.html`. **Key badges:** `docs/mockups/keycaps.html`.

**Decided so far**
- The top-right squad corner (squad slots, divider, profile with level ring and rank, gear box) stays exactly as it is. The mockups draw it the way `home.rs` does, including fewer slots on narrow windows.
- Casual lobby: chat on the left; on the right, players sorted by last round's place, then the vote. The pinned action bar at the bottom is in.
- Squad: its own page instead of the 660 px modal. Management only: members with inline actions on the selected row, the squad code and an invite list on the side, Leave / Invite friends in the bottom bar. No play controls; the leader starts things from the menu.
- Custom match setup: team cards with colors and averages under a balance bar; the teams get the whole page; the settings live in a **Match settings dialog on s** (the header chip shows the current setup and opens it; Shuffle teams moves to t). In it: mode (radio list) and **free numbers instead of presets**: a rounds stepper (1–15, type a number or h/l, with Best of / Play all rounds) and a **grace time** stepper (seconds after the first finisher, today fixed at 50 s); the selected player shows its move-to-team keys; Start match is the one primary button. Back goes to Squad race.
- **Players are always shown with their avatar and level badge** (the same picture + level chip as the squad corner), in every list: lobby, squad, teams, results.
- **Player details on enter:** in any results list, j/k (h/l across teams) moves over players and enter opens a dialog with their numbers for the round in view (wpm, accuracy, errors, raw wpm, time, consistency, plus a per-round table in "All rounds"), with Profile (p) and Watch replay (w). This replaces the "Your race" panel: your own numbers are one enter away, like everyone else's.
- Custom match results: the outcome is the title; the round pips are a switch, **q / e** step through All rounds, R1, R2 (All rounds is the default and shows each player's average). XP is a small chip in the header. Since enter opens player details here, Match setup moves to **s**; it goes back to the setup page (changing the next match is setup work, not part of the results).
- Online (casual) results: your place is the title (with wpm and XP); phase stepper and next-round clock in the header; standings rank everyone, live rows for players still typing; q/e switch between This set and each round; enter opens player details (incl. speed graph and missed keys); Lobby & chat is the primary button on esc, Leave lobby on x.
- Key badges become **raised keycaps** (option B: lighter face, 3 px lip, soft shadow), one cap per key (`h` `j` `k` `l`, `ctrl` + `,`, `shift` + `l`).
  - Labels are **symbols** where a keyboard has one: tab, shift, arrows and backspace use Phosphor glyphs (already embedded); letters, digits, `esc` and `ctrl` stay text.
  - **Enter** is a slightly wider rectangular cap with the ↵ glyph (Phosphor `ARROW_ELBOW_DOWN_LEFT`); **Space** is a wide cap with a small drawn bracket. On the filled main button the caps turn accent-colored.
  - In egui: a keycap is two rounded rects (lip, then face) plus the label; the space bracket is three line segments.

- **Stats tiles get background glyphs** (`docs/mockups/stats-tiles.html`, `?compare` for the rival view). `tiles()` in `stats_screen.rs`:
  - Glyphs, Phosphor Light via `fonts::icon_light`: full avg `GAUGE`, best race `TROPHY`, races `ROAD_HORIZON`, accuracy `CROSSHAIR`, skill tier `RANKING`, exp level `STAR`.
  - Mark: font size 1.15 × tile height, `pal.accent` at 0.13 alpha, clipped to the tile, centered so 10% of it bleeds off the right edge and 14% off the bottom (less than the Multiplayer cards, so these small glyphs stay recognizable). Text stays left of it.
  - Tiles are glass (`paint_glass`), no accent tint on top.
  - Compare: same marks; compare tiles grow from 82 to 92 px (mark 100 px). The rival line is "rival 109.4" in `them_color` lifted 40% toward `text` (today's pure line color is too dark on most palettes), then the gap: accent when you lead, `them_color` when they lead, dim "even". A 2 px bar along the tile bottom in the leader's color (dim when even).
  - Narrow (< `size::NARROW`): 3 per row, same tile and mark. One breakpoint instead of today's 900 / 520.
- **Readability over the background: dim the folds, and veil the lines behind off-card text.** Tested in the real renderer with the headless screenshots (evidence: `shots/readability-*.png`; how: `ai/headless-screenshots.md`).
  - Cause: each ribbon is 34 additive lines. Where the twist turns (`angle.cos()` near 0) the lines bunch up and their sum saturates to white. That's the "intertwine" the user sees, on cards too: dimming each line by a fixed factor doesn't help because the bunched sum still saturates.
  - Fix 1, folds (`background.rs`, `ribbon()`, per point, before the color is pushed): keep light per area constant by dimming each line by its spacing:
    `let gap = spread(x) * h * angle.cos().abs() / (LINES - 1) as f32; brightness *= (gap / 3.0).clamp(0.12, 1.0);`
    Removes the hot spots on every palette, cards included; the ribbons keep their look elsewhere.
  - Fix 2, veil: text drawn straight on the background reports its rect each frame, like glass does (`widgets::text_guard(ui, rect)`, collected and cleared next to `take_glass`). The background, after the ribbons and vignette, paints per rect `epaint::Shadow { offset: [0, 0], blur: 36, spread: 6, color: pal.background at alpha 215 }.as_shape(rect.expand(4.0), 10.0)`: a soft halo in the background color, normal (not additive) blending, so it bounds the brightness behind the text.
    Guard: page header (crumb line, title galley, the right-hand side, status line), section headers and their hints, key hints, round switches / phase steppers and action-bar text. Not cards: they have glass.
  - Checked on Lagoon, Graphite (worst: near-white lines), Ember and Aurora; Nebula and Rosé sit between them.
  - Not chosen: a header scrim band (hides the lines across the whole top, heavy), per-palette brightness caps (the folds saturate whatever the cap), calming the background on text pages (loses the look the user likes), text outlines (egui has no cheap outline; shadows from offset copies look dirty at small sizes).

---

## The short version

The UI isn't ugly; the parts are good (cards, icons, glow, key badges, the singleplayer list + detail page). What's missing is **page structure**. Each multiplayer screen is a vertical pile: 28 px breadcrumbs, then cards, then a `horizontal_wrapped` row of buttons that all look nearly the same, then a line of key hints. No screen answers "what is this page, what's happening, what do I press" in a fixed place.

Top problems, ranked by impact:

1. **Nothing marks the main action.** `action_button(…, primary: true)` is a slightly tinted card, and the same tint marks the *selected option* in mode and rounds pickers. On the squad lobby and custom setup, "Classic race" (a choice) and "Start race" (the action) look identical.
2. **Narrow windows break.** At 470 px the squad dialog is cut off on both sides (fixed 660 px), and the lobby, casual and custom pages overflow the right edge. Breadcrumbs collide with the `esc` hint. Results text overlaps. The app is meant to work in a vertical window, and it doesn't.
3. **Results put the wrong thing first.** Every results screen opens with the XP bar. In multiplayer your place, the team score and the standings come second, and the buttons fall below the fold.
4. **Navigation takes the space content should use.** 28 px breadcrumbs are the biggest text on every page (bigger than titles: `CRUMB` 28 > `TITLE` 22). Add the lobby banner and the top bar, and the first ~190 px of an 860 px window are chrome. At your 1.7 scale that's 38% of the window.
5. **The same thing is drawn four different ways.** There are four player-row designs, three names for the same role (host, leader, owner), seven breakpoints, two key-legend widgets, and the same icon for unrelated things. Every screen feels hand-made because it is.
6. **Timers and phase hide at the bottom of cards.** The casual vote clock sits under the options, and "round 3 starts in 6 s" is a dim 14 px line. The cycle (vote, then 3 rounds) is never shown as a whole.

Directions to choose between (details in [Directions](#directions)):

- **A · Room + side panel (recommended).** Fixed page anatomy: header with status and timer, main column, a 340 px side panel, and a pinned action bar with one filled primary button. Lobbies put **people first**: chat as the main column, players (ranked by last round) and the vote on the side. Below 860 px the side panel stacks or goes behind tabs.
- **B · Stage.** One centered column of about 760 px. The current phase is a big hero ("What do we race next? 0:11"), people are an avatar strip, and chat is a dock. It looks the same at every width and is very console-like, but holds less.
- **C · Fix in place.** Keep today's structure and only do the cheap, system-level fixes: a real primary button, segmented choices, small crumbs, one player row, one breakpoint, results reordered. Fastest; it doesn't fix grouping.

---

## Systemic problems (all screens)

These are listed first because fixing them fixes most per-screen issues at once.

### S1. No primary action, and choices look like actions (high)
`kit.rs:76` `action_button` uses `primary` for two meanings: "this is the main button" and "this option is selected" (`squad.rs:176`, `custom_match.rs:411`, `custom_match.rs:421`). The primary fill is `accent @ 22%`, barely different from the secondary fill. Result: on `shots/lobby.png` and `shots/custom.png` there are 6–9 buttons of near-equal weight and the Start button isn't the strongest thing on the page.
**Fix:** a filled accent primary, at most one per screen. Choices use a segmented control or radio list, which never looks like a button. See `layout-system.html` → Components.

### S2. Narrow windows overflow (high)
- `squad.rs:470` `ui.set_width(660.0)` on the squad / invite modal: at 470 px it's clipped on both sides (`shots/squad-narrow.png`, `shots/invite-narrow.png`). You can't see Close, the names or Leave.
- Lobby, casual and custom pages overflow the right edge (`shots/lobby-narrow.png`, `shots/casual-narrow.png`, `shots/custom-narrow.png`). The likely cause is the breadcrumb row (`kit.rs:144`): at 28 px "Home › Multiplayer › Casual lobby" is wider than the window, and `horizontal` grows the parent, so cards after it get a too-wide `available_width`.
- The right-aligned `esc` hint is drawn over the last crumb (`shots/casual-scale17.png`, `shots/squad-play-narrow.png`, `shots/custom-results-narrow.png`).
- Results: on the custom-match score line the trophy overlaps the "2", "team average85.0" runs together, and "errors" wraps into "err / ors" (`shots/custom-results-narrow.png`).
- Seven different width breakpoints: 520 (`racing.rs:331`, `home.rs:136`), 640 (`settings_screen.rs:282`, `home.rs:135`), 720 (`play.rs:356`), 760 (`custom_match.rs:330`), 860 (`STACK_BELOW`, `mod.rs:60`), 900 (`casual_lobby.rs:255`), 1100 (`home.rs:135`). So at a given width, some pages are "wide" and others "narrow".

**Fix:** one breakpoint (860, the existing `STACK_BELOW`). Crumbs shrink to 13 px and hide when narrow. Modals take `min(660, available - 32)`. Every row elides text instead of growing.

### S3. Breadcrumbs used as the page title (medium-high)
`CRUMB = 28` (`widgets.rs:27`) makes navigation the loudest text on every page, and the actual page has no title or status line. On Results the crumbs say "Home › Results" while Esc says "lobby" or "leave squad": the trail doesn't match where you are (`shots/casual-results.png`, `shots/custom-results.png`).
**Fix:** a page header with small crumbs, a 28 px title, a one-line status, and on the right the phase and timer. The Esc destination appears once, in the action bar.

### S4. Four player rows, three role names (medium)
- Casual: 48 px row, 34 px avatar + level ring, "Level N" subline, wpm + vote icon (`casual_lobby.rs:388`).
- Squad lobby page: 44 px avatar, no ring, "crown host" text, "Lvl N" at the far right (`squad.rs:213`). It also shows *your* level from the lobby data (Lvl 12) while the top bar says Level 8.
- Custom setup: 40 px avatar + ring, crown icon only, no label.
- Squad dialog: 40 px + ring, "crown leader", and an "unranked" trophy on every row (noise until ranked exists).
- Race: 52 px avatar squares with no ring (`racing.rs:808`). Standings: 40 px rows (`net.rs:546`).

The same person is "host" on one screen and "leader" on the next.
**Fix:** one `player_row` widget (avatar + level badge, name + tags, one dim status line, one right metric) and one word, **leader**.

### S5. Two key-legend widgets plus badges, all repeating each other (medium)
Buttons carry key badges, and then a `key_hints` line (`kit.rs:120`) or a clickable `icon_legend` (`kit.rs:99`) repeats the same keys underneath (`shots/lobby.png`: "enter start · i invite · x leave" under buttons that already say `enter`, `i`, `x`). The custom setup legend has seven entries.
**Fix:** keys live on the buttons. The action bar keeps a short hint list only for keys that have no button (`j k`, `H L`, `t`).

### S6. Translucent cards over bright lines hurt legibility (medium)
`widgets::card` fills at 86% alpha. Where a bright background line crosses a card, dim text disappears: "40 races" on `shots/stats.png`, the vote card on `shots/casual.png`. The vote-share fill (`accent @ 10%` behind half the row) also reads as a second, misaligned card.
**Fix:** cards at about 92% plus a light backdrop blur where egui allows it (or a darker band behind dim text). Show the vote share as a thin bar under the option.

### S7. Icons mean several things (low-medium)
`USERS_THREE` is Multiplayer, Squad, the squad banner and the players section. `SWORD` is Ranked, Custom match and Team B. `FLAG_CHECKERED` is Classic race, the "mode" section, the "rounds" buttons (all three), Results and "2nd place".
**Fix:** one meaning per glyph. Mark teams with their color, not an icon.

### S8. The banner costs a row (low-medium)
`banner.rs:57` adds a full-width 32 px strip ("In a squad of 4 · you start the races") under the top bar. It repeats the squad avatars right above it. The top-right corner stays as is, so the option is to move the banner's text into the page header's status line on lobby pages and keep the strip elsewhere. Not decided.

---

## Screens, multiplayer first

### Casual lobby: `casual_lobby.rs` (`shots/casual.png`, `-narrow`, `-scale17`)
What's wrong, by impact:
1. **The clock is at the bottom of the vote card**, under three 96 px options. At your 1.7 scale it's off-screen (`casual-scale17.png`). Players don't know when the round starts.
2. **The cycle is invisible.** "3 rounds each" is a 12 px caption. Nothing shows "vote → round 1 → 2 → 3 → vote".
3. **Narrow:** the vote card overflows (counts and key badges cut off), crumbs are clipped, and key hints draw over the players card.
4. **Keyboard selection vs your vote:** a 1.5 px outline vs a 2 px outline plus glow. When they're on different rows you can't tell which is which.
5. The chat card is mostly empty space (fixed min height). The players card's column legend ("last round · vote") is a 12 px caption far from its values.
6. Equal-weight buttons: there's no primary. Voting is only implied by clicking a row.

Mockup (`mockups/casual-lobby.html`), following your notes: **the lobby is a room of people.**
- **Chat is the main column** (left) and gets the full height.
- **Right column, top:** players, **sorted by last round's place**. Each row shows the place, the wpm and what they voted; the set winner gets a "won the set" tag; newcomers who haven't raced yet sit at the bottom with a "new" tag. This replaces a separate last-results card.
- **Right column, below:** a compact vote card with its own clock bar and three slim options, each with a thin share bar and voter avatars.
- **Header:** title, one status line, and the phase stepper (Vote · Round 1 · 2 · 3).
- **Action bar:** quiet "Leave lobby", hints for keys without buttons, and one primary button that names what Enter does ("Change vote to Sprint 30s"). Keyboard selection = accent outline; your vote = "✓ your vote" text plus a soft inner line.
- **Narrow:** the vote card moves to the top (it's timed), then players and chat behind tabs. The primary button is full width at the bottom.

### Squad: `squad.rs` (`shots/squad.png`, `squad-narrow.png`, `invite.png`, `lobby.png`, `squad-play.png`)
What's wrong:
1. **One squad, three UIs.** The squad modal (`squad_dialog`), the "Your lobby" page (`lobby_screen`, `squad.rs:94`, with its own mode picker and Start button) and the Squad race page (`play.rs:282`) each show the same four people differently.
2. **The modal is fixed at 660 px** and breaks narrow windows (S2). A modal with a "Close" button also contradicts `ui-language.md` ("no Back buttons").
3. Member actions (profile, make leader, kick) exist only as a legend under the list. Nothing on the selected row says it can be acted on.
4. "unranked" on every row is filler. The code button shows the raw code as its label, and "Join code" sits next to it with equal weight.
5. Squad race page: "Start for 3 racers" sits under your *personal* history chart, below the fold when narrow (`squad-play-narrow.png`). Why it's 3 of 4 (kenji is in a solo race) is only visible elsewhere.

Mockup (`mockups/squad-lobby.html`; `?as=member` shows a member's view). **The squad page only manages the squad.** Playing goes through the normal menus, where what the leader starts includes the squad.
- **Main column:** members as one list of 64 px rows. Tags: you, leader. The status line says "in the menu" or "in a solo race". The **selected row shows its actions inline** (Profile `enter`, Make leader `m`, Kick `d`). An invite slot comes last.
- **Side panel:** the squad code with Copy, the join-code hint, and online friends with invite status.
- **Action bar:** quiet "Leave squad" and primary "Invite friends".
- It's a full page, not a modal, so it reflows at 470 px like everything else.
- The "Your lobby" page with its mode picker and Start button should go: it duplicates the menus. Squad race (`play.rs`) keeps the start, but the button should sit in an action bar and say why someone sits out ("3 racers · kenji is in a solo race").

### Custom match setup: `custom_match.rs:299` (`shots/custom.png`, `-narrow`)
1. **Mode and rounds are rows of action buttons** (`:411`, `:421`), and the selected one has the same look as "Start match" (`:434`). All three round buttons use the same flag icon.
2. **Nothing helps balance the teams,** which is the whole job of this screen. Rows show name and level only: no recent wpm, no team average.
3. How to move a player (`H L`) is only in the 7-item legend. The selected row doesn't say "→ Team B".
4. Team cards aren't colored. Team B uses the sword, which is also the custom-match icon.
5. Narrow: teams are paged one at a time behind tiny `‹ ›` carets (`:330`), and the mode buttons overflow right.
6. Rules text is one long dim line between the options and Start.

Mockup (`mockups/custom-setup.html`):
- **Main column:** a balance bar (A 94 vs B 103 recent wpm), then two team cards with a color stripe and the team average in the header. The selected row shows "Team B → L". Dashed slots show room left.
- **Side panel:** settings as choices. Mode is a radio list; length is a segmented control (1 round / Best of 3 / Best of 5); rules sit underneath.
- **Header right:** a summary chip ("Classic race · Best of 3").
- **Action bar:** back to Squad (`esc`), Shuffle (`s`), and primary "Start match". Members see a waiting line instead.
- **Narrow:** the teams stack (both visible: they're short), then the settings.

### Custom match results: `racing.rs:594` + `match_card` `custom_match.rs:477` (`shots/custom-results.png`, `-narrow`)
1. **The XP card comes first** (`racing.rs:638`); the match outcome comes second.
2. **The score line puts the team names at the far edges** and "0 – 2" in the middle, about 500 px from either name. On narrow windows they collide.
3. Round history as chips ("R1 84 · 86 B") is cryptic.
4. "Team B wins the match 2-0" is a 14 px line at the bottom of the card. It's the headline of the page.
5. **Esc leaves the squad.** On a results screen, people press Esc to "go back", and here that's destructive.
6. The buttons sit below your personal stats; at 860 px the speed chart and missed keys are below the fold.

Mockup (`mockups/custom-results.html`):
- **Title:** "Team B wins 2–0".
- **Main column:** a score block with each name next to its number and the winner in its team color, round pips (R1 · 84 vs 86, R2 · 85 vs 93, R3 not needed), then this round per team with wpm bars in team colors and the team average.
- **Side panel:** your race (4 stat tiles, "fastest this round" tag), a compact XP bar, Watch replay.
- **Action bar:** `esc` goes back to the Squad page (not out of the squad), Rematch, primary "Match setup". Leaving the squad is `x`, shown in the hints.

### Online / casual results: `racing.rs:594` + `standings_card` `net.rs:546` (`shots/casual-results.png`)
1. Your **place isn't shown as a headline.** You read it off a 14 px "2nd" in a table, below the XP card.
2. "round 3 starts in 6 s" is a dim line *above* the standings. It's the one timed thing on the page.
3. Racers still typing show "still racing…" with no progress.
4. The buttons offer "Back to lobby / Leave lobby / Watch replay" at equal weight, while the round starts by itself anyway.

Mockup (`mockups/online-results.html`):
- **Title:** your place, big ("2nd of 4 · Classic race · 108 wpm").
- **Header right:** the phase stepper and next-round ring.
- **Main column:** standings with columns, your row outlined, and live progress for anyone still typing, then "this set so far".
- **Side panel:** your stat tiles, a speed sparkline, most-missed keys, compact XP.
- **Action bar:** quiet Leave, Watch replay, and a primary "Lobby & chat", with "Round 3 starts by itself" next to it.

### Online race: `racing.rs:422` (`shots/online.png`, `custom-race.png`, `online-narrow.png`)
Not mocked, but worth noting:
- Racer rows are 52 px each, above the passage. With 8 players (`MAX_MEMBERS`) that's about 530 px, which pushes the text you type off the bottom of an 860 px window.
- Accuracy and time are already below the fold with 4 racers.
- In team matches every bar has the same color; "· Team A" is text.

**Suggestion:** compact 28 px lanes (or a single shared track with avatar markers) in team colors, capped at about 200 px. The passage is the hero.

### Multiplayer hub: `play.rs` tiles (`shots/multiplayer.png`, `squad-multiplayer.png`)
- Two 420 px-tall tiles with about 60% empty space.
- In a squad, Casual is locked ("solo only") and Ranked is "soon", so the page selects a tile you can't use and offers nothing to do. That's a dead end.
- "Ranked" isn't marked locked the way Custom text is.

**Fix:** shorter tiles. When everything is unavailable, say so in the header ("Casual is solo-only for now; race your squad from Squad race") and point to the thing that works.

### Home: `home.rs:273` (`shots/home.png`, `squad-home.png`)
- The menu card is stretched to 640 px for 5 items, leaving about 250 px of empty card.
- The wide layout truncates hints ("Races, words, sprints, t…") that the *narrow* layout shows in full.
- A gear box *and* a Settings menu item.
- The empty squad slots are unlabeled `+` boxes with an "f squad" hint floating under the top bar.

The friends panel is good. Keep it.

### Singleplayer: `play.rs` (`shots/play.png`)
**The best-structured screen in the game:** list on the left, detail with stats on the right, one Start button. It's the model for direction A. Two nits:
- Start sits at the bottom of the detail card, below the chart, and drops below the fold when narrow (`play-narrow.png`).
- The chart takes more room than the description.

### Solo results, stats, settings, replay
These follow the menu-page pattern well enough.
- Solo results share the XP-first ordering. The empty chart for a result with no samples shows axes from -0.5 to 0.4 (`shots/results.png`, dev data only).
- Stats has the legibility problem from S6.
- Settings and replay are fine at both widths. Settings is the only page that already handles 470 px cleanly.

---

## Directions

### A · Room + side panel (recommended)
Every screen uses the same four zones (`layout-system.html`):

1. **Top bar.** Unchanged: logo, the squad corner, settings. (Where the lobby/search banner goes is still open: today's strip, or a line in the page header.)
2. **Page header.** 13 px crumbs, a 28 px title, one status line. On the right: phase, timer, or page tools.
3. **Body.** A flexible main column plus a **340 px side panel**. In lobbies the main column is the chat and the side panel holds the players (ranked by last round) and the vote. Elsewhere the side panel holds settings or your own stats. Below 860 px the side panel stacks, or goes behind tabs when it holds two things.
4. **Action bar.** Pinned. Left: leave or back (quiet), then secondaries. Middle: hints for keys without buttons. Right: **one filled primary**, or a waiting state ("Waiting for Olu to start").

**Why:** it's the singleplayer page's pattern (which already works) extended to every page. The action bar ends the hunt for the button. The side panel gives people and context a fixed home. One breakpoint fixes the narrow-window bugs as a class.
**Cost:** medium. Build a `page(header, main, side, actions)` helper in `kit.rs` plus `player_row`, `segmented`, `phase_stepper` and `countdown`, then port screens one at a time. The custom, casual and squad screens are mostly rearrangements of existing pieces.

### B · Stage (`mockups/direction-b-stage.html`)
- One centered column of about 760 px.
- The current phase is a hero: "What do we race next?" plus a big clock.
- Options are big tiles; people are an avatar strip; chat is a dock at the bottom.

**Why:** the most "game-like" option. It's identical at every width (narrow costs nothing), and it's very clear for console-style keyboard play.
**Cost:** it holds less. Chat is cramped, and custom setup (two teams + settings) doesn't fit a single column well. It also puts the mode first, which is the opposite of what you said you want from the lobby. Good for results and race-adjacent screens, weaker for lobbies.

### C · Fix in place
Keep today's layouts and do only the system fixes:
- S1: filled primary + segmented choices.
- S2: one breakpoint, modal max width, eliding rows.
- S3: small crumbs + titles.
- S4: one player row and the word "leader".
- S5: drop duplicate hints.
- Reorder results: outcome → you → XP.

**Why:** a day or two, no new structure.
**Cost:** the screens still feel like piles. Grouping, timers and status lines still have no fixed home.

A and C aren't exclusive: C's fixes are the first steps of A.

---

## Design decisions in the mockups, briefly

- **The primary button is filled and there's only one.** "What does Enter do" is the most important question on a keyboard-first screen, so it gets the strongest element, and its label says exactly what happens ("Change vote to Sprint 30s", not "Vote").
- **Choices look like choices** (segmented control, radio list). The selected value gets an accent underline or dot, never the primary fill.
- **Selection ≠ state.** Keyboard focus is the accent outline; "your vote" or "leader" is a tag. They never share a style.
- **Timers live in the header.** Anything timed is shown where the eye starts, with the cycle around it (phase stepper).
- **Outcome before self, self before XP.** Multiplayer results are about the group first; XP is a reward strip, not the headline.
- **Team colors come from the palette.** Team A uses `accent`, Team B uses `lines[0]`, so teams follow the theme. With "Graphite" both are grey-ish; that palette would need a fixed second color.
- **Esc never destroys.** Esc goes up one level. Leaving a squad or lobby is always an explicit `x`.
- **People are a list with one row design,** with one status line that says what each person is doing (in the menu, in a solo race, still typing).
- **Narrow = same page, reflowed.** No separate "narrow mode" per screen; the timed thing moves up, and secondary panels go to tabs.

## Smaller notes for later
- `lobby_screen` shows `m.level` for you; other screens use `history.level()`. In the dev data that's Lvl 12 vs Level 8 (`squad.rs:213`).
- The dev data for `casual-results` lists you as "still racing…" on your own results screen. Probably only the fake data, but check that `net.finished` includes you once you finish.
- The `custom` dev screen is only "narrow" by the 760 px rule, and `TYPEFEVER_DEV_NARROW` exists for that one screen only. With one breakpoint that flag can go.
