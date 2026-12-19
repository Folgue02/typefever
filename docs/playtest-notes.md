# Playtest notes

Bugs and rough edges found while playing with friends. Newest first.
Each entry: what happened, then where to look. Strike an entry through
(or delete it) once it's fixed and merged.

## 2026-12-19: two-player playtest (Linux host, friend on Windows)

1. ~~**Custom match didn't reach friends on the main menu.**~~ Fixed: lobby value `setup` brings idle members to the setup. The leader set
   up a custom match; the friends were still on the home screen and stayed
   there. Expected: they're taken to (or at least told about) the match
   setup, like squad races pull everyone in.
   Look at: how the setup reaches members (lobby value `custom`), and
   whether members ever navigate to `Screen::Custom`
   (`src/app/custom_match.rs`, `src/app/net.rs`).

2. ~~**Friends' stats page stays empty after playing.**~~ Fixed: match rounds were saved as `custom`, the Custom text training id, so they counted as practice. Now saved as `match` (older rounds stay hidden: they can't be told apart). For the friends,
   the stats page shows nothing for full average, best race, number of
   races and accuracy, even after they played (online) races. The host's
   stats look fine.
   Look at: whether online races (squad, casual, custom) are saved to the
   non-host's history at all, and how the stats tiles pick their numbers
   (`Profile::from_history`, the mode filter in `src/stats_screen.rs`;
   custom rounds are mode `custom`, which may sit outside "all").

3. ~~**A friend who left a casual match still counted afterwards.**~~ Fixed: heartbeat (`Msg::Here`); silent players drop out after 8 s. The
   friend left mid-match; when the round finished they still showed in the
   casual lobby, so the game started a new round with only the host in it.
   Expected: they're gone from the player list, and with one racer left the
   lobby waits (the vote stays open, its clock paused) instead of starting.
   Look at: the members list after a leave (`Event::Left`, `Online::members`,
   lobby chat-member updates in `src/online.rs`) and the clock runner in
   `casual_upkeep` (`src/app/casual_lobby.rs`), which counts
   `online.members()` rather than who is actually still there.
