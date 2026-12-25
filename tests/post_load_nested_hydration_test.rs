//! The static closures of `HookedObjectHydrator` are thread-local (each
//! test runs on its own thread). What a listener or a hook loads, it loads
//! at once (PLAN.md, D1); a custom hydration mode is a number here.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/PostLoadNestedHydrationTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use extended_hydrator::HydratorDouble;
use orm::*;
use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::event::LifecycleEventArgs;
use php2rs_doctrine_orm::events;
use php2rs_doctrine_orm::internal::hydration::{
    AbstractHydrator, HydrationContext, register_hydrator_class,
};
use php2rs_doctrine_orm::mapping::ordered_map::OrderedMap;
use php2rs_doctrine_orm::native_query::NativeQuery;
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;
use php2rs_doctrine_orm::query::context::{HYDRATE_ARRAY, HYDRATE_OBJECT, HYDRATE_SINGLE_SCALAR};
use php2rs_doctrine_orm::query::{Query, ResultSetMappingBuilder};
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::unit_of_work::Hints;
use php2rs_doctrine_orm::utility::to_text;
use slc_functional::{CACHE_MODELS, TRAVEL, TRAVELER, add_travel, travel, traveler};

use crate::poison::IgnorePoison;
use crate::{extended_hydrator, orm, slc_functional};

/// `'postload-hooked'`.
const HOOKED_HYDRATOR: i64 = 71;
/// `'postload-row-completing'`.
const ROW_COMPLETING_HYDRATOR: i64 = 72;
const FETCH_EAGER: i64 = 3;

type Hook = Arc<dyn Fn() -> Result<(), Thrown>>;
type OnPostLoad = Arc<dyn Fn(&Object) -> Result<(), Thrown> + Send + Sync>;

thread_local! {
    /// `HookedObjectHydrator::$afterRow`.
    static AFTER_ROW: RefCell<Option<Hook>> = const { RefCell::new(None) };
    /// `HookedObjectHydrator::$onCleanup`.
    static ON_CLEANUP: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

fn run_hook(hook: Option<Hook>) -> Result<(), Thrown> {
    hook.map_or(Ok(()), |hook| hook())
}

/// `HookedObjectHydrator`.
fn hooked_object_hydrator() -> HydratorDouble {
    HydratorDouble::new(HYDRATE_OBJECT)
        .on_hydrated_row(|_| run_hook(AFTER_ROW.with_borrow(Clone::clone)))
        .on_cleanup(|| run_hook(ON_CLEANUP.with_borrow(Clone::clone)))
}

fn after_row(hook: impl Fn() -> Result<(), Thrown> + 'static) {
    AFTER_ROW.set(Some(Arc::new(hook)));
}

/// `RowCompletingHydrator`.
struct RowCompletingHydrator;

impl AbstractHydrator for RowCompletingHydrator {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Functional\\RowCompletingHydrator"
    }

    fn hydrate_all_data(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        self.hydrate_all_rows(context)?;
        Ok(Value::Array(context.take_result()))
    }

    fn hydrate_row(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
        row: &PhpArray,
    ) -> Result<(), Thrown> {
        let values: Vec<Value> = row.values().cloned().collect();
        let data = php_array! { "id" => values[0].clone(), "name" => values[1].clone() };
        let em = context.em.clone();
        let uow = em.get_unit_of_work();
        let mut hints = Hints::default();
        let group = run_now(uow.create_entity(CMS_GROUP, data, &mut hints))?;
        context
            .state
            .hydration_result
            .push(Value::Object(group))
            .unwrap();
        uow.hydration_complete()
    }
}

/// The `postLoad()` method of the test case.
#[derive(Default)]
struct PostLoads {
    post_loaded: Mutex<Vec<Object>>,
    on_post_load: Mutex<Option<OnPostLoad>>,
}

