# Backend API: what the game needs

The contract between the game (this repo) and `typefever-api` (Spring,
`/home/folgue/source/java/typefever/typefever-api`). The game is the client;
the backend owns ratings, leaderboards and anything a cheater would fake.
Racing itself stays peer-to-peer over Steam: the backend never relays keys.

All JSON. All endpoints but auth take `Authorization: Bearer <accessToken>`.
Errors are ProblemDetail with a `code` (as the backend already does).

## Done

- `POST /v1/auth/steam` `{ticket}` → `{accessToken, player{steamId, displayName, avatarUrl}}`

## Needed, in order

### 1. Race results: `POST /v1/races`

Sent after every finished race, solo or online. Body is the game's replay
file as-is (`src/replay.rs` `Replay`), plus `kind`:

```json
{
  "kind": "solo | casual | ranked",
  "matchId": "string, online only: same for every racer in the race",
  "version": 1, "timestamp": 1766800000, "mode": "classic",
  "text": "…", "timeLimit": null,
  "wpm": 104.2, "accuracy": 0.97, "seconds": 41.3,
  "inputs": [[0,"H"],[180,"e"],[260,"\b"]]
}
```

`inputs` are `[milliseconds since start, key]`; `"\b"` (U+0008) is Backspace,
U+0017 is Ctrl+Backspace (delete word).

The server **replays the inputs** to recompute wpm/accuracy/seconds (port the
rules from `src/race.rs`: a wrong letter must be fixed before moving on, at
most 10 wrong letters in a row, wpm = correct chars / 5 / minutes). Reject
(`code: REPLAY_MISMATCH`) if the claimed numbers differ by more than 0.5 wpm.
Flag (don't reject) runs that look inhuman: under 15 ms between keys for
long stretches, or a steady rhythm with almost no variance.

→ `201 {raceId, flagged: bool, personalBest: bool, rating?: {before, after, tier}}`

### 2. Ranked rating

- Glicko-2 per player, start 1500 / RD 350. Placement: first 5 ranked races.
- One ranked match = everyone's `POST /v1/races` with the same `matchId`.
  Settle when all racers have posted or 60 s after the first post (missing
  racers count as last). Order by finish time (timed modes: wpm).
- Tiers by rating: Bronze < 1300 ≤ Silver < 1500 ≤ Gold < 1700 ≤ Platinum
  < 1900 ≤ Diamond.
- `GET /v1/players/me/rating` → `{rating, rd, tier, placementLeft, wins, races}`

### 3. Leaderboards: `GET /v1/leaderboards/{mode}?scope=global|friends&limit=50`

Best wpm per player per mode, unflagged runs only. `friends` takes the
caller's Steam friends (Steam Web API `GetFriendList`, cached).
→ `{entries: [{place, steamId, displayName, avatarUrl, wpm, accuracy, raceId}], you?: {place, wpm}}`

Also `GET /v1/leaderboards/ranked` ordered by rating.

### 4. Ghosts: `GET /v1/ghosts?mode=classic&near=104`

A replay of a real player's run close to the given wpm (±8), for racing
when nobody is online. Clearly labelled in the game as a ghost.
→ the same replay JSON as above, plus `{displayName, steamId}`.
`GET /v1/races/{raceId}/replay` returns any leaderboard run's replay.

### 5. Daily challenge: `GET /v1/daily`

Same text for everyone each UTC day. → `{day: "2026-12-27", text, mode}`.
Results go through `POST /v1/races` with `kind: "daily"`;
`GET /v1/daily/leaderboard` like the leaderboards above.

## Game side

The game works fully offline; every call is best-effort and retried later
from a local queue. The game won't call any of this until the endpoint exists
and is tested; tell the game session when one lands.
