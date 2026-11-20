# Working on the qxp spec

Guidance for anyone (human or agent) changing this repository.

## Design principle: dead simple, small groups

qxp is chat for small trusted groups. The protocol must stay dead simple and
only prevent loss of data integrity on a big scale: permanent divergence,
lost contacts or groups, broken interop, security failures.

Transient, self-healing differences are acceptable and must not be engineered
away. If two users see a different order for messages that arrived at almost
the same time, nobody cares. The same goes for brief disagreement after two
devices change the same thing at once: the next update settles it.

Before adding a mechanism, ask: does it prevent lasting loss or corruption,
or does it only polish an edge case? Prefer removing state over syncing it
(for example, send tokens are derived from the seed instead of tracked).
Cheap interop pins are always worth it: byte-exact encoding rules, test
vectors, status codes.

## Files

- `SPEC.md` is normative. `ARCHITECTURE.md` is non-normative implementation
  guidance; keep it consistent with the spec.
- `SPEC.md` §8 is generated. Never edit it by hand. Change
  `scripts/gen-test-vectors.py`, then replace everything from
  `## 8. Test vectors` to the end of `SPEC.md` with the script's output.
  Check with:

  ```sh
  python3 -I scripts/gen-test-vectors.py | diff - <(sed -n '/^## 8. Test vectors/,$p' SPEC.md)
  ```

  The generator needs the `cryptography` Python package.
- `scripts/github-push.sh` force-pushes a single squashed commit to the public
  repo. Run it only when asked.

## Writing style

The spec is written for implementers who are not cryptographers: plain
words, short sentences, every term defined before use (see the glossary in
"Read this first"). Keep section cross-references (`§n.n`) correct when you
move or renumber anything.

Be terse. A justification or rationale is one short clause, not a paragraph.
