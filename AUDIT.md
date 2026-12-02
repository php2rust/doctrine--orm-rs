# ORM audit: initial findings

Baseline: 2026-12-01; `feat/remaining-orm-tests`, code commit `0fe25b5`, plan commit `13e9883`. This is an initial audit, not a claim that the complete source and all assertions have been examined.

**Findings ledger (2026-12-02).** The concrete test defects described below are extracted into `parity/findings.tsv`: one row per finding per upstream test, with its cause, kind, status and the line of this file that describes it. Tests with an open finding are `partial` in `parity/doctrine/orm.tsv`. Sections that only note an accepted representation (async collection calls, Rust fixture constructors, static types in place of `instanceof`, SQLite in place of a platform matrix) produced no rows. Two findings are not tied to one test and are not in the table: the native-query casing helper is fixed to SQLite casing (line 926), and a BasicFunctionalTest identity-collision case fixes the error to flush and uses unordered substrings (line 966). The section texts and tracker counts below are the historical review log; use the findings table for current status.

## Inventory and method

- `parity/doctrine/orm.tsv`: 3,208 tests: 3,099 ported, 70 n/a, 39 pending. `parity/classes/doctrine/orm.tsv` is the class manifest; `parity/sources.tsv` maps Rust modules to upstream files. `scripts/classes.py` defines a class as ported once any module names its source; this is a source-map status, not proof of complete behavior.
- The pinned checkout has 471 ORM PHP files under `src`; 28 are absent from `parity/sources.tsv` and are pending in the class manifest. Each needs a full source, public API and test comparison before assigning a final status. An absence of a map is not by itself proof that all of a class is unimplemented.
- The plan incorrectly named `parity/classes.tsv`; it has been corrected to `parity/classes/doctrine/orm.tsv`.

## Verified stale documentation

The crate README said the following were pending although their ledger entries point to Rust tests that exist:

- `ClassMetadataTest::testClassNameMappingDiscriminatorValue` compares the XML discriminator value, as upstream does (`tests/class_metadata_test.rs`).
- `SwitchContextTest::testSwitchContext` has a Rust test (`tests/switch_context_test.rs`).
- `DDC2387Test`, `DDC3300Test`, `GH10473Test`, `GH12174Test` and `GH7684Test` have individual ported tests; the database driver and target-entity listener also exist. The DDC3300 test checks both resolved entity types and selected properties; the GH7684 test checks the mapped association.
- Both upstream `ManyToManyEventTest` tests are ported (`tests/many_to_many_event_test.rs`).
- `QuoteStrategyTest::testConfiguration` has a test, but upstream mutates the manager's own configuration whereas the Rust test builds a separate configuration. This remains a documented behavior difference, not proof of equivalent runtime behavior.

The obsolete pending claims have been removed, retaining the configuration limitation. This does not audit all assertions of the listed tests.

## Source files missing map entries

These 28 manifest rows remain pending; groupings identify likely areas for investigation, not final dispositions:

- Manager API and events: `EntityManagerInterface.php`, `Decorator/EntityManagerDecorator.php`, `Event/LoadClassMetadataEventArgs.php`.
- Exceptions: `PessimisticLockException.php`, `Exception/ConfigurationException.php`, `Exception/InvalidHydrationMode.php`, `Exception/ManagerException.php`, `Exception/RepositoryException.php`, `Exception/SchemaToolException.php`, `Persisters/PersisterException.php`, `Tools/Exception/NotSupported.php`.
- Identifiers and arguments: `Id/AbstractIdGenerator.php`, `Id/BigIntegerIdentityGenerator.php`, `Internal/NoUnknownNamedArguments.php`.
- Mapping and query: `Mapping/JoinColumns.php`, `Mapping/LegacyReflectionFields.php`, `Mapping/ReflectionEnumProperty.php`, `Persisters/SqlValueVisitorImplementation.php`, `Query/Printer.php`.
- Proxy: `Proxy/DefaultProxyClassNameResolver.php`, `Proxy/InternalProxy.php`.
- Console and debug: `Tools/DebugUnitOfWorkListener.php`, `Tools/Console/ConsoleRunner.php`, `Tools/Console/Command/RunDqlCommand.php`, `Tools/Console/Command/Debug/AbstractCommand.php`, `Tools/Console/Command/Debug/DebugEntityListenersDoctrineCommand.php`, `Tools/Console/Command/Debug/DebugEventManagerDoctrineCommand.php`, `Tools/Console/EntityManagerProvider/ConnectionFromManagerProvider.php`.

Preliminary evidence of partial or alternative representations: `src/id.rs` represents abstract and big-integer generators as `IdGenerator` variants; this alone does not establish `generateId()` parity. `src/exception.rs` has `InvalidHydrationMode` construction. `src/object.rs` models the internal proxy marker/state, while `src/tools/debug.rs` contains a private proxy class-name helper. `src/query/context.rs` has a narrow query-facing manager trait, and `query_builder.rs` documents that unknown named-argument checking has no Rust counterpart. These are leads for file-by-file comparison, not reasons to mark manifest rows ported.

## Follow-up

1. Compare every one of the 28 files in full to implementations and tests, recording concrete missing methods, semantics, errors and dispositions.
2. Compare all ported tests and n/a reasons with upstream, starting with tests whose README describes substitutions. Prioritize mutable manager configuration and the asynchronous lazy-loading boundary.
3. Review metadata-cache hit/miss, aliases, inheritance and mutability independently. Its Rust cache adapter stores in-process metadata; the current test does not establish PHP serialization or complete deep-copy parity.
4. Keep the 39 pending test groups and discovered contract gaps in `PLAN.md`; update the ledger only when equivalent behavior and assertions are established.

## Manager and proxy source audit

Compared the complete pinned PHP files `EntityManagerInterface.php`, `Decorator/EntityManagerDecorator.php`, `Proxy/InternalProxy.php`, and `Proxy/DefaultProxyClassNameResolver.php` with the Rust manager, query context, object proxy and debug implementation. These four manifest rows remain pending; no source-map or test status has been changed.

### EntityManagerInterface.php

- The concrete `EntityManager` exposes most named methods, including connection, metadata, transactions, queries, references, filters and unit of work (`src/entity_manager.rs`). Database-reaching methods are async and some PHP default-argument forms are separate Rust methods. This inventory does not establish equivalence for each method.
- There is no matching general ORM manager interface: `QueryContext` is a narrower query-facing trait and can downcast back to the concrete manager (`src/query/context.rs`). UnitOfWork stores `Weak<EntityManager>` (`src/unit_of_work.rs`), and `Query::new` takes `Arc<EntityManager>` (`src/query/dql_query.rs`); a general manager decorator cannot be substituted throughout those paths.
- Upstream's interface extends persistence `ObjectManager`; ORM/persistence integration and ManagerRegistry compatibility remain to be implemented and tested. The concrete manager returns a cloned event manager from `get_event_manager()` and mutates it via `with_event_manager`, and returns a newly constructed `ProxyFactory` from each `get_proxy_factory()` call. Check upstream shared-instance and mutation/identity behavior before considering the interface complete. Its configuration mutation difference is already recorded above.
- Follow-up: enumerate the inherited ObjectManager API as well as each interface method; design a usable shared manager abstraction without losing async error or object-identity semantics. Test manager substitution through query, unit of work, event listeners and transactions, including repeated accessor identity where observable.

### Decorator/EntityManagerDecorator.php

- Upstream delegates all of its ORM methods to a wrapped `EntityManagerInterface` and inherits the persistence decorator's remaining methods. No equivalent ORM decorator or substitutable full interface is present in the examined Rust paths. The narrow `QueryContext` does not provide this contract.
- `GH7869Test::testDQLDeferredEagerLoad` is pending in the ledger: upstream overrides `getClassMetadata` on a decorator and asserts exactly four calls across entity creation, clear and deferred eager load. Merely adding a wrapper or production counter while the UnitOfWork retains a concrete manager would not exercise that override.
- Upstream paginator tests also construct decorator mocks; audit their Rust counterparts for substitutions separately. Implement and test delegation, return/error propagation, wrapped identity and override dispatch, then port the GH7869 assertion without weakening it.

### Proxy/InternalProxy.php

- Upstream extends persistence `Proxy` with `__setInitialized(bool)`. `EntityObject` recognizes the internal-proxy class marker and implements persistence's `Proxy`, with a distinct initialized flag and counter; its `set_initialized` mutates that state (`src/object.rs`). The Rust `ObjectCastPropertyAccessorTest::testSetGetInternalProxyValue` checks the same value, false flag and two calls as upstream, using proxy state rather than actual fixture properties.
- This is a partial representation, not a general proof of the public interface: `EntityObject::load()` returns `Ok(())`, whereas persistence `Proxy::__load()` promises initialization, and the native lazy-object path is handled separately. Audit actual generated proxies and all callers before mapping the file or claiming the interface complete.

### Proxy/DefaultProxyClassNameResolver.php

- The upstream `resolveClassName` finds the final `\\__CG__\\` marker and returns the suffix or the original string; `getClass` applies it to an object's class. Both trigger the Doctrine deprecation for outside callers on PHP 8.4+, including the referenced message and link.
- `src/tools/debug.rs::get_class` applies the same final-marker string operation privately for debug export. It is not an exposed implementation of either upstream public entry point, and that helper emits no resolver deprecation. `src/cache/persister.rs::class_of` is another related call site requiring comparison.
- Follow-up: port the public resolver and external-call deprecation behavior at the correct boundary; test no marker, multiple markers, object input, leading namespace separators and internal versus external deprecation behavior against the pinned PHP implementation.

## Remaining source-file review

Reviewed the full PHP source of the other 24 files in the 28-file unmapped inventory. The observations below are source comparisons, not a certification of every caller or upstream test. Source-map rows remain pending until each implementation is verified and mapped.

### Events, exceptions, identifiers and argument checks

- `Event/LoadClassMetadataEventArgs.php`: upstream exposes `getEntityManager()` via the persistence base event. The ORM factory exposes metadata hooks rather than dispatching this typed event (`mapping/class_metadata_factory.rs`); port typed arguments, manager identity and dispatch semantics.
- `Exception/ConfigurationException.php`, `ManagerException.php`, `RepositoryException.php`, and `SchemaToolException.php`: these are PHP throwable marker interfaces. Rust reports class metadata and `Thrown`; audit the complete exception inheritance/instance-of registry, not just messages, before claiming coverage.
- `Exception/InvalidHydrationMode.php`: `exception.rs::invalid_hydration_mode` has the same class name and message format; the source class's `LogicException`/`ManagerException` inheritance must also be tested. `abstract_query.rs` registers manager-exception metadata.
- `Persisters/PersisterException.php`: `exception.rs::matching_association_field_requires_object` has the same message and is called by the SQL expression visitor, but inspect the reported exception class and ORMException ancestry against this exact upstream class. Its path differs from the separate `src/Exception/PersisterException.php` already mapped.
- `Tools/Exception/NotSupported.php`: `exception.rs::not_supported` reproduces its fixed message; verify the class's `LogicException` and `SchemaToolException` relationships.
- `PessimisticLockException.php`: no corresponding constructor was found in the reviewed exception module; upstream `lockFailed()` has a fixed message and ORMException ancestry. Verify all lock-failure paths, especially on non-SQLite drivers.
- `Id/AbstractIdGenerator.php`: `IdGenerator` records variants and the post-insert flag, but the Rust representation is not the upstream extensible abstract `generateId` API. Custom generators are registered callbacks; custom post-insert behavior remains documented as unsupported.
- `Id/BigIntegerIdentityGenerator.php`: Rust's `BigIntegerIdentity` variant returns true from `is_post_insert_generator`; inspect the insert path for exact string `lastInsertId` semantics and values outside machine integer range before mapping.
- `Internal/NoUnknownNamedArguments.php`: upstream checks variadic named keys and throws `BadMethodCallException` with class, method and argument names. Rust's typed variadics do not implement the PHP call boundary; the related query-builder ledger row is n/a specifically because Rust lacks named arguments. This is a boundary decision and PHP-invocation compatibility gap, not an upstream skip.

### Mapping, criteria and query

- `Mapping/JoinColumns.php`: deprecated attribute holds a readonly array and upstream explicitly says it has no mapping effect. The driver handles repeated/nested join columns through other representations; check reflection and attribute construction separately, including no-effect behavior.
- `Mapping/LegacyReflectionFields.php`: upstream provides deprecated, cached array access, iteration, readonly/enum/embedded wrappers, original-declaring-class selection and exact unknown-field errors. The crate README says the facade is unported; existing `mapping/reflection_property.rs` helpers do not establish the facade's behavior.
- `Mapping/ReflectionEnumProperty.php`: deprecated wrapper supports null, scalar and array enum conversion and maps invalid values to `MappingException::invalidEnumValue` with previous error. Existing enum property accessors are related but do not expose this class's full reflection contract; compare each branch and exception chain.
- `Persisters/SqlValueVisitorImplementation.php`: upstream's two collections-version traits delegate comparison and composite walking and return null for value walking. Rust `persisters/sql_value_visitor.rs` implements the analogous `ExpressionVisitor` methods with `Result<(), Thrown>`; compare return/error and recursive order for the pinned collections package and whether a public compatibility trait is required.
- `Query/Printer.php`: upstream maintains indentation, silent mode and writes production markers/text to output. No corresponding public printer was identified in the Rust source search; capture exact output, nesting and silent behavior.

### Console and debug

- `Tools/DebugUnitOfWorkListener.php`: upstream dumps identity-map entities, identifiers, object IDs, states and association/collection initialization to a stream on flush. No corresponding ORM module was identified; its output, stream failures and identities need PHP vectors.
- `Tools/Console/ConsoleRunner.php`: upstream creates an application and registers DBAL and ORM commands plus user-supplied commands; DBAL command availability, conditional reserved-words registration, version/catch-exceptions, ordering and run behavior remain to be verified. Both runner tests are pending.
- `Tools/Console/Command/RunDqlCommand.php`: absent from command modules; its three tests remain pending. Besides execution and `Debug::dump`, cover input validation, hydration, depth, limits and SQL-only output.
- `Tools/Console/Command/Debug/AbstractCommand.php`: wraps persistence `ManagerRegistry` and asserts ORM manager type. No equivalent command module was found; depends on manager/registry interoperability.
- `Tools/Console/Command/Debug/DebugEntityListenersDoctrineCommand.php`: absent from command modules; all four tests pending. Includes manager-for-class lookup, interactive empty-entity choice, sorted events, listener order, messages and completion.
- `Tools/Console/Command/Debug/DebugEventManagerDoctrineCommand.php`: absent from command modules; all four tests pending. Includes manager selection, event sorting, `__invoke` versus event method, listener class names and completion.
- `Tools/Console/EntityManagerProvider/ConnectionFromManagerProvider.php`: upstream delegates default/named manager lookup to the provider and returns the same manager's DBAL connection. No corresponding ORM adapter was found; depends on DBAL console provider and error/identity semantics.

## Ledger exclusion and metadata-cache review

All 70 n/a reason strings were enumerated. They include nine upstream Gearman skips, database-specific MySQL/PostgreSQL/SQLite and sequence cases, upstream version/driver skips and incomplete tests. Three explicitly reflect Rust representation choices (`QueryBuilderTest::testWhereWithUnexpectedNamedArguments`, `CursorTest::testCursorIsFinal`, `WindowTest::testWindowIsFinal`), and two ORMSetup cases need an APCu adapter. These five are not evidence of equivalent functionality. The remaining reason strings have not all been independently verified against their upstream conditions or run on the relevant platform; retain them as an audit backlog.

`cache/pool.rs::copy_metadata` clones `ClassMetadataInfo`, which contains `Arc` naming strategies, typed mappers and property accessors as well as PHP values potentially containing shared objects. The existing cache test establishes isolation for a modified association mapping, not all nested state or PHP serialized-copy semantics. The adapter's `save_deferred` immediately calls `save`, `commit` always returns true, and a `None` item cannot be saved; these are observable interface deviations in general, although the current persistence factory's metadata-write path sets a non-null value. Independently test cache error, alias, inheritance, event and mutation behavior before treating the adapter as a full PSR-6 bridge.

## Audit scope still open

The 28 unmapped files have now had their upstream bodies and related Rust source locations reviewed at the level above. Full test-by-test and API equivalence is **not** complete: 3,099 ported test rows have not each had every assertion compared, 70 n/a reasons have not each been independently checked against execution conditions, and the cache concerns have not been experimentally resolved. The source-map and ledger are inventories, not evidence of full parity. Continue these checks before describing the audit as complete; no implementation has been started in this audit.

## Ported-test assertion audit: manager and proxy batch

Reviewed the complete upstream and Rust test bodies for `EntityManagerTest.php`, `ProxyFactoryTest.php`, and `ObjectCastPropertyAccessorTest.php` against the ledger on 2026-12-01. This is a test-comparison batch, not a claim about unreviewed tests or full runtime equivalence. Existing ledger statuses are unchanged pending correction and test repair.

### Findings requiring follow-up

1. **Proxy clone failure is not exercised.** `ProxyFactoryTest::testFailedProxyCloningDoesNotMarkTheProxyAsInitialized` calls `initialize_object(&proxy)` directly in `tests/proxy_factory_test.rs`; it never clones the proxy or invokes a clone's load. Upstream `ProxyFactoryTest.php` clones, attempts to load, expects `EntityNotFoundException`, and verifies the original remains uninitialized. The Rust test duplicates the failed-loading path and cannot establish clone behavior. Restore an actual clone/initialization path and the original-state assertion; retain the async/property-access distinction in the report.
2. **Abstract proxy-generation fixture is weaker.** `testSkipAbstractClassesOnGeneration` constructs metadata for an unregistered class and never initializes reflection or asserts that it exists, whereas upstream initializes reflection on an actual abstract class, asserts a non-null reflection class, then checks zero generated proxies. Because the Rust native proxy factory returns zero without generating classes, this test does not establish the abstract-class classification path. Register an abstract class, initialize reflection, assert it, and exercise the intended behavior (while accounting for native lazy-object mode).
3. **Transparent proxy access is substituted.** In `testReferenceProxyDelegatesLoadingToThePersister` and `testFailedProxyLoadingDoesNotMarkTheProxyAsInitialized`, upstream property/method access initiates loading and the persister mock checks calls; Rust explicitly awaits `initialize_object()`, using a real SQLite persister and SQL log or a missing row. The test retains useful evidence of the manual initializer, identifier and failure state, but does not prove automatic access triggers loading. This is the known async/lazy-object contract gap, not a direct same-operation port.
4. **Proxy unavailable constructor path differs.** `testProxyFactoryThrowsIfLazyGhostsAreUnavailable` upstream changes an existing manager configuration and constructs a proxy factory; Rust disables native lazy objects while constructing a new entity manager, whose factory creation fails. Class and exact error text are checked, but the configuration-mutation and standalone constructor path are not. Revisit after manager configuration semantics are fixed.
5. **Rollback message equality is weaker.** `EntityManagerTest::testItPreservesTheOriginalExceptionOnRollbackFailure` upstream asserts the rollback error's message is exactly `Rollback exception` and the previous error's message is exactly `Original exception`. Rust checks the first with `contains` and the second with equality. Preserve or justify the outer error conversion and add an exact assertion for the upstream-observable message.
6. **Private-property fixture operation differs.** `ObjectCastPropertyAccessorTest::testSetGetPrivatePropertyValue` upstream calls the fixture's `getProperty2()`; Rust reads the entity slot directly. Both assert the stored and accessor values, but method dispatch and PHP visibility are not exercised. Audit whether this operation is separately covered by reflection/method tests.

