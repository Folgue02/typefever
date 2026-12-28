# typefever UX critique

Written 2026-12-28, about `develop` at `3d270e0`. Problems only, worst first.

**How it was checked.** I read the code and looked at test screenshots in three setups:

- **wide:** 1900 × 1150, scale 1.7, Aurora, real history (73 races)
- **narrow:** 800 × 1150, same settings
- **fresh:** 1280 × 720, default settings, no history

Names like `wide/custom` mean that screen in that setup. The pictures aren't kept in the repo; take
them again with `TYPEFEVER_SHOTS` and `TYPEFEVER_SHOT_SIZE` (see `ai/headless-screenshots.md`).
Findings marked *from code* were read, not seen happening.

**Labels.** **Clear bug**: it's wrong whatever your taste. **Your call**: a design choice.
Effort is small, medium or large.

**Fixed since** (branch `fix/ux-bugs`): 1, 3, 4, 5, 8, 17, the message in 15, and everything
in "Wrong words". The rest is open. The findings below are left as they were written.

## The five worst

1. In a full online race, the text you have to type is off the screen (1).
2. There are only 20 passages (2).
3. The squad page tells the leader to do something that starts a solo race (3).
4. Online races grab you in the middle of other things, once even mid-race (4, 5, 6).
5. Stats can't show your progress or your older races (7, 8).

## A. Breaks or spoils a race

### 1. With 8 racers, the text isn't on the screen
**Clear bug · medium**

- **What happens:** On the race screen every racer gets a 52 px row plus a gap. The rows never shrink
  and the page doesn't scroll, so each racer pushes the text down. A lobby holds 8. At 1900 × 1150 and
  scale 1.7, the text card would start about 30 px below the window's edge. In the default
  1200 × 760 window at scale 1.0, about one line fits, and less in casual, which has an extra line on top.
- **Why it hurts:** You can't type what you can't see. It gets worse the more friends join.
- **Fix:** Give the text its room first (at least three lines), then fit the racers in what's left:
  thin one-line rows from 5 racers up, or two columns. Add an 8-racer test screen.
