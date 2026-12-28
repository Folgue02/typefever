# The game's side of typefever-api

The contract lives with the server, which owns it:
`/home/folgue/source/java/typefever/typefever-api/docs/api.md`. This file is
about what the game does with it. Racing itself stays peer-to-peer over Steam.

Code: `src/backend/` (tests: `tests/backend.rs`).

## Uploading races

- A background thread sends each finished race, so the game never waits. If it
  doesn't get through it's tried twice more, after 2 and 4 s, with the same
  `clientRaceId`. Then it's given up: nothing is stored, and it isn't added later.
  It stays in memory until the game closes, and the banner says there's no connection.
- An expired sign-in (401) doesn't use up a try.
- Only texts in classic, words, sprint30 and sprint60: not your own texts, practice
  or lessons. Custom match rounds go up as `match`, races against a recorded run as
  `ghost`, and races a round's end cut short with `cut`.
- Your place goes up on its own, once everyone has finished and the server has the race.
- Squad and casual races go up without a `matchId`; only ranked has one.
- A 4xx whose body has a `code` (except 401, 408 and 429), or a 413, is a refusal.
  Anything else counts as not reaching the server: a 4xx without a `code` didn't
  come from ours.

## Your races and replays

The server is the only place that keeps them. The game writes only settings to the
computer (`src/store.rs`).

- `src/app/connection.rs`: when the game opens it asks for all your races
  (`Ask::Races`), with a dialog on top. An answer means it's connected.
  Without one the dialog says what that means, the background turns red, and it tries
  again after 5, 10, 20 and then every 30 s, with a banner under the top bar.
  Any question or race that finds no server starts this again.
- `src/app/my_races.rs`: `History::merge` adds the server's races to the ones of this
  session. A replay is asked for when it's watched, raced or shown in race details.
- Without Steam or a server address there's nothing to retry, and the dialog says why.

## Signing in

- `server_ticket` in `src/app/net.rs` is the only place that makes the ticket: the
  plain Steam id for a server on this computer, else a Steam Web API ticket with
  the identity `typefever-api`, in hex.
- The token stays in memory. A 401 means a new ticket and a new token.
- If `minGameVersion` is newer than the game, it takes no races until an update.

## Asking for things

`Backend::ask` takes an `Ask` (ranked join and result, rating, leaderboards,
ghosts, replays, daily challenge) and an `Event::Answered` always follows.
The daily challenge uses it (`src/app/daily_page.rs`, state in `src/challenge.rs`):
today's text and leaderboard are asked for when its page opens, on refresh, when
the UTC day changes and after one of your runs on it goes up. A daily run
that reaches the server after its day (00:10 UTC the next day) comes back with
`kind` "solo", and the game says it counts as a normal race. Ranked, the other
leaderboards and online ghosts have no screen yet.

## Your account

Races are always sent. If the server is down, solo play goes on, but those races
aren't saved. Settings › Privacy says so.
That page (`src/app/account.rs`) can hide you from leaderboards, save a copy of
your data and delete the account.

- After a delete, any request that signs in would make a new account. So the client
  drops the races and questions still to send, and `settings.account_deleted`
  keeps the server off until the player starts a new account there.

## Trying it against a real server

`tests/live_server.rs` runs the real client through a player's whole life. Its
first lines say how. `tests/live_app.rs` opens the game itself against one. Use a throwaway
database: both delete the player at the end.

## Which server

- Debug builds use `http://localhost:8080`. If it isn't running, races
  aren't saved. `TYPEFEVER_API_URL` picks another address; set it to
  nothing (`TYPEFEVER_API_URL=`) to turn the server off.
- Release builds use `API_URL` in `src/backend/mod.rs`. It is `None`, so they
  save nothing. Set it only when the server is deployed and tested.

## When texts change

The server flags races on texts it doesn't know. Before releasing a change to
`assets/passages.txt` or `assets/words.txt`, the server's copies must have it.
