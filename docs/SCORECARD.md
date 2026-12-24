# Scorecard

Says whether a change to the text engine makes it better, on words somebody has already judged. It takes
a few seconds once built.

```bash
export YOMINE_DATA_DIR=~/somewhere                                  # dictionaries and labels
cargo run --release --example scorecard -- --save before.json       # before the change
cargo run --release --example scorecard -- --against before.json    # after it
```

Keep the change if it fixes more than it breaks, not because the sentence that prompted it looks right.
Read every line under "Worse", and a sample of "New words nobody judged". Those have no label, so the score
misses them, good or bad.

## What it prints, per set of labels

- **everything shown**: the engine's words with no filters on. **Auto mode would take** leaves out
  the ones the settings make auto mode skip, and hidden parts of speech. Both split into good, noise
  (a real word, but not worth a card) and wrong (wrong word, reading, piece or name).
- **right word offered**: how often it offers the word it should. "Only inside a longer word" means it
  offered 死亡率 where 死亡 was wanted.

Look at each set on its own. Tune on one and confirm on another.

## Labels

They stay out of the repo, because they hold subtitle lines and somebody's mining history. Put these in
`$YOMINE_DATA_DIR/scorecard`, or point at them with `--labels` and `--settings`:

- `settings.json`: a Yomine settings file, for the dictionary weights, mining options and what to skip.
- `labels.jsonl`: one judgement a line. `label` judges a word the engine once showed, `want` names the
  right one. A line can have either or both. `readings`, `note` and `file` are optional.
- `files/`: the lines of the subtitle a label came from, one text file each. A label's `file` names its
  own, and the scorecard finds characters' names in it.

```json
{"set":"auto","sentence":"早く噛め！","lemma":"亀","reading":"かめ","label":"wrong","note":"噛む","want":{"words":["噛む"],"readings":["かむ"]}}
{"set":"hand-mined","sentence":"古い時計が静かに動いている。","want":{"words":["時計"],"readings":["とけい"]}}
```

## What it can't tell you

- Each line is read alone, so nothing that needs the whole file counts, such as merging. Names are the
  exception, for labels with a `file`.
- It scores the engine, not which words auto mode picks first, or whether a word was worth learning.
- The words judged came from an older engine. Judge fresh lines now and then.