### Other reviewed assertions

- The manager's open/closed behavior, type getter checks, native query SQL, builder clone/DQL values, optional/default DQL representation, closed-method provider, transaction-return provider, exception class and closed manager checks are present. Rust replaces runtime `instanceof` with compile-time type checks and uses a SQLite test manager; these do not independently test manager-interface substitution or returned-object identity.
- The transaction no-active-rollback test substitutes a DBAL driver stub for an upstream connection subclass; it checks the resulting commit error contains the upstream expected text. Verify the stub's rollback failure would surface if rollback were attempted before treating it as equivalent instrumentation.
- Proxy mapped-superclass/embeddable generation tests assert zero, null proxy-argument test checks lazy state, and unavailable-lazy-ghost test checks class and message. The native-only implementation means zero generated proxies alone does not demonstrate legacy generation filtering.
- The public and internal-proxy object-cast tests retain their expected values, uninitialized state and two initialization-flag calls; the latter substitutes `EntityObject` proxy state for fixture fields.

Next batch: compare `ReferenceProxyTest`, paginator decorator mocks, and manager configuration/cache tests, recording source and Rust assertion-level evidence before altering ledger classifications.

## Ported-test audit: reference proxies and paginators

Reviewed `ReferenceProxyTest.php` and its Rust counterpart (12 ported ledger rows), `PaginatorTest.php` and `OffsetPaginatorTest.php` (three ported rows each), and `CursorPaginatorTest.php` (25 ported rows). No ledger classifications were changed.

### Reference-proxy findings

- `testLazyLoadsFieldValuesFromDatabase`, `testReferenceFind`, `testInitializeChangeAndFlushProxy`, `testWakeupOnProxy`, and `testInitializeProxyOnGettingSomethingOtherThanTheIdentifier` explicitly call `initialize_object` through a helper or directly where upstream invokes entity methods that must initialize transparently. Their value and identity assertions remain useful for explicit initialization, but they do not test automatic property/method-triggered initialization.
- `testCloneProxy` and `testCloneProxyWithResetId` use a test-local `clone_entity` helper that first initializes, creates a fresh object, copies properties and manually implements the two models' clone bodies. This tests the helper's reproduction of the expected results, not the production runtime's `clone` or model-method dispatch. Upstream asserts detached clone identity, inherited state, clone hook effects and reset-id behavior after a real `clone`. Repair these tests when production clone semantics exist.
- `testInitializeProxy` explicitly initializes via UnitOfWork in both implementations; the before/after lazy-state assertions match in intent. The three identifier-access tests check that the ghost remains uninitialized, including strict identifier value/type for shipping; the Rust tests use raw object access in place of PHP getter execution, so getter dispatch remains outside their coverage. `testAccessMetatadaForProxy` checks metadata class name, and the native-lazy-object configuration has no generated proxy class to resolve.

### Paginator findings

- `PaginatorTest` and `OffsetPaginatorTest` use a recording DBAL connection and real hydrators rather than an entity-manager decorator with mocked hydrators. Their selected tests assert the number and sequence of calls, empty-parameter cases, exception class/message, and the ordered flattened values after DBAL array-parameter expansion. Upstream observes the unexpanded returned-ID array; the substitution tests a different boundary and cannot establish the decorator/newHydrator dispatch or the original pre-expansion parameter shape. Preserve both boundaries in future tests rather than dropping the useful DBAL integration checks.
- In `CursorPaginatorTest::testPaginatorAcceptsQueryBuilder`, upstream asserts that the page contains the exact object supplied by the stubbed hydrator. Rust checks only its identifier on an entity created by the real hydrator. `testGetItemsReturnsRawEntities` likewise checks identifier values where upstream checks object identity against the hydrator's objects. These are weaker identity assertions. A separate Rust `testGetItemsWithCursorsReturnsCursorItems` checks identity between the page's items and its cursor wrappers, but does not establish identity against the hydrator's original returned objects.
- `testDefaultQueryProducesDuplicatesIsTrue` passes `true` explicitly to the Rust constructor, while upstream omits the argument and checks its default. It therefore does not test a default argument; audit the Rust public constructor's intended default representation.
- The cursor tests construct real hydrated entities using queued DBAL rows in place of the upstream decorator/mock hydrator. Query-builder acceptance, ordered IDs, page flags, cursor encodings, error class, count caching and association identifier behavior exercise useful outcomes, but do not verify manager decorator overrides or supplied-object identity. The remaining cursor cases retain their explicit result assertions under this fixture substitution; they do not establish the missing decorator behavior.

## Ported-test audit: ConfigurationTest

Compared all 20 ported `ConfigurationTest.php` rows with `tests/configuration_test.rs`. Default values, custom-function lookups, hydration-mode replacement, filter names, metadata-factory name, and cache/driver/strategy/mapper identity assertions are represented. Rust substitutes real interface implementations for PHP mocks and uses static typing for some `instanceof` checks; these checks do not prove behavior through an already-created manager or arbitrary PHP subclasses.

The test file's introduction says `enableNativeLazyObjects(false)` is refused, but `configuration.rs::enable_native_lazy_objects` triggers the deprecation, stores `false`, and returns `Ok(())`; rejection occurs when a proxy factory checks the setting. The upstream deprecation test checks the deprecation only, and the Rust test likewise counts it, so this is a stale explanation rather than a missing assertion in that test. Check behavior through existing managers as a separate contract item.

The upstream method `setDefaultRepositoryClassName` does not have a `test` prefix and has no ledger row; it nevertheless contains default/custom repository and invalid-class assertions. Check PHPUnit discovery and whether equivalent cases are covered elsewhere before treating it as an omitted executed test.

`parity/ported-test-audit.tsv` tracks every ported ledger row: `reviewed_with_findings` identifies a compared batch with documented substitutions, not a guarantee of exact equivalence; `unreviewed` means no assertion-level audit has yet been recorded. At this checkpoint, 91 rows have been reviewed and 3,008 remain unreviewed.

## Ported-test audit: AbstractQueryTest and CacheConfigTest

Compared all three AbstractQueryTest and four CacheConfigTest ledger rows against their upstream test bodies. Cache/profile identity, default region lifetime, logger/factory identity and default/custom validator assertions are represented. AbstractQuery tests use QueryState directly over a real manager in place of an AbstractQuery subclass and manager stub, so they do not establish subclass dispatch; CacheConfig uses Rust interface stubs and Arc identity. The tracker now records 98 reviewed and 3,001 unreviewed rows.

## Ported-test audit: cache keys and logger chain

Compared all eight CacheKeyTest and four CacheLoggerChainTest rows with upstream. Cache-key hash collision, identifier order/type and constructor checks retain the upstream operands and outcomes; the abstract CacheKey subclass is represented by an other-class variant. The logger mock verifies one call per event and the correct region and hash, but upstream compares the complete key object with equalTo. Matching only the hash does not establish that all key fields and type reached the listener unchanged. Record and compare complete keys in future parity tests. The tracker now records 110 reviewed and 2,989 unreviewed rows.

## Ported-test audit: collection and entity cache hydrators

Compared both DefaultCollectionHydratorTest and all seven DefaultEntityHydratorTest cases to their upstream counterparts. The Rust tests retain collection/list object identity, element classes and IDs, managed state, proxy identity, cache-entry field values and association class/identifier checks. Entity getter calls are represented by recorded object-property access; typed Rust return values and trait checks stand in for PHP CacheEntry and EntityCacheEntry instance assertions. The wrong-identifier-type case compares typed Value integers, but does not independently test PHP getter dispatch. No assertion was removed solely because of these substitutions. The tracker records 119 reviewed and 2,980 unreviewed rows.

## Ported-test audit: default cache region

Compared all eight DefaultRegionTest rows, including the two inherited RegionTestCase tests and provider rows, with the Rust tests and common/cache.rs helpers. Put/get/evict, region isolation, multi-get ordering and keys, and corrupt-entry outcomes retain their explicit assertions; the shared helper reproduces both provider values. Rust uses its in-memory cache implementation and typed entries in place of PHP ArrayAdapter/iterator objects, so this does not verify PHP serialization or third-party pool interoperability. The tracker records 127 reviewed and 2,972 unreviewed rows.

## Ported-test audit: statistics, missing entity and metadata event

Compared all four StatisticsCacheLoggerTest, two EntityNotFoundExceptionTest and one OnClassMetadataNotFoundEventArgsTest ledger rows. Statistics totals, per-region counts and map membership are retained; exception tests check the exact class names and messages for populated and empty identifiers. The metadata-not-found event test retains manager and metadata identity, null defaults and reset checks, using real Rust entities and metadata in place of PHP interface stubs. It does not establish that the factory dispatches the actual PHP event: the factory currently uses hooks, as documented separately. The tracker records 134 reviewed and 2,965 unreviewed rows.

## Ported-test audit: file-lock region

Compared all ten FileLockRegionTest rows including inherited RegionTestCase provider cases. Lock content and file existence, existing/changed lock handling, locked put/eviction, expiry, and both provider values retain the upstream checks. The tests use a fresh directory beneath the process temp directory; the user's checkout-local artifact preference requires setting TEMP and TMP beneath the base checkout's target when running them. The file lifetime test uses an already-expired negative lifetime; it does not independently verify PHP and Rust timestamp behavior for ordinary positive expiry. The tracker records 144 reviewed and 2,955 unreviewed rows.

## Ported-test audit: entity constructor and repository expression

Compared ConstructorTest::testFieldInitializationInConstructor and ORM EntityRepositoryTest::testExpr. The constructor test implements the PHP constructor body in a test helper which sets the property itself, then checks that value; it does not establish production constructor invocation. The repository expression test compares Debug strings of two expression builders where upstream asserts the same builder object returned by a mocked manager; it does not establish object identity or manager override dispatch. The tracker records 146 reviewed and 2,953 unreviewed rows.

## Ported-test audit: DefaultCacheTest

Compared all 13 DefaultCacheTest rows with the Rust test bodies. Entity and collection contains/eviction, uncached-class behavior, named/default query cache identity and identifier normalization retain their explicit checks. The Rust collection fixture stores typed entity-cache keys where upstream stores identifier arrays; the test exercises cache membership and eviction, not compatibility with the upstream fixture's stored representation. PHP interface assertions use Rust trait typing. The tracker records 159 reviewed and 2,940 unreviewed rows.

## Ported-test audit: DefaultCacheFactoryTest

Compared all fourteen upstream factory cases with the Rust tests and their shared builders and mock. Region calls are recorded with count and full cache options; inherited and distinct region identities, invalid strategy errors and file-lock-directory messages are checked. PHP runtime instance checks for cached persister subclasses are replaced by get_class_name string checks on Rust trait objects; that does not independently verify downcasting or actual implementation type. The mocked factory delegates to free build helpers rather than an overridden PHP factory subclass, so dynamic subclass dispatch is a separate interface gap. The tracker records 173 reviewed and 2,926 unreviewed rows.

## Ported-test audit: DefaultQueryCacheTest

Compared 24 ported test methods, their upstream assertions and the Rust fixture helpers. Put call counts and entry/key variants, cache modes, misses, result values, region identity, association collection sizes and exception classes/messages are represented. The Rust region mock represents upstream false/null items in getMultiple results by an absent entry or empty vector; the tests check the resulting miss but do not exercise PHP's exact returned container values. Class/collection assertions use Rust variants, downcasts and class strings, while PHP getters are represented by property access. The Rust cache exception helper accepts three explicit classes rather than testing the general PHP CacheException subtype relation. Tracker: 197 reviewed, 2,902 unreviewed.

## Ported-test audit: shared collection-persister cases

Compared the eight inherited CollectionPersisterTestCase methods for the non-strict, read-only and read-write cached collection persisters (24 ledger rows) with common/collection_persister_test_case.rs and the per-strategy wrappers. Call counts and collection pointer identity, object identity, offsets, return values and the three interface checks are represented. PHP mock interface checks become Rust trait bounds; the manager is a real SQLite-backed instance instead of EntityManagerMock. The read-write-specific lock and transaction cases are not included in this batch and remain unreviewed. Tracker: 221 reviewed, 2,878 unreviewed.

## Ported-test audit: read-write collection locks

Compared the ten read-write-specific collection persister cases to upstream. Lock and evict calls, transaction completion/rollback queue lengths, and failed-lock delegation are represented. The shared Rust RegionMock serializes keys with Debug formatting before comparison, while PHPUnit compares the complete key object with equalTo. This is not independently proven equivalent for all key fields; record typed keys and compare semantics directly. The remaining eight inherited cases were reviewed in the preceding batch. Tracker: 231 reviewed, 2,868 unreviewed.

## Ported-test audit: shared entity-persister cases

Compared EntityPersisterTestCase.php with common/entity_persister_test_case.rs and identified 71 ledger rows across the three cache strategies whose Rust wrapper delegates to the corresponding reviewed helper. Method call counts, primitive arguments, returned entity identity and SQL strings are checked. Material substitutions: upstream identicalTo on association mappings is reduced to source/field/target text; criteria identity is reduced to Debug text; hints are a typed structure rather than the original PHP array. The expand-parameter tests check a values vector and discard the second result component, while upstream asserts the entire returned array. These cases do not prove full argument identity or return-shape fidelity. Strategy-specific tests and any wrapper not delegating to the shared helper remain unreviewed. Tracker: 302 reviewed, 2,797 unreviewed.

## Ported-test audit: entity cache strategy cases

Compared the 13 remaining non-strict, read-only and read-write cached entity-persister strategy cases with upstream, including queue transitions, lock/evict counts and keys, insert/update/delete delegation and read-only update error. The Rust RegionMock records keys and entries using Debug text where upstream compares objects; entity mock arguments use identity rather than upstream's value equality in these particular cases, a stricter but different predicate. The PHP base CacheException check is represented as a specific error class. Tracker: 315 reviewed, 2,784 unreviewed.

## Ported-test audit: AdvancedDqlQueryTest

Compared all 12 upstream methods, fixture setup, Rust test bodies and the iterable comparison helper. Aggregation, comments, scalar keys, order, associations, subselects, group-by, deletion and iterable comparisons retain the asserted values; iterable results are compared by PHP Value identity in object and array modes. Rust fixture helper functions replace PHP constructors and model methods. In testUpdateAs upstream compares an array result to zero; the Rust test checks it is an array to reproduce PHP's comparison rather than verifying the update count. Thus neither assertion establishes the number of updated rows; add a separate substantive persistence check. Tracker: 327 reviewed, 2,772 unreviewed.

## Ported-test audit: eager association and cascade order

Compared AbstractFetchEagerTest and both CascadeRemoveOrderTest cases. Expected eagerly associated name, reverse collection membership and removal of all child entities are asserted. The eager test explicitly initializes the related object before reading the name, so it does not independently prove the association was eager; upstream reads it directly. Both files reproduce model constructors as test helpers, so they do not test production constructor dispatch. Tracker: 330 reviewed, 2,769 unreviewed.

## Ported-test audit: event, defaults and mapping cases

Compared the sole ported methods in ClearEventTest, DefaultValuesTest, InvalidMappingDefinitionTest, MappedSuperclassTest and PrePersistEventTest. Event notification and insert-scheduling assertions are represented, with the manager/listener constructed before the operation. DefaultValuesTest and MappedSuperclassTest explicitly initialize references before reading non-identifier fields where upstream relies on transparent loading. The invalid-mapping test asks the metadata factory directly rather than invoking schema creation; it checks the same error class relationship and exact message but not the schema entry point. Tracker: 335 reviewed, 2,764 unreviewed.

## Ported-test audit: inheritance and composite relations

Compared both ClassTableInheritanceSecondTest and both CompositeKeyRelationsTest methods. They retain relationship class, value, reverse identity, collection initialization and composite-key/null assertions. Collection counting and access are awaited Rust calls; the composite customer is explicitly initialized before reading its name rather than loading on PHP property access. Test-local model constructors and setters replace PHP method execution. Tracker: 339 reviewed, 2,760 unreviewed.

## Ported-test audit: DDC1041, DDC1043, DDC1080, DDC1113, DDC1129

Compared these five ticket test methods. Wrong-subtype find/reference nulls, exact status string, three related records, deletion of all three entity classes, and version/change-set checks are present. Rust uses registered models and test helpers for PHP constructors/setters; DDC1080 collection count is async rather than PHP's synchronous count. These tests do not by themselves establish production PHP constructor dispatch or transparent collection loading. Tracker: 344 reviewed, 2,755 unreviewed.

## Ported-test audit: ten DDC regressions

Compared the sole ported cases for DDC1163, DDC1181, DDC1193, DDC1225, DDC1250, DDC1300, DDC1306, DDC1400, DDC142 and DDC1436. Class, identity-map, collection/deletion, generated SQL, entity values and no-query assertions are represented. DDC1163 explicitly initializes the lazy product before a property write, while upstream relies on the write to do so; constructors and setters in these fixtures are Rust test helpers or raw property writes. DDC1400 checks a recording query log and asserts zero operations after reset. Tracker: 354 reviewed, 2,745 unreviewed.

## Ported-test audit: DDC144 through DDC163

Compared the sole ported cases for DDC144, DDC1454, DDC1458, DDC1461, DDC1514, DDC1515, DDC1526, DDC1548, DDC1595 and DDC163. The explicit identity-map, managed-state, joined-result, collection initialization, null association, SQL and scalar-result assertions are present. DDC1458 manually initializes the related proxy before checking the original entity's changed value, while upstream triggers it through getBool. DDC1454 supplies a fixed file identifier in the fixture; several others use test-local constructor/property helpers. DDC1595 awaits collection access and compares the same SQL strings using the same case handling as upstream. Tracker: 364 reviewed, 2,735 unreviewed.

## Ported-test audit: DDC1666 through DDC1925

