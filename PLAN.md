# Doctrine ORM port plan

Ledger on 2026-12-26 (Doctrine ORM 3.8.0): 3,326 upstream tests, of which 3,290 are `ported` and 36 are `n/a` with a reason; none is `partial` or `pending`, and no row of `parity/findings.tsv` is open. Of the 471 class files, 470 are ported and one is `n/a`. These counts measure test mappings, not complete behavioral parity. The phases below are done; they stay as the record of the decisions. The audit behind them is `AUDIT.md`; the plan it replaces is in this file's Git history.

## Goal

php2rust ports existing PHP applications to Rust. This crate succeeds when an application that uses Doctrine ORM can be ported with its entity mappings, queries, repositories, lifecycle callbacks and lazy associations behaving as they did in PHP. Priorities below follow that goal: behavior a ported application depends on comes before reproducing PHP runtime artifacts that a Rust application does not have.

## Working rules

- Port Doctrine's source and test behavior one upstream file at a time where practical. Read each complete upstream file and its tests before implementing; preserve assertions, errors and license notices.
- Supporting packages stay in their own source-aligned repositories. PHP-runtime behavior belongs in compatibility-tools; persistence, DBAL, event-manager and Symfony behavior belongs in its package. Work on one repository at a time, pin an immutable revision in ORM, and validate the integration.
- A test moves to `ported` only when its upstream assertions hold for the same operation. When a repair resolves a finding, set the finding to `resolved` and the row to `ported` in the same commit. Record any new gap as a finding instead of leaving the row `ported`.
- Moving a `pending` test to `n/a` needs concrete upstream evidence or an owner decision recorded in this file. Never drop a test silently.
- Record evidence before calling a feature done: ported tests, PHP-recorded vectors where needed, negative and error cases, source and class maps, the ledger and the crate README.
- Before a push run `python scripts/dev_check.py full`; verify Windows and Linux as applicable. Reuse the checkout's `target/`; keep build output and temporary tests inside it.

## Phase 0: Decisions

Four design questions block most of the remaining work. Each needs a short prototype against real upstream tests, then an owner decision recorded here before the dependent phase starts. Until a decision is recorded, do not repair the tests it covers with workarounds.

### D1: Transparent lazy loading

- **Question.** PHP loads a proxy or lazy collection when code touches it (`$order->getCustomer()->getName()`). The Rust port loads only when a test awaits `initialize_object()`, because DBAL is async. How does a ported application get PHP's behavior?
- **Options to prototype.** (a) A synchronous DBAL driver path used for lazy loads; (b) a reentrant bridge that blocks on the async load from property access, with defined behavior on current-thread runtimes, nested flushes, cancellation and lock ordering; (c) keep explicit initialization and have the converter insert the awaits into ported code.
- **Evidence.** Run the 76 `lazy-access` findings' upstream operations and the lifecycle reentrancy tests in Phase 3 against each prototype on SQLite. Record deadlock, error-propagation and performance results.
- **Unblocks.** Phase 3 (11 pending, 76 partial) and the synchronous console commands in Phase 6.
- **Recommendation.** Prototype (a) and (b) first; (c) changes the ported application's code shape and should be chosen only if both fail.
- **Decision (owner, 2026-12-02): (a).** (c) was ruled out because every sibling port that would call a lazy load is synchronous: persistence's `ObjectManager::find`, collections' `Collection`, compatibility-tools' `PhpObject` methods, the event manager's listeners and Twig's attribute reads. (b) was not prototyped.
- **What (a) is.** DBAL's `pdo_sqlite` runs on rusqlite and finishes every call when its future is first polled. It keeps the async API, and an async caller blocks its thread for each query, as PHP does. A lazy ghost gets an initializer from `EntityManager::get_proxy()` that runs `initialize_object()` through `run_now()`. `run_now()` polls once with `Waker::noop()` and throws a `LogicException` if the call suspended, which happens on an asynchronous driver. `EntityObject::read()` (`$o->p`), `assign()` (`$o->p = v`) and `Proxy::load()` (`__load()`) start the initializer for a lazy property. PHP marks the object non-lazy while its initializer runs, so reads and writes inside the initializer do not start it again. Approaches compared: maybe-async (it builds the sync API or the async one, never both), and a second synchronous connection (it cannot see the open transaction or a `:memory:` database).
- **Still open under (a).** Lazy collections load on first use through collections' synchronous `Collection` traits on `CollectionRef` (`sync_collection.rs`, done 2026-12-02); the free functions in `collection_object.rs` stay async. Cloning an uninitialized proxy is `object::clone_object()` (done 2026-12-03: F001, F008, F030, F043, F056). If an initializer fails, properties it already wrote are not reverted. `pdo_mysql` (sqlx) and `pdo_pgsql` (tokio) suspend, so a lazy load on them throws `run_now`'s `LogicException`. D4 has to give MySQL a driver that finishes at the first poll too, such as the `mysql` crate.

