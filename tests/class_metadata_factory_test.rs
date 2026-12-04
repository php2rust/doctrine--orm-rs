//! Port of `ClassMetadataFactoryTest`. `createEntityManager()` is a
//! `FactoryConfiguration` with the driver, and the event listeners are its
//! hooks; `testAcceptsEntityManagerInterfaceInstances` gives the factory
//! an entity manager. PHPUnit's platform stub is
//! `TestPlatform` (tests/common/platform.rs); `new PostgreSQLPlatform()`
//! is DBAL's.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/ClassMetadataFactoryTest.php

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use php_value::{Thrown, Value, php_array};
use php2rust_doctrine_dbal::driver::BoxFuture;
use php2rust_doctrine_dbal::platforms::{AbstractPlatform, PostgreSQLPlatform};
use php2rust_doctrine_dbal::{Connection, ConnectionOverrides, Exception as DbalException};
use php2rust_doctrine_event_manager::{
    EventArgs, EventListener, EventListenerRegistry, ListenerError,
};
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::event::OnClassMetadataNotFoundEventArgs;
use php2rust_doctrine_orm::events;
use php2rust_doctrine_orm::mapping::class_metadata::{self as cm, ClassMetadata};
use php2rust_doctrine_orm::mapping::driver::AttributeDriver;
use php2rust_doctrine_orm::mapping::{
    ClassMetadataFactory, FactoryConfiguration, mapping_exception,
};
use php2rust_doctrine_persistence::mapping::driver::MappingDriver;
use php2rust_doctrine_persistence::mapping::{
    AbstractClassMetadataFactory, ClassMetadata as PersistenceClassMetadata,
    ClassMetadataFactoryState, ReflectionService, RuntimeReflectionService,
};
use php2rust_doctrine_persistence::php_reflection::{is_a, thrown_is_a};
use platform::TestPlatform;

use crate::{models, orm, platform};

const NS: &str = "Doctrine\\Tests\\ORM\\Mapping\\";
const INVALID_CUSTOM_GENERATOR: &str = "Doctrine\\ORM\\Mapping\\Exception\\InvalidCustomGenerator";
const CMS_USER: &str = "Doctrine\\Tests\\Models\\CMS\\CmsUser";
const CMS_ARTICLE: &str = "Doctrine\\Tests\\Models\\CMS\\CmsArticle";

fn ns(class: &str) -> String {
    format!("{NS}{class}")
}

fn text(error: &Thrown) -> String {
    String::from_utf8_lossy(error.message.as_bytes()).into_owned()
}

/// `Doctrine\Tests\Mocks\MetadataDriverMock`.
struct MetadataDriverMock;

impl MappingDriver for MetadataDriverMock {
    fn load_metadata_for_class(
        &self,
        _class_name: &str,
        _metadata: &dyn PersistenceClassMetadata,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    fn get_all_class_names(&self) -> Result<Vec<String>, Thrown> {
        Ok(Vec::new())
    }

    fn is_transient(&self, _class_name: &str) -> Result<bool, Thrown> {
        Ok(false)
    }
}

/// `createEntityManager()`: the configuration, on a platform that
/// supports identity columns.
fn create_entity_manager(driver: Arc<dyn MappingDriver>) -> FactoryConfiguration {
    models::register();
    FactoryConfiguration::new(driver)
}

fn attribute_driver() -> Arc<dyn MappingDriver> {
    Arc::new(AttributeDriver::new(Vec::<String>::new(), true).unwrap())
}

fn factory(driver: Arc<dyn MappingDriver>) -> ClassMetadataFactory {
    let cmf = ClassMetadataFactory::new();
    cmf.set_entity_manager(create_entity_manager(driver));
    cmf
}

/// `ClassMetadataFactoryTestSubject`: `newClassMetadataInstance()` returns
/// the metadata set for the class.
struct ClassMetadataFactoryTestSubject {
    inner: ClassMetadataFactory,
    state: ClassMetadataFactoryState<ClassMetadata>,
    mock_metadata: Mutex<HashMap<String, Arc<ClassMetadata>>>,
    wakeup_count: AtomicUsize,
    /// `wakeupReflection` is a mocked method (`onlyMethods([...,
    /// 'wakeupReflection'])`): it only counts its calls. The metadata that
    /// `newClassMetadataInstance()` gives is then `createStub(ClassMetadata::class)`:
    /// its `initializeReflection()` does nothing, so it has no reflection
    /// class (and `validateRuntimeMetadata()` skips it).
    mocked_wakeup: bool,
}

impl ClassMetadataFactoryTestSubject {
    fn new() -> Self {
        Self {
            inner: ClassMetadataFactory::new(),
            state: ClassMetadataFactoryState::new(),
            mock_metadata: Mutex::new(HashMap::new()),
            wakeup_count: AtomicUsize::new(0),
            mocked_wakeup: false,
        }
    }