Compared the sole ported cases for DDC1666, DDC168, DDC1695, DDC1707, DDC1719, DDC1757, DDC1787, DDC1843, DDC1918 and DDC1925. Explicit orphan-removal, inherited fields, SQLite SQL, lifecycle flag, CRUD, DQL, version, pagination and collection-value assertions are represented. DDC1707 registers the lifecycle callback body in the test, so it does not prove automatic execution of the original PHP method; other cases similarly use recorded classes and Rust fixture constructors/setters. DDC1925 awaits collection access. Tracker: 374 reviewed, 2,725 unreviewed.

## Ported-test audit: DDC192 through DDC2214

Compared the sole ported cases for DDC192, DDC1998, DDC199, DDC2012, DDC2090, DDC2106, DDC211, DDC2138, DDC2175 and DDC2214, including DDC2090's update and assertion helpers. Schema, identifier conversion, polymorphic collection, custom type call counts, cached parameter updates, criteria, association counts, foreign keys, versions and logged parameter types have corresponding assertions. The Rust cases use recorded classes and fixture property helpers; DDC211 explicitly constructs collections and DDC199 awaits collection operations. Tracker: 384 reviewed, 2,715 unreviewed.

## Ported-test audit: DDC2252 through DDC2519

Compared the sole ported cases for DDC2252, DDC2306, DDC2346, DDC2350, DDC2359, DDC237, DDC2387, DDC2415, DDC2494 and DDC2519. The listed assertions for collection mutation, proxy state and identity, query counts, metadata, identifier generation, conversion counts and partial associations are represented. DDC2359 inserts metadata directly into the Rust factory instead of stubbing new metadata creation, so it exercises a different setup path. DDC2494 explicitly initializes the proxy before reading its non-identifier property, bypassing the automatic property access trigger. DDC2415 compares fixed hashes and registers its generator in the test; other cases construct model fields and collections with fixture helpers. Tracker: 394 reviewed, 2,705 unreviewed.

## Ported-test audit: DDC2575 through DDC279

Compared the sole ported cases for DDC2575, DDC2579, DDC258, DDC2655, DDC2692, DDC2759, DDC2775, DDC2780, DDC2790 and DDC279. Hydration and identity, composite identifier repository operations, inheritance, scalar-null, subscriber count, nested associations, cascade removal, join selection and flush count assertions have Rust counterparts. Fixtures use recorded model fields and test-local helpers, including direct association construction in DDC2775; model methods themselves are not exercised there. DDC258 retains the upstream loop without independently requiring any particular number of results. Tracker: 404 reviewed, 2,695 unreviewed.

## Ported-test audit: DDC2895 through DDC3123

Compared the sole ported cases for DDC2895, DDC2984, DDC2996, DDC3033, DDC3042, DDC3068, DDC309 and DDC3123, including their assertion and event helpers. Callback metadata, identity, change-set, SQL alias, composite lookup, interleaved iteration and post-flush extra-update assertions are represented. DDC2895, DDC2996 and DDC3033 register callback bodies in the test; DDC2996 also explicitly initializes the related object before checking its counter. DDC3123 checks the extra-update collection through a public accessor and additionally requires the listener to run exactly once. Tracker: 412 reviewed, 2,687 unreviewed.

## Ported-test audit: DDC3160 through DDC3330

Compared the sole ported cases for DDC3160, DDC3170, DDC3192, DDC3223, DDC3300, DDC3303, DDC331 and DDC3330, including the object comparison and pagination fixture helpers. DDC3223 explicitly initializes the proxy and constructs a new object containing its identifier instead of cloning the uninitialized proxy, so it does not cover the original clone behavior. DDC3300 compares class and selected id and column properties rather than PHP whole-object equality. DDC3170 uses exact class equality where PHPUnit checks instance compatibility. Remaining explicit refresh, hydration, conversion, embedded object, SQL and page count assertions are represented; model methods are emulated through test fixture helpers. Tracker: 420 reviewed, 2,679 unreviewed.

## Ported-test audit: DDC345 through DDC4003

Compared the sole ported cases for DDC345, DDC3582, DDC3597, DDC3719, DDC371, DDC3785, DDC3967 and DDC4003. Lifecycle counts and timestamp type, nested embeddable types, deletion, criteria, initialization state, orphan removal and cached identifiers and values have corresponding assertions. DDC345 and DDC3597 register callback implementations in the Rust test. DDC4003 substitutes a fixed new name for uniqid, and the fixtures use explicit property and collection setup in place of original constructors and methods. Tracker: 428 reviewed, 2,671 unreviewed.

## Ported-test audit: DDC422 through DDC513

Compared the sole ported cases for DDC422, DDC425, DDC440, DDC444, DDC448, DDC493, DDC512 and DDC513. Persistent collection state and SQL count, datetime delete result, original entity data, explicit change policy, generated SQL, and left-join result assertions are represented. DDC512 preserves the upstream conditional in which one result ordering does not check the item's identifier. The Rust fixtures use field and collection helpers and await collection access. Tracker: 436 reviewed, 2,663 unreviewed.

## Ported-test audit: DDC531 through DDC735

Compared the sole ported cases for DDC531, DDC588, DDC6558, DDC656, DDC698, DDC69, DDC719 and DDC735. Parent and collection state, refresh, inherited field presence, ordered change-set keys, SQL, relation values and orphan removal have corresponding assertions. DDC69 explicitly initializes each related type before reading its field, rather than testing PHP property-triggered proxy initialization; it preserves the upstream loop without asserting a relation count. Fixtures use field and association helpers. Tracker: 444 reviewed, 2,655 unreviewed.

## Ported-test audit: DDC767 through DDC960

Compared the sole ported cases for DDC767, DDC7969, DDC809, DDC812, DDC837, DDC881, DDC949 and DDC960. Cache hits, hydrated collection sizes and state, inheritance, boolean values and version assertions are represented. DDC837 explicitly initializes related aggregate proxies before reading them, bypassing PHP getter-triggered initialization. DDC767 inherits the upstream test's weak transaction check: errors are rolled back without asserting successful completion. DDC949 uses exact class equality where upstream accepts subclasses. Tracker: 452 reviewed, 2,647 unreviewed.

## Ported-test audit: eager second-level cache and GH10049 through GH10454

Compared EagerSecondLevelCacheCollection and the sole cases GH10049, GH10132, GH10336, GH10348, GH10387, GH10450 and GH10454, including all listed data-provider inputs. Cache collection counts, enum query, removal, schema columns and mapping exceptions are represented. GH10336 explicitly initializes the detached relation after clearing the manager, so it does not test PHP's automatic property-triggered initialization. GH10049 uses a generic property write in the fixture, which does not independently establish PHP readonly-property enforcement. GH10454 checks a prefix and substring instead of the precise upstream regular-expression match. Tracker: 460 reviewed, 2,639 unreviewed.

## Ported-test audit: GH10473 through GH11017

Compared the sole cases GH10473, GH10625, GH10747, GH10808, GH10880, GH10889, GH10912 and GH11017, including GH10625's three provider cases. Mapping metadata, inherited query results, orphan collection count, SQL update and delete order, identity-map cleanup and enum hydration assertions are represented. GH10808 repeats the upstream error of checking the deferred-load result twice, leaving the eager-load result unchecked. GH10912 permits absent identity-map buckets where upstream indexes and tests the buckets. Fixture constructors and methods are represented through Rust helpers. Tracker: 468 reviewed, 2,631 unreviewed.

## Ported-test audit: GH11135 through GH11501

Compared GH11135, GH11149, GH11163, GH11199, GH11386, GH11487, GH11500 and GH11501, including all five GH11199 discriminator examples. GH11386 initializes a proxy and manually copies its properties instead of cloning an uninitialized proxy, so original clone-triggered initialization is untested. GH11149 checks that a translation is initialized, whereas upstream requires it not to implement Proxy, a stronger type distinction. Remaining explicit metadata, eager-order, SQL, error and collection assertions are represented. Tracker: 476 reviewed, 2,623 unreviewed.

## Ported-test audit: GH11524 through GH2947

Compared GH11524, GH11982, GH12166, GH12174, GH12183, GH12225, GH12505 and GH2947, including relevant helper bodies. GH11524's test-local translation helper explicitly initializes the proxy before checking the listener-populated locale, so it does not exercise PHP getter-triggered initialization. GH12166 reads the identifier directly and cannot establish readonly getter semantics. GH2947 reads the brand field instead of invoking PHP string conversion. Schema, metadata, paginator, filtered collection and cache-result assertions otherwise have corresponding Rust checks. Tracker: 484 reviewed, 2,615 unreviewed.

## Ported-test audit: GH5562 through GH6217

Compared GH5562, GH5762, GH5804, GH5887, GH5988, GH5998, GH6141 and GH6217, including GH5998's shared class-tests body. Cache, joined collection values, version, custom identifiers, transaction/update/delete, discriminator hydration and query-count assertions have corresponding checks. GH5562 explicitly initializes the manager proxy before both writing and reading its username and uses a fixed integer instead of a random value. GH5804 registers a generator in the test and adds an identifier assertion. Fixture constructors and association methods are emulated by helpers. Tracker: 492 reviewed, 2,607 unreviewed.

## Ported-test audit: GH6362 through GH7012

Compared GH6362, GH6394, GH6464, the two GH6499 relationship cases, GH6682, GH7006 and GH7012. Result-set mapping, version increments, join SQL and empty result, foreign-key relationships, sequence normalization, generated identifier types and association update checks are represented. GH6464 replaces the upstream regular expression with a hand-written SQL-word matcher; the tests use recorded classes and test-local constructor and association setup. Tracker: 500 reviewed, 2,599 unreviewed.

## Ported-test audit: GH7062 through GH7661

Compared GH7062, GH7067, GH7068, GH7366, GH7496WithToIterable, GH7505, GH7512 and GH7661, including GH7062's three helper bodies. Association updates, cached versions, lock behavior, iterated hydration, default array values and indexed keys have corresponding checks. GH7062 preserves upstream's loops without asserting that any ranking positions exist. Rust constructs fixture entities with recorded fields and helper functions rather than invoking PHP constructors and getters. Tracker: 508 reviewed, 2,591 unreviewed.

## Ported-test audit: GH7684 through GH8127

Compared GH7684, GH7717, GH7735, GH7737, GH7864, GH8055, GH8061 and GH8127, including both GH8127 provider inputs. Schema association, null matching, cached association values, criteria, removal, inheritance and field hydration checks are represented. GH7735 explicitly initializes its engine proxy before reading a field instead of relying on the PHP getter. GH8061 replaces its SQL regex with a hand-written ASCII-word matcher. Fixture model methods are emulated by helpers. Tracker: 516 reviewed, 2,583 unreviewed.

## Ported-test audit: GH8217 through GH9192

Compared GH8217, GH8415, GH8415ToManyAssociation, GH8663, GH8914, GH9027, GH9109 and GH9192. Query count, inherited association fields, optimistic-lock null, UnitOfWork relation, quoted and unquoted criteria and removal operations are represented. The no-assertion metadata and deletion tests preserve upstream's no-error scope. Rust fixtures use direct field and association helpers in place of model constructors and methods. Tracker: 524 reviewed, 2,575 unreviewed.

## Ported-test audit: GH9230 through LazyEagerCollection

Compared GH9230, GH9335, GH9516, GH9538, GH9579, GH9807, Issue5989 and LazyEagerCollection, including all 25 GH9230 provider values. Hydration, association metadata, deletion, collection count, array values and refresh assertions are represented. GH9230 also preserves upstream's json=null provider entry targeting the enabled field. GH9335 compares the exact recorded class instead of accepting subclasses; GH9538 preserves the upstream no-error-only check and does not independently establish PHP readonly semantics. Tracker: 532 reviewed, 2,567 unreviewed.

## Ported-test audit: filter contexts and Ticket4646

Compared SwitchContextWithFilter/SwitchContext, SwitchContextWithFilterAndIndexedRelation/ChangeFilters, Ticket2481 and five Ticket4646 instance-of cases. Context-specific counts and names, filter-altered category values, generated identifier and inheritance query counts and types have corresponding assertions. SwitchContext's Rust helper filters recorded insurance objects by class directly rather than invoking the PHP model's primary and secondary getter methods. Tracker: 540 reviewed, 2,559 unreviewed.

## Ported-test audit: DDC1040, DDC1228, DDC1238 and DDC1452

Compared both ported tests in each file. Named and positional parameter reuse, original entity data, proxy identifiers, refresh and fetch-join state and identity assertions have corresponding checks. DDC1228 explicitly initializes the profile before the field write and later read, so it cannot verify the original proxy getter/setter initialization trigger. DDC1238 reads identifiers through the fixture field helper instead of invoking the model getter. Tracker: 548 reviewed, 2,551 unreviewed.

## Ported-test audit: DDC1655, DDC1995, DDC2074 and DDC2084

Compared both ported tests in each file, including Rust callback and cloning helpers. DDC1655 registers callback bodies in test setup and its collection loop, like upstream, does not require a nonempty collection. DDC2074 manually copies product properties and explicitly clones its persistent collection rather than invoking the original product clone hook; the second case calls the collection clone operation directly. DDC2084 explicitly initializes the association before reading its value. Callback, metadata, cached query, collection and exception assertions have corresponding checks. Tracker: 556 reviewed, 2,543 unreviewed.

## Ported-test audit: DDC2224, DDC2660, DDC2862 and DDC2931

Compared both ported tests in each file and the shared query, native hydration and ranking helpers. SQL conversion cache, result count and type, second-level cache and query counts, refresh and rank assertions are represented. DDC2862 explicitly initializes the profile before reading its name. DDC2931 replaces the model's rank method with a test helper that explicitly initializes each parent, leaving automatic method-triggered proxy initialization untested. Tracker: 564 reviewed, 2,535 unreviewed.

## Ported-test audit: DDC2943, DDC353, DDC3644 and DDC4024

Compared both ported tests in each file, including DDC2943's cache hit and put assertion helpers. Paginator totals, page sizes and region statistics, managed proxy state, collection replacement counts and exception messages are represented. DDC353 uses integer-only positive-id checks where upstream uses a loose greater-than assertion; DDC3644 substitutes test-local collection-setting helpers for PHP model methods. Tracker: 572 reviewed, 2,527 unreviewed.

## Ported-test audit: DDC522, DDC5684, DDC599 and DDC6303

Compared both ported tests in each file and the object-id and hydration assertion helpers. DDC522's null-association test compares only id, cartId and cart rather than upstream whole-object equality after removing the dynamic name field. DDC5684 requires an exact class where upstream accepts subclasses. DDC599 preserves an upstream weak check that repeats assertions on the first removed item and child after removing the second pair. Remaining association, identifier and inherited-hydration assertions are represented. Tracker: 580 reviewed, 2,519 unreviewed.

## Ported-test audit: DDC633, DDC6460, DDC6573 and DDC736

Compared both ported tests in each file, including both hydration modes and DDC6573's object comparison helpers. DDC6460 explicitly initializes the proxy before reading the embeddable, bypassing the property-read trigger under test. DDC6573 compares selected amount and currency-code fields rather than complete object equality and registers test-local constructors. DDC633 preserves upstream's eager-load loop without requiring a nonempty result. DDC736 uses exact class checks where upstream accepts subclasses. Tracker: 588 reviewed, 2,511 unreviewed.

## Ported-test audit: DDC748, DDC992, GH10288 and GH10334

Compared both ported tests in each file and GH10288's shared discriminator helper. Refresh identity and collection type, self-referential associations, enum discriminators and enum-id collection results are represented. DDC748 preserves the upstream weak comparison of an article to the entire articles collection; it does not prove the article remains in that collection. Rust fixtures emulate constructor and association methods. Tracker: 596 reviewed, 2,503 unreviewed.

## Ported-test audit: GH10531, GH10532, GH10566 and GH10752

Compared both ported tests in each file and GH10566's three starting-entity cases. Insert-order identifiers, cyclic removal database results and foreign-key exception checks are represented. The GH10531 and GH10532 delete cases preserve upstream's no-error-only assertion scope. Rust builds fixture relationships through field helpers. Tracker: 604 reviewed, 2,495 unreviewed.

## Ported-test audit: GH11037, GH11072, GH11112 and GH11341

Compared both ported tests in each file and all GH11341 provider inputs. Validator diagnostics, SQL pagination and query-cache count, discriminator values and instance-of result assertions are represented. GH11341 replaces the upstream regular expressions with a purpose-built SQL suffix matcher; GH11112 invokes the Rust query clone method instead of PHP clone syntax. The validator operates on recorded Rust type metadata. Tracker: 612 reviewed, 2,487 unreviewed.

## Ported-test audit: GH12254, GH12403, GH5742 and GH6029

Compared both ported tests in each file. Empty-criteria results, lazy-object state and database change, collection replacement and association error assertions are represented. GH12403 exercises the no-second-level-cache branch and toggles the Rust lazy flag directly instead of PHP reflection's markLazyObjectAsInitialized; it does not exercise the upstream conditional cache-enabled branch. GH5742 and GH6029 construct associations and collections through test helpers. Tracker: 620 reviewed, 2,479 unreviewed.

## Ported-test audit: GH6123, GH6499, GH6699 and GH7079

Compared both ported tests in each file and the parameter assertion helper. Removed and managed entity identity and state, generated identifier types, mixed parameter values and schema-qualified table names have corresponding checks. Model fixtures use Rust field helpers and recorded metadata. Tracker: 628 reviewed, 2,471 unreviewed.

## Ported-test audit: GH7180, GH7259, GH7286 and GH7629

Compared both ported tests in each file. Cyclic insertion identifiers, ordering-dependent persistence, aggregate query values and dirty-check scheduling assertions are represented. GH7286 registers its custom function before Rust EntityManager construction rather than adding it afterward; model association construction uses Rust field helpers. Tracker: 636 reviewed, 2,463 unreviewed.

## Ported-test audit: GH7761, GH7767, GH7829 and GH7875

Compared both ported tests in each file. Collection clear and criteria ordering, paginator query counts and schema update SQL assertions are represented. GH7875 sets the schema-assets filter before creating the connection and schema, while upstream changes the existing connection configuration after schema creation; this leaves runtime filter reconfiguration untested. Tracker: 644 reviewed, 2,455 unreviewed.

## Ported-test audit: GH8443 and Issue9300

Compared both ported tests in each file. Join values, collection snapshot presence and replacement persistence have corresponding checks. Both GH8443 tests explicitly initialize the related proxy before reading its name, bypassing the original PHP getter-triggered initialization. Tracker: 648 reviewed, 2,451 unreviewed.

## Ported-test audit: DDC1301 and DDC1430

Compared the three remaining ported cases in each file, including shared count/iteration and ordered-result assertion helpers. Collection initialization, counts and query counts, DQL and SQL, result types, identifiers and aggregate values have corresponding checks. DDC1301 materializes an awaited array in place of PHP foreach, exercising the Rust asynchronous collection interface. Tracker: 654 reviewed, 2,445 unreviewed.

