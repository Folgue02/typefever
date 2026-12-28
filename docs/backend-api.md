# The game's side of typefever-api

The contract lives with the server, which owns it:
`/home/folgue/source/java/typefever/typefever-api/docs/api.md`. This file is
about what the game does with it. Racing itself stays peer-to-peer over Steam.

Code: `src/backend/` (tests: `tests/backend.rs`).

## Uploading races

- Finished races are queued on disk (`<data dir>/uploads/`, at most 200, the
  oldest go first) and sent by a background thread. The game never waits.
- Only classic, words, sprint30 and sprint60. Not ghost, custom, practice or
  lessons, custom match rounds, or races cut short by a round's end.
- Squad and casual races go up without a `matchId`; only ranked has one.
- Dropped on a 4xx whose body has a `code` (except 401, 408 and 429), or a 413.
  Anything else keeps the race for a retry, after 30 s up to an hour: a 4xx
  without a `code` didn't come from our server.
- A ranked race goes first and is retried every 5 s for 3 minutes.

## Signing in

- `server_ticket` in `src/app/net.rs` is the only place that makes the ticket: the
  plain Steam id for a server on this computer, else a Steam Web API ticket with
  the identity `typefever-api`, in hex.
- The token stays in memory. A 401 means a new ticket and a new token.
- If `minGameVersion` is newer than the game, races wait on disk for an update.

## Asking for things

`Backend::ask` takes an `Ask` (ranked join and result, rating, leaderboards,
ghosts, replays, daily challenge) and an `Event::Answered` always follows.
The daily challenge uses it (`src/app/daily_page.rs`, state in `src/challenge.rs`):
today's text and leaderboard are asked for when its page opens, on refresh, when
the UTC day changes and after one of your runs on it goes up. Ranked, the other
leaderboards and online ghosts have no screen yet.

## Which server

- Debug builds use `http://localhost:8080`. If it isn't running, races wait on
  disk and go up once it is. `TYPEFEVER_API_URL` picks another address; set it to
  nothing (`TYPEFEVER_API_URL=`) to turn the server off.
- Release builds use `API_URL` in `src/backend/mod.rs`. It is `None`, so they
  queue and send nothing. Set it only when the server is deployed and tested.

## When texts change

The server flags races on texts it doesn't know. Before releasing a change to
`assets/passages.txt` or `assets/words.txt`, the server's copies must have it.