    /// `getMockBuilder(ClassMetadataFactory::class)->onlyMethods(
    /// ['newClassMetadataInstance', 'wakeupReflection'])->getMock()`.
    fn with_mocked_wakeup() -> Self {
        Self {
            mocked_wakeup: true,
            ..Self::new()
        }
    }

    fn set_metadata_for_class(&self, class_name: &str, metadata: Arc<ClassMetadata>) {
        self.mock_metadata
            .lock()
            .unwrap()
            .insert(class_name.to_owned(), metadata);
    }
}

impl AbstractClassMetadataFactory for ClassMetadataFactoryTestSubject {
    type Metadata = ClassMetadata;

    fn factory_state(&self) -> &ClassMetadataFactoryState<ClassMetadata> {
        &self.state
    }

    fn initialize(&self) -> Result<(), Thrown> {
        self.inner.initialize()?;
        self.state.set_initialized(true);
        Ok(())
    }

    fn get_driver(&self) -> Result<Arc<dyn MappingDriver>, Thrown> {
        self.inner.get_driver()
    }

    fn wakeup_reflection(
        &self,
        class: &Arc<ClassMetadata>,
        refl_service: &dyn ReflectionService,
    ) -> Result<(), Thrown> {
        self.wakeup_count.fetch_add(1, Ordering::SeqCst);
        if self.mocked_wakeup {
            return Ok(());
        }
        self.inner.wakeup_reflection(class, refl_service)
    }

    fn initialize_reflection(
        &self,
        class: &Arc<ClassMetadata>,
        refl_service: &dyn ReflectionService,
    ) -> Result<(), Thrown> {
        if self.mocked_wakeup {
            // the stub metadata's initializeReflection()
            return Ok(());
        }
        self.inner.initialize_reflection(class, refl_service)
    }

    fn is_entity(&self, class: &ClassMetadata) -> bool {
        self.inner.is_entity(class)
    }

    fn do_load_metadata(
        &self,
        class: &Arc<ClassMetadata>,
        parent: Option<&Arc<ClassMetadata>>,
        root_entity_found: bool,
        non_superclass_parents: &[String],
    ) -> Result<(), Thrown> {
        self.inner
            .do_load_metadata(class, parent, root_entity_found, non_superclass_parents)
    }

    fn new_class_metadata_instance(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        self.mock_metadata
            .lock()
            .unwrap()
            .get(class_name)
            .cloned()
            .ok_or_else(|| {
                Thrown::new(
                    "InvalidArgumentException",
                    format!("No mock metadata found for class {class_name}."),
                    0,
                )
            })
    }