## Ported-test audit: DDC1778 and DDC1884

Compared three ported tests in each file and their shared clone, reload and query helpers. Collection clone mutations and reloaded counts, composite-key fetch-join result counts and array keys are represented. DDC1778 calls the asynchronous Rust collection clone operation instead of PHP clone syntax, and DDC1884 uses test-local fixture construction. Tracker: 660 reviewed, 2,439 unreviewed.

## Ported-test audit: DDC3346 and DDC3634

Compared the three ported tests in each file. Eager collection counts under limit and offset and generated identifiers, including a large string identifier, have corresponding assertions. The Rust cases use asynchronous collection counting and a test-local ID mock. Tracker: 666 reviewed, 2,433 unreviewed.

## Ported-test audit: DDC849 and GH10661

Compared three ported tests in each file. Collection membership and counts after clear or removal, and schema validator property-type diagnostics and opt-out behavior, have corresponding checks. Rust uses asynchronous collection calls and recorded property metadata. Tracker: 672 reviewed, 2,427 unreviewed.

## Ported-test audit: GH12438 and GH6531

Compared three ported tests in each file and GH12438's version collection helper. Ordered and filtered join values, scalar results and derived-identity object identity have corresponding checks. Rust fixtures emulate PHP constructors and model association methods using recorded fields and helpers; collection operations are asynchronous. Tracker: 678 reviewed, 2,421 unreviewed.

## Ported-test audit: GH6937 and GH7836

Compared three ported tests in each file and their shared assertion helpers. Manager fields across find, normal query and simple hydration, and both criteria ordering keys under default and explicit ordering, have corresponding strict checks. Rust uses recorded model fields and asynchronous collection access. Tracker: 684 reviewed, 2,415 unreviewed.

## Ported-test audit: GH8499 and filter changes

Compared three ported cases in GH8499 and three in SwitchContextWithFilter/ChangeFilters, including shared timestamp and order assertion helpers. Optimistic lock state, revision value, filter changes and cached-query results are represented. GH8499 reconstructs the earlier revision timestamp in UTC rather than the original PHP date formatting/parsing path. The ChangeFilters query helper requires exact classes where upstream accepts subclasses. Tracker: 690 reviewed, 2,409 unreviewed.

## Ported-test audit: DDC1335 and DDC1643

Compared four ported tests in each file and their shared phone-key and collection-clone helpers. Indexed DQL, result and phone keys, cloned and shared collection counts and insert diffs have corresponding checks. DDC1643 invokes the Rust collection clone method rather than PHP clone syntax; fixture constructors are represented by helpers. Tracker: 698 reviewed, 2,401 unreviewed.

## Ported-test audit: DDC1685 and DDC1885

Compared four ported tests in each file and DDC1885's shared user and group assertions. Paginator totals, iteration type and exception, and quoted association retrieval, deletion and counts are represented. DDC1685 preserves the upstream iterator loop without asserting a nonempty page. DDC1885 compares exact class names where PHPUnit accepts subclasses. Tracker: 706 reviewed, 2,393 unreviewed.

## Ported-test audit: GH10913 and GH11058

Compared four ported tests in each file and their shared deletion-count and persistence-order helpers. Cyclic deletion query counts and exception, and all four child insertion-order assertions, have corresponding checks. GH11058's helper requires integer identifiers before comparison; fixtures construct associations with Rust helpers. Tracker: 714 reviewed, 2,385 unreviewed.

## Ported-test audit: GH6402 and GH7820

Compared four ported tests in each file, including GH7820's cache adapter and paginator helpers. Address association presence, paginator song values, cache overwrite and miss checks are represented. GH7820 reads the recorded line-text value directly rather than invoking the PHP line model's toString method. Tracker: 722 reviewed, 2,377 unreviewed.

## Ported-test audit: DDC1654

Compared all five ported cases and the shared setup and comment-count helper. Removal by key and element, clear, and re-add scenarios preserve the upstream flush, clear and repository count assertions. The Rust setup constructs the initial collection through fixture helpers and uses asynchronous collection operations. Tracker: 727 reviewed, 2,372 unreviewed.

## Ported-test audit: DDC618

Compared five ported cases and the shared book-title helper. Index-by result keys, hydrated object and array values, joined collection counts and association types are represented. The Rust helper checks key presence with contains_key for collections, whereas PHP isset also rejects a null value at that key; normal fixture values are non-null. Tracker: 732 reviewed, 2,367 unreviewed.

## Ported-test audit: DDC657

Compared five ported tests and the date and scalar-string helpers. Date, time and datetime result shapes, formatted values and scalar substrings have corresponding checks. The Rust date helper requires the exact DateTime class rather than PHPUnit's instance-of relation; its scalar substring helper converts a value to a PHP string instead of requiring that the input is already a string. Tracker: 737 reviewed, 2,362 unreviewed.

## Ported-test audit: GH6740

Compared five ported cases and their shared criteria-matching helper. Equal, greater-than, greater-or-equal, less-than and less-or-equal collection count assertions use the same fixture identifiers and expected counts. Rust uses the collections 3 criteria API and asynchronous matching. Tracker: 742 reviewed, 2,357 unreviewed.

## Ported-test audit: DDC1545

Compared six ported cases for linking, changing and unlinking article associations with and without an initial fetch join. Each preserves the flush, clear and subsequent joined-query association or null assertion; Rust uses fixture helpers for database setup and association writes. Tracker: 748 reviewed, 2,351 unreviewed.

## Ported-test audit: DDC832

Compared six ported tests and the shared found-equality and missing-entity helpers. Basic, joined and joined-child quoted table update and removal assertions are represented; Rust uses its loose object comparison helper and test-local constructors. Tracker: 754 reviewed, 2,345 unreviewed.

## Ported-test audit: GH12172

Compared seven ported tests for initialization of non-entity, unmanaged and valid entity objects, including a mapping-driver chain. Uninitialized-state checks and no-error-only cases follow upstream; Rust represents PHP objects through recorded runtime types and fixture constructors. Tracker: 761 reviewed, 2,338 unreviewed.

## Ported-test audit: GH9467, first five cases

Compared the non-insertable and non-updatable child column insert/update cases and non-writable insert, including the shared insert/update helper assertions. The Rust update cases repeat the dependent insert setup within each test and clear before updating; expected stored and in-memory values and type checks are represented. Tracker: 766 reviewed, 2,333 unreviewed.

## Ported-test audit: GH9467, remaining cases

Compared the remaining five tests and shared root/child column helpers. Non-writable and writable child updates and root column insert/update values, including reread and entity-type checks, are represented. Rust repeats dependent insert setup for each update and clears the manager before the update case. Tracker: 771 reviewed, 2,328 unreviewed.

## Ported-test audit: DDC117, first five cases

Compared array hydration with composite keys, association-only composite lookup, clearing a foreign-key many-to-many collection, DQL composite deletion and DQL fetch. Rust explicitly checks a nonempty result where upstream passes the array itself to assertGreaterThan(0); both retain the upstream association test's repeated assertions on the earlier mapRef in its second phase. Fixture constructors and getters are represented by helpers. Tracker: 776 reviewed, 2,323 unreviewed.

## Ported-test audit: DDC117, second five cases

Compared entity-state, composite index-by, inverse-side access and two foreign-key many-to-many loading cases, including the collection type helper. DDC117 inverse-side access preserves upstream's repeated checks against the detached original article rather than the newly queried article. Contains-only loops can pass on an empty collection where upstream likewise has no count assertion in those particular checks. Tracker: 781 reviewed, 2,318 unreviewed.

## Ported-test audit: DDC117, third five cases

Compared one-to-many loading and association identifier, mixed composite key, duplicate-key error and one-to-one cascade tests. The duplicate-key Rust check accepts any error rather than specifically PHP Exception, and the mixed-key test preserves upstream's final assertion on the original translation rather than the DQL result. Fixture association methods are reproduced by Rust helpers. Tracker: 786 reviewed, 2,313 unreviewed.

## Ported-test audit: DDC117, final five cases

Compared cascade removal, one-to-one foreign-object identifiers, foreign-key references, composite deletion and association update. Explicit final assertions are represented. The foreign-object identifier and foreign-key reference tests explicitly initialize related proxies before field access, so they do not cover the original getter-triggered initialization. Tracker: 791 reviewed, 2,308 unreviewed.

## Ported-test audit: functional associations and inheritance

Compared the remaining ported case in CompositePrimaryKeyWithAssociations, EagerFetchOneToManyWithCompositeKey, both OneToOneInverseSideLoadAfterDqlQuery variants, OneToOneSingleTableInheritance and OrderedJoinedTableInheritanceCollection. Composite lookup values, counts, association identifiers, logged SQL and ordered child names have corresponding checks. Both inverse-side DQL tests use exact class equality where upstream accepts subclasses; ordered child names are read through a fixture helper rather than model getters. Tracker: 797 reviewed, 2,302 unreviewed.

## Ported-test audit: schema defaults, cache and criteria conversions

Compared DBAL483, SecondLevelCacheCompositePrimaryKeyWithAssociations, SecondLevelCacheExtraLazyCollection and both ValueConversionType criteria-matching cases, including equal and IN provider cases. Schema update, cache state and query counts, lazy collection state and matching entity assertions are represented. The composite cache case explicitly initializes the country association through load_one, bypassing PHP property-triggered initialization. Tracker: 802 reviewed, 2,297 unreviewed.

## Ported-test audit: versioning, hydration, sequence and mapping serialization

Compared VersionedOneToOne, CustomHydrator, SequenceGenerator, ClassMetadataLoadEvent, DiscriminatorColumnMapping and EmbeddedClassMapping, including the sequence mock's call assertions. Identity, generated sequence state and serialized mapping values are represented. CustomHydrator configures its mode before EntityManager construction and requires an exact class. ClassMetadataLoadEvent installs a metadata-factory callback directly rather than registering an event-manager listener; its property-accessor type check is expressed by the Rust map's static type. Tracker: 808 reviewed, 2,291 unreviewed.

## Ported-test audit: field and association mapping serialization

Compared FieldBuilder, FieldMapping, InverseSideMapping, OwningSideMapping and ToManyAssociationMapping. Custom generator metadata and all explicit serialized-field assertions are represented. Association mappings pass an explicit custom class descriptor to Rust deserialization instead of using PHP's runtime class reconstruction. ToManyAssociationMapping preserves upstream's omission of an indexBy assertion. Tracker: 813 reviewed, 2,286 unreviewed.

## Ported-test audit: typed enum, binary identifiers and unrecognized field

Compared TypedEnumFieldMapper's non-backed enum error, BinaryIdPersister's eager one-to-many result count and UnrecognizedField's exception message. The corresponding checks are represented; the Rust exception tests check the exception object directly rather than throwing it through PHPUnit. Tracker: 816 reviewed, 2,283 unreviewed.

## Ported-test audit: typed field mappings and relationship errors

Compared TypedFieldMapper and ORMInvalidArgumentException with their full provider cases. Rust covers the default, custom and chained mappings and the one-entity, two-entity and stringable relationship messages. The typed-field test compares keys via their Debug rendering rather than strict PHP array identity; the exception test uses Rust object addresses for the source's runtime object IDs. Tracker: 818 reviewed, 2,281 unreviewed.

## Ported-test audit: persister, query, visitor and console

Compared ManyToManyPersister, NativeQuery, ParameterTypeInferer, SqlExpressionVisitor and SchemaTool CreateCommand, including all 15 parameter provider rows. NativeQuery no longer mocks UnitOfWork to assert getSingleIdentifierValue is never called, so its empty-result assertion alone does not establish that interaction. ManyToManyPersister uses a logged real connection instead of a mock and checks an exact class. The other explicit assertions are represented. Tracker: 823 reviewed, 2,276 unreviewed.

## Ported-test audit: drop command, pagination walkers and autoloader

Compared SchemaTool DropCommand, RootTypeWalker, WhereInWalker and proxy Autoloader, including all three root-type, ten where-in and four path provider inputs. SQL execution, SQL and parameter-position results, and resolved paths have corresponding checks. Rust loops over provider cases in each test and uses its platform directory separator. Tracker: 827 reviewed, 2,272 unreviewed.

## Ported-test audit: advanced associations and custom functions

Compared the two remaining AdvancedAssociation and CustomFunctions cases. Collection state, eager joins, iterable comparisons and query results are represented. AdvancedAssociation requires an integer where upstream accepts any numeric identifier and uses exact class checks. CustomFunctions registers callable and override functions before EntityManager construction instead of changing configuration after persistence. Tracker: 831 reviewed, 2,268 unreviewed.

## Ported-test audit: default time expressions

Compared two attribute and two XML default-time-expression tests and their deprecation counter and persistence helpers. Expected ORM and DBAL deprecation identifiers and database operations are represented. The Rust tests run on SQLite and assert standard platform SQL instead of upstream's conditional skip for unsupported platforms. Tracker: 835 reviewed, 2,264 unreviewed.

## Ported-test audit: flush events and update ordering

Compared the two remaining FlushEvent and GH11345 tests. On-flush collection state and listener counts, update statement order and ID parameter assertions are represented. Rust registers listeners before constructing the manager; GH11345 writes model fields through helpers rather than invoking setters. Tracker: 839 reviewed, 2,260 unreviewed.

## Ported-test audit: hydration cache and insertable/updatable fields

Compared two HydrationCache and two InsertableUpdatable tests. Query counts, explicit cache key, hydration-mode cache separation, generated defaults and reread field values have corresponding assertions. Rust fixture objects use recorded fields and helpers. Tracker: 843 reviewed, 2,256 unreviewed.

## Ported-test audit: composite inheritance and collection events

Compared two JoinedTableCompositeKey and two ManyToManyEvent tests. JoinedTableCompositeKey compares class and four selected fields instead of upstream whole-object equality. The event tests check the same listener flag before and after collection add/remove; fixture association methods are represented by Rust helpers. Tracker: 847 reviewed, 2,252 unreviewed.

## Ported-test audit: unidirectional associations and orphan removal

Compared two OneToManyUnidirectionalAssociation and two OneToOneOrphanRemoval tests. The uniqueness error, route association values and orphan-removal result counts are represented. Rust narrows the uniqueness error to a DBAL exception prefix and emulates the CMS email unlink setter through direct field mutation. Tracker: 851 reviewed, 2,248 unreviewed.

## Ported-test audit: collection criteria and query parentheses

Compared two PersistentCollectionCriteria and two QueryBuilderParenthesis tests. Lazy criteria type, initialization state and counts, converted association criteria values, generated DQL and empty results have corresponding assertions. Rust expresses the lazy collection type through an enum variant and uses asynchronous collection calls. Tracker: 855 reviewed, 2,244 unreviewed.

## Ported-test audit: company schema and concurrent cache locks

Compared two CompanySchema and two SecondLevelCacheConcurrent tests, including the shared schema helper. Table presence, column nullability, cache lock state, cache hit/miss counts and SQL query counts are represented. The concurrent collection case explicitly initializes the related country through the Rust fixture helper before accessing its name. Tracker: 859 reviewed, 2,240 unreviewed.

## Ported-test audit: single-table composite keys and standard persister

Compared two SingleTableCompositeKey and two StandardEntityPersister tests. SingleTableCompositeKey compares class and four selected properties instead of PHP whole-object equality. Foreign-key criteria, persistent collection counts and feature identity checks are represented; fixture model methods are emulated through Rust helpers. Tracker: 863 reviewed, 2,236 unreviewed.

## Ported-test audit: assigned identifiers and quote strategy

Compared two AssignedGenerator and two DefaultQuoteStrategy cases, including both missing-id and all four quoted-table provider inputs. Identifier values, mapping errors and table names have corresponding checks. The missing-id Rust test requires a specific exception class where upstream expects the broader ORMException. Tracker: 867 reviewed, 2,232 unreviewed.

## Ported-test audit: join column and join table mappings

Compared two JoinColumnMapping and two JoinTableMapping tests. Foreign-key names, serialized mapping values, column counts and absence of nullable in join columns have corresponding checks. The join-table array test preserves upstream's loop without separately asserting that a join column exists. Tracker: 871 reviewed, 2,228 unreviewed.

## Ported-test audit: owning-side association mappings

Compared two ManyToManyOwningSideMapping and two ManyToOneAssociationMapping tests, including all nine nullable provider rows. Serialization, nullable values and deprecation checks are represented. The many-to-one provider retains upstream's mislabeled not-nullable case that actually supplies nullable=true; both nullable tests preserve upstream loops without independently asserting join-column count. Tracker: 875 reviewed, 2,224 unreviewed.

## Ported-test audit: readonly and typed property accessors

Compared two ReadOnlyAccessor and two TypedNoDefaultPropertyAccessor tests. Initial writes, repeat-write error and nullable typed property reads/writes have corresponding checks. Accessor class checks require exact names in Rust rather than PHPUnit instance-of compatibility; objects use the port's recorded entity type. Tracker: 879 reviewed, 2,220 unreviewed.

## Ported-test audit: embedded property reflection and table deprecations

Compared two ReflectionEmbeddedProperty and two TableMapping tests, including six reflection provider inputs. Embedded writes, reads, null handling and table index deprecation assertions are represented. Rust instantiates recorded entity objects and calls its attribute instantiation function instead of PHP's instantiator and attribute constructor. Tracker: 883 reviewed, 2,216 unreviewed.

## Ported-test audit: composite criteria parameters and custom join walker

Compared two BasicEntityPersisterCompositeTypeParameters and two CustomTreeWalkersJoin tests and their shared expected-type and SQL assertion helpers. Expanded composite values and types and both generated SQL statements are represented. Tracker: 887 reviewed, 2,212 unreviewed.

## Ported-test audit: SQL walker aliases and typed expressions

The SQL walker alias tests exercise the three upstream table-name provider cases, including the non-ASCII name, and repeated lookup. The typed-expression tests check the modern and legacy deprecation paths; the expectation guard checks the recorded deprecation on drop. Tracker: 891 reviewed, 2,208 unreviewed.

## Ported-test audit: discriminator and identifier utilities

The two discriminator resolver cases retain metadata call counts and discriminator keys. The enum identifier cases retain found and missing lookups and identifier counts; the association identifier cases retain object/type checks and flattened key/value checks. Tracker: 897 reviewed, 2,202 unreviewed.

## Ported-test audit: custom identifiers and detached entities

The custom identifier tests retain the query, identity, and result-count checks; detached entity tests retain the identity-map, constraint exception, and query-result checks. The GH7877 insertion-order tests retain the upstream no-exception operations and ordering. Tracker: 906 reviewed, 2,193 unreviewed.

## Ported-test audit: ordered collections, flush events, and proxies