impl EventListener for PostLoads {
    fn call(&self, _event_name: &str, args: &dyn EventArgs) -> Result<(), ListenerError> {
        let entity = (args as &dyn Any)
            .downcast_ref::<LifecycleEventArgs>()
            .expect("PostLoadEventArgs")
            .get_object()
            .clone();
        self.post_loaded.lock().ignore_poison().push(entity.clone());

        let on_post_load = self.on_post_load.lock().ignore_poison().clone();
        if let Some(on_post_load) = on_post_load {
            on_post_load(&entity)?;
        }
        Ok(())
    }
}

impl PostLoads {
    fn all(&self) -> Vec<Object> {
        self.post_loaded.lock().ignore_poison().clone()
    }

    /// `postLoadedOf($className)`.
    fn of(&self, class: &str) -> Vec<Object> {
        let mut entities = self.all();
        entities.retain(|entity| entity.instance_of(class));
        entities
    }

    fn contains(&self, entity: &Object) -> bool {
        self.all().iter().any(|loaded| same(loaded, entity))
    }

    fn clear(&self) {
        self.post_loaded.lock().ignore_poison().clear();
    }

    /// `$this->onPostLoad = ...`.
    fn on(&self, on_post_load: impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + 'static) {
        *self.on_post_load.lock().ignore_poison() = Some(Arc::new(on_post_load));
    }

    /// `$this->onPostLoad = null`.
    fn off(&self) {
        *self.on_post_load.lock().ignore_poison() = None;
    }
}

struct TestCase {
    em: Arc<dyn EntityManagerInterface>,
    user_ids: Vec<Value>,
    post_loads: Arc<PostLoads>,
}

fn runtime(message: &str) -> Thrown {
    Thrown::new("RuntimeException", message, 0)
}

async fn set_up() -> TestCase {
    let classes: Vec<&str> = CMS_MODELS.into_iter().chain(CACHE_MODELS).collect();
    let em = orm::set_up(&classes).await;
    let mut user_ids = Vec::new();
    for i in 1..=3 {
        let user = cms_user_with(&format!("User {i}"), &format!("user{i}"), "active");
        set_address(&user, &cms_address("Germany", &format!("5311{i}"), "Bonn"));

        for k in 1..=2 {
            add_phonenumber(&user, &cms_phonenumber(&format!("{i}00{k}")));

            let group = cms_group(&format!("Group {i}-{k}"));
            add_group(&user, &group);
            em.persist(&group).unwrap();
        }

        em.persist(&user).unwrap();
        em.flush().await.unwrap();

        user_ids.push(get(&user, "id"));
    }

    em.clear().unwrap();

    let hooked = "Doctrine\\Tests\\ORM\\Functional\\HookedObjectHydrator";
    register_hydrator_class(hooked, Arc::new(|_| Box::new(hooked_object_hydrator())));
    em.get_configuration()
        .add_custom_hydration_mode(&HOOKED_HYDRATOR.to_string(), hooked);
    let post_loads = Arc::new(PostLoads::default());
    let listener: Arc<dyn EventListener> = post_loads.clone();
    em.get_event_manager()
        .add_event_listener(&[events::POST_LOAD], listener);
    TestCase {
        em,
        user_ids,
        post_loads,
    }
}

/// `count($collection)`, `$collection->first()` and so on, in a listener.
fn now<T>(future: impl Future<Output = T>) -> T {
    run_now(async { Ok(future.await) }).unwrap()
}

fn remove_first(entity: &Object, field: &str) {
    let first = now(elements(entity, field)).remove(0);
    now(remove_element(entity, field, &first));
}

fn persistent_collection(entity: &Object, field: &str) -> Arc<PersistentCollection> {
    PersistentCollection::from_value(&get(entity, field)).expect("a PersistentCollection")
}

fn objects(result: &Value) -> Vec<Object> {
    list(result).iter().map(obj).collect()
}