    fn on_not_found_metadata(
        &self,
        class_name: &str,
    ) -> Result<Option<Arc<ClassMetadata>>, Thrown> {
        self.inner.on_not_found_metadata(class_name)
    }
}

fn create_test_factory() -> ClassMetadataFactoryTestSubject {
    let cmf = ClassMetadataFactoryTestSubject::new();
    cmf.inner
        .set_entity_manager(create_entity_manager(Arc::new(MetadataDriverMock)));
    cmf
}

/// `setUpCmfForPlatform()`.
fn set_up_cmf_for_platform(
    platform: impl AbstractPlatform + Send + Sync + 'static,
    preferences: Vec<(String, i64)>,
) -> ClassMetadataFactoryTestSubject {
    let cmf = ClassMetadataFactoryTestSubject::new();
    let mut configuration = create_entity_manager(Arc::new(MetadataDriverMock));
    configuration.platform =
        php2rust_doctrine_orm::mapping::class_metadata_factory::LazyPlatform::fixed(Arc::new(
            platform,
        ));
    configuration.identity_generation_preferences = preferences;
    cmf.inner.set_entity_manager(configuration);
    cmf
}

/// `createValidClassMetadata()`.
fn create_valid_class_metadata() -> Arc<ClassMetadata> {
    models::register();
    // Self-made metadata
    let cm1 = ClassMetadata::new(ns("TestEntity1"), None, None);
    {
        let mut cm1 = cm1.write();
        cm1.initialize_reflection(&RuntimeReflectionService::new())
            .unwrap();
        cm1.set_primary_table(&php_array! { "name" => "`group`" });
        // Add a mapped field
        cm1.map_field(php_array! { "fieldName" => "name", "type" => "string" })
            .unwrap();
        // Add a mapped field
        cm1.map_field(php_array! { "fieldName" => "id", "type" => "integer", "id" => true })
            .unwrap();
        // and a mapped association
        cm1.map_one_to_one(
            php_array! { "fieldName" => "other", "targetEntity" => "TestEntity1", "mappedBy" => "this" },
        )
        .unwrap();
        // and an association on the owning side
        let join_columns =
            php_array![php_array! { "name" => "other_id", "referencedColumnName" => "id" },];
        cm1.map_one_to_one(php_array! {
            "fieldName" => "association",
            "targetEntity" => "TestEntity1",
            "joinColumns" => join_columns,
        })
        .unwrap();
        // and an id generator type
        cm1.set_id_generator_type(cm::GENERATOR_TYPE_AUTO);
    }
    Arc::new(cm1)
}

fn table_name(class: &ClassMetadata) -> Option<Value> {
    class.read().table.get(&"name".into()).cloned()
}

#[test]
fn testGetMetadataForSingleClass() {
    let cm1 = create_valid_class_metadata();

    // SUT
    let cmf = ClassMetadataFactory::new();
    let mut configuration = create_entity_manager(Arc::new(MetadataDriverMock));
    // A platform that supports sequences.
    configuration.platform =
        php2rust_doctrine_orm::mapping::class_metadata_factory::LazyPlatform::fixed(Arc::new(
            TestPlatform::new(platform::ABSTRACT_PLATFORM).supporting_sequences(true),
        ));
    cmf.set_entity_manager(configuration);
    let name = cm1.read().name.clone();
    cmf.set_metadata_for(&name, Arc::clone(&cm1));

    // Prechecks
    {
        let info = cm1.read();
        assert_eq!(info.parent_classes, [] as [std::string::String; 0]);
        assert_eq!(cm::INHERITANCE_TYPE_NONE, info.inheritance_type);
        assert!(info.has_field("name"));
        assert_eq!(2, info.association_mappings.len());
        assert_eq!(cm::GENERATOR_TYPE_AUTO, info.generator_type);
    }
    assert_eq!(Some(Value::from("group")), table_name(&cm1));

    // Go
    let cm_map1 = cmf.get_metadata_for(&name).unwrap();

    assert!(Arc::ptr_eq(&cm1, &cm_map1));
    assert_eq!(Some(Value::from("group")), table_name(&cm_map1));
    assert_eq!(
        Some(&Value::Bool(true)),
        cm_map1.read().table.get(&"quoted".into())
    );
    assert_eq!(
        cm_map1.read().parent_classes,
        [] as [std::string::String; 0]
    );
    assert!(cm_map1.read().has_field("name"));
}

#[test]
fn testGetMetadataForReturnsLoadedCustomIdGenerator() {
    let cm1 = create_valid_class_metadata();
    {
        let mut info = cm1.write();
        info.set_id_generator_type(cm::GENERATOR_TYPE_CUSTOM);
        info.custom_generator_definition = Some(php_array! { "class" => ns("CustomIdGenerator") });
    }
    let cmf = create_test_factory();
    let name = cm1.read().name.clone();
    cmf.set_metadata_for_class(&name, cm1);

    let actual = cmf.get_metadata_for(&name).unwrap();

    assert_eq!(cm::GENERATOR_TYPE_CUSTOM, actual.read().generator_type);
    // assertInstanceOf(CustomIdGenerator::class, $actual->idGenerator)
    let id_generator = actual.read().id_generator.clone().unwrap();
    assert!(is_a(id_generator.class_name(), &ns("CustomIdGenerator")));
}

#[test]
fn testPostgresSwitchesToIdentityColumnsWhenDbal4IsUsed() {
    let cm = create_valid_class_metadata();
    cm.write().set_id_generator_type(cm::GENERATOR_TYPE_AUTO);
    let cmf = set_up_cmf_for_platform(PostgreSQLPlatform::new(), Vec::new());
    let name = cm.read().name.clone();
    cmf.set_metadata_for_class(&name, cm);

    let metadata = cmf.get_metadata_for(&name).unwrap();

    assert_eq!(cm::GENERATOR_TYPE_IDENTITY, metadata.read().generator_type);
}

#[test]
fn testGetMetadataForThrowsExceptionOnUnknownCustomGeneratorClass() {
    let cm1 = create_valid_class_metadata();
    {
        let mut info = cm1.write();
        info.set_id_generator_type(cm::GENERATOR_TYPE_CUSTOM);
        info.custom_generator_definition = Some(php_array! { "class" => "NotExistingGenerator" });
    }
    let cmf = create_test_factory();
    let name = cm1.read().name.clone();
    cmf.set_metadata_for_class(&name, cm1);

    // InvalidCustomGenerator is an ORMException.
    let error = cmf.get_metadata_for(&name).unwrap_err();
    assert_eq!(INVALID_CUSTOM_GENERATOR, error.class);
}

#[test]
fn testGetMetadataForThrowsExceptionOnMissingCustomGeneratorDefinition() {
    let cm1 = create_valid_class_metadata();
    cm1.write().set_id_generator_type(cm::GENERATOR_TYPE_CUSTOM);
    let cmf = create_test_factory();
    let name = cm1.read().name.clone();
    cmf.set_metadata_for_class(&name, cm1);

    // InvalidCustomGenerator is an ORMException.
    let error = cmf.get_metadata_for(&name).unwrap_err();
    assert_eq!(INVALID_CUSTOM_GENERATOR, error.class);
}

/// `createMock(MappingDriver::class)` with `isTransient()` expected twice.
struct TransientDriverMock {
    calls: Mutex<usize>,
}

impl MappingDriver for TransientDriverMock {
    fn load_metadata_for_class(
        &self,
        _class_name: &str,
        _metadata: &dyn PersistenceClassMetadata,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    fn get_all_class_names(&self) -> Result<Vec<String>, Thrown> {
        Ok(Vec::new())
    }

    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        *self.calls.lock().unwrap() += 1;
        Ok(class_name == CMS_USER)
    }
}

#[test]
fn testIsTransient() {
    let driver = Arc::new(TransientDriverMock {
        calls: Mutex::new(0),
    });
    let cmf = factory(Arc::clone(&driver) as Arc<dyn MappingDriver>);

    assert!(cmf.is_transient(CMS_USER).unwrap());
    assert!(!cmf.is_transient(CMS_ARTICLE).unwrap());
    assert_eq!(2, *driver.calls.lock().unwrap());
}

/// `createStub(Connection::class)` whose `getDatabasePlatform()` throws.
struct BadConnection;

impl ConnectionOverrides for BadConnection {
    fn get_database_platform<'a>(
        &'a self,
        _connection: &'a Connection,
    ) -> Option<
        BoxFuture<'a, Result<&'a (dyn AbstractPlatform + Send + Sync + 'static), DbalException>>,
    > {
        Some(Box::pin(std::future::ready(Err(DbalException::new(
            "Exception",
            "Exception thrown in test when calling getDatabasePlatform",
        )))))
    }
}

/// `createEntityManager($metadataDriver, $conn)`: an entity manager over
/// `conn` with the metadata driver.
fn create_entity_manager_instance(
    metadata_driver: Arc<dyn MappingDriver>,
    conn: Arc<Connection>,
) -> Arc<dyn EntityManagerInterface> {
    orm::entity_manager_with(conn, |config| {
        config.set_metadata_driver_impl(metadata_driver);
    })
}

#[test]
fn testGetAllMetadataWorksWithBadConnection() {
    // DDC-3551
    let conn = crate::stub_connection::stub_connection_with(Arc::new(BadConnection));

    let mock_driver: Arc<dyn MappingDriver> = Arc::new(MetadataDriverMock);
    let em = create_entity_manager_instance(mock_driver, conn);

    let cmf = ClassMetadataFactory::new();
    cmf.set_entity_manager_instance(&em);

    // getting all the metadata should work, even if get DatabasePlatform blows up
    let metadata = cmf.get_all_metadata().unwrap();
    // this will just be an empty array - there was no error
    assert!(metadata.is_empty());
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "the upstream test, assertion by assertion"
)]
fn testQuoteMetadata() {
    const QUOTE: &str = "Doctrine\\Tests\\Models\\Quote\\";
    let cmf = factory(attribute_driver());

    let user_metadata = cmf.get_metadata_for(&format!("{QUOTE}User")).unwrap();
    let phone_metadata = cmf.get_metadata_for(&format!("{QUOTE}Phone")).unwrap();
    let group_metadata = cmf.get_metadata_for(&format!("{QUOTE}Group")).unwrap();
    let address_metadata = cmf.get_metadata_for(&format!("{QUOTE}Address")).unwrap();
    let user_metadata = user_metadata.read();
    let phone_metadata = phone_metadata.read();
    let group_metadata = group_metadata.read();
    let address_metadata = address_metadata.read();

    // Phone Class Metadata
    let number = phone_metadata.field_mappings.get("number").unwrap();
    assert_eq!(Some(true), number.quoted);
    assert_eq!("phone-number", number.column_name);

    let user = phone_metadata.association_mappings.get("user").unwrap();
    assert_eq!(Some(true), user.join_columns[0].quoted);
    assert_eq!("user-id", user.join_columns[0].name);
    assert_eq!("user-id", user.join_columns[0].referenced_column_name);

    // User Group Metadata
    assert_eq!(
        Some(true),
        group_metadata.field_mappings.get("id").unwrap().quoted
    );
    assert_eq!(
        Some(true),
        group_metadata.field_mappings.get("name").unwrap().quoted
    );

    assert_eq!(
        "user-id",
        user_metadata.field_mappings.get("id").unwrap().column_name
    );
    assert_eq!(
        "user-name",
        user_metadata
            .field_mappings
            .get("name")
            .unwrap()
            .column_name
    );

    let user = group_metadata.association_mappings.get("parent").unwrap();
    assert_eq!(Some(true), user.join_columns[0].quoted);
    assert_eq!("parent-id", user.join_columns[0].name);
    assert_eq!("group-id", user.join_columns[0].referenced_column_name);

    // Address Class Metadata
    assert_eq!(
        Some(true),
        address_metadata.field_mappings.get("id").unwrap().quoted
    );
    assert_eq!(
        Some(true),
        address_metadata.field_mappings.get("zip").unwrap().quoted
    );

    assert_eq!(
        "address-id",
        address_metadata
            .field_mappings
            .get("id")
            .unwrap()
            .column_name
    );
    assert_eq!(
        "address-zip",
        address_metadata
            .field_mappings
            .get("zip")
            .unwrap()
            .column_name
    );

    let user = address_metadata.association_mappings.get("user").unwrap();
    assert_eq!(Some(true), user.join_columns[0].quoted);
    assert_eq!("user-id", user.join_columns[0].name);
    assert_eq!("user-id", user.join_columns[0].referenced_column_name);

    // User Class Metadata
    assert_eq!(
        Some(true),
        user_metadata.field_mappings.get("id").unwrap().quoted
    );
    assert_eq!(
        Some(true),
        user_metadata.field_mappings.get("name").unwrap().quoted
    );

    assert_eq!(
        "user-id",
        user_metadata.field_mappings.get("id").unwrap().column_name
    );
    assert_eq!(
        "user-name",
        user_metadata
            .field_mappings
            .get("name")
            .unwrap()
            .column_name
    );

    let groups = user_metadata.association_mappings.get("groups").unwrap();
    let join_table = groups.join_table.as_ref().unwrap();
    assert_eq!(Some(true), join_table.quoted);
    assert_eq!(Some(true), join_table.join_columns[0].quoted);
    assert_eq!("quote-users-groups", join_table.name);
    assert_eq!("user-id", join_table.join_columns[0].name);
    assert_eq!("user-id", join_table.join_columns[0].referenced_column_name);

    assert_eq!(Some(true), join_table.inverse_join_columns[0].quoted);
    assert_eq!("group-id", join_table.inverse_join_columns[0].name);
    assert_eq!(
        "group-id",
        join_table.inverse_join_columns[0].referenced_column_name
    );
}

