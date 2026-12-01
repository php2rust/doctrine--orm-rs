# ORM audit: initial findings

Baseline: 2026-12-01; `feat/remaining-orm-tests`, code commit `0fe25b5`, plan commit `13e9883`. This is an initial audit, not a claim that the complete source and all assertions have been examined.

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