/// `$entity->$field` counted in each postLoad of a class.
fn count_in_post_load(
    t: &TestCase,
    class: &'static str,
    field: &'static str,
) -> Arc<Mutex<Vec<usize>>> {
    let counts = Arc::new(Mutex::new(Vec::new()));
    let seen = counts.clone();
    t.post_loads.on(move |entity| {
        if entity.instance_of(class) {
            let count = now(count_of(entity, field));
            seen.lock().ignore_poison().push(count);
        }
        Ok(())
    });
    counts
}

impl TestCase {
    /// Travelers do not cause a nested load per row, which would trigger the
    /// eager batch load early.
    async fn load_travelers(&self) {
        for i in 1..=3 {
            let traveler = traveler(&format!("Traveler {i}"));
            add_travel(&traveler, &travel(&traveler));
            add_travel(&traveler, &travel(&traveler));

            self.em.persist(&traveler).unwrap();
        }

        self.em.flush().await.unwrap();
        self.em.clear().unwrap();
    }

    fn eager_travels_query(&self) -> Query {
        let query = self
            .em
            .create_query(&format!("SELECT t FROM {TRAVELER} t ORDER BY t.id"));
        query.set_fetch_mode(TRAVELER, "travels", FETCH_EAGER);
        query
    }

    fn eager_travels_native_query(&self) -> NativeQuery {
        let mut rsm = ResultSetMappingBuilder::new(&self.em, None);
        rsm.add_root_entity_from_class_metadata(TRAVELER, "t", &OrderedMap::default(), None)
            .unwrap();
        let select = rsm.generate_select_clause(&PhpArray::new()).unwrap();

        let query = self
            .em
            .create_native_query(
                &format!("SELECT {select} FROM cache_traveler t ORDER BY t.id"),
                rsm.into_result_set_mapping(),
            )
            .unwrap();
        query.set_fetch_mode(TRAVELER, "travels", FETCH_EAGER);
        query
    }

    fn eager_phonenumbers_query(&self) -> Query {
        let query = self.hooked_query();
        query.set_fetch_mode(CMS_USER, "phonenumbers", FETCH_EAGER);
        query
    }

    fn hooked_query(&self) -> Query {
        self.em
            .create_query(&format!("SELECT u FROM {CMS_USER} u ORDER BY u.id"))
    }

    async fn find_group(&self, name: &str) -> Object {
        self.em
            .get_repository(CMS_GROUP)
            .unwrap()
            .find_one_by(&php_array! { "name" => name }, None)
            .await
            .unwrap()
            .unwrap()
    }

    async fn assert_hydration_fails(&self, message: &str) {
        let e = self
            .hooked_query()
            .get_result(HOOKED_HYDRATOR)
            .await
            .expect_err("Expected hydration to fail");
        assert_eq!("RuntimeException", e.class);
        assert_eq!(message, orm::message(&e));
    }

    /// Asserts that each given user received postLoad once and nothing is
    /// left over for the next load, which also has to fire its own postLoad
    /// right away.
    async fn assert_tracking_is_intact(&self, user_ids: &[Value]) {
        AFTER_ROW.set(None);
        ON_CLEANUP.set(None);

        let loaded: Vec<Value> = self
            .post_loads
            .of(CMS_USER)
            .iter()
            .map(|user| get(user, "id"))
            .collect();
        assert_eq!(user_ids, loaded);

        self.post_loads.clear();

        let group = self.find_group("Group 3-2").await;

        assert_only(&group, &self.post_loads);
    }

    async fn count_rows(&self, table: &str) -> String {
        to_text(&fetch_one(&*self.em, &format!("SELECT COUNT(*) FROM {table}")).await)
    }
}

/// `assertSame([$entity], $this->postLoaded)`.
fn assert_only(entity: &Object, post_loads: &PostLoads) {
    let loaded = post_loads.all();
    assert_eq!(1, loaded.len());
    assert!(same(entity, &loaded[0]));
}