/// The anonymous `onClassMetadataNotFound` listener of
/// testFallbackLoadingCausesEventTriggeringThatCanModifyFetchedMetadata.
struct FallbackListener {
    metadata: Arc<ClassMetadata>,
    em: std::sync::Weak<dyn EntityManagerInterface>,
}

impl EventListener for FallbackListener {
    fn call(&self, event_name: &str, args: &dyn EventArgs) -> Result<(), ListenerError> {
        assert_eq!(events::ON_CLASS_METADATA_NOT_FOUND, event_name);
        let any: &dyn std::any::Any = args;
        let args = any
            .downcast_ref::<OnClassMetadataNotFoundEventArgs>()
            .unwrap();
        assert!(args.get_found_metadata().is_none());
        assert_eq!("Foo", args.get_class_name());
        assert!(Arc::ptr_eq(
            &self.em.upgrade().unwrap(),
            args.get_object_manager()
        ));

        args.set_found_metadata(Some(Arc::clone(&self.metadata)));
        Ok(())
    }
}

#[test]
fn testFallbackLoadingCausesEventTriggeringThatCanModifyFetchedMetadata() {
    let metadata = Arc::new(ClassMetadata::new("Foo", None, None));
    let cmf = ClassMetadataFactory::new();
    let mock_driver: Arc<dyn MappingDriver> = Arc::new(MetadataDriverMock);
    let em = create_entity_manager_instance(mock_driver, orm::connection());

    cmf.set_entity_manager_instance(&em);

    let listener: Arc<dyn EventListener> = Arc::new(FallbackListener {
        metadata: Arc::clone(&metadata),
        em: Arc::downgrade(&em),
    });
    em.with_event_manager(|evm| {
        evm.add_event_listener(&[events::ON_CLASS_METADATA_NOT_FOUND], listener);
    });

    assert!(Arc::ptr_eq(
        &metadata,
        &cmf.get_metadata_for("Foo").unwrap()
    ));
}