- **Evidence:** `src/app/racing.rs:554` (fixed row), `src/app/passage.rs` (`room`, minimum 2 lines even
  if they don't fit), `src/online.rs:29` (8 seats). The test screens only draw 4 racers, so I shot
  `online` in a window shorter by four rows (1900 × 702, and 1280 × 456 at scale 1.0): no text visible in either.
  Even with 4 racers, `wide/online` has room for only two lines of text.

### 2. Only 20 passages, and 491 words
**Clear gap · large (writing), small (code)**

- **What happens:** Classic picks from 20 passages of 31 to 39 words. Only the passage you just had is
  skipped. Sprints, casual and squad races use the same 20.
- **Why it hurts:** A regular sees every text within days and starts typing from memory. Then speeds,
  personal bests and the daily goal stop meaning much. In 49 Classic races you've seen each about twice.
- **Fix:** Aim for a few hundred passages in short, medium and long. Until then, deal them like a
  shuffled deck, so none comes back before all have been used.
- **Evidence:** `assets/passages.txt`, `assets/words.txt`, `src/app/racing.rs:7` (`random_passage`).

### 3. The squad page gives the leader wrong instructions
**Clear bug · small**

- **What happens:** The page says "To race together, pick a mode from Play or Multiplayer as usual: it
  starts for the whole squad", and the header says "what you start from the menu, the squad plays".
  Neither is true. No menu is called Play, a mode in Singleplayer starts a solo race, and Casual is
  blocked for squads. Only Home › Squad race starts a race for everyone.
- **Why it hurts:** It's the one sentence a new leader needs. Following it leaves friends waiting
  while the leader races alone. The page also has no button to start a race.
- **Fix:** Say "Start from Squad race on Home", and give the page a "Squad race" button.
- **Evidence:** `src/app/squad.rs:347`, `:436`; `src/app/play.rs:42` (solo) and `:43` (squad);
  `wide/squad`, `narrow/squad`.

### 4. In a casual lobby, your own solo race can be cut off
**Clear bug · small · from code**

- **What happens:** You wait alone in a casual lobby and start a solo race to warm up. Someone joins,
  the vote ends, and a round starts. Players in a solo race are meant to sit out, but the player whose
  game runs the lobby's clock is thrown into the round anyway and loses the solo race.
- **Why it hurts:** The first person in the lobby runs the clock, so this hits exactly the person who
  waited. The others don't see them as a racer either.
- **Fix:** If the clock runner is busy, start the round for the others without moving them.
- **Evidence:** `src/app/casual_lobby.rs:88-98`: busy players are left out of `racers`, then
  `begin_net_race` runs for the clock runner regardless.

### 5. An open "Leave?" dialog stays on top of the race
**Clear bug · small · from code**

- **What happens:** Press `x` in a lobby just before a round starts, and the dialog stays over the race.
  Your keys go to the race, so Enter and Esc no longer answer the dialog: Esc leaves the round.
  If the "Delete my account" dialog is open, it's the other way round: the race starts and your typing goes to the dialog.
- **Why it hurts:** You lose a round to a box you can only click away.
- **Fix:** Close all dialogs when an online race starts.
- **Evidence:** `src/app/net.rs:114` (clears neither), `src/app/mod.rs:500` and `:544` (who gets the keys),
  `:775` (drawn on every screen).

### 6. Online races pull you out of whatever you're doing
**Your call · medium · from code**

- **What happens:** When a round starts you get three seconds, from any screen: Settings, Stats, a replay,
  or halfway through a chat message. Only a solo race where you've already typed protects you.
  Going Home with Esc doesn't leave the lobby, so it still pulls you in.
- **Why it hurts:** On Home it feels like the game took over. Whatever you were doing is dropped.
- **Fix:** Off the lobby screen, show "Round starts in 10 s · Enter to join · x to sit out" instead.
  At least count an open solo text or replay as busy.
- **Evidence:** `src/app/net.rs:348` and `src/app/mod.rs:483` (what counts as busy), `:837` (three seconds).

## B. The regular player

### 7. Stats has no "over time"
**Clear bug (the promise), your call (the design) · medium**

- **What happens:** Home says "Speed and accuracy over time". The Stats page has averages and a list,
  but no chart. The only trend is a small chart in the mode panel under Singleplayer, and it's left out
  when space is short: at 1.7 it isn't there.
- **Why it hurts:** "Am I getting faster?" is the main reason to open Stats.
- **Fix:** Put a speed chart, with accuracy under it, near the top. Let the mode tabs filter it.
- **Evidence:** `src/app/home.rs:412`, `src/app/play.rs:356`; `wide/stats`, `wide/play`.

### 8. "All races" stops at 50
**Clear bug · small**

- **What happens:** The header says 73 races, the list says "10 of 50", and "All races" ends at 50.
  Mode tabs filter those same 50, so older races in a mode are missing too.
- **Why it hurts:** Old bests, their replays and ghosts can't be reached. It looks like lost data.
- **Fix:** List them all (the page already scrolls), or say "latest 50 of 73".
- **Evidence:** `src/profile.rs:11`, `:173`; `src/stats_screen.rs:137`; `wide/stats`.

### 9. You can set a personal best by typing the same text again
**Your call · small**

- **What happens:** "Retry text", and repeated daily runs, count as normal Classic races for bests, XP and the daily goal.
- **Why it hurts:** The best ends up measuring memory. With 20 passages it happens fast.
- **Fix:** Keep the XP, but only let the first run on a text set a best, or mark it "on a text you know".
- **Evidence:** `src/recap.rs:75-89` (no check for repeats), `src/app/results.rs` ("Retry text").

### 10. The daily challenge is hidden
**Your call · small to medium**

- **What happens:** It's sixth in the Singleplayer list. Home doesn't mention it, and neither do normal
  results. Past days and yesterday's place are nowhere.
- **Why it hurts:** It's the best reason to come back every day, and a new player may never see it.
- **Fix:** A row on Home by the streak: "Daily challenge · not raced yet" or "57th today · 4 h left".
- **Evidence:** `wide/home`, `wide/play`, `src/app/home.rs:9`.

### 11. "Daily goal" and "Daily challenge" sound the same
**Your call · small**

- **What happens:** One is any three races, ending at your midnight. The other is one shared text, ending at midnight UTC.
- **Why it hurts:** "Daily goal done" reads as if you did the daily challenge.
- **Fix:** Call the first "Today's races". Show the challenge's end in local time as well as "new text in 4 h".
- **Evidence:** `src/app/today.rs`, `src/modes.rs:372`; `wide/home`, `wide/daily`.

### 12. Beating your ghost doesn't improve your best in the mode
**Your call · small · from code**

- **What happens:** Ghost races are saved as their own mode. Beat your Classic best against its ghost,
  and Classic keeps the old number, while the results can announce "a new best in Ghost" instead.
  "Next race" then always picks your fastest ghost of all, whichever mode you were racing.
- **Why it hurts:** The race where you try hardest doesn't count where you look.
- **Fix:** Save it under the ghost's own mode, or say on the results that it doesn't count. Decide it together with 9.
- **Evidence:** `src/recap.rs:77-89`, `:132-137`; `src/replay.rs:171`; `src/app/racing.rs:25`.

## C. The first ten minutes

### 13. The menus advertise things that don't exist
**Your call · small**

- **What happens:**
  - Home's first line promises "training", but everything in Training is locked. So is Custom text.
  - Multiplayer gives half its page to Ranked, with placement races and "Bronze to Diamond", all locked inside.
  - "unranked" sits under a trophy on every screen, and training rules say "Never counts toward rank".
- **Why it hurts:** A new player runs into closed doors, and "unranked" sounds like something they haven't done.
- **Fix:** Hide what isn't built. If you want a teaser, one "Coming later" line is enough.
- **Evidence:** `src/modes.rs:175`, `:295`, `:314`, `:384`; `src/app/home.rs:410`; `src/widgets.rs:463`; `fresh/play`, `wide/multiplayer`.

### 14. Too many scores, none explained
**Your call · medium**

- **What happens:** Stats shows an XP level, a skill tier ("Blazing"), points per race, "unranked", badges
  and a streak. XP and points are two different numbers for the same race.
- **Why it hurts:** You can't tell which one to care about or how it goes up.
- **Fix:** Drop points from the race list. Say what the tier is based on when you point at it.
- **Evidence:** `wide/stats`, `fresh/stats-new`, `src/history.rs` (`xp_of`), `src/profile.rs:106`.

### 15. Starting Steam later doesn't help, and nothing says so
**Clear bug · small (text), medium (retry) · from code**

- **What happens:** Without Steam the game says "Steam isn't running. Start Steam to play online". It only
  looks for Steam once, at launch. Starting Steam as told changes nothing.
- **Why it hurts:** The player does what the message asks and it still says no.
- **Fix:** Now: "Start Steam, then restart typefever". Later: a "Try again" button.
- **Evidence:** `src/online.rs:252-258`.

### 16. Home's biggest panel is often empty
**Your call · medium**

- **What happens:** Friends fills two thirds of Home. With no friends online or no Steam it's one line of
  text in a big box. With friends it only opens profiles: you can't invite from there.
- **Why it hurts:** The best spot in the game does nothing for a solo player and little for a social one.
- **Fix:** Add an invite button to friend rows. When there's nobody, show the daily challenge or your progress.
- **Evidence:** `fresh/home`, `wide/home-friends`, `src/app/home.rs:374`.

## D. Friends together

### 17. Team A and Team B are both green
**Clear bug · small**

- **What happens:** In Aurora, the team stripes, squares and bars are two nearly equal greens. Team B
  takes the palette's first line color, which is often close to the accent: two pinks in Rosé, two violet-blues in Nebula.
- **Why it hurts:** The colors are there to tell teams apart and don't. The names still do.
- **Fix:** Pick a fixed second color for Team B in each palette, and check the pairs for color blindness.
- **Evidence:** `src/app/custom_match.rs:787`, `src/settings.rs:51-56`; `wide/custom`, `wide/custom-results`.

### 18. "1st of 4" above a table that says you're 2nd
**Clear bug · small**

- **What happens:** After a casual round the title is your place in that round, but the table opens on "This set", where your place can differ.
- **Why it hurts:** The page contradicts itself at the moment you care most.
- **Fix:** Open on the round just raced, or title it "1st in round 2 · 2nd in the set".
- **Evidence:** `wide/casual-results`; `src/app/online_results/standings.rs:98-118`.

### 19. One group, several names
**Clear bug (wrong instructions), your call (the names) · small**

- **What happens:**
  - Your squad is also a "lobby": "You left the lobby", "Lobby ready", "joined the lobby".
  - The leader is also "the host".
  - Copying the *squad* code says "Lobby code copied. Friends paste it with p in their lobby screen".
    The page says "under Join code". The button says "join another squad".
  - Casual is also "Quick match".
- **Why it hurts:** A friend on voice chat can't follow "go to Join code" when no button has that name.
- **Fix:** Squad and leader for friends, lobby only for casual, and one button name: "Join with code".
  One name for the code is already on your list; this is the rest of it.
- **Evidence:** `src/app/squad.rs:61`, `:461`, `:465`; `src/app/net.rs:31`, `:223-254`; `src/modes.rs:272`.

### 20. Fast typists wait a lot in casual
**Your call · small · from code**

- **What happens:** After you finish, the others get up to 30 s, then there's a 10 s break. Every third round
  adds a 20 s vote. A Classic text takes about 20 s at 110 wpm.
- **Why it hurts:** You can wait longer than you type.
- **Fix:** Longer texts, a shorter cutoff, and ending the vote once everyone has voted.
- **Evidence:** `src/casual.rs:10`, `:14`, `:16`.

## E. Keys and mouse

### 21. The same key does different things from page to page
**Your call · medium**

- **What happens:**
  - **`Enter` on results:** next race after solo, leaderboard after a daily, player details after online races.
  - **Next race:** `Enter` solo, `r` in a squad. After a solo race, `r` retries the same text.
  - **`s`:** Stats on Home, "export a file" on Stats, match settings in a custom match.
  - **`q`:** previous tab on Stats and results, quit the game on Home.
- **Why it hurts:** You learn the keys by hand, then the hand is wrong. `q` is the costly one. A quit
  confirmation is already on your list, and this is the best argument for it.
- **Fix:** Enter always moves on to the next race. Move export off a single letter.
- **Evidence:** `src/app/mod.rs:567-590`, `src/app/home.rs:82-84`, `src/app/stats_page.rs:49`, `src/app/online_results/standings.rs:159-180`.

### 22. Tab throws your race away
**Your call · small**

- **What happens:** In a solo race, Tab swaps the text at once, even on the last word. The first Esc restarts just as quickly.
- **Why it hurts:** Tab sits next to `q` and `a`. One slip ends a possible best.
- **Fix:** Once you've typed, say, ten letters, ask for a second press.
- **Evidence:** `src/app/racing.rs:264-266`; `wide/race-sprint`.

### 23. With only a mouse, some things can't be done
**Clear bug · small**

- **What happens:** The race screen's "new text", "restart" and "leave race" are labels, not buttons. So is
  "race this ghost" in a replay. They look like the clickable buttons on other pages.
- **Why it hurts:** You click and nothing happens. In a race the logo is the only way out.
- **Fix:** Make key hints clickable everywhere, in `key_hints`.
- **Evidence:** `src/app/kit.rs:101` (hover only), `src/app/replay_view.rs:237`; `wide/race`, `wide/replay`.

### 24. Links and buttons that don't do what they say
**Clear bug · small**

- **What happens:** In a casual lobby, the "Multiplayer" link at the top goes Home. On Stats, the main
  button "Compare" only shows a message telling you to go somewhere else.
- **Why it hurts:** It teaches you not to trust the buttons.
- **Fix:** Send the link to Multiplayer. Make Compare open a list of friends, or hide it until there's someone to compare with.
- **Evidence:** `src/app/casual_lobby.rs:311`, `:422`; `src/app/stats_page.rs` (`out.compare`).

## F. Reading it

### 25. The small grey text is too faint
**Clear bug for the small text · small**

- **What happens:** One grey does all the quiet text: hints, rules, table headers, key labels, mostly at
  12 to 13 px, and 10 px for "unranked". Its contrast is about 4.0 : 1 on cards and 4.3 : 1 on the
  background, in every palette. The usual minimum for small text is 4.5 : 1. Moving lines behind the glass cards lower it further in places.
- **Why it hurts:** This text holds the explanations. A scale of 1.7 may be partly a way around it.
- **Fix:** A lighter grey for small text (about `#8b91a1`), and nothing under 12 px. The text you type is
  big enough to pass, so it can stay.
- **Evidence:** `src/settings.rs:45`, `src/widgets.rs:15-17`, `:463`; `wide/stats`, `fresh/play`.

### 26. Text is cut off or drawn over
**Clear bug · small to medium**

- **What happens:**
  - Half-width window (800 px at 1.7): on casual results the round steps are drawn on top of your place.
    In custom match setup the settings chip covers the title.
  - Same window: settings read "Interfac…", "Caret st…", "Show me on leaderbo…", and the page titles "Sta…" and "You…".
  - Wide at 1.7: Home cuts "Races, words, sprints, t…" and "Speed and accuracy over …". The casual bar cuts the
    countdown: "You voted Classic race · round 1 st…".
- **Why it hurts:** Half a screen is normal in a tiling desktop, and what gets cut is often the useful part.
- **Fix:** When narrow, put the steps and the chip on their own line, and let labels wrap. Shorten Home's hints. Put the countdown first.
- **Evidence:** `narrow/casual-results`, `narrow/custom`, `narrow/settings`, `narrow/stats`, `wide/home`, `wide/casual`; `src/app/kit.rs:182`.

## G. When things go wrong

### 27. Failed saves are silent
**Clear bug · small · from code**

- **What happens:** If the history, settings or a replay can't be saved (full disk, wrong permissions), only the terminal hears about it.
- **Why it hurts:** From Steam there is no terminal. You'd play all evening and lose it.
- **Fix:** Show one message: "Couldn't save your race. Is the disk full?"
- **Evidence:** `src/history.rs:69`, `:80`; `src/settings.rs:276`; `src/replay.rs:154`.

### 28. "No place yet" doesn't say why
**Clear bug · small · from code**

- **What happens:** The daily page says "No place yet" whether you haven't raced or your run isn't on the board. A run that
  arrives after midnight gets one short message and then leaves no trace.
- **Why it hurts:** If you did race, it looks as if your run got lost.
- **Fix:** Remember on this computer that today's text was raced, then say "You haven't raced today's text yet" when that's the case. Keep a line about a late run on the page.
- **Evidence:** `src/app/daily_page.rs:329-333`, `:88`.

### 29. Export overwrites the last one
**Clear bug · small · from code**

- **What happens:** `s` on Stats writes `typefever-history.csv` to Downloads right away, replacing any earlier one.
- **Why it hurts:** It's one key press, and it can replace a file you've edited.
- **Fix:** Put the date in the name, and don't overwrite.
- **Evidence:** `src/app/stats_page.rs:149-160`.

## H. Wrong words

All **clear bugs**, all **small**: only text changes.

| Screen | It says | But | Where |
|---|---|---|---|
| Classic rules | "One passage, about 40 to 70 words" | They have 31 to 39 | `src/modes.rs:132` |
| Ghost race | "Its caret and progress bar move along with yours" | There's no ghost caret, on purpose | `src/modes.rs:117` |
| Settings, Live stats | "WPM, accuracy and time under the text" | They're above it | `src/settings_screen.rs:151` |
| Stats, Badges | "also Steam achievements" | No achievement code exists | `src/stats_screen.rs:770` |
| Custom match rules | "1, 3 or 5 rounds" | You can pick 1 to 15 | `src/modes.rs:366`, `src/custom.rs:8` |
| Custom match setup | "kenji_types is in a solo race and sit out" | "sits out" | `src/app/custom_match.rs:526` |
| Joining a casual lobby | "joins an open lobby of the same mode" | You vote on the mode inside | `src/app/squad.rs:101` |

## Is it fun?

A single race is good: it starts fast, the results compare you with yourself, and a slow race isn't scolded.
What's thin is the reason for the next one:

- Texts repeat (2) and you can't see yourself improve (7).
- There are five badges, and three of them are "100 wpm", "100 races" and "win 10 races".
  A 45 wpm player may only ever see "Flawless" and the 7-day streak soon. Badges for beating your own numbers would reach everyone.
- Online, one race can bring a badge, a best and a new level, but you're only told about the first (`src/app/results.rs:22-30`).

If you only do two things for fun: more texts, and progress you can see. Both are **your call** in how, not in whether.

## What I couldn't check

- **Real multiplayer over Steam:** invites, joining, lag, people dropping out, the Steam overlay. Findings 4, 5 and 6 come from the code.
- **A real 8-player race:** finding 1 uses 4 racers in a shorter window, which gives the same layout.
- **The live server:** late, refused and flagged runs were only read in the code.
- **Feel:** sound, animation, input delay, and whether the background distracts in motion. I only had still pictures.
- **Real people:** nobody new to the game tried it, and nobody color blind looked at it.
- Some screenshots use made-up numbers, such as "2073 wpm" at the start of a sprint. I didn't count those as problems.

Your own open ideas (Back returning to where you came from, icons with Nerd Font UI fonts) aren't repeated here.