Ordered collection tests retain count and ordered values; post-flush tests check notification, exception suppression, and manager identity. Proxy tests retain identifier, initialization, change-set, and DQL checks, but testPersistUpdate explicitly initializes the Rust ghost before the username write, so it does not test automatic initialization by that write. Tracker: 915 reviewed, 2,184 unreviewed.

## Ported-test audit: cache keys, criteria, and result mapping

Composite-key cache tests retain cache membership, entity and association identity values, departure updates, and query counts through the shared assertion helper. Criteria tests retain results and query counts, but testCollectionMatching omits the upstream explicit Collection instance assertions. Result-set mapping tests retain the field, alias, relation, scalar, and index checks. Tracker: 924 reviewed, 2,175 unreviewed.

## Ported-test audit: scalar hydration, graph components, and one-to-one mappings

The scalar hydrator tests retain row counts and the two-row values; array access via the Rust list helper enforces the expected array shape. The graph tests retain nodes, edges, and same/different component assertions. One-to-one mapping tests retain serialization values and all three nullable-key and four deprecation/default provider cases. Tracker: 933 reviewed, 2,166 unreviewed.

## Ported-test audit: property access and info command

Enum accessor tests retain scalar and list conversions in both directions. Readonly reflection tests retain same-value reads and exception class/message checks. Info command tests retain output checks for empty, invalid, and populated metadata. Tracker: 942 reviewed, 2,157 unreviewed.

## Ported-test audit: many-to-many associations

Bidirectional and self-referential association tests retain join-table presence and absence checks. Their loading helpers retain collection counts, element types, identity comparisons, and lazy initialization checks where upstream requires them. Tracker: 950 reviewed, 2,149 unreviewed.

## Ported-test audit: unidirectional collections and iterable queries

The association tests retain join-table checks and eager/lazy collection element and equality checks via the shared helper. Iterable tests retain the single-result count and username checks in the helper and compare results against key-preserving iterable arrays in both object and array hydration modes. Tracker: 958 reviewed, 2,141 unreviewed.

## Ported-test audit: readonly entity hydration and cache query counts

Readonly entity tests retain the ID, name, title, and association values, but the lazy many-to-one case explicitly initializes the author before reading it, so automatic initialization by the upstream property access is not exercised. Cache query count tests retain all three cache-usage provider values and insert, update, and delete counts. Tracker: 966 reviewed, 2,133 unreviewed.

## Ported-test audit: SQL type conversion and extra-lazy associations

Custom type tests retain entity and database values, association counts, and update checks. The extra-lazy one-to-many tests retain slice and total counts, entity membership, and indexed-key membership. Tracker: 974 reviewed, 2,125 unreviewed.

## Ported-test audit: scalar column and single scalar hydration

Scalar-column tests retain array shape, empty and two-value results, and multiple-selector exception class and message. Single-scalar field and scalar mapping tests retain all three valid and four invalid provider inputs and their value or exception checks. Tracker: 982 reviewed, 2,117 unreviewed.

## Ported-test audit: post-load dispatch and association mappings

Hydration completion tests retain the six listener-flag combinations, invocation counts, event arguments, and no-listener behavior. Association mapping tests retain serialized field values and unknown-property exception classes. Tracker: 990 reviewed, 2,109 unreviewed.

## Ported-test audit: listener resolution and inherited XML driver tests

Listener resolver cases retain type and object-identity checks across resolve, register, and clear operations. Symfony XML driver cases inherit their PHP bodies from DriverTestCase; the Rust tests retain both successful path lookups and missing-file exception type and message checks. Tracker: 998 reviewed, 2,101 unreviewed.

## Ported-test audit: composite SQL and repository factory

Composite-condition tests retain exact SQL and the IN-on-composite-key exception. Repository factory tests retain caching and manager identity checks; custom and default repository tests compare the reported repository class name rather than asserting that the returned object is an instance of the upstream repository subclass. Tracker: 1,006 reviewed, 2,093 unreviewed.

## Ported-test audit: listener attachment and collection cache commands

Listener attachment tests retain per-event counts, listener names, factory recreation, and duplicate-listener exception type and text. Collection cache command tests retain the four upstream output checks and command arguments. Tracker: 1,014 reviewed, 2,085 unreviewed.

## Ported-test audit: entity and query cache commands

Cache command tests retain the upstream argument and output scenarios. ClearCacheEntityRegionCommandTest::testClearCacheEntryName checks only a substring in Rust, while upstream requires equality after normalizing the console prefix and whitespace, so extra output can pass. Tracker: 1,022 reviewed, 2,077 unreviewed.

## Ported-test audit: target entity resolution

Target listener tests retain mapping targets, join columns, metadata identity, and SQL checks. The DQL test explicitly warms a shared metadata cache with an additional target mapping before exercising resolution; this differs from the visible upstream test setup and makes that prerequisite relevant to interpreting its coverage. Tracker: 1,026 reviewed, 2,073 unreviewed.

## Ported-test audit: identity maps and indexed associations

Identity map tests retain object identity, dirty-state, external update, and refresh-hint checks for single and collection associations. Indexed association tests retain counts, key membership and values through their shared helper, plus the overridden-key absence checks. Tracker: 1,036 reviewed, 2,063 unreviewed.

## Ported-test audit: orphan removal and many-to-many cache

Orphan removal tests retain the entity and collection query counts after deletion, clearing, and re-addition. Many-to-many cache tests retain membership, per-region statistics, loaded entity types and values, identity changes, query counts, and readonly exception checks. Tracker: 1,046 reviewed, 2,053 unreviewed.

## Ported-test audit: unit-of-work lifecycle and composite identifiers

Unit-of-work lifecycle cases retain invalid-argument exception class and message checks. Composite-ID conversion cases retain fetched types, converted values, database values, and collection counts; the proxy case explicitly initializes the proxy before accessing its property, leaving automatic initialization by the upstream read untested. Tracker: 1,056 reviewed, 2,043 unreviewed.

## Ported-test audit: one-to-many and one-to-one converted identifiers

Both value-conversion suites retain type, association, identifier, and database value checks. Their owning-to-inverse proxy tests explicitly initialize before property access, so they do not verify automatic initialization by the upstream read. Tracker: 1,066 reviewed, 2,033 unreviewed.

## Ported-test audit: one-to-one conversion and insertion batches

One-to-one conversion retains entity types and mapped/database values; the proxy is explicitly initialized before the property read. Insert batch tests retain empty results, group ordering, entity class, and group sizes through the assertion helper. Tracker: 1,076 reviewed, 2,023 unreviewed.

## Ported-test audit: mapping attributes and custom tree walkers

Attribute reader tests retain options, repeatability exception class, and messages. Custom tree walker cases retain their DQL, expected SQL strings, multiple-walker ordering, and unknown-component exception checks. Tracker: 1,086 reviewed, 2,013 unreviewed.

## Ported-test audit: parser results and metadata filters

Parameter mapping, executor exception/deprecation, and metadata filter membership/count scenarios are retained. ParserResultTest::testSetGetSqlExecutor compares cloned executor values in Rust rather than the upstream object identity; testGetRsm relies on the statically typed return. String-filter scenarios pass one-element slices in Rust rather than the upstream string input form. Tracker: 1,096 reviewed, 2,003 unreviewed.

## Ported-test audit: pagination count output walker

The five count walker tests retain DQL, hint and pagination setup, and complete expected SQL; the SQL Server case explicitly selects the corresponding platform instead of relying on a platform-gated test environment. Tracker: 1,101 reviewed, 1,998 unreviewed.

## Ported-test audit: custom foreign keys and database driver

Foreign-key naming tests retain names, constraint shape and invalid composite-name exception. Database driver tests retain mapping keys, types, nullable/length, index and foreign-key assertions; the detailed case is run against the Rust test's SQLite fixture rather than the upstream platform matrix. The upstream many-to-many test repeats the groups user-key assertion for tags, and the Rust test preserves that same omission. Tracker: 1,113 reviewed, 1,986 unreviewed.

## Ported-test audit: eager collections and repository criteria

Eager-fetch tests retain query counts, collection sizes, iterable traversal, and WITH-condition exception checks; the paginator array assertion is represented by its typed slice return. Repository criteria tests retain date/null counts and lazy initialization/membership checks. Tracker: 1,125 reviewed, 1,974 unreviewed.

## Ported-test audit: self-referential associations

One-to-many tests retain foreign-key, count, child type, parent identity, and name checks. One-to-one tests retain foreign-key, type, name, and nested null checks, but explicitly initialize mentor and nested proxies before property reads; these tests do not exercise the upstream automatic initialization on those reads. Tracker: 1,137 reviewed, 1,962 unreviewed.

## Ported-test audit: unidirectional associations and query cache

One-to-one tests retain values, type, partial-load and foreign-key checks; the lazy case explicitly initializes shipping before reading days. Query cache tests retain count and finalizer checks, but the hit case does not explicitly assert cache-item set is never called, and the miss case does not assert get is never called or that the saved item is identical to the fetched item, as the upstream mocks do. Tracker: 1,149 reviewed, 1,950 unreviewed.

## Ported-test audit: query parameter types and many-to-one cache

Parameter tests retain builder/query placement, types, and exact returned rows. Many-to-one cache tests retain membership, type, values, and query counts; country proxies are explicitly initialized before property reads in the cache-load and missing-association cases. The composite case chooses the native-lazy-object branch of upstream's proxy-dependent expected query count. Tracker: 1,161 reviewed, 1,938 unreviewed.

## Ported-test audit: one-to-one and repository caching

One-to-one cache tests retain entity membership, association values, types, and query counts; load_one explicitly initializes the associated proxy before property access. Repository cache tests retain result counts, entity types, invalidation, query counts, and hit/miss statistics. Tracker: 1,173 reviewed, 1,926 unreviewed.

## Ported-test audit: many-to-many composite identifier conversion

The six tests retain entity types, association counts on both sides, converted identifiers and join-table values, and the association-removal row count. Tracker: 1,179 reviewed, 1,920 unreviewed.

## Ported-test audit: many-to-many identifier conversion

The six simple-ID cases retain fetched types, collection counts, converted values, and join-table removal assertions. Tracker: 1,185 reviewed, 1,914 unreviewed.

## Ported-test audit: association-valued composite foreign keys

The tests retain scalar and entity-valued identifier lookups, types, collection size, identifier conversion and database values. The proxy test checks the identifier before explicitly initializing the proxy, then checks the nonidentifier field; automatic initialization on that latter read is not tested. Tracker: 1,191 reviewed, 1,908 unreviewed.

## Ported-test audit: one-to-one composite foreign-key identifiers

The tests retain scalar and entity-valued lookups, entity types, converted identifiers and database values. The owning-to-inverse proxy is explicitly initialized before reading the nonidentifier field. Tracker: 1,197 reviewed, 1,902 unreviewed.

## Ported-test audit: abstract hydrator cleanup and enums

Hydrator tests retain enum cases, listener cleanup on normal and exceptional hydration, and iterator cleanup after an early exit. The tracker now uses Pending audit in previously blank notes to avoid trailing tab whitespace. Tracker: 1,203 reviewed, 1,896 unreviewed.

## Ported-test audit: simple object hydration

The six tests retain object equality for extra and inherited fields, discriminator exception classes and text, and unknown-enum exception checks. Tracker: 1,209 reviewed, 1,890 unreviewed.

## Ported-test audit: naming strategies

The six naming methods retain their default, underscore and custom provider inputs and exact expected outputs, including namespace, case, digit and custom join-column cases. Tracker: 1,215 reviewed, 1,884 unreviewed.

## Ported-test audit: parser token matching

Parser cases retain schema names, all five valid and six invalid token provider inputs, and exception checks for invalid tokens and null lookahead. Tracker: 1,221 reviewed, 1,878 unreviewed.

## Ported-test audit: query expression visitor

The visitor tests retain composite expression type and parts, parameter clearing, values, and all 18 comparison-provider cases with their expected parameters and expression shapes. Tracker: 1,227 reviewed, 1,872 unreviewed.

## Ported-test audit: mapping describe command

The six command cases retain output substrings, JSON validity and keys, error messages, and both completion-provider cases. Error checks inspect the formatted error class prefix in Rust. Tracker: 1,233 reviewed, 1,866 unreviewed.

## Ported-test audit: bidirectional one-to-one associations

The tests retain foreign-key, object identity, initialization-state and field checks. The get_one helper explicitly initializes associated objects before reading fields in eager, lazy, and update tests, so those uses do not independently verify automatic property-read initialization. Tracker: 1,240 reviewed, 1,859 unreviewed.

## Ported-test audit: read-only entities

The seven tests retain read-only flags after clear and query hints, known-object and proxy behavior, and unchanged database values after modifying a read-only entity. Tracker: 1,247 reviewed, 1,852 unreviewed.

## Ported-test audit: joined inheritance cache

The seven cases retain root and subclass cache membership, region names, collection and entity types, values, identity changes, query counts and timestamp invalidation. Tracker: 1,254 reviewed, 1,845 unreviewed.

## Ported-test audit: many-to-many composite foreign-key conversion

The seven tests retain entity-valued lookup, collection sizes, entity types and converted identifiers, stored values, and association removal. Tracker: 1,261 reviewed, 1,838 unreviewed.

## Ported-test audit: lazy criteria collections

The seven tests retain count caching including zero, initialized collection values, empty checks and filtered results. The mock checks the expected criteria and count/load call counts. Tracker: 1,268 reviewed, 1,831 unreviewed.

## Ported-test audit: ORM setup

Setup tests retain metadata driver, proxy settings, cache instance identity, and XML validation-disable scenarios. Configuration object type is enforced by Rust's return type; the deprecation tests exercise the PHP 8.4-or-later branch. Tracker: 1,275 reviewed, 1,824 unreviewed.

## Ported-test audit: composite primary keys

The eight cases retain composite lookup values, association and collection counts, IDENTITY results and iterable comparison, plus missing, extra and unsupported identifier exception checks. Tracker: 1,283 reviewed, 1,816 unreviewed.

## Ported-test audit: single-table inheritance cache

The eight cases retain root and subclass membership, region names, entity and collection types, query counts, cache invalidation and identity/value comparisons. Tracker: 1,291 reviewed, 1,808 unreviewed.

## Ported-test audit: cache lifecycle and failures

Cache lifecycle cases retain membership, values, statistics, and query counts. The post-flush failure test verifies error text and cache state but does not assert the RuntimeException type required by the upstream catch; post-remove and post-update likewise check the message without the upstream catch's Exception type constraint. Tracker: 1,299 reviewed, 1,800 unreviewed.

## Ported-test audit: many-to-many extra-lazy conversion

The eight cases retain counts, slices, entity membership and indexed-key checks for both association directions. Tracker: 1,307 reviewed, 1,792 unreviewed.

## Ported-test audit: ANSI quote strategy

The eight cases retain expected table, column, alias, identifier, join and sequence names. Tracker: 1,315 reviewed, 1,784 unreviewed.

## Ported-test audit: second-level cache performance

The eight performance cases retain cached/uncached workload sizes and repetitions, but assert different query totals: Rust subtracts two per flush (for example 6000 versus upstream 6002, and 466 versus 472). The Rust test attributes this to statement-only logging; that explanation is a stated test assumption, not independently established by this comparison. Tracker: 1,323 reviewed, 1,776 unreviewed.

## Ported-test audit: pagination count walker

The eight cases retain DQL, DISTINCT settings, exact SQL, and HAVING exception type and message. Tracker: 1,331 reviewed, 1,768 unreviewed.

## Ported-test audit: eager one-to-one loading

The nine cases retain eager-state, null, ID, refresh, exact SQL and query-count checks. In testEagerLoadOneToOneInverseSide the upstream test ignores the find result and inspects the original detached owner, whereas Rust checks the newly found owner; this changes the tested object and strengthens the intended loading check. Tracker: 1,340 reviewed, 1,759 unreviewed.

## Ported-test audit: post-load events

The nine cases retain event counts for query, find, joined and partial results, plus association population checks. The two proxy property-read cases call initialize_object explicitly before reading, so event dispatch is tested on explicit initialization rather than automatic getter initialization. Tracker: 1,349 reviewed, 1,750 unreviewed.

## Ported-test audit: one-to-many cache collections

The nine cases retain collection initialization, membership, counts and values, per-region cache statistics, object identity, removal, missing-entity recovery and query counts. Tracker: 1,358 reviewed, 1,741 unreviewed.

## Ported-test audit: mapped scalar and temporal types

The nine tests retain boolean and decimal values, date/time formatting and DateTime type checks through the helper, string lookups, and typed DQL and builder parameters. Tracker: 1,367 reviewed, 1,732 unreviewed.

## Ported-test audit: quote strategy

The nine cases retain quoted and unquoted identifier, alias, table and column outputs. Configuration checks strategy Debug text rather than the upstream interface and concrete-class instance assertions; the trait supplies the interface constraint but the Debug string is a weaker concrete-type check. Tracker: 1,376 reviewed, 1,723 unreviewed.

## Ported-test audit: query filter collection

The nine cases retain enabled/suspended state transitions, hash dirtiness, identity, type and invalid-operation checks. Tracker: 1,385 reviewed, 1,714 unreviewed.

## Ported-test audit: debug export

Array, collection, date and inherited-property export cases retain their expected outputs and both attribute-provider cases. testExportObjectWithReference constructs a separate changed Rust object and omits the upstream assertion that the original array reference changes, so reference aliasing and export isolation under mutation are not covered. The Rome datetime case uses a fixed offset instead of a named time zone. Tracker: 1,394 reviewed, 1,705 unreviewed.

## Ported-test audit: entity listener lifecycle

The ten tests retain listener counts, entity identity and type, assigned IDs before post-persist and cleared identity-map entries before post-remove. The shared Rust assertion checks a recorded event-argument class-name string rather than asserting the actual argument is an instance of the upstream event-argument class. Tracker: 1,404 reviewed, 1,695 unreviewed.

## Ported-test audit: pagination limit subquery walker

The ten cases retain DQL inputs, walker and DISTINCT hints, and complete SQL expectations for sorting, aggregates and joins. Upstream clones each query before setting the walker while Rust creates the query directly; these tests do not separately assert clone behavior. Tracker: 1,414 reviewed, 1,685 unreviewed.

## Ported-test audit: pagination windows

The ten window cases retain offsets, page numbers, size, immutability, clamping and invalid-argument checks. Tracker: 1,424 reviewed, 1,675 unreviewed.

## Ported-test audit: model-set schema validation

The validator test iterates all 37 upstream model-set names; a comparison of class short names in each set found the same members in the same order. Each Rust class is validated and required to have no errors. The name comparison does not independently verify every fully qualified namespace. Tracker: 1,425 reviewed, 1,674 unreviewed.