#[test]
fn testInheritsIdGeneratorMappingFromEmbeddable() {
    let cmf = factory(attribute_driver());

    let user_metadata = cmf
        .get_metadata_for("Doctrine\\Tests\\Models\\DDC4006\\DDC4006User")
        .unwrap();

    assert!(user_metadata.read().is_id_generator_identity());
}

#[test]
fn testIdentifierPositionsAreInheritedFromMappedSuperclass() {
    let cmf = factory(attribute_driver());

    let metadata = cmf
        .get_metadata_for("Doctrine\\Tests\\Models\\CompositeIdWithPosition\\CompositeIdEntity")
        .unwrap();
    let metadata = metadata.read();

    assert_eq!(vec!["first", "second", "third"], metadata.identifier);
    assert_eq!(
        vec![("first", 1), ("second", 2), ("third", 3)],
        metadata
            .identifier_positions
            .iter()
            .map(|(name, position)| (name, *position))
            .collect::<Vec<_>>()
    );
}

#[test]
fn testInvalidSubClassCase() {
    let cmf = factory(attribute_driver());

    let error = cmf.get_metadata_for(&ns("Shape")).unwrap_err();

    assert!(thrown_is_a(&error, mapping_exception::CLASS), "{error:?}");
    assert_eq!(
        "Entity class 'Doctrine\\Tests\\ORM\\Mapping\\cube' used in the discriminator map of class 'Doctrine\\Tests\\ORM\\Mapping\\Shape' does not exist.",
        text(&error)
    );
}

