# The game's side of typefever-api

The contract lives with the server, which owns it:
`/home/folgue/source/java/typefever/typefever-api/docs/api.md`. This file is
about what the game does with it. Racing itself stays peer-to-peer over Steam.

Code: `src/backend/` (tests: `tests/backend.rs`).

## Uploading races

- A background thread sends each finished race, so the game never waits. If it
  doesn't get through it's tried twice more, after 2 and 4 s, with the same
  `clientRaceId`. Then it's given up: nothing is stored, and it isn't added later.
  It still counts in the local history and stats, and the game says so once.
- An expired sign-in (401) doesn't use up a try.
- Only classic, words, sprint30 and sprint60. Not ghost, custom, practice or
  lessons, custom match rounds, or races cut short by a round's end.
- Squad and casual races go up without a `matchId`; only ranked has one.
- A 4xx whose body has a `code` (except 401, 408 and 429), or a 413, is a refusal.
  Anything else counts as not reaching the server: a 4xx without a `code` didn't
  come from ours.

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

Races are always sent. If the server is down, solo play goes on and those races
only count on this computer. Home says so once (`server_notice`), and Settings › Privacy says it always.
That page (`src/app/account.rs`) can hide you from leaderboards, save a copy of
your data and delete the account.

- After a delete, any request that signs in would make a new account. So the client
  drops the races and questions still to send, and `settings.account_deleted`
  keeps the server off until the player starts a new account there.

## Trying it against a real server

`tests/live_server.rs` runs the real client through a player's whole life. Its
first lines say how. Use a throwaway database: it deletes the player at the end.

## Which server

- Debug builds use `http://localhost:8080`. If it isn't running, races
  only count on this computer. `TYPEFEVER_API_URL` picks another address; set it to
  nothing (`TYPEFEVER_API_URL=`) to turn the server off.
- Release builds use `API_URL` in `src/backend/mod.rs`. It is `None`, so they
  send nothing. Set it only when the server is deployed and tested.

## When texts change

The server flags races on texts it doesn't know. Before releasing a change to
`assets/passages.txt` or `assets/words.txt`, the server's copies must have it.
