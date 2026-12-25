# Differences from PHP

This is the complete list of the known differences between `php2rs-doctrine-orm` and
`doctrine/orm` 3.8.0. Each one has its reason, and the test that fixes the behaviour
of the port. "Types" in the last column means that the compiler enforces it.

Review: tests and source compared with the PHP source on 2026-12-24
(`parity/ported-test-audit.tsv`). Approved by the owner on 2026-12-25.
No. 35 is new (2026-12-26) and not yet approved.

| No. | In PHP | In this port | Reason | Test |
|---|---|---|---|---|
| 1 | Every method that reaches the database returns when the work is done | Those methods are `async`: `find()`, `flush()`, `remove()`, `refresh()`, `getReference()`, a query's `getResult()`, the loading methods of a `PersistentCollection` | The DBAL port is asynchronous, so that a program can also use it with an asynchronous driver | `basic_functional_test.rs` |
| 2 | Reading a property of a lazy object, or using a lazy collection, runs a query | The same on a blocking connection, the default. On a connection with the parameter `async` it gives a `LogicException` that names the property; await `initialize_object()` before the read | A property read is not `async` in Rust | `reference_proxy_test.rs`, `sync_collection_test.rs`, `async_connection_test.rs` |
| 3 | Lifecycle callbacks and listeners may call the entity manager | They may, through its synchronous interface, on a blocking connection. On a connection with the parameter `async` a query in a listener gives a `LogicException`: do it before or after the call that runs the listener | An event listener is a synchronous function | `ddc2602_test.rs`, `gh10869_test.rs` |
| 4 | Before PHP 8.4, or when native lazy objects are off, the ORM generates proxy classes | There are only native lazy objects. `enableNativeLazyObjects(false)` triggers its deprecation, and creating an entity manager then fails; `orm:generate-proxies` does nothing, as in PHP with native lazy objects | A Rust program cannot make a class at run time | `proxy_factory_test.rs`, `configuration_test.rs` |
| 5 | `Proxy\Autoloader::register()` loads proxy files | Only `resolveFile()` exists | No PHP file is loaded | `autoloader_test.rs` |
| 6 | An entity is an object of a PHP class, with its methods | An entity is an `EntityObject` of a declared class. Its methods, constructor, callbacks and property hooks are Rust functions registered for the class (`register_method()`, `register_property_hooks()`) | A Rust program has no PHP classes; the converter writes these registrations | `lifecycle_callback_test.rs`, `property_hooks_test.rs` |
| 7 | Mapping attributes are read from the class with reflection | They are registered for the class (`mapping::attributes`) | Rust keeps no attributes at run time | `attribute_driver_test.rs` |
| 8 | A class that is named in the configuration is made with `new $class()`: DQL functions, filters, repositories, hydrators, identifier generators, `NEW` objects | The constructor is registered under the class name; a name that is not registered is an unknown class | Rust cannot make an object from a class name | `custom_functions_test.rs`, `custom_id_generator_instance_test.rs`, `new_operator_test.rs` |
| 9 | A custom repository class inherits `EntityRepository` | It is an `EntityRepository` that knows its class name; its methods are registered and called with `call()` | Rust has no class inheritance | `entity_repository_test.rs`, `default_repository_factory_test.rs` |
| 10 | `EntityManagerDecorator`, `SQLFilter`, the walkers and the hydrators are abstract classes | They are traits, or structs that hold one, with the same methods to override | Rust has no class inheritance | `gh7869_test.rs`, `sql_filter_test.rs` |
| 11 | The persisters and their cached versions are classes that inherit each other | One type each, which knows which class it is (`kind()`, `get_class_name()`) | Same reason | `basic_entity_persister_type_value_sql_test.rs`, `read_write_cached_entity_persister_test.rs` |
| 12 | The lifecycle event arguments are one class for each event | One type that knows its class name; `PreUpdateEventArgs` is a type of its own | The classes differ only in their name | `entity_listeners_test.rs` |
| 13 | A value of a wrong type for a typed parameter is a `TypeError` | It does not compile. Where the port gives a `TypeError`, the text has no ", called in ... on line N" | Rust checks types when it compiles | Types |
| 14 | A method with a variable number of arguments refuses named arguments | It takes a `Vec`, so there is nothing to refuse | Rust has no named arguments | Types |
| 15 | Optional arguments are left out, and setters return `$this` | `Option`, or a second method such as `find_with_lock()`; query setters return `&Self` | Rust has no optional arguments | Types |
| 16 | `assert()` can be turned on | Assertions are off, as in PHP in production | The port follows the production settings | No test |
| 17 | Object ids in messages and dumps are small numbers | They are the address of the object | Rust has no object ids | `debug_unit_of_work_listener_test.rs` |
| 18 | A deprecation names the file and line of the caller, and an error handler may throw | The message has `native code:0`, and what the handler throws is dropped | The caller is not known at run time | No test |
| 19 | `DatabaseDriver` reads the tables when they are first needed | `DatabaseDriver::new()` is `async` and reads the list of tables at once; later changes of the database are not seen | The methods of a mapping driver are synchronous | `database_driver_test.rs` |
| 20 | `ResolveTargetEntityListener` and `AttachEntityListenersListener` are added to the event manager | They are added to the metadata factory (`subscribe()`) | The factory calls them while it builds the metadata | `resolve_target_entity_listener_test.rs`, `attach_entity_listeners_listener_test.rs` |
| 21 | Metadata in a cache is serialized | The memory pool keeps a copy of the Rust value. Metadata that is unserialized gets the default naming strategy and type mapper | The metadata hold Rust objects | `class_metadata_factory_test.rs` |
| 22 | The query cache stores the serialized result of the parser | The pool shares the result in memory. `ParserResult::serialize()` gives the bytes of PHP | It is faster and the results are the same | `parser_result_serialization_test.rs` |
| 23 | A DQL function or tree walker changes the objects of the syntax tree | It gets the statement as `&mut`. `Node::__toString()` and `dump()` do not exist | Rust has no shared objects that change without a lock | `custom_tree_walkers_test.rs` |
| 24 | A query builder can be a value inside an expression, such as `exists($qb)` | `to_value()` gives the DQL at that moment | A builder is not a PHP value here | `expr_test.rs` |
| 25 | A query shares its parameter objects with the builder | `getQuery()` copies them | Parameters are values here | `query_builder_test.rs` |
| 26 | A result is read from the database row by row | The rows are fetched first; `toIterable()` then makes each object when it is asked for | The drivers of the DBAL port give all rows | `query_iterable_test.rs` |
| 27 | `toIterable()` that is left early runs its cleanup | The same, without the deferred eager loads | Rust cannot wait for the database when a value is dropped | `query_iterable_test.rs` |
| 29 | `ORMSetup` picks APCu, Memcached or Redis outside dev mode | With the `apcu` feature a table in the memory of the process, else a memory pool. Pass another pool to use one | The port has no client for these servers | `orm_setup_test.rs` |
| 30 | A second-level cache entry goes through `serialize()` | The pool in memory keeps a copy. A lock's name comes from a counter in place of `uniqid()` | The entries are Rust values | `default_region_test.rs`, `file_lock_region_test.rs` |
| 31 | `SchemaTool` changes the schema filter of the connection for a moment to see its own tables | It reads the tables that the filter leaves out one by one; the SQL is the same | The configuration of the connection is shared and stays as it is | `gh7875_test.rs` |
| 32 | A `postGenerateSchemaTable` listener that calls `setSchema()` with a clone loses the foreign keys (`useSchemaEditorApi` off): they go to the old table objects | The foreign keys are added to the table of that name | Rust values have no object identity, so the port cannot tell a clone from the same tables | No test |
| 33 | `Debug::dump()` numbers objects by their handle, and `strip_tags()` knows PHP blocks | The objects are numbered from 1 in the order of the dump; only plain tags are removed | Rust has no object handles | `debug_test.rs` |
| 34 | The console commands are always there | They need the `console` feature, and a Tokio runtime with more than one thread | They bring in the console port, which a web program does not need | `console_runner_test.rs` |
| 35 | `setSecondLevelCacheEnabled(true)` gives a `LogicException` when the package `doctrine/orm-plugin-second-level-cache` is not installed | The second-level cache is always there | The crate contains the cache; there is no package to install | `configuration_test.rs` |