#[tokio::test]
async fn testRemovalFromEagerBatchedOneToManyInPostLoadIsPersisted() {
    let t = set_up().await;
    t.load_travelers().await;

    t.post_loads.on(|entity| {
        if entity.instance_of(TRAVELER) {
            remove_first(entity, "travels");
        }
        Ok(())
    });

    let travelers = objects(
        &t.eager_travels_query()
            .get_result(HYDRATE_OBJECT)
            .await
            .unwrap(),
    );

    assert_eq!(3, travelers.len());

    for traveler in &travelers {
        assert_eq!(1, count_of(traveler, "travels").await);
        assert!(persistent_collection(traveler, "travels").is_dirty());
    }

    t.em.flush().await.unwrap();

    assert_eq!("3", t.count_rows("cache_travel").await);
}

#[tokio::test]
async fn testReadingEagerBatchedOneToManyInPostLoadDoesNotDuplicateItems() {
    let t = set_up().await;
    t.load_travelers().await;

    let counts = count_in_post_load(&t, TRAVELER, "travels");

    let travelers = objects(
        &t.eager_travels_query()
            .get_result(HYDRATE_OBJECT)
            .await
            .unwrap(),
    );

    assert_eq!([2, 2, 2], counts.lock().ignore_poison()[..]);
    assert_eq!(3, travelers.len());
    for traveler in &travelers {
        assert_eq!(2, count_of(traveler, "travels").await);
    }
}

#[tokio::test]
async fn testEagerBatchedEntitiesReceivePostLoadAfterCollectionsAreBuilt() {
    let t = set_up().await;
    t.load_travelers().await;

    let in_collection = Arc::new(Mutex::new(Vec::new()));
    let seen = in_collection.clone();
    t.post_loads.on(move |entity| {
        if entity.instance_of(TRAVEL) {
            let traveler = get_object(entity, "traveler").unwrap();
            let collection = persistent_collection(&traveler, "travels");
            seen.lock().ignore_poison().push(
                collection.is_initialized()
                    && !collection.is_dirty()
                    && now(contains(&traveler, "travels", entity)),
            );
        }
        Ok(())
    });

    t.eager_travels_query()
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap();

    assert_eq!([true; 6], in_collection.lock().ignore_poison()[..]);
}

#[tokio::test]
async fn testRemovalFromFetchJoinedCollectionInPostLoadIsPersistedDespiteNestedLoadPerRow() {
    let t = set_up().await;
    t.post_loads.on(|entity| {
        if entity.instance_of(CMS_USER) {
            remove_first(entity, "groups");
        }
        Ok(())
    });

    let users =
        t.em.create_query(&format!(
            "SELECT u, g FROM {CMS_USER} u JOIN u.groups g ORDER BY u.id, g.id"
        ))
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap();
    let users = objects(&users);

    assert_eq!(3, users.len());

    for user in &users {
        assert_eq!(1, count_of(user, "groups").await);
        assert!(persistent_collection(user, "groups").is_dirty());
    }

    t.em.flush().await.unwrap();

    assert_eq!("3", t.count_rows("cms_users_groups").await);
}

#[tokio::test]
async fn testEveryEntityOfNestedLoadsReceivesPostLoadOnce() {
    let t = set_up().await;
    t.eager_phonenumbers_query()
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap();

    assert_eq!(3, t.post_loads.of(CMS_USER).len());
    assert_eq!(3, t.post_loads.of(CMS_ADDRESS).len());
    assert_eq!(6, t.post_loads.of(CMS_PHONENUMBER).len());
}

#[tokio::test]
async fn testPostLoadOrderOfNestedLoadsIsKept() {
    let t = set_up().await;
    t.eager_phonenumbers_query()
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap();

    let loaded = t.post_loads.all();
    let classes: Vec<&str> = loaded.iter().map(|entity| entity.class()).collect();
    let row = [CMS_ADDRESS, CMS_PHONENUMBER, CMS_PHONENUMBER, CMS_USER];
    assert_eq!([row, row, row].concat(), classes);
}

