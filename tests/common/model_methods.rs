//! The method bodies of the test models (decision D2): what the converter
//! emits next to each class. The ORM calls them through
//! `PhpObject::call_method()` and its lifecycle callbacks; tests call
//! them as `$entity->method()`.
//!
//! Upstream: doctrine/orm tests/Tests/Models/CMS/CmsUser.php tests/Tests/Models/CMS/CmsAddress.php tests/Tests/Models/CMS/CmsArticle.php tests/Tests/Models/Company/CompanyPerson.php tests/Tests/Models/Company/CompanyEmployee.php tests/Tests/Models/Company/CompanyManager.php tests/Tests/Models/Company/CompanyContract.php tests/Tests/Models/Company/CompanyFixContract.php tests/Tests/Models/Company/CompanyFlexContract.php tests/Tests/Models/Company/CompanyFlexUltraContract.php tests/Tests/Models/CustomType/CustomIdObjectTypeParent.php tests/Tests/ORM/Entity/ConstructorTest.php tests/Tests/ORM/Mapping/PropertyAccessors/ObjectCastPropertyAccessorTest.php tests/Tests/ORM/Functional/Ticket/DDC1707Test.php tests/Tests/ORM/Functional/Ticket/GH2947Test.php tests/Tests/ORM/Functional/Ticket/GH8499Test.php tests/Tests/ORM/Functional/Ticket/DDC1655Test.php tests/Tests/ORM/Functional/Ticket/DDC2895Test.php tests/Tests/ORM/Functional/Ticket/DDC2931Test.php tests/Tests/ORM/Functional/Ticket/DDC2996Test.php tests/Tests/ORM/Functional/Ticket/DDC3033Test.php tests/Tests/ORM/Functional/Ticket/DDC345Test.php tests/Tests/Models/DDC3597/DDC3597Root.php tests/Tests/ORM/Functional/Ticket/GH10049/ReadOnlyPropertyOwner.php tests/Tests/ORM/Functional/Ticket/GH12166/LazyEntityWithReadonlyId.php

#![allow(dead_code, reason = "each test binary uses a part of the models")]

use std::any::Any;
use std::sync::Once;
use std::task::{Context, Poll, Waker};

use php2rs_compatibility_tools::value::datetime::{DateTime, DateTimeImmutable, TimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::{self as coll, ArrayCollectionObject, downcast};
use php2rs_doctrine_orm::event::{LifecycleEventArgs, ManagerEventArgs};
use php2rs_doctrine_orm::object::{
    Call, EntityObject, PropertyHooks, clone_object, invoke, method, register_method,
    register_property_hooks, void_method,
};

use super::company::{
    COMPANY_CONTRACT, COMPANY_EMPLOYEE, COMPANY_FIX_CONTRACT, COMPANY_FLEX_CONTRACT,
    COMPANY_FLEX_ULTRA_CONTRACT, COMPANY_MANAGER, COMPANY_PERSON,
};
use super::orm::{get, obj, set};

const TICKET: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\";

fn ticket(short: &str) -> String {
    format!("{TICKET}{short}")
}

/// `new DateTime()`.
fn now() -> Value {
    DateTime::object(DateTimeImmutable::now(TimeZone::Utc))
}

/// `$this->$property++` (`null++` is 1).
fn increment(this: &Object, property: &str) {
    let next = match get(this, property) {
        Value::Int(n) => n + 1,
        _ => 1,
    };
    set(this, property, Value::Int(next));
}

/// The event arguments of a lifecycle callback, as the class it declares.
fn event<'a, T: Any>(call: Call<'a>, class: &str) -> Result<&'a T, Thrown> {
    call.event
        .and_then(|event| (event as &dyn Any).downcast_ref::<T>())
        .ok_or_else(|| {
            Thrown::new(
                "TypeError",
                format!("Argument #1 must be of type {class}"),
                0,
            )
        })
}

/// `$this->$name` inside a method: loads a lazy ghost first; PHP's
/// `Error` for an uninitialized typed property.
pub fn prop(this: &Object, name: &str) -> Result<Value, Thrown> {
    let entity = downcast::<EntityObject>(this)
        .ok_or_else(|| Thrown::new("Error", format!("{} is not an entity", this.class()), 0))?;
    entity.read(name)?.ok_or_else(|| {
        Thrown::new(
            "Error",
            format!(
                "Typed property {}::${name} must not be accessed before initialization",
                this.class()
            ),
            0,
        )
    })
}

/// `$this->$name = $value` inside a method.
pub fn assign(this: &Object, name: &str, value: Value) -> Result<(), Thrown> {
    let entity = downcast::<EntityObject>(this)
        .ok_or_else(|| Thrown::new("Error", format!("{} is not an entity", this.class()), 0))?;
    entity.assign(name, value).map(drop)
}

