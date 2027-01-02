//! What a package of extensions, such as gedmo/doctrine-extensions, uses
//! of the ORM: its own elements in an XML mapping, the change set of an
//! entity, the entity manager of a filter, a hydrator that extends a
//! built-in one, and value objects as parameters. No upstream test covers
//! it, and none covers `getDropSchemaSQL()` with a table that the database
//! does not have.
//!
//! Upstream: none (doctrine/orm src/Mapping/Driver/XmlDriver.php, src/UnitOfWork.php, src/Query/Filter/SQLFilter.php, src/Internal/Hydration/AbstractHydrator.php, src/Tools/SchemaTool.php)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Mutex};
use std::{env, fs, process, ptr};

use orm::{CMS_ADDRESS, CMS_GROUP, CMS_MODELS, CMS_USER, cms_user_with, get, s, set};
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::internal::hydration::{
    AbstractHydrator, HydrationContext, register_hydrator_class,
};
use php2rs_doctrine_orm::mapping::ClassMetadataInfo;
use php2rs_doctrine_orm::mapping::driver::{XmlDriver, XmlElement};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query::{
    FilterConstraint, SqlFilter, hydration_mode, register_filter_class,
};
use php2rs_doctrine_orm::tools::schema_tool::SchemaTool;

use crate::orm;
use crate::poison::IgnorePoison;

const SELECT: &str = "SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u ORDER BY u.id";

#[test]
fn xml_children_in_a_namespace() {
    let dir = env::temp_dir().join(format!("extension_points_test_{}", process::id()));
    fs::create_dir_all(&dir).unwrap();
    let xml = r#"<?xml version="1.0"?>
        <doctrine-mapping xmlns="http://doctrine-project.org/schemas/orm/doctrine-mapping"
            xmlns:my="http://example.com/my" xmlns:other="http://example.com/other">
            <entity name="App\Item">
                <field name="title"><my:slug name="a"/><other:slug/><my:tree/></field>
            </entity>
        </doctrine-mapping>"#;
    fs::write(dir.join("App.Item.dcm.xml"), xml).unwrap();
    let paths = vec![dir.to_string_lossy().into_owned()];
    let driver = XmlDriver::create(paths, ".dcm.xml", false);
    let entity = driver.get_element("App\\Item").unwrap();
    fs::remove_dir_all(&dir).unwrap();

    let field = &entity.children_named("field")[0];
    assert!(field.children().is_empty());
    let children = field.children_in("http://example.com/my");
    let names: Vec<_> = children.iter().map(XmlElement::get_name).collect();
    assert_eq!(names, ["slug", "tree"]);
    assert_eq!(children[0].attr("name"), Some("a"));
}

#[tokio::test]
async fn a_change_set_is_replaced() {
    let em = orm::set_up(&CMS_MODELS).await;
    let user = cms_user_with("Guilherme", "gblanco", "developer");
    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    set(&user, "name", "Other");
    let meta = em.get_class_metadata(CMS_USER).unwrap();
    let unit_of_work = em.get_unit_of_work();
    unit_of_work.compute_change_set(&meta, &user).await.unwrap();
    assert_eq!(unit_of_work.get_entity_change_set(&user).len(), 1);

    let changes = php_array! { "status" => php_array! { 0 => "developer", 1 => "admin" } };
    unit_of_work.set_entity_change_set(&user, changes.clone());
    assert_eq!(unit_of_work.get_entity_change_set(&user), changes);
}

/// A filter that keeps the entity manager that it gets.
struct ManagerFilter(Arc<Mutex<Option<Arc<dyn EntityManagerInterface>>>>);

impl FilterConstraint for ManagerFilter {
    fn add_filter_constraint(
        &self,
        filter: &SqlFilter,
        _target_entity: &ClassMetadataInfo,
        _target_table_alias: &str,
    ) -> Result<String, Thrown> {
        *self.0.lock().ignore_poison() = Some(filter.get_entity_manager()?);
        Ok(String::new())
    }
}

#[tokio::test]
async fn a_filter_gives_its_entity_manager() {
    const FILTER: &str = "App\\ManagerFilter";
    let seen = Arc::new(Mutex::new(None));
    let constraint = seen.clone();
    register_filter_class(
        FILTER,
        Arc::new(move |em| SqlFilter::new(em, FILTER, Box::new(ManagerFilter(constraint.clone())))),
    );
    let em = orm::set_up(&CMS_MODELS).await;
    em.get_configuration().add_filter("manager", FILTER);
    em.get_filters().enable("manager").unwrap();
    em.create_query(SELECT)
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap();

    let seen = seen.lock().ignore_poison().take().unwrap();
    assert!(ptr::eq(seen.get_unit_of_work(), em.get_unit_of_work()));
}

