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
3. Open Multiplayer › Friends to make a lobby, then either:
   - **Invite friends** (`i`). This opens the in-game list of your Steam
     friends. Pressing Enter on a friend sends them a Steam invite, which
     arrives in their Steam chat. Accepting it joins your lobby, but only if
     their typefever is already open. If it isn't, Steam would try to launch
     app 480 (Spacewar) instead.
     Steam's own invite dialog needs the Steam overlay, and Steam only adds
     the overlay to games it launches itself. Builds started from a terminal
     or a zip don't have it. The list offers that dialog (`s`) only when the
     overlay is there.
   - Share the **lobby code** (`c` copies it). Friends press `p` on the lobby
     screen and paste it. This works without the overlay. The lobby is
     friends-only, so they must be on the host's (or a member's) Steam
     friends list.
   - Friends can also use **Join game** on you in their Steam friends list
     while their game is running.
4. The host picks the mode (`1` to `3`, or `h`/`l`) and presses Enter. Everyone
   gets the same text and a 3-second countdown.

Windows friends need a Windows build. It ships `steam_api64.dll` instead of
the `.so`, and `build.rs` copies the right library for each platform.

**Casual** quick match looks for an open public lobby of the same mode, or
opens one. Public lobbies start a race by themselves 10 s after a second racer
joins.

## How a race works

- The host sends `Start { race, mode, text, time_limit }` reliably to every
  member. Everyone starts their countdown when it arrives.
- Each racer's clock starts at "go", whether they've typed or not.
- Every racer sends `Progress { typed, wpm }` 10 times a second (unreliable),
  and one last reliable message with their final wpm, accuracy and time.
- Places go by each racer's own time from "go" (by wpm in timed races), not by
  when their message arrived. Your place is settled once everyone has finished
  or left, or after 5 s, and then saved with the race in history
  (`RaceRecord.place`).
- When someone joins, every member sends a `Hello`, so Steam opens the
  peer-to-peer sessions before the first race. The game also connects to
  Steam's relays at startup.
- Esc during a race leaves it (back to the lobby). The others see you as
  "still racing".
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