/// `public function $name() { return $this->$property; }`.
pub fn getter(class: &str, name: &str, property: &'static str) {
    register_method(class, name, method(move |this, _| prop(this, property)));
}

/// `public function $name($value): void { $this->$property = $value; }`.
pub fn setter(class: &str, name: &str, property: &'static str) {
    register_method(
        class,
        name,
        void_method(move |this, call| assign(this, property, call.argument(0))),
    );
}

/// `new ArrayCollection()`.
fn new_collection() -> Value {
    ArrayCollectionObject::value(PhpArray::new())
}

/// `$a !== $b`.
fn not_identical(a: &Value, b: &Value) -> bool {
    !a.identical(b)
}

/// Declares the bodies, once per process.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        cms();
        company();
        constructor_test();
        property_accessors();
        property_hooks();
        custom_type();
        ddc1655();
        gh2947();
        gh8499();
        ddc1707();
        ddc2895();
        ddc2931();
        ddc2996();
        ddc3033();
        ddc345();
        readonly_models();
        ddc3597();
        ecommerce();
    });
}

/// The hooks of `Models/PropertyHooks`.
fn property_hooks() {
    let user = "Doctrine\\Tests\\Models\\PropertyHooks\\User";
    for name in ["first", "last"] {
        register_property_hooks(
            user,
            name,
            PropertyHooks::new().set(move |this, value| {
                if to_text(&value).is_empty() {
                    return Err(Thrown::new("ValueError", "Name must be non-empty", 0));
                }
                this.assign_backing(name, value).map(drop)
            }),
        );
    }
    let language = PropertyHooks::new()
        .get(|this| {
            let language = this.read_backing("language")?.unwrap_or_default();
            Ok(Value::string(to_text(&language).to_ascii_uppercase()))
        })
        .set(|this, value| {
            let language = Value::string(to_text(&value).to_ascii_lowercase());
            this.assign_backing("language", language).map(drop)
        });
    register_property_hooks(user, "language", language);
    for class in [
        user,
        "Doctrine\\Tests\\Models\\PropertyHooks\\MappingVirtualProperty",
    ] {
        let full_name = PropertyHooks::new_virtual()
            .get(|this| {
                let first = this.read("first")?.unwrap_or_default();
                let last = this.read("last")?.unwrap_or_default();
                Ok(Value::string(format!(
                    "{} {}",
                    to_text(&first),
                    to_text(&last)
                )))
            })
            .set(|this, value| {
                // [$this->first, $this->last] = explode(' ', $value, 2)
                let value = to_text(&value);
                let (first, last) = value.split_once(' ').unwrap_or((&value, ""));
                this.assign("first", Value::string(first))?;
                this.assign("last", Value::string(last)).map(drop)
            });
        register_property_hooks(class, "fullName", full_name);
    }
}

fn to_text(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_default(|s| s.to_string_lossy().into_owned())
}

/// The `Models/CMS` classes.
fn cms() {
    let user = "Doctrine\\Tests\\Models\\CMS\\CmsUser";
    let address = "Doctrine\\Tests\\Models\\CMS\\CmsAddress";
    let article = "Doctrine\\Tests\\Models\\CMS\\CmsArticle";
    getter(user, "getId", "id");
    getter(address, "getId", "id");
    getter(article, "getId", "id");
    // CmsUser::setAddress(CmsAddress $address): if ($this->address !==
    // $address) { $this->address = $address; $address->setUser($this); }
    register_method(
        user,
        "setAddress",
        void_method(|this, call| {
            let address = call.argument(0);
            if not_identical(&prop(this, "address")?, &address) {
                assign(this, "address", address.clone())?;
                invoke(
                    &obj(&address),
                    "setUser",
                    Call::with(&[Value::Object(this.clone())]),
                )?;
            }
            Ok(())
        }),
    );
    // CmsAddress::setUser(CmsUser $user): if ($this->user !== $user) {
    // $this->user = $user; $user->setAddress($this); }
    register_method(
        address,
        "setUser",
        void_method(|this, call| {
            let user = call.argument(0);
            if not_identical(&prop(this, "user")?, &user) {
                assign(this, "user", user.clone())?;
                invoke(
                    &obj(&user),
                    "setAddress",
                    Call::with(&[Value::Object(this.clone())]),
                )?;
            }
            Ok(())
        }),
    );
    // CmsArticle::setAuthor(CmsUser $author): $this->user = $author;
    setter(article, "setAuthor", "user");
}