- **Decision (owner, 2026-12-25): "Build async drivers".** It adds (c) for connections with the parameter `async`; (a) stays for blocking connections, the default. On an async connection nothing loads on a property read: `run_now()` sends nothing to the server and throws a `LogicException` that names the property, and the converter puts `initialize_object().await` before the read. The synchronous methods that can need the database have an async form: `connect()`, `persist_async()`, `get_create_schema_sql_async()` and `get_schema_from_metadata_async()`. Listeners and lifecycle callbacks stay synchronous, so they cannot run a query there.

### D2: What an entity is in a ported application

- **Question.** Do ported applications keep PHP-shaped entities whose getters, setters, constructors and callbacks the ORM must call, or are entities Rust types produced by the converter, with the ORM reproducing Doctrine's behavior rather than PHP's runtime?
- **Why it matters.** 42 `php-dispatch` findings exist because tests replace PHP methods with Rust helpers. Ten pending tests exercise PHP runtime artifacts: generated proxy class loading (`AutoloaderTest`), PHP serialization formats (four `ParserResultSerializationTest` cases, `DDC381Test`), and PHP 8.4 property hooks and raw property values (`PropertyHooksTest::testMapPropertyHooks`, `testMappingVirtualPropertyIsNotSupported`, two `RawValuePropertyAccessorTest` cases).
- **Recommendation.** Entities are converter-generated Rust types; the ORM calls their methods through a defined dispatch trait so callbacks, getters and constructors run as ported code. Under that decision, the PHP-artifact tests above become candidates for `n/a: Rust representation`, each with the owner's sign-off and a note of the behavior a ported application still needs (for example, a stable query-cache format).
- **Decision (owner, 2026-12-02): the recommendation.** Entities are converter-generated Rust types. The ORM calls their methods through a dispatch trait. The 42 `php-dispatch` findings are fixed by calling entity methods. Each PHP-artifact test is either ported or recorded `n/a: Rust representation` with the owner's sign-off. Under D1, a generated getter reads its property through `EntityObject::read()`, so the getter loads a lazy ghost as PHP's does.

### D3: Manager abstraction and mutable configuration

- **Question.** Upstream code programs against `EntityManagerInterface`, wraps managers in `EntityManagerDecorator`, and changes configuration on a live manager. The Rust `UnitOfWork` and queries hold the concrete `EntityManager`, and configuration is fixed at construction.
- **Decide.** A shared manager trait that `UnitOfWork`, queries, repositories, paginators and listeners use, with decorator substitution and preserved object identity; and which configuration settings may change after construction, with what effect on existing queries and clones.
- **Unblocks.** Phase 2 (1 pending, 63 partial).
- **Decision (owner, 2026-12-02).**
  - **The interface.** A trait-object `EntityManagerInterface` that extends persistence's `ObjectManager`. Its async methods return a `BoxFuture`. `EntityManager` implements the synchronous `ObjectManager` methods through `run_now` (D1).
  - **Who holds it.** `UnitOfWork`, queries, repositories, paginators and listener arguments hold `Arc<dyn EntityManagerInterface>`, or `Weak` for back-references. `get_entity_manager()` returns the manager upstream would return, so a decorator keeps its identity and its overrides run.
  - **The decorator.** `EntityManagerDecorator` forwards every method to the manager it wraps.
  - **Configuration.** One `Arc` with a single lock inside, shared the way PHP's object is. Settings are read where they are used, so a change made after construction applies to later queries, clones, filters, hydration modes, custom functions and listeners. Settings that upstream locks after use keep upstream's exceptions.
  - **Limits on `Arc`.** It is used only where PHP shares a handle. Helpers take `&dyn EntityManagerInterface` and do not clone the `Arc`. See "Future work: fewer `Arc`s".

