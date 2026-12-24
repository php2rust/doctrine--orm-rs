# Instructions for agents

This repository ports Doctrine ORM 3.7.5 to Rust, behaviour for behaviour.
Its Doctrine dependencies are maintained in their own repositories and
referenced as Git dependencies on their `main` branch.

## Per-file loop

1. Port one PHP file at a time. Read the whole file and its tests first.
   Each Rust module's first doc lines name the PHP file it ports
   (`//! Upstream: src/X.php`); `scripts/sources.sh` builds
   `parity/sources.tsv` from those lines. Then run
   `python scripts/classes.py sync`.
2. Port the upstream tests in the same change, with the same names and
   assertions, and mark them `ported` in `parity/doctrine/<package>.tsv`.
   Record vectors from real PHP for what tests leave open (a recorder in
   `oracle/recorders/`, a target in `scripts/record.sh`).
3. Update the crate README's contract table. Nothing outside it is claimed.

## Rules

- No PHP source code (php-src) in this repository. the Doctrine packages' source
  and tests (MIT) are the specification. PHP's own behaviour belongs in
  php2rs-compatibility-tools (its module `value`), learned from the oracle.
- Copy behaviour, not style. Use upstream's message texts; never reword
  one. If PHP's behaviour cannot be kept, stop and ask the owner.
- SQL through sqlx with bound parameters only. No `unsafe`. No
  `unwrap`/`expect` on anything from a database, a file or the network.
- Keep `publish = false` until the owner decides to publish.
- Run `python scripts/port_check.py` before a push: `cargo +nightly fmt
  --check`, clippy `-D warnings` without and with `--all-features`, `cargo
  test --workspace --all-features`, the script tests and the sources,
  parity and classes checks (it reuses `dev_check.py full`). There is no
  hosted CI; do not add GitHub workflows. Tests must also build on Windows.
- Small commits named after the PHP file (`feat(Connection.php): ...`).
- Keep the MIT licence and the Doctrine Project's copyright line. No
  wording that suggests Doctrine endorses this work.

## Audit and remaining work

Before continuing the port, consult `PLAN.md` for the phased work and
`AUDIT.md` for source-review findings and test assertion gaps. Use
`parity/doctrine/orm.tsv` for the current upstream test ledger,
`parity/findings.tsv` for the open assertion gaps in ported tests,
`parity/ported-test-audit.tsv` for the assertion-level review, and
`parity/na-test-audit.tsv` for the reasons and source locations of excluded
tests. `parity/sources.tsv` and `parity/classes/doctrine/orm.tsv` inventory
source mappings; the crate README describes the supported contract.

The 2026-12-01 audit baseline compared 3,099 mapped test rows, identified
39 pending tests, and categorized 70 n/a rows. These are baseline counts:
check the current ledger before reporting progress. A reviewed row or source
mapping does not establish behavioral parity, and an n/a platform condition
is not proof that the behavior is unnecessary. Address relevant findings
when porting a feature, preserve upstream assertions, and record remaining
limits and validation evidence in the appropriate plan and parity files.

A ledger row is `partial` when its Rust test exists but `parity/findings.tsv`
has an `open` finding for it: a weaker assertion, a substituted operation, a
missing scenario or a looser type check. `scripts/parity-check.sh` fails when
a `partial` row has no open finding or an open finding's row is not
`partial`. When you repair a test, set its findings to `resolved` and the row
back to `ported` in the same commit; record any new gap you find as a
finding instead of leaving the row `ported`. The `cause` column groups
findings by what has to change first: `lazy-access`, `manager-abstraction`,
`config-mutation` and `php-dispatch` need production design work; `test-only`
can be fixed in the test; `upstream` rows record weak upstream assertions and
do not make a row partial.

## Binary files

Never add or commit binary files. No exceptions.

This rule covers all tracked files, including executables, libraries, build
output, archives, databases, raster images, fonts, media, and test fixtures.
Use text SVG source for icons. Generate binary test data from source during
tests and keep the generated files ignored. Do not use Git LFS or encode a
binary file merely to bypass this rule.

The rule applies to repository contents. Local builds and tests may create
ignored binary output; never stage or commit that output.