/// The `Models/Company` classes.
fn company() {
    // CompanyPerson
    register_method(
        COMPANY_PERSON,
        "__construct",
        void_method(|this, _| assign(this, "friends", new_collection())),
    );
    getter(COMPANY_PERSON, "getId", "id");
    getter(COMPANY_PERSON, "getName", "name");
    setter(COMPANY_PERSON, "setName", "name");
    getter(COMPANY_PERSON, "getSpouse", "spouse");
    getter(COMPANY_PERSON, "getFriends", "friends");
    // if ($spouse !== $this->spouse) { $this->spouse = $spouse;
    // $this->spouse->setSpouse($this); }
    register_method(
        COMPANY_PERSON,
        "setSpouse",
        void_method(|this, call| {
            let spouse = call.argument(0);
            if not_identical(&spouse, &prop(this, "spouse")?) {
                assign(this, "spouse", spouse.clone())?;
                invoke(
                    &obj(&spouse),
                    "setSpouse",
                    Call::with(&[Value::Object(this.clone())]),
                )?;
            }
            Ok(())
        }),
    );
    // CompanyEmployee
    getter(COMPANY_EMPLOYEE, "getSalary", "salary");
    setter(COMPANY_EMPLOYEE, "setSalary", "salary");
    getter(COMPANY_EMPLOYEE, "getDepartment", "department");
    setter(COMPANY_EMPLOYEE, "setDepartment", "department");
    getter(COMPANY_EMPLOYEE, "getStartDate", "startDate");
    setter(COMPANY_EMPLOYEE, "setStartDate", "startDate");
    // CompanyManager
    getter(COMPANY_MANAGER, "getTitle", "title");
    setter(COMPANY_MANAGER, "setTitle", "title");
    getter(COMPANY_MANAGER, "getCar", "car");
    setter(COMPANY_MANAGER, "setCar", "car");
    // CompanyContract
    register_method(
        COMPANY_CONTRACT,
        "__construct",
        void_method(|this, _| assign(this, "engineers", new_collection())),
    );
    getter(COMPANY_CONTRACT, "getId", "id");
    register_method(
        COMPANY_CONTRACT,
        "markCompleted",
        void_method(|this, _| assign(this, "completed", Value::Bool(true))),
    );
    getter(COMPANY_CONTRACT, "isCompleted", "completed");
    getter(COMPANY_CONTRACT, "getSalesPerson", "salesPerson");
    setter(COMPANY_CONTRACT, "setSalesPerson", "salesPerson");
    getter(COMPANY_CONTRACT, "getEngineers", "engineers");
    // $this->engineers[] = $engineer;
    register_method(
        COMPANY_CONTRACT,
        "addEngineer",
        void_method(|this, call| coll::add(&prop(this, "engineers")?, call.argument(0))),
    );
    // CompanyFixContract
    getter(COMPANY_FIX_CONTRACT, "calculatePrice", "fixPrice");
    getter(COMPANY_FIX_CONTRACT, "getFixPrice", "fixPrice");
    setter(COMPANY_FIX_CONTRACT, "setFixPrice", "fixPrice");
    // CompanyFlexContract
    // return $this->hoursWorked * $this->pricePerHour;
    register_method(
        COMPANY_FLEX_CONTRACT,
        "calculatePrice",
        method(|this, _| {
            let hours = to_int(&prop(this, "hoursWorked")?);
            let price = to_int(&prop(this, "pricePerHour")?);
            Ok(Value::Int(hours.wrapping_mul(price)))
        }),
    );
    getter(COMPANY_FLEX_CONTRACT, "getHoursWorked", "hoursWorked");
    setter(COMPANY_FLEX_CONTRACT, "setHoursWorked", "hoursWorked");
    getter(COMPANY_FLEX_CONTRACT, "getPricePerHour", "pricePerHour");
    setter(COMPANY_FLEX_CONTRACT, "setPricePerHour", "pricePerHour");
    getter(COMPANY_FLEX_CONTRACT, "getManagers", "managers");
    // $this->managers[] = $manager;
    register_method(
        COMPANY_FLEX_CONTRACT,
        "addManager",
        void_method(|this, call| coll::add(&prop(this, "managers")?, call.argument(0))),
    );
    // CompanyFlexUltraContract
    // return max($this->maxPrice, parent::calculatePrice());
    register_method(
        COMPANY_FLEX_ULTRA_CONTRACT,
        "calculatePrice",
        method(|this, _| {
            let max_price = to_int(&prop(this, "maxPrice")?);
            let hours = to_int(&prop(this, "hoursWorked")?);
            let price = to_int(&prop(this, "pricePerHour")?);
            Ok(Value::Int(max_price.max(hours.wrapping_mul(price))))
        }),
    );
    getter(COMPANY_FLEX_ULTRA_CONTRACT, "getMaxPrice", "maxPrice");
    setter(COMPANY_FLEX_ULTRA_CONTRACT, "setMaxPrice", "maxPrice");
}