## Ported-test audit: optimistic locking

Version initialization, incremental updates, proxy lock and timestamp exception type checks are retained. All five failure cases omit upstream's exception getEntity identity assertion. The three standard/joined failure tests accept successful flushes in both ports; the Rust helper checks the exception class only when an error occurs, so those tests do not require a failure. Tracker: 1,436 reviewed, 1,663 unreviewed.

## Ported-test audit: embeddable value objects

The eleven tests retain CRUD and DQL results, embedded fields and prefixes, and both infinite-nesting exception cases. Some upstream loose object equality checks are strengthened to identity checks in Rust. Tracker: 1,447 reviewed, 1,652 unreviewed.

## Ported-test audit: persister SQL and custom types

The eleven cases retain count, insert, select, null-list and update SQL expectations and many-to-many delete parameters/types. The update test computes a change set instead of invoking upstream propertyChanged notifications; the delete test checks executed SQL/log entries rather than mock delete arguments. Tracker: 1,458 reviewed, 1,641 unreviewed.

## Ported-test audit: arithmetic ordering

The twelve GH8011 cases retain the DQL expressions, result counts and ordered employee names. Upstream explicitly skips several expressions on PostgreSQL; the Rust fixture exercises its configured database rather than that platform-dependent matrix. Tracker: 1,470 reviewed, 1,629 unreviewed.

## Ported-test audit: lifecycle callbacks

The twelve cases retain callback state, persisted changes and inherited mapping checks. Event argument assertions compare recorded class-name strings instead of actual argument instances. Two iteration cases check after consuming the first item, while upstream materializes the whole iterator first; the delayed proxy case explicitly initializes instead of triggering a getter. Tracker: 1,482 reviewed, 1,617 unreviewed.

## Ported-test audit: bidirectional one-to-many associations

The twelve cases retain foreign keys, lazy collection state, object identity, feature values and matching results. The inverse-side proxy test explicitly initializes through get_initialized before reading the name, so it does not exercise automatic initialization by the upstream getter. Tracker: 1,494 reviewed, 1,605 unreviewed.

## Ported-test audit: result cache

Result-cache tests retain cache keys, values, parameter and hint sensitivity, hydration-mode and query-count checks. testEnableResultCacheWithIterable creates and drops the Rust iterable without consuming it, while upstream converts it to an array, so the full iteration and cleanup path is not exercised. Tracker: 1,506 reviewed, 1,593 unreviewed.

## Ported-test audit: pagination cursors

The twelve cases retain encoding, directional flags, parameters, invalid input and chained JSON exception checks. Tracker: 1,518 reviewed, 1,581 unreviewed.

## Ported-test audit: lock modes

The thirteen cases retain lock-mode transaction and version exceptions, no-lock query counts and identity, and null-mode deprecation checks. Tracker: 1,531 reviewed, 1,568 unreviewed.

## Ported-test audit: metadata factory

The thirteen cases retain metadata, quoted field, generator, transient and inherited identifier checks. The bad-connection case does not construct a failing connection, so it cannot demonstrate resilience to platform access failure. The fallback listener receives only a class name in Rust and does not assert the upstream null found-metadata value or object-manager identity. Custom generator verification checks a generator variant and class name rather than a PHP object instance. Tracker: 1,544 reviewed, 1,555 unreviewed.

## Ported-test audit: persistent collections

Collection state, keys, values and dirty-initialization outcomes are retained. The serialization test uses serialized_copy instead of a serialize/unserialize round trip. Clear and dirty-load tests check actual unit-of-work outcomes using real fixtures rather than upstream mock expectations for exactly one scheduling/loading call; exact call counts are not checked. Tracker: 1,557 reviewed, 1,542 unreviewed.

## Ported-test audit: inheritance mappings

The fourteen cases retain mapped and transient fields, indexes, repository classes, serialization/reflection, exceptions and all five invalid-hierarchy provider cases. The sequence generator check uses the Rust sequence variant instead of an upstream generator object instance. Tracker: 1,571 reviewed, 1,528 unreviewed.

## Ported-test audit: cursor walker

The fourteen cases retain ordering and cursor conditions, exact SQL, collision-safe parameter values, join scenarios and missing-order exception. Tracker: 1,585 reviewed, 1,514 unreviewed.

## Ported-test audit: DQL lexer

The fifteen cases retain numeric, parameter, string and reserved-word tokens, seven provider inputs, and the full simple-query token values, types and positions. Tracker: 1,600 reviewed, 1,499 unreviewed.

## Ported-test audit: joined class-table inheritance

The sixteen cases retain inheritance CRUD, identity, types, associations, lazy-state and iterable checks. testBulkUpdateIssueDDC368 checks only that its count-query result is an array; upstream compares the array itself with zero rather than asserting the numeric count, so neither test establishes that any rows were updated. Tracker: 1,616 reviewed, 1,483 unreviewed.

## Ported-test audit: topological sorting

Compared all 16 mapped cases and their graph helpers. Ordering and optional-edge cases preserve their expected sequences. The multiple-edge cycle case checks only that some error is returned in Rust, whereas upstream requires CycleDetectedException. Both versions of the larger-cycle test assert its cycle only inside a catch/error branch and can pass if sorting unexpectedly succeeds; this is an inherited upstream coverage gap. Tracker: 1,632 reviewed, 1,467 unreviewed.

## Ported-test audit: window pages

Compared 16 mapped cases. Navigation, offsets, page counts and exception classes retain the upstream expectations. Item and iterator comparisons use zip without separately asserting each returned sequence length, so a truncated sequence can pass; the page count assertion does not independently establish the length returned by each accessor. The window accessor compares copied values rather than upstream object identity. Tracker: 1,648 reviewed, 1,451 unreviewed.

## Ported-test audit: schema validation

Compared 17 mapped cases, including all six model-set provider entries and the fixture helpers. Diagnostic strings, empty results, and the association validation checks retain the upstream assertions. Model-set discovery uses registered reflection namespaces instead of scanning the upstream model directories; the empty-error assertion alone does not establish that every expected model was discovered. Tracker: 1,665 reviewed, 1,434 unreviewed.

## Ported-test audit: update SQL generation

Compared 18 mapped cases and their SQL assertion helpers. Each retains the same DQL and expected SQL, including associations, predicates, and subqueries. The Rust helper drops the query rather than explicitly calling upstream free(); the tests do not assert cleanup behavior. Tracker: 1,683 reviewed, 1,416 unreviewed.

## Ported-test audit: delete SQL generation

Compared 28 mapped cases and their SQL assertion helpers. The DQL inputs and expected SQL are preserved, including escape syntax and nested predicates. As with update SQL generation, Rust drops the query instead of explicitly calling free(); neither suite asserts cleanup behavior. Tracker: 1,711 reviewed, 1,388 unreviewed.

## Ported-test audit: DQL function execution

Compared 28 mapped cases, shared helpers, and all seven date-provider entries. Column helper checks row counts and expected values. The bitwise helper loops over whatever rows arrive, while upstream accesses all four expected rows, so an empty or truncated result can pass Rust. The date helper covers SQLite behavior but omits upstream's non-SQLite month-end adjustment, leaving that platform-dependent branch uncovered. Tracker: 1,739 reviewed, 1,360 unreviewed.

## Ported-test audit: native queries

Compared 21 mapped cases and their common assertion helpers. Query SQL, mappings, DTO values, fluent identity, and exception assertions are retained. The two joined-address cases explicitly initialize the address before checking its fields, and the builder cases explicitly initialize the related user before checking its name; upstream accesses those values through getters without that intervention, leaving transparent initialization unverified. The casing helper is fixed to SQLite casing instead of deriving casing from the active platform. Tracker: 1,760 reviewed, 1,339 unreviewed.

## Ported-test audit: unit of work

Compared 22 mapped cases, identifier and invalid-association providers, cascade fixtures, and rollback setup. Identity map, state, scheduling, and persister count assertions are retained. Rollback-failure coverage checks that the outer message contains the upstream exact message and preserves the prior commit message, but does not assert the upstream exception class or exact outer message. The collision message uses independent substring checks instead of upstream's ordered regular expression. The commit-failure case uses a different persister setup. Tracker: 1,782 reviewed, 1,317 unreviewed.

## Ported-test audit: many-to-many associations

Compared 22 mapped cases and shared collection, criteria, and count helpers. Lazy collection state, persisted links, and query counts are checked. The limit-and-offset case retrieves all matching values and pops the last value instead of exercising the collection's last() method; the ordered-name helper maps after converting to an array instead of exercising collection map(). The mapping check unwraps a typed mapping rather than checking PHP runtime class identity. Tracker: 1,804 reviewed, 1,295 unreviewed.

## Ported-test audit: single-table inheritance

Compared 22 mapped cases and inheritance fixture and assertion helpers. The mapped tests retain subtype, discriminator, query, update, removal, proxy-state, and association matching expectations. Rust accesses object fields directly where upstream invokes entity getters and setters, so those tests do not independently cover translated accessor behavior. Tracker: 1,826 reviewed, 1,273 unreviewed.

## Ported-test audit: enums

Compared 24 mapped cases, card-class and genre providers, and DTO and canonicalization helpers. The non-null DTO test selects an empty CardWithNullable table in both suites; Rust explicitly turns a missing row into null, allowing success without hydrating any DTO. Canonical enum-array comparisons reduce cases to class and name instead of comparing enum objects. Invalid typed native enum input is skipped as upstream does, including on SQLite; the MySQL-specific reason does not establish behavior on other platforms. Tracker: 1,850 reviewed, 1,249 unreviewed.

## Ported-test audit: limit subquery output walker

Compared 27 mapped cases, SQL assertion helpers, and platform selection. SQL inputs and expected outputs cover the same MySQL, PostgreSQL, Oracle and default cases; cache-entry count and changing limit/offset expectations are retained. Clone coverage checks query identity and copied parameter value but does not independently assert that the parameter collection has distinct identity or that the parameter is a runtime Parameter instance, as upstream does. Tracker: 1,877 reviewed, 1,222 unreviewed.

## Ported-test audit: second-level query cache

Compared 26 mapped cases and shared cache, nested-association, and exception helpers. Cache counts, modes, invalidation, region hits, and SQL counts retain their upstream expectations. The association-resolution case explicitly initializes the country after the query-count assertion, so it does not verify transparent getter initialization or count any SQL caused by that initialization. Both suites recheck the first result's count after the second many-to-one fetch; both also check result3 again after fetching result4 in the region test, leaving those result lengths unchecked. Upstream's update/delete test names are reversed relative to their actual statements; Rust preserves the exercised statements. Tracker: 1,903 reviewed, 1,196 unreviewed.

## Ported-test audit: schema tool

Compared 33 mapped cases, index and foreign-key helpers, listeners, and all four joined-hierarchy provider rows. The ignore-class test creates a second entity manager instead of changing configuration on the original manager and reusing its schema tool and metadata. The joined-hierarchy regression omits upstream's explicit no-deprecation expectation. Both suites test absence of cms_address after listener replacement although the CMS mapping names the original table cms_addresses; that absence assertion can pass even if the original table remains. Rust exercises the current DBAL constraint APIs rather than upstream's older-version branches. Tracker: 1,936 reviewed, 1,163 unreviewed.

## Ported-test audit: metadata builder

Compared 38 mapped cases and association, embedded, fluent and exception helpers. Association mappings, cascade options, metadata contents, fluent parent-builder identity, exceptions, and deprecation identifiers are checked. Rust's embedded prefix setter consumes and returns a builder value, so the test does not check the original embedded builder against its setter result as upstream does. Concrete builder return types are enforced by Rust types rather than upstream's runtime instance assertions. Tracker: 1,974 reviewed, 1,125 unreviewed.

## Ported-test audit: basic functional cases, first batch

Compared 12 mapped cases and shared iterable and fixture helpers. Collection initialization, refresh, identity map, and SQL count expectations are retained. The proxy hydration test obtains a reference and then checks collection contents on the query result, but neither suite asserts the returned object is the reference; a distinct replacement could go undetected. The basic unit-of-work case requires an integer ID in Rust, while upstream accepts any numeric value. Tracker: 1,986 reviewed, 1,113 unreviewed.

## Ported-test audit: basic functional cases, second batch

Compared seven more mapped cases. Refresh, flush, eager loading and collection-state expectations are retained. The identity-collision case expects persist to succeed and checks the error at flush, whereas upstream allows the collision to arise at either persist or flush; Rust also uses two independent message substrings rather than the upstream ordered regular expression. Tracker: 1,993 reviewed, 1,106 unreviewed.

## Ported-test audit: basic functional cases, third batch

Compared seven more mapped cases. Association exceptions, cascade removal, orphan removal and SQL result checks remain. Rust asserts integer database count values where upstream uses loose equality, narrowing the accepted driver return types. Tracker: 2,000 reviewed, 1,099 unreviewed.

## Ported-test audit: basic functional cases, final batch

Compared the remaining eight mapped cases. Reference identity, unit-of-work state transitions, and persisted values are checked. The to-one reference test explicitly initializes the address before invoking set_address, bypassing upstream's implicit initialization on the setter's property write. Its article author setter is replaced by a direct field assignment. Tracker: 2,008 reviewed, 1,091 unreviewed.

## Ported-test audit: array hydration, initial cases

Compared four mapped cases and the four user-key provider values. Chained scalar, joined ordering and index-by checks retain the upstream expected values. The iteration case in both suites checks row contents only inside its loop, with no final count assertion, so it can pass for an empty iterator or ignore extra rows. Tracker: 2,012 reviewed, 1,087 unreviewed.

## Ported-test audit: array hydration, aliases and unknown columns

Compared three mapped cases. Both aliased multiple-root tests retain all four expected rows, aliases and field values; unknown-column coverage retains both positive and negative key assertions. Tracker: 2,015 reviewed, 1,084 unreviewed.

## Ported-test audit: array hydration, additional roots

Compared three mapped cases and the four scalar-query provider values. Multiple-root counts and values and scalar-query key-presence checks are retained. Neither version of the scalar-query case asserts the values of the scalar or entity fields, only their keys. Tracker: 2,018 reviewed, 1,081 unreviewed.

## Ported-test audit: array hydration, simple entities

Compared three mapped cases. Simple entity and aliased entity result counts and values are preserved. The aliased iteration case inherits the same missing final row-count assertion as the unaliased iteration case; extra rows receive only an alias-key check. Tracker: 2,021 reviewed, 1,078 unreviewed.

## Ported-test audit: array hydration, mixed roots

Compared the missing-identifier and normal-join cases across all four user-key provider values. Root nulls, scalar values, entity key presence and row counts retain the upstream assertions. Tracker: 2,023 reviewed, 1,076 unreviewed.

## Ported-test audit: array hydration, fetch joins

Compared the mixed fetch-join and custom-index cases across all four user-key values. Phone counts, scalar values, phone values and custom-index presence retain the upstream assertions. Tracker: 2,025 reviewed, 1,074 unreviewed.

## Ported-test audit: array hydration, nested fetch joins

Compared the final two mapped cases. Both joined fixture sets, collection counts, phone and article values, and nested empty-comment assertions are preserved. All 19 mapped ArrayHydratorTest cases have now been compared. Tracker: 2,027 reviewed, 1,072 unreviewed.

## Ported-test audit: object hydration, empty joins

Compared two mapped chained-join cases, with and without a user alias. Both retain result counts, runtime user checks and empty article collection counts. Tracker: 2,029 reviewed, 1,070 unreviewed.

## Ported-test audit: object hydration, lazy proxy creation

Compared both product result variants and the upstream proxy-factory spy. Rust checks the resulting shipping object's class, uninitialized state, and identifier, but does not install the spy or verify the proxy factory call's class and identifier arguments as upstream does. Tracker: 2,031 reviewed, 1,068 unreviewed.

## Ported-test audit: object hydration, collection joins

Compared custom result ordering and default-array collection fetch joins. Distinct entity identity, IDs, collection counts, and runtime collection/member types retain the upstream checks. Tracker: 2,033 reviewed, 1,066 unreviewed.

## Ported-test audit: object hydration, indexed results

Compared the indexed entity/scalar cases and both user-key provider values. Entity result keys and IDs and the complete scalar-indexed result match the upstream checks. Tracker: 2,035 reviewed, 1,064 unreviewed.

## Ported-test audit: object hydration, discriminator and many-to-many

Compared two mapped cases. The invalid discriminator exception class and message, and many-to-many collection counts and entity types, retain the upstream checks. The many-to-many case in both suites checks collection counts without checking member values. Tracker: 2,037 reviewed, 1,062 unreviewed.

## Ported-test audit: object hydration, aliased collections

Compared the aliased many-to-many and missing-discriminator cases. Rust preserves the source rows, collection counts, entity types and discriminator exception class and message. As in the unaliased case, neither suite checks the individual collection members. Tracker: 2,039 reviewed, 1,060 unreviewed.

## Ported-test audit: object hydration, missing identifiers

Compared the two missing-identifier cases across both user-key provider values. Root nulls, scalar values, user types, and child collection counts match the upstream checks. Tracker: 2,041 reviewed, 1,058 unreviewed.

## Ported-test audit: object hydration, missing metadata

Compared the missing single-valued child identifier and discriminator metadata cases. Both user-key provider values, null child, entity type, and exception class and message retain upstream checks. Tracker: 2,043 reviewed, 1,056 unreviewed.

## Ported-test audit: object hydration, mixed fetch joins

Compared ordinary and custom-index mixed fetch joins across both user-key provider values. Row counts, scalar values, collection types, phone values and index presence are retained. Both suites repeat the first user's phone type checks and do not explicitly check the second user's phone type. Tracker: 2,045 reviewed, 1,054 unreviewed.

## Ported-test audit: object hydration, deep mixed joins

Compared the deep mixed fetch-join test and both user-key provider values. Joined rows, object and collection types, and empty-comment counts retain upstream checks. Tracker: 2,046 reviewed, 1,053 unreviewed.

## Ported-test audit: object hydration, multiple fetch joins

Compared the multiple fetch-join case and both user-key values. Object and collection type checks match upstream. Neither suite asserts the scalar values or collection lengths beyond the indexed members accessed. Tracker: 2,047 reviewed, 1,052 unreviewed.

## Ported-test audit: object hydration, iteration

Compared the mixed normal join and two-pass result iteration cases. Rust retains both provider values, scalar and entity checks, and both iteration row-count assertions. Tracker: 2,049 reviewed, 1,050 unreviewed.

## Ported-test audit: object hydration, aliased iteration

Compared aliased iteration and scalar-only result cases. The iteration checks both passes and row counts, but both Rust passes use the same array-backed helper; upstream's first pass uses an ArrayResultFactory wrapper and its second uses a result mock, leaving the wrapper path untested by this port. Scalar-only row values and both provider values are retained. Tracker: 2,051 reviewed, 1,048 unreviewed.