### D4: Database platform order

- **Question.** Only SQLite works today. Most PHP applications run on MySQL or MariaDB, then PostgreSQL. Which DBAL drivers come first, and do they run alongside Phases 1 to 3 in the DBAL repository?
- **Why it matters.** 31 n/a tests are platform or driver specific, and no ported MySQL application can run without a driver.
- **Recommendation.** MySQL/MariaDB first, in the DBAL repository, in parallel with Phases 1 to 3.
- **Decision (owner, 2026-12-02): the recommendation, with D1's constraint.**
  - **MySQL and MariaDB first.** `pdo_mysql` moves from sqlx to the `mysql` crate (rust-mysql-simple). It is synchronous and pure Rust, and no vendor publishes an official Rust crate; MariaDB's Rust guide recommends this one and MariaDB has contributed to it. Each call finishes when first polled, as `pdo_sqlite` does, so lazy loads work on it. The work is in the DBAL repository, in parallel with the ORM phases. It is checked against MySQL 8.4 and MariaDB in Docker, with answers recorded from PHP's `pdo_mysql`.
  - **PostgreSQL second.** The libpq port moves from tokio sockets to blocking `std::net` sockets; its `postgres-protocol` code stays.
  - **Then** pin DBAL in the ORM and port the platform-specific `n/a` tests.

### Phase 0 housekeeping

- Review the 28 upstream source files without a source-map entry (listed in `AUDIT.md`) and record a disposition for each.
- Resolve the two findings `AUDIT.md` could not tie to one test (native-query casing helper; BasicFunctionalTest identity collision).
- **Change (owner, 2026-12-25).** The drivers get an async mode next to the blocking one, chosen by the connection parameter `async`: `pdo_pgsql` first, then the other servers. SQLite stays blocking.

## Phase 1: Test-only repairs and quick wins

No design decision needed; start immediately.

1. **Test-only findings (192 partial tests).** Strengthen the Rust tests to upstream's assertions: exact messages and classes, whole-object comparisons, complete key objects instead of hashes or Debug text, instance-compatible type checks, regular expressions instead of hand matchers, missing scenarios and default arguments. Work file by file using `parity/findings.tsv` (`cause` = `test-only`). A repair that exposes a production bug becomes production work with its own finding.
2. **SQLite math in DBAL (2 pending).** Register `SQRT` for every SQLite connection in the DBAL repository; verify null, type conversion, domain and error behavior; pin DBAL and port `QueryDqlFunctionTest::testFunctionSqrt` and `GH7941Test::typesShouldBeConvertedForDQLFunctions`.
3. **Custom identifier types (2 pending).** Support DateTime subclasses with string conversion and DBAL custom types for scalar and composite identifiers; port both `DDC1209Test` cases, checking identity-map keys, persistence, lookup and errors.

**Exit:** 192 partial and 4 pending tests become `ported`.

## Phase 2: Manager abstraction and configuration (after D3)

1. Port and map `EntityManagerInterface.php` and `Decorator/EntityManagerDecorator.php` with delegation, error propagation, wrapped identity and override dispatch. Route `UnitOfWork`, queries, repositories, paginators and listeners through the abstraction. Port `GH7869Test::testDQLDeferredEagerLoad` with its exact four metadata calls; do not add production counters to satisfy it.
2. Implement the configuration mutability decided in D3, including its effect on existing queries, clones, filters, hydration modes, custom functions and listeners.
3. Repair the 46 `manager-abstraction` and 17 `config-mutation` findings: restore decorator and mock boundaries, exact call-count expectations and identity checks, and mutate the live configuration where upstream does.

**Exit:** 1 pending and 63 partial tests become `ported`.