#[test]
fn testAcceptsEntityManagerInterfaceInstances() {
    let class_metadata_factory = ClassMetadataFactory::new();

    let entity_manager = orm::entity_manager(orm::connection(), None);
    class_metadata_factory.set_entity_manager_instance(&entity_manager);

    // not really the cleanest way to check it, but we won't add a getter to the CMF just for the sake of testing.
    // (the port's getter stands for the reflection of the private `em` property)
    assert!(Arc::ptr_eq(
        &entity_manager,
        &class_metadata_factory.get_entity_manager().unwrap()
    ));
}

/// DDC-2359: loading metadata from a driver wakes reflection once.
#[test]
fn testIssue() {
    const FOO: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC2359Foo";
    let stub_driver: Arc<dyn MappingDriver> = Arc::new(MetadataDriverMock);
    let stub_metadata = Arc::new(ClassMetadata::new(FOO, None, None));
    // The entity manager stub: its configuration's getMetadataDriverImpl()
    // gives the stub driver, getConnection() a stub connection,
    // getEventManager() a new EventManager.
    let connection =
        crate::stub_connection::stub_connection(crate::stub_connection::Failures::default());
    let entity_manager = create_entity_manager_instance(stub_driver, connection);

    let metadata_factory = ClassMetadataFactoryTestSubject::with_mocked_wakeup();
    metadata_factory.set_metadata_for_class(FOO, Arc::clone(&stub_metadata));

    metadata_factory
        .inner
        .set_entity_manager_instance(&entity_manager);

    assert!(Arc::ptr_eq(
        &stub_metadata,
        &metadata_factory.get_metadata_for(FOO).unwrap()
    ));
    // expects(self::once())->method('wakeupReflection')
    assert_eq!(1, metadata_factory.wakeup_count.load(Ordering::SeqCst));
}