fn custom_type() {
    // CustomIdObjectTypeParent::__construct(CustomIdObject $id):
    // $this->id = $id; $this->children = new ArrayCollection();
    register_method(
        "Doctrine\\Tests\\Models\\CustomType\\CustomIdObjectTypeParent",
        "__construct",
        void_method(|this, call| {
            assign(this, "id", call.argument(0))?;
            assign(this, "children", new_collection())
        }),
    );
}

fn property_accessors() {
    // ObjectClass::getProperty2(): string { return $this->property2; }
    getter(
        "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\ObjectClass",
        "getProperty2",
        "property2",
    );
}

fn constructor_test() {
    // ConstructorTestEntity1::__construct(string|null $username = null)
    register_method(
        "Doctrine\\Tests\\ORM\\Entity\\ConstructorTestEntity1",
        "__construct",
        void_method(|this, call| {
            let username = call.argument(0);
            if !username.is_null() {
                set(this, "username", username);
            }
            Ok(())
        }),
    );
}

fn ddc1655() {
    // DDC1655Foo::postLoad(): $this->loaded++;
    register_method(
        &ticket("DDC1655Foo"),
        "postLoad",
        void_method(|this, _| {
            increment(this, "loaded");
            Ok(())
        }),
    );
    // DDC1655Bar::postSubLoaded(): $this->subLoaded++;
    register_method(
        &ticket("DDC1655Bar"),
        "postSubLoaded",
        void_method(|this, _| {
            increment(this, "subLoaded");
            Ok(())
        }),
    );
}

fn gh2947() {
    let car = ticket("GH2947Car");
    // public function __construct(public string $brand) {}
    setter(&car, "__construct", "brand");
    // public function __toString(): string { return $this->brand; }
    getter(&car, "__toString", "brand");
}

fn gh8499() {
    let entity = ticket("GH8499VersionableEntity");
    getter(&entity, "getId", "id");
    getter(&entity, "getName", "name");
    setter(&entity, "setName", "name");
    getter(&entity, "getDescription", "description");
    setter(&entity, "setDescription", "description");
    getter(&entity, "getRevision", "revision");
}

fn ddc1707() {
    // DDC1707Base::onPostLoad(): $this->postLoad = true;
    register_method(
        &ticket("DDC1707Base"),
        "onPostLoad",
        void_method(|this, _| {
            set(this, "postLoad", Value::Bool(true));
            Ok(())
        }),
    );
}

fn ddc2895() {
    // AbstractDDC2895::setLastModified($lastModified)
    register_method(
        &ticket("AbstractDDC2895"),
        "setLastModified",
        void_method(|this, call| {
            set(this, "lastModified", call.argument(0));
            Ok(())
        }),
    );
    // AbstractDDC2895::getLastModified()
    register_method(
        &ticket("AbstractDDC2895"),
        "getLastModified",
        method(|this, _| Ok(get(this, "lastModified"))),
    );
    // AbstractDDC2895::setLastModifiedPreUpdate():
    // $this->setLastModified(new DateTime());
    register_method(
        &ticket("AbstractDDC2895"),
        "setLastModifiedPreUpdate",
        void_method(|this, _| {
            php2rs_doctrine_orm::object::invoke(this, "setLastModified", Call::with(&[now()]))
                .map(drop)
        }),
    );
}

fn ddc2931() {
    // DDC2931User::getRank(): int
    // return 1 + ($this->parent ? $this->parent->getRank() : 0);
    register_method(
        &ticket("DDC2931User"),
        "getRank",
        method(|this, _| {
            let parent = prop(this, "parent")?;
            let rank = if parent.is_truthy() {
                to_int(&invoke(&obj(&parent), "getRank", Call::default())?)
            } else {
                0
            };
            Ok(Value::Int(1 + rank))
        }),
    );
}

fn ddc2996() {
    // DDC2996UserPreference::preFlush(PreFlushEventArgs $event)
    register_method(
        &ticket("DDC2996UserPreference"),
        "preFlush",
        void_method(|this, call| {
            let event = event::<ManagerEventArgs>(call, "PreFlushEventArgs")?;
            let em = event.get_object_manager();
            let uow = em.get_unit_of_work();
            let user = obj(&get(this, "user"));
            if !uow.get_original_entity_data(&user).is_empty() {
                // $this->user->counter++;
                increment(&user, "counter");
                uow.recompute_single_entity_change_set(
                    &em.get_class_metadata(user.class())?,
                    &user,
                )?;
            }
            Ok(())
        }),
    );
}