**Status (2026-12-02).** Steps 1 and 2 are done; GH7869Test is ported. Step 3 resolved 13 findings (F004, F013, F069, F082, F083, F088, F089, F117, F139, F146, F151, F154, F160), so 19 partial tests became `ported`. 49 tests keep 18 open findings; each finding's summary says why. They need a concrete type replaced by a seam: DBAL's `Connection` (`rollBack()`, `quote()`, mocks), DBAL's `Configuration` setters on a live connection (F070), the `UnitOfWork`, hydrators chosen outside `newHydrator()`, `AbstractQuery` and `DefaultCacheFactory` subclasses, and PSR-6 `CacheItem` identity (F108).
One deviation from the decision: `EntityManagerInterface` does not extend `ObjectManager`. On a trait object a method a supertrait also names is ambiguous (E0034), so `EntityManager` and `Decorated<T>` implement `ObjectManager` separately and `as_object_manager()` gives it.

## Phase 3: Lazy loading and lifecycle reentrancy (after D1)

1. Implement the D1 design for proxies, lazy collections and entity-manager ghosts: one-time initialization, property skip rules, exceptions and retry, identity, and clone behavior. Port `EntityManagerTest::testLazyGhostEntityManager`, `StandardEntityPersisterTest::testPersistLazyGhost` and `PropertyHooksTest::testTriggerLazyLoadingWhenAccessingPropertyHooks` (if D2 keeps property hooks).
2. Partial DQL hydration: managed ghosts with selected fields and original snapshots; unloaded fields initialize once without overwriting changes. Port both `PartialObjectsTest` cases, `QueryTest::testJoinPartialObjectHydration` and `ValueObjectsTest::testPartialDqlOnEmbeddedObjectsField`.
3. Lifecycle reentrancy: callbacks and listeners may count uninitialized collections, load proxies, run DQL and flush. Port `LifecycleCallbackTest::testCascadedEntitiesLoadedInPostLoad`, `PostLoadEventTest::testEventRaisedCorrectTimesWhenOtherEntityLoadedInEventHandler`, `DDC2602Test::testPostLoadListenerShouldBeAbleToRunQueries` and `GH10869Test::testPostPersistListenerUpdatingObjectFieldWhileOtherInsertPending`; check dispatch order, recursion, transactions and rollback.
4. Repair the 76 `lazy-access` findings by removing the explicit initialization calls and asserting that access alone loads.

**Exit:** 11 pending and 76 partial tests become `ported`.

## Phase 4: Entity method dispatch and PHP artifacts (after D2)

1. Implement the dispatch model decided in D2 for constructors, getters, setters, string conversion, clone hooks and lifecycle callbacks, in compatibility-tools or persistence as appropriate. Repair the 42 `php-dispatch` findings so tests call entity methods instead of reading or writing fields.
2. For each of the ten PHP-artifact pending tests, either port it under the D2 decision (PHP serialization vectors, proxy reattachment, autoloader, property hooks and raw values) or move it to `n/a` with the owner's recorded sign-off and the replacement behavior a ported application needs.

**Progress (2026-12-02).** Entity methods dispatch through `PhpObject::call_method()` (`object::register_method()`, `invoke()`, `construct()`, `__toString()`); test models declare their bodies in `tests/common/model_methods.rs`. Readonly properties take one write; `EntityRepository::instance_of()` covers custom repository classes; `processParameterValue()` handles Traversable objects. All php-dispatch findings are resolved. F121 uses the exception properties of `Thrown` (compatibility-tools b349f84, which all ports pin since 2026-12-02): `exception::optimistic_lock_entity()` is `OptimisticLockException::getEntity()`. The owner signed off (2026-12-02) on `n/a: Rust representation` for the eleven PHP-artifact tests (ParserResultSerializationTest x4, DDC381Test, PropertyHooksTest x3, RawValuePropertyAccessorTest x2, AutoloaderTest) and for DebugTest::testExportObjectWithReference (F118) and ProxyFactoryTest::testSkipAbstractClassesOnGeneration (F002).

**Exit:** 42 partial tests become `ported`; all ten artifact tests are `ported` or carry a recorded `n/a` decision.

## Phase 5: Database platforms (D4; DBAL work can start in parallel)

1. In the DBAL repository, add the drivers chosen in D4 with reproducible local databases; pin DBAL in ORM.
2. Re-run the 25 platform-conditional and 6 driver-specific `n/a` tests on each new platform and move those that apply to `ported`. Run the full ORM suite on each platform and record failures as findings.
3. Reassess the remaining `n/a` rows (14 version-conditional, 11 optional dependency, 3 native-lazy, 3 Rust representation, 2 discovery, 2 incomplete, 4 upstream skips) against the pinned upstream version.

