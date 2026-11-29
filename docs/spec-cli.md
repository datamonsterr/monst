# Working with specs

Run `monst spec` from a project checkout, or pass `--project <path>`. By
default Monst looks for the closest ancestor that contains `specs/`. A new
project can start in an empty directory.

```bash
monst spec new epic E12 "Review workflow"
monst spec new tech E12.TS1 "Review checklist" --parent E12
monst spec new task E12.TS1.T1 "Prepare the review"
monst spec new criterion E12.TS1.T1.AC1 "Collect evidence" --body "Attach the reviewer notes."
monst spec list
monst spec show E12.TS1.T1.AC1
monst spec search 'reviewer notes'
```

`new` prints the new handle, ULID, and relative source path. You can pass a
parent handle or ULID. If you omit it, Monst uses the handle prefix. A new epic
or tech spec gets a Markdown file. Tasks and criteria are written into their
parent’s tech file and inherit its status. Create them under a draft tech spec.

Monst reads `specs/E<number>-<slug>/spec.md` and its
`TS<number>-<slug>.md` siblings. Tech specs use the epic ULID as
`parent_id`. A task starts at a level-two heading with its handle, a criterion
starts at level three, and each starts its section with a standalone
``**ID** `<ULID>``` paragraph. Keep ULIDs when editing titles, handles, and
paths so other tools can still resolve those identities.

`list` displays the hierarchy in natural handle order. `show` accepts a handle
or ULID and displays the authored Markdown, the source path, and the immediate
parent and children. An unknown identity exits with an error.

`search` treats the input as one literal phrase. The SQLite Unicode61
tokenizer applies case-insensitive word matching and treats punctuation,
including quotes, as separators. Give the phrase at least one letter or
number and omit NUL bytes. Matching nodes are ranked by BM25, then sorted by
handle and ULID when scores tie. Unmatched searches succeed with empty output.
Invalid input exits with a diagnostic.

Commands refresh the local `.monst/spec.sqlite` index from the Markdown. Use
`--database <path>` to choose another index. A failed refresh leaves the
previous graph and search projection in the database. External adapters can
share the refresh and authoring behavior through `monst_store::SpecProject`.