#[tokio::test]
async fn testEntityLoadedInPostLoadListenerReceivesPostLoadBeforeTheLoadReturns() {
    let t = set_up().await;
    let fired_before_return = Arc::new(Mutex::new(Vec::new()));
    let (seen, em) = (fired_before_return.clone(), t.em.clone());
    let post_loads = Arc::downgrade(&t.post_loads);
    t.post_loads.on(move |entity| {
        if !entity.instance_of(CMS_USER) {
            return Ok(());
        }

        let repository = em.get_repository(CMS_PHONENUMBER)?;
        let criteria = php_array! { "user" => Value::Object(entity.clone()) };
        let phonenumber = run_now(repository.find_one_by(&criteria, None))?.unwrap();

        let loaded = post_loads.upgrade().unwrap().all();
        seen.lock()
            .ignore_poison()
            .push(same(loaded.last().unwrap(), &phonenumber));
        Ok(())
    });

    t.hooked_query().get_result(HYDRATE_OBJECT).await.unwrap();

    assert_eq!([true; 3], fired_before_return.lock().ignore_poison()[..]);
    assert_eq!(3, t.post_loads.of(CMS_USER).len());
}

#[tokio::test]
async fn testArrayHydrationDuringObjectHydrationDoesNotFirePostLoadOfOuterHydration() {
    let t = set_up().await;
    let fired_during_hydration = Arc::new(Mutex::new(Vec::new()));

    let (seen, em) = (fired_during_hydration.clone(), t.em.clone());
    let post_loads = t.post_loads.clone();
    after_row(move || {
        for (dql, mode) in [
            (format!("SELECT u.id FROM {CMS_USER} u"), HYDRATE_ARRAY),
            (format!("SELECT g FROM {CMS_GROUP} g"), HYDRATE_ARRAY),
            (
                format!("SELECT COUNT(u.id) FROM {CMS_USER} u"),
                HYDRATE_SINGLE_SCALAR,
            ),
        ] {
            run_now(em.create_query(&dql).get_result(mode))?;
        }

        seen.lock()
            .ignore_poison()
            .push(post_loads.of(CMS_USER).len());
        Ok(())
    });

    t.hooked_query().get_result(HOOKED_HYDRATOR).await.unwrap();

    assert_eq!([0, 0, 0], fired_during_hydration.lock().ignore_poison()[..]);
    assert_eq!(3, t.post_loads.of(CMS_USER).len());
}

#[tokio::test]
async fn testIterationFiresPostLoadForEachRowBeforeItIsYielded() {
    let t = set_up().await;
    let query = t.hooked_query();

    let mut users = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    while let Some(user) = users.next().await {
        assert!(t.post_loads.contains(&obj(&user.unwrap())));
    }

    assert_eq!(3, t.post_loads.of(CMS_USER).len());
}

#[tokio::test]
async fn testIterationFiresPostLoadOfEntitiesLoadedLaterInTheRowBeforeItIsYielded() {
    let t = set_up().await;
    let query = t.em.create_query(&format!(
        "SELECT p, u FROM {CMS_PHONENUMBER} p JOIN p.user u ORDER BY p.phonenumber"
    ));

    let mut phonenumbers = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    while let Some(phonenumber) = phonenumbers.next().await {
        let user = get_object(&obj(&phonenumber.unwrap()), "user").unwrap();
        assert!(t.post_loads.contains(&user));
        let address = get_object(&user, "address").unwrap();
        assert!(t.post_loads.contains(&address));
    }
}