**Exit:** every platform-specific `n/a` test is `ported` on a supported platform or remains `n/a` only because its platform is not supported.

## Phase 6: Console and debug commands (after D1 and D3)

1. Implement `Tools\Debug::dump()` on `export()` with an upstream-compatible formatter, checked against PHP vectors; do not substitute the scalar-only `var_dump`.
2. Port `RunDqlCommand.php` and its three tests, with all hydration modes, depth and limit validation and SQL-only output.
3. Implement persistence `ObjectManager`/`ManagerRegistry` integration on the D3 abstraction and listener metadata in the event-manager repository; port both debug commands and their eight tests.
4. Port DBAL `ConnectionProvider`, `RunSqlCommand` and `ReservedWordsCommand` in DBAL, then complete `ConsoleRunner.php` and its two tests.

**Exit:** 13 pending tests become `ported`.

## Future work: fewer `Arc`s

The owner wants less `Arc` in the port. D3 keeps it at the handles PHP shares. These plans can reduce it further once the port is complete:

1. **One owner per request.** The application owns the `EntityManager` by value, as PHP owns one per request. The manager owns its `UnitOfWork`, `Configuration`, metadata factory and event manager by value, and `Configuration` changes through `get_configuration()`.
2. **Borrowing types.** `Query<'em>`, `QueryBuilder<'em>`, `EntityRepository<'em>` and `Paginator<'em>` hold `&'em dyn EntityManagerInterface`. The converter emits these lifetimes in ported code: a service that keeps a repository becomes `Service<'em>`, or it gets the repository each time it uses it.
3. **Passing the manager as a parameter.** `UnitOfWork` drops its back-pointer to the manager, and each method takes `&dyn EntityManagerInterface`. The outermost decorator passes itself, so its overrides run without the manager holding a shared handle to itself.
4. **A decorator that owns what it wraps.** `EntityManagerDecorator<M>` owns `M` (or a `Box<dyn EntityManagerInterface>`).
5. **One `Arc` for lazy ghosts.** Only the manager's loading core stays shared. Ghosts hold a `Weak` to it, because a proxy is read after the call that made it has returned.
6. **Entity handles (a decision across repositories).** `php_value::Object` (`Arc<dyn PhpObject>`) gives every port PHP's object identity. Alternatives such as generational arena handles (slotmap-style), with `===` as a handle comparison, need a compatibility-tools decision and a migration of every port.
7. **Smaller cleanups.** Prefer `&T` to cloning an `Arc` inside functions. Merge per-field `Arc<Mutex<_>>` into one lock per object. Replace an `Arc` that has a single owner with a value or a `Box`.

Costs to weigh: lifetimes in converted code, no `tokio::spawn` of work that borrows the manager (PHP has no equivalent), and a refactor of most ORM signatures.

## Phase 7: Completion

1. Verify all mapped upstream files, classes and public APIs, README contracts, examples, error paths and dependency pins.
2. Run the full Windows and Linux gates, PHP oracle comparisons and the supported database matrix; record test counts and remaining exceptions.
3. A release or publish decision is separate from finishing the port.

## Phase exits

| Phase | Pending closed | Partial closed | Depends on |
|---|---|---|---|
| 1 | 4 | 192 | none |
| 2 | 1 | 63 | D3 |
| 3 | 11 | 76 | D1 |
| 4 | 0 to 10 (rest recorded `n/a`) | 42 | D2 |
| 5 | n/a rows only | new findings only | D4 |
| 6 | 13 | 0 | D1, D3 |
| **Total** | **39** | **373** | |

The partial total counts one test twice: it has both a `lazy-access` and a `php-dispatch` finding.

## Completion criteria

- No `pending` or `partial` rows remain; every `n/a` row has verified upstream evidence or a recorded owner decision, with platform gaps reported separately.
- Every upstream ORM source and class has a verified implementation or a justified disposition.
- Relevant PHP behavior has oracle coverage; supporting repositories are validated and pinned; source maps, ledger, findings and the crate README agree with the code.
- Full checks pass on Windows and Linux for supported features and on each supported database. Report remaining non-equivalences honestly; an empty pending list alone does not make the port complete.