## Ported-test audit: object hydration, simple entities

Compared both simple entity query cases. Result counts, aliases, entity types, IDs and names match upstream assertions. Tracker: 2,053 reviewed, 1,046 unreviewed.

## Ported-test audit: object hydration, multiple roots

Compared simple multiple-root results with and without an article alias. Result counts, entity types, IDs, field values, and alias-key presence and absence retain upstream checks. Tracker: 2,055 reviewed, 1,044 unreviewed.

## Ported-test audit: object hydration, multiple aliased roots

Compared user-only and dual-aliased multiple-root cases. Rust retains four results, alias-key presence and absence, object types, IDs and field values. Tracker: 2,057 reviewed, 1,042 unreviewed.

## Ported-test audit: object hydration, unknown columns

Compared the last mapped ObjectHydratorTest case. Both suites verify hydration succeeds and returns one user, but neither explicitly checks that the unknown column was excluded from the object. Tracker: 2,058 reviewed, 1,041 unreviewed.

## Ported-test audit: query configuration and fluency

Compared five query cases. The default-hints test mutates the query's hint in Rust instead of mutating the entity-manager configuration as upstream does; consequently it does not verify that an existing query retains old defaults after configuration changes or that its clone receives new defaults. The fluent-interface chain omits expireQueryCache, setQueryCacheLifetime and setQueryCache. Collection parameter and clone expectations remain. Tracker: 2,063 reviewed, 1,036 unreviewed.

## Ported-test audit: query parameters

Compared five parameter cases and the shared parameter comparison helper. Freeing, colon normalization, numeric name normalization and parameter contents retain upstream checks. Rust compares vectors of parameter fields instead of PHP ArrayCollection equality, leaving collection runtime behavior outside these cases. Tracker: 2,068 reviewed, 1,031 unreviewed.

## Ported-test audit: query cache and iteration

Compared five cases and the cache spy. Both cache tests count at least one get-item call and hints retain their assertions. The distinct-iteration test only constructs and drops the Rust iterable; upstream checks that the returned value is a Generator, so it does not verify iteration or generator identity. The empty-iteration case consumes the Rust stream and asserts successful items. Tracker: 2,073 reviewed, 1,026 unreviewed.

## Ported-test audit: query parameter conversion

Compared five cases, enum conversion helper, and iterable provider. Rust covers sparse arrays, collections and arrays of enums but omits the upstream generator input; its code explicitly notes that generators are not represented as values. Enum, metadata and syntax exception checks are retained. Tracker: 2,078 reviewed, 1,021 unreviewed.

## Ported-test audit: query objects and result cache

Compared five cases. Null, entity ID and value-object identity assertions are retained. The result-cache test substitutes a real SQLite row deletion for upstream's sequential driver-result stubs, preserving the observed one-row then zero-row expectation but changing the test boundary. Tracker: 2,083 reviewed, 1,016 unreviewed.

## Ported-test audit: query cache eviction and subqueries

Compared five cases. Cache eviction uses live row insertion and deletion in Rust instead of sequential mocked driver results, retaining all four result-count checks. Cache profile removal, unsupported subquery exceptions and hydration-cache null assertions are retained. Tracker: 2,088 reviewed, 1,011 unreviewed.

## Ported-test audit: lock modes and parameter names

Compared five cases and both lock-mode provider values. Transactional and no-lock hints and both parameter-name insertion orders and numeric-string normalization retain upstream expectations. Tracker: 2,093 reviewed, 1,006 unreviewed.

## Ported-test audit: query iterable errors and typed parameters

Compared the final four mapped QueryTest cases. Iterable exceptions and parameter contents retain the upstream assertions. The specified-type test asserts an empty result but omits upstream's unit-of-work mock expectation that getSingleIdentifierValue is never called, so it cannot establish that the value bypassed identifier resolution. Tracker: 2,097 reviewed, 1,002 unreviewed.

## Ported-test audit: DTO constructor expressions

Compared four mapped NEW-operator cases and their query and fixture helpers. Constructor and missing-alias exception classes and messages, and DTO entity and scalar field checks for all three fixtures, retain upstream expectations. Tracker: 2,101 reviewed, 998 unreviewed.

## Ported-test audit: named DTO arguments and errors

Compared five NEW-operator cases and the named-arguments helper. Duplicate aliases and invalid constructor errors retain exception classes and messages; named DTO properties and accompanying scalar columns are checked for all three fixture rows. Tracker: 2,106 reviewed, 993 unreviewed.

## Ported-test audit: nested DTO objects

Compared four object-only DTO cases and the shared named-DTO helper. The three fixture rows, nested DTO types, address fields and aliases retain upstream assertions. Tracker: 2,110 reviewed, 989 unreviewed.

## Ported-test audit: DTO namespaces and aggregates

Compared four NEW-operator cases, hydration-mode provider and common assertion helpers. Nested object types and values, namespace resolution, both hydration modes, and aggregate result values retain upstream assertions. Tracker: 2,114 reviewed, 985 unreviewed.

## Ported-test audit: DTO expressions and multiple constructors

Compared four cases and the multiple-constructor helper. Arithmetic, CASE and literal results, DTO types and field values are checked for all three fixtures; multiple-constructor results retain both DTO types and values. Tracker: 2,118 reviewed, 981 unreviewed.

## Ported-test audit: multiple DTOs and scalars

Compared three multiple-NEW cases with unaliased, aliased and mixed scalar selections against the shared helper. Result keys, DTO types and scalar and DTO values are retained for each fixture. Tracker: 2,121 reviewed, 978 unreviewed.

## Ported-test audit: multiple DTOs and one scalar

Compared three single-scalar variants against the common multiple-constructor helper. Aliased and unaliased DTO keys, scalar keys and values, DTO types and fixture fields match the upstream assertions. Tracker: 2,124 reviewed, 975 unreviewed.

## Ported-test audit: aliased and nested DTO constructors

Compared three cases against the common multiple-constructor and fixture helpers. Both alias combinations and nested named arguments retain the upstream type, null and field-value assertions. Tracker: 2,127 reviewed, 972 unreviewed.

## Ported-test audit: nested NEW expressions

Compared two nested NEW cases and fixture helpers. Nested DTO types, null fields, selected scalar values and per-fixture field comparisons match upstream checks. Tracker: 2,129 reviewed, 970 unreviewed.

## Ported-test audit: nested DTO positions and null literals

Compared three cases. Nested constructor argument order, types, scalar fields and null literal assertions are retained across all three fixture rows. Tracker: 2,132 reviewed, 967 unreviewed.

## Ported-test audit: final NEW-operator cases

Compared the remaining three mapped cases and their previously inspected helpers. Arithmetic values, both hydration modes, and variadic named DTO arguments retain the upstream checks. Tracker: 2,135 reviewed, 964 unreviewed.

## Ported-test audit: expression builders, initial cases

Compared eight expression cases, invalid-type provider and subquery helper. String rendering, empty/null additions, nesting and all three invalid input types retain upstream assertions. Tracker: 2,143 reviewed, 956 unreviewed.

## Ported-test audit: expression rendering

Compared ten expression cases. Literal, arithmetic, comparison, aggregate, concat and subquery strings match upstream expectations. Both suites' testCountExpr actually tests MAX rather than COUNT, leaving a misleading inherited test name. Tracker: 2,153 reviewed, 946 unreviewed.

## Ported-test audit: expression getters and iterables

Compared ten cases and both array/generator providers. Getter fields, expression strings and array and generator rows retain upstream assertions. Tracker: 2,163 reviewed, 936 unreviewed.

## Ported-test audit: expression ordering and comparisons

Compared ten expression cases. Null, comparison, string and aggregate rendering and both legacy ordering deprecation checks retain upstream assertions. Tracker: 2,173 reviewed, 926 unreviewed.

## Ported-test audit: expression operators and ordering

Compared ten expression cases, including iterable NOT IN providers, numeric literals, subquery negation, and ordering count. Their checked rendering and values match upstream. Tracker: 2,183 reviewed, 916 unreviewed.

## Ported-test audit: remaining expression cases

Compared all 13 remaining expression cases, including arithmetic precedence, incremental OR expressions, subqueries and optional substring arguments. The upstream rendering assertions are retained. ExprTest is fully reviewed. Tracker: 2,196 reviewed, 903 unreviewed.

## Ported-test audit: extra-lazy keyed associations

Compared five contains-key cases across owning, inverse, joined-inheritance and primary-key indexing; the Rust tests retain success, non-initialization and one-query checks. The shared logger counts actual recorded queries. Tracker: 2,201 reviewed, 898 unreviewed.

## Ported-test audit: extra-lazy membership

Compared six keyed and entity membership cases, including new, persisted and managed entities and query counts. Rust retains the assertions. The inverse membership test inherits upstream's postcondition on the user's groups, rather than checking the group users collection itself. Tracker: 2,207 reviewed, 892 unreviewed.

## Ported-test audit: extra-lazy membership and counts

Compared six one-to-many membership and collection count cases. Persisted and transient membership, query counts, initialization states, and counts around flush retain the upstream checks. Tracker: 2,213 reviewed, 886 unreviewed.

## Ported-test audit: extra-lazy count behavior

Compared six count tests covering initialization, iteration, pending additions and joined inheritance. Assertions and query counts are retained; testCountOneToMany inherits upstream's precondition on groups rather than articles. Tracker: 2,219 reviewed, 880 unreviewed.

## Ported-test audit: first, slice and identifier lookup

Compared six extra-lazy collection cases for empty and populated first(), full slice, and identifier lookup. Initialization state, result checks, identity and query counts match the upstream tests. Tracker: 2,225 reviewed, 874 unreviewed.

## Ported-test audit: indexed lookup and slice

Compared six keyed lookup, lazy initialization and slice cases; identity, null, result type/count, initialization and query-count assertions are retained. Tracker: 2,231 reviewed, 868 unreviewed.

## Ported-test audit: remaining extra-lazy slices

Compared four initialized, inverse, dirty and one-to-many slice cases. Rust retains upstream's assertions; the one-to-many test inherits upstream's lack of result-value checks. ExtraLazyCollectionTest is fully reviewed. Tracker: 2,235 reviewed, 864 unreviewed.

## Ported-test audit: functional query parameters and results

Compared five functional query tests for inferred and entity parameters, eager fetch and empty single results. Rust retains their assertions. The eager-fetch case inherits upstream's check of the root articles rather than their user association. Tracker: 2,240 reviewed, 859 unreviewed.

## Ported-test audit: scalar failures and iteration

Compared five functional tests for non-unique scalar results, invalid parameters and iteration. Rust retains exception classes/messages and result assertions. The array-iteration test sets parameters on the query before calling to_iterable instead of passing them to to_iterable, leaving that argument path uncovered. Tracker: 2,245 reviewed, 854 unreviewed.

## Ported-test audit: iteration, joins and limits

Compared five functional cases for incremental identity maps, joins and result pagination. Rust retains upstream checks, including nested partial arrays. The scalar result at the end of testModifiedLimitQuery is executed but unasserted in both suites. Tracker: 2,250 reviewed, 849 unreviewed.

## Ported-test audit: functional query expressions

Compared five cases covering left joins, parameter order, conditional expressions, entity arrays and hidden selects. Rust retains the upstream result counts, types and null checks. Tracker: 2,255 reviewed, 844 unreviewed.

## Ported-test audit: binding and hydration

Compared five parameter binding and simple-query cases. Mixed entity and identifier collections, logged parameter values, and object, array and scalar hydration retain upstream checks. Tracker: 2,260 reviewed, 839 unreviewed.

## Ported-test audit: iterable mixed results

Compared five iterable query cases; mixed scalar/entity rows and multiple select assertions are retained. The fetch-joined collection exception test preserves upstream's malformed literal DQL, so it does not establish rejection of a valid fetch join. Tracker: 2,265 reviewed, 834 unreviewed.

## Ported-test audit: parameter and result errors

Compared five functional tests covering parameter counts, result exception inheritance, and integer/string backed enum parameters. Their exception, message and selected-username checks are retained, including through the enum helper. Tracker: 2,270 reviewed, 829 unreviewed.

## Ported-test audit: remaining functional query cases

Compared five remaining unknown/zero-based parameter and one-or-null cases; result values and expected errors are retained. Functional QueryTest is fully reviewed. Tracker: 2,275 reviewed, 824 unreviewed.

## Ported-test audit: filter configuration and lifecycle

Compared five filter configuration, enable, disable and lookup cases. Rust retains filter identity/count and invalid-argument assertions. Tracker: 2,280 reviewed, 819 unreviewed.

## Ported-test audit: inheritance and collection filters

Compared five enabled-state, joined-inheritance and extra-lazy membership cases. The Rust tests retain before/after filter result and initialization assertions. Tracker: 2,285 reviewed, 814 unreviewed.

## Ported-test audit: filtered extra-lazy collections

Compared five filtered many-to-many membership, count and slice cases across inheritance mappings; counts, membership and initialization checks are retained. Tracker: 2,290 reviewed, 809 unreviewed.

## Ported-test audit: filtered joins and slices

Compared five filtered association cases spanning joined and single-table inheritance, collection slices and one-to-many membership. The before/after result and initialization assertions are retained. Tracker: 2,295 reviewed, 804 unreviewed.

## Ported-test audit: filtered one-to-many collections

Compared five membership, count and slice cases with active filters, including inheritance. Rust retains upstream's preconditions and before/after result assertions. Tracker: 2,300 reviewed, 799 unreviewed.

## Ported-test audit: filter cache and generation

Compared five filtered slices, inverse one-to-one, query cache and SQL generation cases. Rust preserves result counts, address emptiness, cache-entry counts and changed-SQL checks. Tracker: 2,305 reviewed, 794 unreviewed.

## Ported-test audit: filtered repository lookups

Compared five repository find variants before and after enabling the group filter and clearing the entity manager. Rust retains the expected counts and presence checks. Tracker: 2,310 reviewed, 789 unreviewed.

## Ported-test audit: filter parameter errors and connection

Compared five repository, filter conversion and constraint cases. The connection test checks the returned connection identity but uses a real manager and does not retain upstream's exactly-once getConnection mock expectation. Tracker: 2,315 reviewed, 784 unreviewed.

## Ported-test audit: filter parameters and serialization

Compared five filter parameter, serialization and inheritance cases. The parameter tests use real manager/connection state and assert dirty state plus quoted output, but omit upstream's exactly-once mock expectations for dirty marking and, for scalar parameters, connection access and quoting. Tracker: 2,320 reviewed, 779 unreviewed.

## Ported-test audit: remaining filter cases

Compared four remaining inheritance, to-one join and WHERE filter cases; before/after result counts are retained. SQLFilterTest is fully reviewed. Tracker: 2,324 reviewed, 775 unreviewed.

## Ported-test audit: static PHP driver inherited mappings

Compared six inherited MappingDriverTestCase tests via their shared Rust helpers. Association overrides, options, columns and typed fields retain their checks. Attribute overrides use assert_ne!(Some(true)) for two upstream assertFalse properties, accepting absent values as well as false. Tracker: 2,330 reviewed, 769 unreviewed.

## Ported-test audit: static driver metadata details

Compared six inherited naming, default type, discriminator, generator and index cases through the shared test helpers. Their metadata assertions are retained. Tracker: 2,336 reviewed, 763 unreviewed.

## Ported-test audit: static driver listeners and table metadata

Compared six inherited index, listener, table-option and sequence tests. The shared Rust helpers retain the specified metadata values and listener ordering. Tracker: 2,342 reviewed, 757 unreviewed.

## Ported-test audit: static driver field metadata

Compared six table, constraint, enum, fetch override and field mapping cases; the shared Rust helpers preserve upstream assertions. Tracker: 2,348 reviewed, 751 unreviewed.

## Ported-test audit: field types and identifiers

Compared six inherited field option, reflection type and identifier cases, including mapping exception messages. Shared Rust assertions preserve the upstream checks. Tracker: 2,354 reviewed, 745 unreviewed.

## Ported-test audit: association and lifecycle metadata

Compared six inherited insertability, association, join-column and lifecycle cases. The shared Rust tests retain upstream's values and checks. Tracker: 2,360 reviewed, 739 unreviewed.

## Ported-test audit: naming, ordering and repositories

Compared six inherited static driver tests. testNamingStrategy omits upstream's checks of default and changed configuration strategy types, assigning the test factory configuration directly. The mapped-superclass repository test registers an isTrue callback and checks repository class strings rather than PHP instance types. Tracker: 2,366 reviewed, 733 unreviewed.

## Ported-test audit: cache and field metadata

Compared six inherited association, cache, string, update and version metadata tests. The shared Rust helpers retain upstream's asserted values. Tracker: 2,372 reviewed, 727 unreviewed.

## Ported-test audit: static driver inherited entity metadata

The final static PHP driver test verifies successful metadata construction and class name; Rust's concrete return type supplies the upstream ClassMetadata type check. StaticPHPMappingDriverTest is fully reviewed. Tracker: 2,373 reviewed, 726 unreviewed.

## Ported-test audit: shared inherited attribute and XML tests

Verified 48 inherited test wrappers in each of AttributeDriverTest and XmlMappingDriverTest invoke the same previously compared MappingDriverTestCase helpers, and confirmed their distinct driver selection. The earlier shared-helper findings on optional false values, naming strategy checks and repository emulation apply to these drivers too; the order-by helper branches for XML deprecations. This is assertion-level reuse, not independent verification of every driver fixture. Tracker: 2,469 reviewed, 630 unreviewed.

## Ported-test audit: discriminator defaults and attribute driver

Compared four inherited discriminator-default helpers and verified their attribute and XML wrappers; the static PHP suite skips these upstream. Also compared attribute composite identifier ordering and class locator behavior. Assertions are retained. Tracker: 2,479 reviewed, 620 unreviewed.

## Ported-test audit: invalid metadata and attribute transience

Compared attribute transience and invalid-constructor cases, plus shared invalid index, unique constraint and parent-class errors. Verified the first two shared wrappers also in the XML suite; its parent-class error is overridden and remains separately queued. Tracker: 2,486 reviewed, 613 unreviewed.

## Ported-test audit: nested attributes and schemas

Compared the remaining four attribute-driver cases for nested join columns, independent attributes and explicit/implicit schemas. Verified the two schema helpers also run under XML. AttributeDriverTest is fully reviewed. Tracker: 2,492 reviewed, 607 unreviewed.

## Ported-test audit: XML metadata and validation setup

Compared five XML-specific mapping cases for field class names, discriminators, composite identifiers, disabled-validation construction and embeddables. Rust retains the upstream checks. Tracker: 2,497 reviewed, 602 unreviewed.

## Ported-test audit: XML embeddables and cache error

