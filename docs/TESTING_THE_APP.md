# Testing the app

How to run the real Windows app on throwaway data, use it from a terminal, and prove a change works.
[The checks](CHECKS.md) never start the app, so do this when a change shows on screen, saves
something or talks to Anki.

Run everything in WSL, from the top of the checkout. You need Rust and Node 22.13 or newer installed on
Windows (`cargo.exe`, `node.exe`), `pnpm` in WSL, and ffmpeg on both for pool mining.

## Stay safe

The test build can't find the real Anki, Yomitan or asbplayer. `build.sh` changes the default ports in
a copy of the code, because Yomine goes back to its defaults when its settings are lost.

| | Real port | Test build |
| --- | --- | --- |
| AnkiConnect | 8765 | 18765, the stand-in |
| Yomitan | 19633 | 18765, the stand-in |
| Tsunagi | 7777 | 18777, nothing there |
| asbplayer | 8766 | 18766, nothing there |

- Never test with an installed Yomine, a normal build, or a copy of someone's settings. Copied settings
  bring back the real ports and API keys.
- Don't open file or folder dialogs. The driver can't reach them, and typed keys go to whatever window
  the person at the computer is using. Use `drop` for files and `settings` for folders.
- The test window opens in front once, at the start. After that nothing needs the real mouse or keyboard.

## Start

```bash
tests/app/build.sh                    # 3 to 4 minutes the first time, then about 90 seconds
A="node.exe tests/app/app.mjs"        # bash only; set it again in every new shell
$A reset                              # fresh data
$A start                              # returns once the app can be used
```

The first `start` downloads the dictionaries (half a minute or so). `reset` keeps them. Everything lives
in `%LOCALAPPDATA%\yomine-app-test`, and `start` prints where. Build again after every code change.

Only one can run at a time. If it says Yomine is running and you didn't start it, someone else is testing:
wait or ask, don't stop it.

## Drive

| Command | Does |
| --- | --- |
| `$A read` | Prints the front dialog's text, or the page's. `$A read .counts` prints what a CSS selector matches |
| `$A click "Pool Mining"` | Clicks by text, label or tooltip, or `"css:.error-banner button"`. Fails if it is missing, disabled or covered, and lists what is there |
| `$A type "Search terms" 猫` | Replaces the text in a box |
| `$A key Escape` | Presses a key |
| `$A wait "2 videos"`, `$A gone "Loading"` | Waits up to 30 seconds. Add a number for longer |
| `$A drop tests/app/sample.srt` | Opens a file as if dropped on the window |
| `$A shot name` | Saves a screenshot in `proof` |
| `$A sql "select * from notes"` | Reads the database. It can't write |
| `$A anki findNotes '{"query":"deck:*"}'` | Asks the stand-in Anki |
| `$A sync` | Makes Yomine sync with it, and waits |
| `$A eval "innerWidth"` | Runs JavaScript in the page |
| `$A settings '{"mining_mode":"local"}'` | Changes settings while the app is stopped |

The stand-in is an AnkiConnect with one note type, `Mining`, and it also answers for Yomitan. Besides the
usual actions it has `restoreNotes` (brings back deleted notes, or gives this profile another one's) and
`loadProfile`. An action or search it doesn't know fails: add it to `tests/app/stand-ins.mjs`.

## Prove

- Look at both sides: the screen (`read`, and `shot` for anything visual) and what was saved (`sql`, a
  file in `data`, or the note in the stand-in). A message saying it worked isn't proof.
- For a bug, build the old code too and show that the same steps fail there.
- `requests.log` has every request to the stand-in. `app.log` has what the app printed.

## Clean up

```bash
$A stop       # stops this app and stand-in only, and prints where the proof is
```

Always stop it, also after a failure. `reset`, `start` and `stop` never touch `proof`. Say in the PR what
you did and saw. Never put screenshots with personal paths in it.

## Main features

Each starts from `$A stop; $A reset; $A start`.

### Open a file and mine a word

```bash
$A drop tests/app/sample.srt
$A wait "14 shown"
$A click "Select 時計"
$A click "Mine 1"
$A click "Mine without recording"
$A wait "1 card in"
$A read
$A shot mined
$A sql "select note_id, term, collection, deleted_at from notes"
$A anki findNotes '{"query":"deck:*"}'
$A click Done
```

Works if the summary says `Complete · 1 card`, the row has 時計 with `Test` as its collection and no
`deleted_at`, and the stand-in lists the same id. Note `1` is always there: Yomine ignores an Anki with no
words in it.

### Undo a batch

After mining a word:

```bash
$A click Mining
$A click "Batch History"
$A click sample
$A click "Undo batch"
$A click "Delete notes"
$A wait "1 undone"
$A sql "select term, deleted_at from notes"
$A anki findNotes '{"query":"deck:*"}'
```

Works if the row now has a `deleted_at` and the stand-in only has note `1`.

### Sync: deleted, restored, and a second profile

After mining a word. Put its id in place of `ID`:

```bash
$A anki deleteNotes '{"notes":[ID]}';  $A sync; $A sql "select deleted_at from notes"   # a time
$A anki restoreNotes '{"notes":[ID]}'; $A sync; $A sql "select deleted_at from notes"   # null

$A anki loadProfile '{"name":"Other"}'
$A anki restoreNotes '{"notes":[ID]}'; $A sync
$A anki deleteNotes '{"notes":[ID]}';  $A sync; $A sql "select deleted_at from notes"   # still null
```

Works if each line gives what its comment says. The last one is a note that two profiles share: deleting
it in one must not mark the other's.

### A damaged settings file

```bash
$A stop
$A reset '{"dark_mode": true, "anki_interval": 4'
$A start
$A read .error-banner
$A click "Switch to"       # changes the theme, which saves the settings
```

Works if the message names `settings.unreadable-1.json`, that file in `data` still has the damaged text,
and `settings.json` is whole again. After `$A stop; $A start` there is no message.

### Pool mining

```bash
$A stop; $A reset
videos="$(wslpath "$(cmd.exe /d /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')")/yomine-app-test/videos"
mkdir -p "$videos"
for n in 1 2; do
  ffmpeg -v error -y -f lavfi -i testsrc=d=10:s=320x180 -f lavfi -i sine=d=10 "$videos/Sample S01E0$n.mp4"
done
cp tests/app/sample.srt "$videos/Sample S01E01.srt"
printf '1\n00:00:01,000 --> 00:00:03,000\n駅の前で祖父が新聞を読んでいる。\n' > "$videos/Sample S01E02.srt"
$A settings "{\"mining_mode\":\"local\",\"pool\":{\"roots\":[\"$(wslpath -m "$videos")\"]}}"
$A start
$A click Mining
$A click "Pool Mining"
$A click "Read and pick 2 videos"
$A wait "from 2 videos"
$A click "Mine 4 cards"
$A wait "1 of 1 cards"
$A sql "select n.term, s.title from notes n join sources s on s.id = n.source_id"
$A sql "select count(*) as opened from opens"
$A anki notesInfo "{\"notes\":$($A anki findNotes '{"query":"deck:*"}')}"
```

Works if it says `3 of 3 cards` and `1 of 1 cards`, each word has its video as source, nothing was opened,
and the new notes have both `Audio` and `Picture`.