#[tokio::test]
async fn testIterationFiresPostLoadBeforeYieldForCustomHydratorCompletingItsRows() {
    let t = set_up().await;
    let class = RowCompletingHydrator.class();
    register_hydrator_class(class, Arc::new(|_| Box::new(RowCompletingHydrator)));
    t.em.get_configuration()
        .add_custom_hydration_mode(&ROW_COMPLETING_HYDRATOR.to_string(), class);

    let query =
        t.em.create_query(&format!("SELECT g FROM {CMS_GROUP} g ORDER BY g.id"));

    let mut groups = query
        .to_iterable(None, ROW_COMPLETING_HYDRATOR)
        .await
        .unwrap();
    let mut count = 0;
    while let Some(group) = groups.next().await {
        assert!(t.post_loads.contains(&obj(&group.unwrap())));
        count += 1;
    }
    assert_eq!(6, count);
}

#[tokio::test]
async fn testEntityLoadedInsideIterationLoopReceivesPostLoadBeforeTheLoadReturns() {
    let t = set_up().await;
    let query = t.hooked_query();

    let mut users = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    while let Some(user) = users.next().await {
        user.unwrap();
        let group = t.find_group("Group 1-1").await;

        assert!(t.post_loads.contains(&group));

        t.em.clear().unwrap(); // common batch processing pattern, must not disturb the iteration
        t.post_loads.clear();
    }
}

#[tokio::test]
async fn testIterationAbandonedBeforeItsEndDoesNotDeferLaterPostLoads() {
    let t = set_up().await;
    let query = t.hooked_query();
    let mut generator = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();

    generator.next().await.unwrap().unwrap();

    let group = t.find_group("Group 1-1").await;

    assert!(
        t.post_loads.contains(&group),
        "Iteration is suspended, but not finished"
    );

    drop(generator);

    let group = t.find_group("Group 2-1").await;

    assert!(t.post_loads.contains(&group), "Iteration was destroyed");
}

#[tokio::test]
async fn testNativeQueryIterationFiresPostLoadForEachRowAfterEagerCollectionsAreLoaded() {
    let t = set_up().await;
    t.load_travelers().await;

    let counts = count_in_post_load(&t, TRAVELER, "travels");

    let query = t.eager_travels_native_query();
    let mut travelers = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    while let Some(traveler) = travelers.next().await {
        assert!(t.post_loads.contains(&obj(&traveler.unwrap())));
    }

    assert_eq!([2, 2, 2], counts.lock().ignore_poison()[..]);
}

#[tokio::test]
async fn testNativeQueryIterationDoesNotDuplicateEagerItemsAccessedInTheLoop() {
    let t = set_up().await;
    t.load_travelers().await;

    let mut travelers = Vec::new();
    let query = t.eager_travels_native_query();
    let mut iterable = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    while let Some(traveler) = iterable.next().await {
        let traveler = obj(&traveler.unwrap());
        assert_eq!(2, count_of(&traveler, "travels").await);

        travelers.push(traveler);
    }

    assert_eq!(3, travelers.len());
    for traveler in &travelers {
        assert_eq!(2, count_of(traveler, "travels").await);
    }
}

/// `$rows++` in `$afterRow`, and what happens in row `$rows`.
fn after_each_row(hook: impl Fn(usize) -> Result<(), Thrown> + 'static) {
    let rows = std::cell::Cell::new(0);
    after_row(move || {
        rows.set(rows.get() + 1);
        hook(rows.get())
    });
}

#[tokio::test]
async fn testExceptionDuringHydrationFiresPostLoadOfAlreadyHydratedEntitiesAndKeepsTrackingIntact()
{
    let t = set_up().await;
    after_each_row(|row| {
        if row == 2 {
            return Err(runtime("hydration failed"));
        }
        Ok(())
    });

    t.assert_hydration_fails("hydration failed").await;
    t.assert_tracking_is_intact(&t.user_ids[..2]).await;
}