Compared five XML-specific embedded metadata, prefix and second-level cache error tests. Rust retains field, prefix and exception assertions. Tracker: 2,502 reviewed, 597 unreviewed.

## Ported-test audit: XML mapping failures and ordering

Compared five XML-specific identifier, error and default ordering tests. The overridden invalid-entity test checks only the tail of upstream's libxml error message, omitting its prefix and namespace; the ordering tests use PHPUnit-style equality for values where upstream uses assertSame. Tracker: 2,507 reviewed, 592 unreviewed.

## Ported-test audit: remaining XML validation cases

Compared all five remaining XML-specific cases, including every valid and invalid schema provider vector. Enabled-validation error checks retain the decisive invalid-attribute fragment but omit upstream's libxml prefix and element namespace. XmlMappingDriverTest is fully reviewed. Tracker: 2,512 reviewed, 587 unreviewed.

## Ported-test audit: paginator cloning and counting

Compared four functional pagination tests for query cloning, HAVING counts and select-parameter removal. Their parameter, count and exception assertions are retained. Tracker: 2,516 reviewed, 583 unreviewed.

## Ported-test audit: paginator count variants

Compared five paginator cases covering joins, scalar ordering, subquery counts and a custom identifier. Both walker modes are exercised where parameterized. The custom identifier test inspects its inner id instead of invoking the upstream string conversion. Tracker: 2,521 reviewed, 578 unreviewed.

## Ported-test audit: paginator walkers and ordering

Compared five output-walker, cache-reuse and ordered iteration cases. Verified the shared ordering helper checks page count and first field for ascending/descending and limit variants, with both fetch-join settings. Tracker: 2,526 reviewed, 573 unreviewed.

## Ported-test audit: paginator iteration and windows

Compared seven iteration cases across both walker modes and fetch-join combinations, including ordered limit/offset and count-subquery results. Shared helper checks retain upstream's page counts and first-item expectations. Tracker: 2,533 reviewed, 566 unreviewed.

## Ported-test audit: fetch-join ordering

Compared seven paginator fetch-join ordering cases. The two order-by-both success cases pass complete DQL to a Rust helper without appending ASC/DESC to the joined d.name expression, whereas upstream's order helper appends the direction; the descending joined-column ordering is consequently different. Error cases stop on the first expected exception in both suites. Tracker: 2,540 reviewed, 559 unreviewed.

## Ported-test audit: ordered fetch-join windows

Compared seven fetch-join ordered iteration cases; the shared helper executes both walker settings, both directions and the specified windows, retaining page count and first-item assertions. Tracker: 2,547 reviewed, 552 unreviewed.

## Ported-test audit: complex joined ordering

Compared seven regular/fetch join ordering variants and shared helper arguments. Rust retains the upstream checks; the inheritance case named as including an offset inherits upstream's actual limit-only window. Tracker: 2,554 reviewed, 545 unreviewed.

## Ported-test audit: joined pagination and inheritance

Compared five regular-join ordering and class-table inheritance cases. Walker/fetch combinations, window settings and upstream assertions are retained. Tracker: 2,559 reviewed, 540 unreviewed.

## Ported-test audit: offset paginator pages

Compared five reuse, invalid position, first/last page and fetch-join cases. Page counts, navigation, state isolation and expected exception assertions are retained. Tracker: 2,564 reviewed, 535 unreviewed.

## Ported-test audit: remaining functional pagination cases

Compared five remaining window, index-by, subselect and custom-walker cases. The index-by case asserts only length at runtime; the Rust page exposes a list-shaped collection, making sequential indexing a type-level property. PaginationTest is fully reviewed. Tracker: 2,569 reviewed, 530 unreviewed.

## Ported-test audit: repository basics

Compared five repository find, identity, count and result-set mapping cases. Rust retains the value assertions; builder return type is statically represented. Tracker: 2,574 reviewed, 525 unreviewed.

## Ported-test audit: repository classes and magic methods

Compared five repository class, error and lookup cases. testDefaultRepositoryClassName checks class names but omits upstream's isDefaultRepository/isCustomRepository calls and restoring the default on the same configuration; it constructs a second manager for the configured case. Tracker: 2,579 reviewed, 520 unreviewed.

## Ported-test audit: repository association criteria

Compared five association lookup cases using IDs, objects and inverse-side criteria; result and exception checks are retained. Tracker: 2,584 reviewed, 515 unreviewed.

## Ported-test audit: repository field and null criteria

Compared five field, invalid-field, offset and null-IN cases. Result identity, counts and invalid-field error assertions match upstream. Tracker: 2,589 reviewed, 510 unreviewed.

## Ported-test audit: repository ordering and magic calls

Compared five direct and magic find/order cases, including association ordering and limit/offset. Rust retains counts, field values and identity checks. Tracker: 2,594 reviewed, 505 unreviewed.

## Ported-test audit: repository identifiers and single results

Compared five identifier injection, nullable criteria and association single-result cases. Rust retains expected exception fragments, counts, identity and field checks. Tracker: 2,599 reviewed, 500 unreviewed.

## Ported-test audit: repository errors and locking

Compared five invalid field/magic call, ordering and optimistic-lock cases. Rust preserves expected exceptions and result identity; the injection test checks a specific error class rather than upstream's broader ORMException. Tracker: 2,604 reviewed, 495 unreviewed.

## Ported-test audit: null and in-memory criteria

Compared five invalid orientation, null parameter and association criteria cases. Rust preserves query parameter logging and both repository and in-memory matching counts. Tracker: 2,609 reviewed, 490 unreviewed.

## Ported-test audit: repository comparison criteria

Compared five contains, ends-with, equality and greater-than criteria tests. Rust retains each upstream query and expected count. Tracker: 2,614 reviewed, 485 unreviewed.

## Ported-test audit: remaining comparison operators

Compared five repository IN, less-than, inequality and NOT IN tests. Their operands and expected counts are retained. Tracker: 2,619 reviewed, 480 unreviewed.

## Ported-test audit: repository matching and locking

Compared five null-association, prefix, empty, injection and optimistic-lock cases. Rust retains their count, result and exception assertions. Tracker: 2,624 reviewed, 475 unreviewed.

## Ported-test audit: remaining repository locking cases

Compared pessimistic read/write locks without a transaction; both expected exception classes are retained. EntityRepositoryTest is fully reviewed. Tracker: 2,626 reviewed, 473 unreviewed.

## Ported-test audit: metadata overrides and instantiation

Compared five association/attribute override and internal-class instantiation cases, including the serialization helper. Expected cascade, declaring class and instance checks are retained. Tracker: 2,631 reviewed, 468 unreviewed.

## Ported-test audit: metadata serialization and identifiers

Compared five case sensitivity, serialization, discriminator XML and identifier ordering tests. Rust retains the state and metadata checks; reflection class is represented by an optional reflected class. Tracker: 2,636 reviewed, 463 unreviewed.

## Ported-test audit: metadata identifiers and defaults

Compared six identifier ordering/serialization, default names, discriminator deprecation and duplicate association cases. The asserted values and expected mapping exception are retained. Tracker: 2,642 reviewed, 457 unreviewed.

## Ported-test audit: metadata collision errors

Compared six duplicate column, discriminator, association and missing-field cases. Rust retains the expected mapping exception and message checks. Tracker: 2,648 reviewed, 451 unreviewed.

## Ported-test audit: metadata type inference and naming

Compared six nullable, reflection type mapper and naming-strategy tests. Their field, association and table-name checks are retained, including the upstream conditional number type case. Tracker: 2,654 reviewed, 445 unreviewed.

## Ported-test audit: metadata generated names

Compared six naming, sequence-provider, identifier error and temporary-table tests. All four quoted/unquoted schema vectors and expected assertions are retained. Tracker: 2,660 reviewed, 439 unreviewed.

## Ported-test audit: metadata invalid associations and listeners

Compared six null-class deprecation, identifier association, embeddable and listener/cascade error cases. Their assertions and exception messages are retained. Tracker: 2,666 reviewed, 433 unreviewed.

## Ported-test audit: invalid metadata overrides

Compared six override, inverse identifier and embedded lifecycle error cases. Rust retains the upstream values and expected exception messages. Tracker: 2,672 reviewed, 427 unreviewed.

## Ported-test audit: self-referencing joins and callbacks

Compared six join, lifecycle and namespace cases. The self-referencing join test compares name and join column arrays rather than upstream's full JoinTableMapping object, leaving other table properties unchecked. Tracker: 2,678 reviewed, 421 unreviewed.

## Ported-test audit: metadata join defaults and errors

Compared six identifier, default join table, missing mapping, discriminator, orphan removal and sequence cases. The join-table test concatenates owning and inverse columns before comparing them and omits some JoinTableMapping properties, weakening upstream's whole-object comparison. Tracker: 2,684 reviewed, 415 unreviewed.

## Ported-test audit: metadata serialization and identifier setters

Compared six embeddable error, listener/cascade serialization, discriminator and identifier setter cases. Rust retains the upstream assertions. Tracker: 2,690 reviewed, 409 unreviewed.

## Ported-test audit: remaining class metadata cases

Compared six version, composite identifier, sequence, association validation and underscore naming cases; their upstream checks are retained. ClassMetadataTest is fully reviewed. Tracker: 2,696 reviewed, 403 unreviewed.

## Ported-test audit: query builder criteria

Compared six criteria limit, order, predicate and duplicate-parameter cases. DQL parts, parameter values and limit checks are retained. Tracker: 2,702 reviewed, 397 unreviewed.

## Ported-test audit: query builder criteria aliases

Compared six criteria alias and repeated-field parameter cases. Rust retains generated DQL and parameter-value assertions. Two tests labeled subpaths inherit upstream's use of simple fields. Tracker: 2,708 reviewed, 391 unreviewed.

## Ported-test audit: query builder DQL composition

Compared six distinct, FROM, criteria, order and HAVING tests. The shared Rust validation helper, like upstream, obtains both DQL and query and asserts the expected DQL. Tracker: 2,714 reviewed, 385 unreviewed.

## Ported-test audit: query builder predicates and joins

Compared seven AND, IN, nested predicate, join and legacy deprecation cases. The DQL and expected deprecation assertions are retained. Tracker: 2,721 reviewed, 378 unreviewed.

## Ported-test audit: joins and named parameters

Compared seven composite/function join, WHERE and named-parameter cases. DQL, values and explicit types match upstream assertions. Tracker: 2,728 reviewed, 371 unreviewed.

## Ported-test audit: query builder state and delete

Compared seven clone, delete, distinct-state and literal cases. Expected DQL, exceptions and expression counts are retained. Tracker: 2,735 reviewed, 364 unreviewed.

## Ported-test audit: query builder getters

Compared seven alias, entity manager, hint and parameter getter tests. Rust retains upstream's expected values and identity checks. Tracker: 2,742 reviewed, 357 unreviewed.

## Ported-test audit: builder roots and grouping

Compared seven parameter collection, query type, root alias/entity and grouping cases. Values and DQL are retained; query type is statically represented. Tracker: 2,749 reviewed, 350 unreviewed.

## Ported-test audit: builder joins and hints

Compared seven hint, HAVING, inner/left join and legacy order cases; expected DQL and deprecation checks are retained. Tracker: 2,756 reviewed, 343 unreviewed.

## Ported-test audit: legacy ordering and multiple roots

Compared seven legacy order, predicate and multiple-FROM builder cases. Rust preserves deprecation and DQL assertions. Tracker: 2,763 reviewed, 336 unreviewed.

## Ported-test audit: query isolation and composition

Compared seven multi-root, hint, isolation and predicate cases. The isolated-query test checks independent parameter counts but its pointer comparison is between separate Rust stack values, so it does not establish distinct underlying identity like PHP's assertNotSame. Tracker: 2,770 reviewed, 329 unreviewed.

## Ported-test audit: query builder OR, ordering and cloning

Compared seven OR predicate, order, parameter clone and DQL-part rebuilding cases. Rust retains upstream's DQL and parameter checks. Tracker: 2,777 reviewed, 322 unreviewed.

## Ported-test audit: builder resets, cache and selection

Compared seven DQL reset, second-level cache, selection and inferred-parameter cases. Their state, options and DQL assertions are retained. Tracker: 2,784 reviewed, 315 unreviewed.

## Ported-test audit: builder parameter names and selection

Compared seven parameter name coercion, parameter collection, select and delete cases. Rust retains expected values, counts and DQL. Tracker: 2,791 reviewed, 308 unreviewed.

## Ported-test audit: query types and hint provider

Compared seven indexed selects, update, query type, subquery and hint cases, including all five hint provider values and the anonymous upstream type-test body. Assertions are retained. Tracker: 2,798 reviewed, 301 unreviewed.

## Ported-test audit: remaining query builder cases

Compared six remaining update errors, WHERE append and quoted IN literal cases. DQL and exception expectations are retained. QueryBuilderTest is fully reviewed. Tracker: 2,804 reviewed, 295 unreviewed.

## Ported-test audit: simple DQL recognition vectors

Compared 31 complete simple test bodies mechanically: each contains only direct valid/invalid assertions with identical DQL and expected polarity. Inspected both shared helpers: valid DQL is parsed with a null output walker, while invalid DQL must throw a QueryException. This comparison does not independently prove all fixture metadata equivalent. Tracker: 2,835 reviewed, 264 unreviewed.

## Ported-test audit: additional direct DQL vectors

Mechanically compared 65 further complete direct valid/invalid assertion bodies, decoding PHP and Rust string literals and matching both DQL and assertion polarity. The shared parser-helper comparison and fixture limitation above also apply. Tracker: 2,900 reviewed, 199 unreviewed.

## Ported-test audit: remaining DQL recognition cases

Compared the final 16 cases, including namespace-expanded literals, custom function, deprecation and all invalid-DQL provider vectors. The invalid-provider Rust test omits upstream's entity namespace configuration. The sequential invalid-syntax Rust test exercises all four vectors, whereas upstream's first expected exception ends the test. LanguageRecognitionTest is fully reviewed. Tracker: 2,916 reviewed, 183 unreviewed.

## Ported-test audit: direct select SQL vectors

Mechanically compared 110 complete two-argument SQL assertion bodies after decoding literals, matching every DQL and expected SQL string in order. The shared Rust helper generates SQL through a lightweight SQLite-platform test context and compares the full string; upstream disables the query cache and frees the query, operations not exercised by this helper. Fixture metadata has not been independently proven equivalent. Tracker: 3,026 reviewed, 73 unreviewed.

## Ported-test audit: platform-specific SQL and custom types

Compared seven alias, SQLite/PostgreSQL, quoted-column and custom-type SQL tests. Their DQL and expected SQL vectors are retained; platform-specific cases select the corresponding Rust platform. Tracker: 3,033 reviewed, 66 unreviewed.

## Ported-test audit: SQL custom types and subqueries

Compared seven custom type, correlated subquery, four-operator HAVING provider and invalid-query cases. Rust retains expected DQL/SQL and error checks, subject to the shared SQL helper's cache/free limitation. Tracker: 3,040 reviewed, 59 unreviewed.

## Ported-test audit: identity and inheritance SQL

Compared seven identity, custom function and partial-load inheritance cases. Expected SQL, custom function setup, hint values and invalid-query checks are retained. Tracker: 3,047 reviewed, 52 unreviewed.

## Ported-test audit: partial-load inheritance SQL

Compared eight joined and single-table inheritance SQL cases with enabled/disabled partial-load hints. DQL, expected SQL and hint values are retained. Tracker: 3,055 reviewed, 44 unreviewed.

## Ported-test audit: SQL limits, locks and joins

Compared eight inheritance, invalid association, join, limit and lock-hint cases. SQL, allowed limit variants and expected errors are retained. Tracker: 3,063 reviewed, 36 unreviewed.

## Ported-test audit: SQL partial identifiers, locks and quoting

Compared seven inverse-side error, partial identifier, MySQL/Oracle/PostgreSQL lock and quoted-table/join cases. All six quoted join vectors and platform-specific SQL expectations are retained. Tracker: 3,070 reviewed, 29 unreviewed.

## Ported-test audit: inheritance join predicates

Compared seven arithmetic and single-table inheritance join cases, including parameterized ON/WHERE behavior. Rust retains expected DQL, parameter and SQL strings. Tracker: 3,077 reviewed, 22 unreviewed.

## Ported-test audit: SQL string and date functions

Compared seven LIKE, quoted alias, custom function, platform CONCAT and current date/time cases. The custom function test uses an isolated test manager rather than explicitly clearing its registration afterward. Tracker: 3,084 reviewed, 15 unreviewed.

## Ported-test audit: SQL INSTANCE OF and MEMBER OF

Compared eight timestamp, function, INSTANCE OF and MEMBER OF cases. The parameterized INSTANCE OF and three membership tests substitute null values (or null arrays) for upstream metadata/entity objects, preserving expected SQL but not object parameter processing. Tracker: 3,092 reviewed, 7 unreviewed.

## Ported-test audit: remaining SQL generation cases

Compared seven remaining membership, MySQL CONCAT/MOD/TRIM and related SQL cases. The self-referencing membership test substitutes null for the upstream entity parameter, as in the other membership SQL cases. SelectSqlGenerationTest is fully reviewed. Tracker: 3,099 reviewed, 0 unreviewed.

## Audit conclusion: pinned baseline

All 3,099 rows marked ported in the baseline test ledger now have a recorded assertion-level comparison in parity/ported-test-audit.tsv. The status reviewed_with_findings marks a reviewed batch, not a defect on every row. Direct SQL and DQL literal cases were compared mechanically where their entire bodies contained only matching assertions; helpers and substitutions were examined as described above. These are source comparisons, not test executions or proof that every fixture, public API, platform, or behavior is equivalent.

The 70 n/a rows are individually inventoried and categorized in parity/na-test-audit.tsv, with test-declaration locations and the original ledger reasons. Source checks confirmed the named upstream skip, requirement, incomplete, override, or representation condition at the test, its fixture setup, or inherited driver case. Counts: 25 platform conditional, 14 version conditional, 11 optional dependency, 6 driver-specific skip, 4 unconditional upstream skip, 3 native-lazy conditional, 3 Rust representation, 2 discovery/override and 2 upstream incomplete. These categories describe why this checkout omits the tests; platform and extension conditions are not permanent upstream skips and must be revisited in the matching environments. The declaration location is an entry point, not necessarily the guard's location. No excluded platform test was run during this source audit.

The 28 unmapped upstream source files and metadata-cache bridge were reviewed and their remaining work recorded above; 39 pending tests remain listed in parity/doctrine/orm.tsv and assigned in PLAN.md. The source review identifies concrete gaps and follow-up questions rather than establishing equivalence of all mapped code. Implementations, experiments, platform-matrix runs and parity repairs remain future work.