fn ddc3033() {
    // DDC3033Product::preUpdate(PreUpdateEventArgs $eventArgs): void {}
    register_method(
        &ticket("DDC3033Product"),
        "preUpdate",
        void_method(|_, _| Ok(())),
    );
    // DDC3033Product::postUpdate(PostUpdateEventArgs $eventArgs)
    // (`computeChangeSet()` is async; the callback is synchronous, so it
    // polls it once: it does not wait on the database here.)
    register_method(
        &ticket("DDC3033Product"),
        "postUpdate",
        void_method(|this, call| {
            let event_args = event::<LifecycleEventArgs>(call, "PostUpdateEventArgs")?;
            let em = event_args.get_object_manager();
            let uow = em.get_unit_of_work();
            let entity = event_args.get_object();
            let class_metadata = em.get_class_metadata(entity.class())?;
            let mut compute = uow.compute_change_set(&class_metadata, entity);
            match compute
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(result) => result?,
                Poll::Pending => {
                    return Err(Thrown::new("LogicException", "computeChangeSet() waits", 0));
                }
            }
            set(
                this,
                "changeSet",
                Value::Array(uow.get_entity_change_set(entity)),
            );
            Ok(())
        }),
    );
}

fn ddc345() {
    let membership = ticket("DDC345Membership");
    // ++$this->prePersistCallCount; $this->updated = new DateTime();
    register_method(
        &membership,
        "doStuffOnPrePersist",
        void_method(|this, _| {
            increment(this, "prePersistCallCount");
            set(this, "updated", now());
            Ok(())
        }),
    );
    // ++$this->preUpdateCallCount; $this->updated = new DateTime();
    register_method(
        &membership,
        "doStuffOnPreUpdate",
        void_method(|this, _| {
            increment(this, "preUpdateCallCount");
            set(this, "updated", now());
            Ok(())
        }),
    );
}

fn readonly_models() {
    // ReadOnlyPropertyOwner::__construct(public readonly int $id)
    setter(
        "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH10049\\ReadOnlyPropertyOwner",
        "__construct",
        "id",
    );
    let lazy = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12166\\LazyEntityWithReadonlyId";
    // LazyEntityWithReadonlyId::__construct(int $id, string $name)
    register_method(
        lazy,
        "__construct",
        void_method(|this, call| {
            assign(this, "id", call.argument(0))?;
            assign(this, "name", call.argument(1))
        }),
    );
    getter(lazy, "getId", "id");
    getter(lazy, "getName", "name");
    setter(lazy, "setName", "name");
}

fn ddc3597() {
    let root = "Doctrine\\Tests\\Models\\DDC3597\\DDC3597Root";
    // DDC3597Root::prePersist(): $this->updatedAt = $this->createdAt = new DateTime();
    register_method(
        root,
        "prePersist",
        void_method(|this, _| {
            let now = now();
            set(this, "createdAt", now.clone());
            set(this, "updatedAt", now);
            Ok(())
        }),
    );
    // DDC3597Root::preUpdate(): $this->updatedAt = new DateTime();
    register_method(
        root,
        "preUpdate",
        void_method(|this, _| {
            set(this, "updatedAt", now());
            Ok(())
        }),
    );
}

/// The `__clone()` bodies of the `Models/ECommerce` classes.
fn ecommerce() {
    // ECommerceProduct::__clone(): $this->isCloned = true;
    // if ($this->categories) { $this->categories = clone $this->categories; }
    register_method(
        "Doctrine\\Tests\\Models\\ECommerce\\ECommerceProduct",
        "__clone",
        void_method(|this, _| {
            assign(this, "isCloned", Value::Bool(true))?;
            let categories = prop(this, "categories")?;
            if categories.is_truthy() {
                let copy = clone_object(&obj(&categories))?;
                assign(this, "categories", Value::Object(copy))?;
            }
            Ok(())
        }),
    );
    // ECommerceProduct2::__clone(): $this->id = null;
    // $this->name = 'Clone of ' . $this->name;
    register_method(
        "Doctrine\\Tests\\Models\\ECommerce\\ECommerceProduct2",
        "__clone",
        void_method(|this, _| {
            assign(this, "id", Value::Null)?;
            let name = prop(this, "name")?.to_php_string().unwrap_or_default();
            assign(
                this,
                "name",
                Value::string(format!("Clone of {}", name.to_string_lossy())),
            )
        }),
    );
}
