# Multiplayer (Steam)

Online play runs through Steam: lobbies, invites, and peer-to-peer race
messages relayed by Steam (`src/online.rs`). There's no server of our own,
and players never see each other's IP addresses.

## App id

Until typefever has its own Steam app id, it runs as Valve's public test app
**480 ("Spacewar")** (`online::APP_ID`). That's free and needs no Steamworks
account. It has some side effects:

- Friends see you "playing Spacewar".
- Thousands of other developers test on 480 too. Lobbies are tagged
  `game = typefever` plus a protocol version, and anything else is refused,
  so we never match theirs.
- There are no achievements, stats, leaderboards or store page until we have
  our own id.

After paying for Steam Direct ($100, paid back once the game earns $1,000),
change `APP_ID` and `steam_appid.txt`, and the rest stays the same.

## Testing with friends

1. Run `tools/package.sh`. It builds `dist/typefever-linux.zip` with the game,
   `libsteam_api.so`, `steam_appid.txt` and the license files.
2. Send the zip. Each friend needs Steam running and logged in, then unzips the
   folder and runs `typefever`.
3. Click the squad card at the top (or press `f`, then Enter) to open the
   squad dialog, then either:
   - **Invite friends** (`i`, or the empty slot). This opens the in-game list of your Steam
     friends. Pressing Enter on a friend sends them a Steam invite, which
     arrives in their Steam chat. Accepting it joins your lobby, but only if
     their typefever is already open. If it isn't, Steam would try to launch
     app 480 (Spacewar) instead.
     Steam's own invite dialog needs the Steam overlay, and Steam only adds
     the overlay to games it launches itself. Builds started from a terminal
     or a zip don't have it. The list offers that dialog (`s`) only when the
     overlay is there.
   - Share the **squad code** (`c` copies it). Friends press `p` on their squad
     page and paste it. This works without the overlay. The lobby is
     friends-only, so they must be on the host's (or a member's) Steam
     friends list.
   - Friends can also use **Join game** on you in their Steam friends list
     while their game is running.
   - The friends list on home is for looking: Enter (or a click) opens a
     friend's profile, compared with yours (only for friends playing
     typefever; `Msg::ProfileRequest` goes to friends outside your lobby,
     and only profile messages are accepted from them). Invites are on the
     squad page.
   The squad is a page (the squad corner or `f`): members with their actions
   on the selected row, the code and online friends on the side. The leader
   can make someone else leader (`m`) or kick them (`d`, twice). `x` leaves the squad (a Leave / Stay dialog asks first), like on every screen. Kicked players are put on a list in the lobby data and
   can't rejoin. Enter on a member opens their profile, compared with yours.
4. With someone in your squad, the home menu gets **Squad race** (`t`) on
   top. The leader picks a mode there and presses Enter. Everyone not in a
   solo race gets the same text and a 3-second countdown. The others see
   "Waiting for <leader>".

Windows friends need a Windows build. It ships `steam_api64.dll` instead of
the `.so`, and `build.rs` copies the right library for each platform.

**Casual** quick match looks for an open public lobby of the same mode, or
opens one. Public lobbies start a race by themselves 10 s after a second racer
joins.

## How a race works

- The host sends `Start { race, mode, text, time_limit, racers }` reliably to
  every member. `racers` leaves out members who set `busy` (in a solo race);
  they skip this race. Everyone starts their countdown when it arrives.
- Each racer's clock starts at "go", whether they've typed or not.
- Every racer sends `Progress { typed, wpm }` 10 times a second (unreliable),
  and one last reliable message with their final wpm, accuracy and time.
- Places go by each racer's own time from "go" (by wpm in timed races), not by
  when their message arrived. Your place is settled once everyone has finished
  or left, or after 5 s, and then sent to the server with the race
  (`RaceRecord.place`).
- When someone joins, every member sends a `Hello`, so Steam opens the
  peer-to-peer sessions before the first race. The game also connects to
  Steam's relays at startup.
- Esc during a race leaves it (back to the lobby) and sends `Quit`: the others
  see you dimmed with an X, and rounds stop waiting for you.
- The leader's next squad race waits until everyone has finished or left, or
  45 s after the leader finished.
- Joining another lobby leaves the current one only once the new one has let
  you in. While in a lobby, match or search, a banner under the top bar says
  so on other screens (ctrl+L opens it).
- Nothing is checked by a server: a modified game could report any speed.
  That's fine for casual play. Ranked play needs server-side checks, for
  example replaying the keystroke log.

## Checks

- `cargo test` runs the code, connect-string and message tests.
- `cargo test -- --ignored steam_lobby` needs Steam running. It makes a real
  lobby, checks its data and leaves.
- `TYPEFEVER_DEV_SCREEN=lobby` and `=online` (debug builds) show a made-up
  lobby and race without going online.
- `TYPEFEVER_NO_STEAM=1` turns online play off.

## Planned: squads and custom matches

Decided with the owner. Build them in this order:

1. **Squad card and dialog** (done). The squad *is* the Steam lobby: a squad of
   one has none, and the first invite or copied code makes one. The whole squad card in the top bar (squad
   slots plus your profile) is one button. It opens the squad dialog over the
   current screen: members (view profile, make leader, kick), an empty slot
   at the bottom to invite, the lobby code, and leave. It has no mode picker
   and no start button.
2. **Squad-aware Play menu** (done). In a squad with others, the Play menu starts
   races for the whole squad. Only the leader can start; the others see
   "Waiting for the leader" and may play solo meanwhile. Starting a race
   pulls in everyone who isn't in a race. Quick match stays solo-only for now.