#[tokio::test]
async fn testExceptionDuringNestedLoadThatIsCaughtDoesNotEndOuterHydration() {
    let t = set_up().await;
    let fired_during_hydration = Arc::new(Mutex::new(Vec::new()));
    let nested = std::cell::Cell::new(false);
    let (seen, em) = (fired_during_hydration.clone(), t.em.clone());
    let post_loads = t.post_loads.clone();
    after_row(move || {
        if nested.get() {
            return Err(runtime("nested load failed"));
        }

        nested.set(true);

        let query = em.create_query(&format!("SELECT g FROM {CMS_GROUP} g"));
        let e =
            run_now(query.get_result(HOOKED_HYDRATOR)).expect_err("Expected nested load to fail");
        assert_eq!("nested load failed", orm::message(&e));

        nested.set(false);
        seen.lock().ignore_poison().push(post_loads.all().len());
        Ok(())
    });

    t.hooked_query().get_result(HOOKED_HYDRATOR).await.unwrap();

    assert_eq!([0, 0, 0], fired_during_hydration.lock().ignore_poison()[..]);
    assert_eq!(3, t.post_loads.of(CMS_USER).len());
}

#[tokio::test]
async fn testExceptionInCleanupFiresPostLoadAndKeepsTrackingIntact() {
    let t = set_up().await;
    ON_CLEANUP.set(Some(Arc::new(|| Err(runtime("cleanup failed")))));

    t.assert_hydration_fails("cleanup failed").await;
    t.assert_tracking_is_intact(&t.user_ids).await;
}

#[tokio::test]
async fn testExceptionDuringIterationFiresPostLoadAndKeepsTrackingIntact() {
    let t = set_up().await;
    let query = t.hooked_query();

    // The consumer's exception leaves the loop, which destroys the iterable.
    let mut users = query.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    users.next().await.unwrap().unwrap();
    drop(users);

    assert_eq!(1, t.post_loads.of(CMS_USER).len());

    t.assert_tracking_is_intact(&t.user_ids[..1]).await;
}

#[tokio::test]
async fn testExceptionDuringRowHydrationKeepsTrackingIntact() {
    let t = set_up().await;
    after_row(|| Err(runtime("row failed")));

    let e = t
        .hooked_query()
        .to_iterable_array(None, HOOKED_HYDRATOR)
        .await
        .expect_err("Expected row hydration to fail");
    assert_eq!("row failed", orm::message(&e));

    t.assert_tracking_is_intact(&t.user_ids[..1]).await;
}

#[tokio::test]
async fn testExceptionFromPostLoadListenerKeepsTrackingIntact() {
    let t = set_up().await;
    t.post_loads.on(|entity| {
        if entity.instance_of(CMS_USER) {
            return Err(runtime("listener failed"));
        }
        Ok(())
    });

    let e =
        t.em.find(CMS_USER, t.user_ids[0].clone())
            .await
            .expect_err("Expected listener exception");
    assert_eq!("listener failed", orm::message(&e));

    t.post_loads.off();
    t.post_loads.clear();

    let group = t.find_group("Group 3-1").await;

    assert_only(&group, &t.post_loads);
}

#[tokio::test]
async fn testClearInPostLoadListenerStillFiresPostLoadOfTheOtherEntities() {
    let t = set_up().await;
    let (em, first) = (t.em.clone(), t.user_ids[0].clone());
    t.post_loads.on(move |entity| {
        if entity.instance_of(CMS_USER) && get(entity, "id") == first {
            em.clear()?;
        }
        Ok(())
    });

    t.hooked_query().get_result(HYDRATE_OBJECT).await.unwrap();

    assert_eq!(3, t.post_loads.of(CMS_USER).len());

    t.post_loads.off();

    t.assert_tracking_is_intact(&t.user_ids).await;
}

#[tokio::test]
async fn testClearDuringHydrationKeepsTrackingIntact() {
    let t = set_up().await;
    let em = t.em.clone();
    after_each_row(move |row| {
        if row == 1 {
            em.clear()?;
        }
        Ok(())
    });

    let users = t.hooked_query().get_result(HOOKED_HYDRATOR).await.unwrap();

    assert_eq!(3, list(&users).len());
    assert_eq!(3, t.post_loads.of(CMS_USER).len());

    t.assert_tracking_is_intact(&t.user_ids).await;
}