/// `class X extends ObjectHydrator`, which notes its calls.
struct ExtendedObjectHydrator(Arc<Mutex<Vec<&'static str>>>);

impl AbstractHydrator for ExtendedObjectHydrator {
    fn class(&self) -> &'static str {
        "App\\ExtendedObjectHydrator"
    }

    fn built_in_mode(&self) -> Option<i64> {
        Some(HYDRATE_OBJECT)
    }

    fn prepare(&mut self, _context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        self.0.lock().ignore_poison().push("prepare");
        Ok(())
    }

    fn cleanup(&mut self, _context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        self.0.lock().ignore_poison().push("cleanup");
        Ok(())
    }

    fn hydrate_all_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        unreachable!("the query uses the built-in mode")
    }
}

#[tokio::test]
async fn a_hydrator_extends_a_built_in_one() {
    // The application gives the mode a name.
    let mode = hydration_mode("extended");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let hydrator_calls = calls.clone();
    register_hydrator_class(
        "App\\ExtendedObjectHydrator",
        Arc::new(move |_| Box::new(ExtendedObjectHydrator(hydrator_calls.clone()))),
    );
    let em = orm::set_up(&CMS_MODELS).await;
    em.get_configuration()
        .add_custom_hydration_mode("extended", "App\\ExtendedObjectHydrator");
    for name in ["one", "two"] {
        em.persist(&cms_user_with(name, name, "developer")).unwrap();
    }
    em.flush().await.unwrap();
    let take = || std::mem::take(&mut *calls.lock().ignore_poison());

    let query = em.create_query(SELECT);
    let users = query.get_result(mode).await.unwrap();
    assert_eq!(orm::list(&users).len(), 2);
    assert_eq!(take(), ["prepare", "cleanup"]);

    let mut users = query.to_iterable(None, mode).await.unwrap();
    assert!(take().is_empty(), "nothing runs before the first value");
    let user = users.next().await.unwrap().unwrap();
    assert_eq!(get(&orm::obj(&user), "username"), s("one"));
    assert_eq!(take(), ["prepare"]);
    // The `break` of a `foreach`.
    drop(users);
    assert_eq!(take(), ["cleanup"]);

    let error = query.get_result(hydration_mode("unknown")).await;
    let error = error.unwrap_err();
    assert_eq!(error.message, "\"unknown\" is an invalid hydration mode.");
}

/// A value object that has no description for reflection.
#[derive(Debug, Clone)]
struct Username(&'static str);

impl PhpObject for Username {
    fn class(&self) -> &'static str {
        "App\\Username"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(PhpString::from(self.0))
    }
}

#[tokio::test]
async fn a_value_object_is_a_criterion() {
    let em = orm::set_up(&CMS_MODELS).await;
    let user = cms_user_with("Guilherme", "gblanco", "developer");
    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    let criteria = php_array! { "username" => Value::new_object(Username("gblanco")) };
    let found = em.get_repository(CMS_USER).unwrap();
    let found = found.find_one_by(&criteria, None).await.unwrap();
    assert!(orm::same(&found.unwrap(), &user));
}

#[tokio::test]
async fn only_deployed_tables_are_dropped() {
    let em = orm::entity_manager(orm::connection(), None);
    let metadata = |classes: &[&str]| -> Vec<_> {
        let classes = classes.iter();
        classes
            .map(|class| em.get_class_metadata(class).unwrap())
            .collect()
    };
    let schema_tool = SchemaTool::new(&em);
    let all = metadata(&[CMS_GROUP, CMS_ADDRESS]);
    let drop_sql = schema_tool.get_drop_schema_sql(&all).await.unwrap();
    assert_eq!(drop_sql, Vec::<String>::new());

    let groups = metadata(&[CMS_GROUP]);
    schema_tool.create_schema(&groups).await.unwrap();
    let drop_sql = schema_tool.get_drop_schema_sql(&all).await.unwrap();
    assert_eq!(drop_sql, ["DROP TABLE cms_groups"]);
}