3. **Custom match (done)** (like League of Legends' custom games): two team columns
   plus an unassigned column. The leader sets the number of rounds (1, 3 or 5)
   and the text type: passages, random words, or sprints. Every round, everyone
   types the same text. The round goes to the team with the higher average
   wpm, and the match to the team that wins more rounds, with the total
   average breaking ties.
   - An untimed round ends when everyone finishes, or **50 s after the first
     finisher**.
   - Players still typing count with their wpm when the round ends; players
     who left are dropped from their team's average.
   - A scoreboard shows between rounds, then the next round starts after
     about 8 s.
   - Custom matches give XP but don't count toward personal bests or
     averages. Squad races count normally.
   - Raise the lobby cap from 8 to 10 for 5v5.

## Custom matches

Squad race › Custom match (needs someone else in your squad).

- The leader sets it up: `j`/`k` pick a player, `shift`+`h`/`l` move them to
  Team A or B (or click a selected player), `t` shuffles even teams, and `s`
  opens Match settings: the mode (Classic, Random words, Sprint 30s, Sprint
  60s), 1–15 rounds as best of or play all rounds, and the grace time after
  the first finisher (10–120 s, 50 by default). `m`, `r` and `g` open it on
  that setting. Enter starts. Team averages use each player's recent speed
  (member data `wpm`, the average of their last 10 races). The setup is lobby data (`custom`, JSON), so
  everyone sees it live. Newcomers join the smaller team.
- Members in a solo race sit the match out.
- Each round is a normal `Start` with `round: { id, round, rounds, teams,
  play_all, grace }`. A round ends `grace` seconds after its first finisher (or 5 minutes after go if
  nobody finishes): every client cuts its own race at that time, worked out
  from the finish times it has seen.
- The leader scores the round once everyone is in (or 5 s after the
  cutoff): each team's average wpm, players who left don't count. It sends
  `RoundOver { id, result }`, shows the scoreboard, and starts the next round
  8 s later (or right away with `n`). The match ends once a team can't be
  caught (unless it plays all rounds); tied round wins go to the higher total
  of team averages.
- Results: the outcome is the title; `q`/`e` switch between all rounds and
  each round; `h j k l` pick a player and Enter opens their details (wpm,
  accuracy, errors, raw wpm, time, consistency, each round). `s` goes to
  setup and `r` is a rematch once it's over; `ctrl`+`e` ends it early
  (leader). Esc goes to Squad race; `x` leaves the squad. Finishes carry
  errors, raw wpm and consistency so details work for everyone (protocol 6+).
- Rounds are recorded as mode `match` (not `custom`, which is the Custom
  text training mode): they earn XP and points and count in the stats (own
  row, Custom match), but set no places or best-ghost replays.
- The leader can't leave a round with Esc; others can, and count as having
  stopped where they were.

## Casual lobbies

Multiplayer › Casual drops you straight into a public lobby (lobby value
`mode` = `casual`); there's no mode to pick on the way in and no visible
owner. Logic in `src/casual.rs`, screen in `src/app/casual_lobby.rs`.

- **Vote.** With two or more players, a ballot of 3 of the 4 modes opens
  for 20 s (`Msg::Ballot { ballot, left }`, repeated every second so
  newcomers see it). Each player's vote is lobby member data
  `vote` = `<ballot id>:<mode>`, so everyone sees who voted for what. Most
  votes win; ties and empty votes are settled at random.
- **Rounds.** The winning mode is raced 3 times. `Msg::Start` carries
  `set: { id, round }`. A round ends 30 s after the first finisher (5 min
  at most); unfinished racers are cut off with their speed so far. Then a
  10 s results break (`Msg::NextRound { left }`), then the next round, or
  after round 3 the next vote.
- **XP** is saved with each round's race, so leaving mid-set keeps what you
  earned. Esc during a round leaves that round only; you race the next one.
- **Last round wpm** is member data `last`, shown next to each name.
- **Joining mid-set:** lobby value `phase` = `round:<n>:<mode>` (or `vote`,
  `wait`) says what's going on; newcomers race from the next round.
- **Clock.** Steam lobbies always have an owner. Here the owner's game only
  runs the clock: it scores rounds, runs breaks and votes, and sends the
  starts. If it leaves, Steam picks a new owner whose game carries on.
- **Chat:** `Msg::Chat { text }` to everyone, at most 140 characters, with
  join/leave notices. `t` focuses the box, Enter sends, Esc hands the keys
  back.
- **Results** put your place in the title, rank everyone (live rows for
  anyone still typing) and switch between this set and each round with
  `q`/`e`. Enter opens a player's details. Esc goes back to the lobby; the
  next round starts by itself.
- **Esc never leaves a lobby or squad**, anywhere: in the casual lobby it
  goes home and you stay in (the banner and Multiplayer › Casual bring you
  back). `x` leaves (a dialog asks: Enter or `y` leaves, Esc or `n` stays) from the lobby, its results, the
  squad page or home; the leave button is outlined in red. Esc during a
  custom round leaves that round only.

## Presence

Steam can keep listing a player for a while after their game died. Every
game's network thread sends `Msg::Here` every 2 s (it runs while the window
is minimised too); a listed player silent for 8 s is dropped from
`Online::members()` (with a "left" notice) and comes back when heard from
again. If the lobby owner goes silent, the remaining player with the lowest
Steam id runs the lobby. Protocol 7.

## Match setup

The leader's game sets lobby value `setup` = `1` while the custom match
setup is open (or a match is running). Members on Home, Play, the lobby or
the squad page are taken to it with a toast; anyone busy gets the banner.
When the leader closes it without starting, members on it go back to Squad
race.
