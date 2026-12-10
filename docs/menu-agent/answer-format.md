# The answer forms of agent mode

An agent that works on a disc's menu hands in its findings as one small JSON file. There are three forms, one for each
role: the explorer, the checker and the reader. `core::menu::answer` reads them (`parse_explorer`, `parse_checker`,
`parse_reader`). An answer is written by a program that may be wrong, so the reader trusts nothing: it checks every key,
every type and every limit, and it refuses the whole file at the first fault. Every example here is made up.

## What every answer shares

- One JSON object, at most 1048576 bytes (`ANSWER_MAX_BYTES`), in UTF-8. A longer file is refused before it is parsed.
- Its keys are exactly the form's keys, at every level. An unknown or a missing key refuses the file.
- `form` is `lazymkv menu agent answer v1` (`ANSWER_FORM`). `role` is `explorer`, `checker` or `reader`, the role the
  caller asked for.
- A string holds at most 200 characters (`ANSWER_MAX_CHARS`, counted as characters, not bytes) and no control
  character (the characters U+0000 to U+001F and U+007F to U+009F, a new line included).
- A list holds at most 400 items (`ANSWER_MAX_ITEMS`).
- Only the explorer's `play` and `start.seconds_to_menu` may be `null`. A number is any JSON number, not `true` or
  `false`; it is written back in JSON's plain form, so `12` stays `12` and `14.299` stays `14.299`, while `1e2`
  becomes `100.0`.

## The name patterns

| Name | Pattern | Examples |
|---|---|---|
| session | `e` and three digits | `e001`, `e042` |
| id | `play`, or `c` and three digits | `play`, `c007` |
| shot | one or two lower-case letters, then one to three digits | `a1`, `ab12` |

A name has no other text before or after it.

## The explorer form

```json
{
 "form": "lazymkv menu agent answer v1",
 "role": "explorer",
 "start": {"session": "e001", "passed": ["a made-up language chooser"], "seconds_to_menu": 12.5},
 "play": {"label": "PLAY", "session": "e002"},
 "choices": [
  {"section": "SETUP > AUDIO", "label": "Language A 5.1", "kind": "audio", "surface": "main",
   "applies": "at-play", "session": "e003", "label_shot": "a1"}
 ],
 "not_mapped": ["a made-up item that could not be reached"],
 "quirks": [],
 "blocker": ""
}
```

- `start.session` is a session; `start.passed` is a list of notes; `start.seconds_to_menu` is a number or `null`.
- `play` is `null` or an object with `label` (a string) and `session` (a session).
- Each choice has `section` and `label` (strings), `kind` (`audio`, `subtitle`, `version`, `bonus` or `other`),
  `surface` (`main`, `popup` or `other`), `applies` (`at-play` or `immediately`), `session` and `label_shot`.
- `not_mapped` and `quirks` are lists of notes; `blocker` is one note.

## The checker form

```json
{
 "form": "lazymkv menu agent answer v1",
 "role": "checker",
 "checks": [
  {"id": "play", "highlights": "one", "printed": "text", "heading": "AUDIO", "reading": "Language A"},
  {"id": "c001", "highlights": "none", "printed": "icon", "heading": "", "reading": ""}
 ]
}
```

Each check has an `id`, `highlights` (`one`, `none` or `several`), `printed` (`text`, `icon` or `none`), and the two
strings `heading` and `reading`. An id that comes twice in the list refuses the file (`checks: an id comes twice`).

## The reader form

```json
{
 "form": "lazymkv menu agent answer v1",
 "role": "reader",
 "readings": [
  {"id": "c002", "printed": "none", "heading": "AUDIO", "reading": "Language B"}
 ]
}
```

A reading is a check without `highlights`. An id that comes twice refuses the file (`readings: an id comes twice`).

## What is refused and what is only tidied

A file is refused, with one sentence `<where>: <why>`, when:

- it is over the limit (`the file is over the limit of 1048576 bytes`);
- it is not UTF-8, not JSON, holds `NaN` or `Infinity`, a number outside the range of a double (such as `1e400`), an
  escape of half a surrogate pair (such as `"\ud800"` alone), or nests so deep that the reader gives up (`the file is
  not JSON`);
- it is not an object, or its `form` or `role` is not the one asked for (`answer: not an object`, `answer.form: ...`,
  `answer.role: ...`);
- a key differs (`answer: keys differ (unknown: extra; missing: none)`; the key names are listed sorted, and the list
  of unknown names is cut so the sentence stays under 300 characters; an unknown name that holds a character that is
  not printable, such as a direction mark, a tab or U+2028, is written escaped and quoted as Python's `repr` writes
  it, for example `'a\u202eb'`);
- a value has the wrong type, an unknown word, a bad name, too many characters or items, or a control character.

The `<where>` names the place in the answer, such as `answer`, `start.session`, `choices[0].label` or `checks[2].id`.
The checks run in the form's order, so an answer with two faults gets the sentence of the first. A sentence never
quotes a value of the answer, except the key names of the `keys differ` sentence.

Only the explorer's four notes (`start.passed`, `not_mapped`, `quirks` and `blocker`) are tidied instead of refused for
their content: each control character becomes a space and the note is cut to its first 200 characters. A note that is
not a string is still refused.
