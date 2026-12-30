<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# php2rs-doctrine-orm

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
3.8.0, behaviour for behaviour. The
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

## Async connections

By default a connection blocks its thread during a query, and a lazy object
or collection loads where the code reads it, as in PHP. With the connection
parameter `async` (DBAL README, Async connections) one thread can wait for
many queries, and the program must await each load:

```rust
em.connect().await?; // the synchronous methods can need the platform
let article = em.find("App\\Entity\\Article", id).await?;
let author = article.get_author()?; // a proxy that is not loaded
em.initialize_object(&author).await?;
let name = author.get_name()?; // LogicException without the line above
```

- `connect()` is not necessary when the connection has the parameter
  `serverVersion`, or after a method that you awaited.
- `persist()` fails for an entity whose ID comes from a sequence. Use
  `persist_async()`.
- Event listeners and lifecycle callbacks are synchronous, so they cannot
  run a query. Do it before or after the call that runs them.
- A clone of a proxy that is not loaded loads it. Await
  `initialize_object()` before the clone.

## Shared caches

The caches of `ORMSetup` are in the memory of the process, unless one of
these features is on:

- `symfony-cache`: `cache::SymfonyPool` makes a pool of the symfony/cache
  port (files, a database, Redis) a cache of the ORM: metadata, queries,
  results and the second-level cache. The items have the bytes that PHP
  writes, so more than one process can use them.
- `memcached` and `redis`: outside dev mode, `ORMSetup` uses the server on
  `127.0.0.1`, as in PHP with the extension of that name. With both, it is
  Memcached.

An application's own enum in a cached value must be known to the cache:
call `symfony_cache::marshaller::register_enum()`.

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

