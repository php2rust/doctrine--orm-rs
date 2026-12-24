# php2rust-doctrine-orm

<a href="https://www.php2rust.io/"><img src="php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://www.php2rust.io/) · [All projects](https://github.com/php2rust)

## Purpose

The main purpose of php2rust is to support the migration of applications
built on PHP's Symfony framework to Rust. The long-term goal is to replace
all non-Rust code in those applications while preserving application behavior.

Dependencies are ported as separate projects to keep the code modular,
reduce complexity, and make each component easier to develop and maintain.

**These ports are migration components, not drop-in replacements for PHP
packages.** They provide building blocks for converting applications to Rust;
they are not intended to be installed in an existing PHP application as
package substitutes. Supported behavior is limited to each project's
documented scope.

An unofficial Rust port of [Doctrine ORM](https://github.com/doctrine/orm)
3.7.5, behaviour for behaviour. The
upstream PHPUnit tests are ported with the same names, and vectors recorded
from real PHP 8.4.27 pin what the tests leave open. Not affiliated with or
endorsed by the Doctrine Project.

Part of the php2rust project. Doctrine's supporting libraries are maintained
in their own source-aligned repositories and used as Git dependencies.
DBAL comes from
[php2rust/doctrine--dbal-rs](https://github.com/php2rust/doctrine--dbal-rs)
and PHP's own behaviour (values, arrays, dates) from
[php2rust/compatibility-tools](https://github.com/php2rust/compatibility-tools),
both as git dependencies on their `main` branch; `Cargo.lock` records the
commits.

**Status.** Work in progress. The ORM crate's README has its contract table,
and `parity/doctrine/orm.tsv` lists every upstream test as `ported`, `n/a`
or `pending`. Not published to
crates.io (`publish = false`).

To change a git dependency and see the result here at once, add an
uncommitted `.cargo/config.toml` with a `[patch."<git url>"]` section that
points to your local checkout.

## Checks

There is no hosted CI. Run the checks locally:

```sh
bash scripts/fetch-upstream.sh       # once: the pinned upstream sources
python scripts/port_check.py         # every gate, from any directory
```

`port_check.py` runs `cargo +nightly fmt --check` (rustfmt.toml has
nightly-only options), clippy with `-D warnings` without and with
`--all-features` (the `console` feature), `cargo test --workspace
--all-features`, the script tests and the sources, parity and classes
checks. It reuses `dev_check.py full`, which runs the same with the
pinned toolchain's `cargo fmt`. Every check runs even after a failure;
the failures are listed at the end.

## Licence

MIT, see [LICENSE](LICENSE) and [LICENSE-UPSTREAM](LICENSE-UPSTREAM). The Doctrine source and tests are
copyright the Doctrine Project (MIT); the port keeps their notice.

