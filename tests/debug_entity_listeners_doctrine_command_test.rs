//! Port of `DebugEntityListenersDoctrineCommandTest`. The entity manager
//! stub is an entity manager decorator whose `getClassMetadata()` is the
//! test's metadata and whose configuration has the stub mapping driver.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/Debug/DebugEntityListenersDoctrineCommandTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_event_manager::EventManager;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::tools::console::command::debug::DebugEntityListenersDoctrineCommand;
use php2rs_doctrine_persistence::mapping::ClassMetadata as PersistenceClassMetadata;
use php2rs_doctrine_persistence::mapping::driver::MappingDriver;
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};
use symfony_console::application::{Application, SharedCommand};
use symfony_console::completion::completion_input::CompletionInput;
use symfony_console::completion::suggestion::CompletionSuggestions;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

use crate::debug_command::{
    BAR_LISTENER, BAZ_LISTENER, EntityManagerStub, FOO_LISTENER, ManagerRegistryStub,
    object_manager, register_fixtures,
};
use crate::{console, orm};

/// `self::class`.
const SELF_CLASS: &str =
    "Doctrine\\Tests\\ORM\\Tools\\Console\\Command\\Debug\\DebugEntityListenersDoctrineCommandTest";

struct Test {
    _application: Application,
    command: SharedCommand,
}

/// `setUp()`.
fn set_up() -> Test {
    let mut application = Application::default();
    let command = console::add_command_to_application(
        &mut application,
        DebugEntityListenersDoctrineCommand::command(get_mock_manager_registry()).unwrap(),
    );
    Test {
        _application: application,
        command,
    }
}

impl Test {
    /// `(new CommandTester($this->command))->execute($input)` and
    /// `getDisplay(true)`.
    fn execute(&self, items: &[(&str, Value)]) -> String {
        let mut tester = CommandTester::new(self.command.clone());
        let input = console::command_input(&self.command, items);
        console::execute(&mut tester, input, ExecuteOptions::default()).1
    }

    /// `$this->command->complete(CompletionInput::fromTokens($args,
    /// $currentIndex), $suggestions)`: the suggested values.
    fn complete(&self, args: &[&str], current_index: usize) -> Vec<String> {
        let mut command = self.command.lock();
        let mut input = CompletionInput::from_tokens(
            args.iter().map(|&arg| arg.to_owned()).collect(),
            current_index,
        );
        input.bind(command.get_definition().clone()).unwrap();
        let mut suggestions = CompletionSuggestions::default();

        command.complete(&input, &mut suggestions).unwrap();

        suggestions
            .get_value_suggestions()
            .iter()
            .map(|suggestion| suggestion.get_value().to_owned())
            .collect()
    }
}

#[test]
fn testExecute() {
    let test = set_up();
    assert_eq!(
        r"
Entity listeners for Doctrine\Tests\ORM\Tools\Console\Command\Debug\DebugEntityListenersDoctrineCommandTest
===========================================================================================================

 ------------- ------- ------------------------------------------------------------------------------------ 
  Event         Order   Listener                                                                            
 ------------- ------- ------------------------------------------------------------------------------------ 
  postPersist   #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BazListener::postPersist()  
 ------------- ------- ------------------------------------------------------------------------------------ 
  preUpdate     #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\FooListener::preUpdate()    
                #2      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BarListener::__invoke()     
 ------------- ------- ------------------------------------------------------------------------------------ 

",
        test.execute(&[("entity", Value::from(SELF_CLASS))])
    );
}

#[test]
fn testExecuteWithEvent() {
    let test = set_up();
    assert_eq!(
        r"
Entity listeners for Doctrine\Tests\ORM\Tools\Console\Command\Debug\DebugEntityListenersDoctrineCommandTest
===========================================================================================================

 ------------- ------- ------------------------------------------------------------------------------------ 
  Event         Order   Listener                                                                            
 ------------- ------- ------------------------------------------------------------------------------------ 
  postPersist   #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BazListener::postPersist()  
 ------------- ------- ------------------------------------------------------------------------------------ 

",
        test.execute(&[
            ("entity", Value::from(SELF_CLASS)),
            ("event", Value::from("postPersist")),
        ])
    );
}

#[test]
fn testExecuteWithMissingEvent() {
    let test = set_up();
    assert_eq!(
        r#"
 [INFO] No listeners are configured for the "preRemove" event.                                                          

"#,
        test.execute(&[
            ("entity", Value::from(SELF_CLASS)),
            ("event", Value::from("preRemove")),
        ])
    );
}

/// Without an entity the command asks for it, and asks again after an
/// invalid answer. The display was recorded with PHP 8.4.27 for a class
/// named `EntA`.
#[test]
fn asks_for_the_entity() {
    let test = set_up();
    let mut tester = CommandTester::new(test.command.clone());
    tester.set_inputs(["nope", "0"]);
    let input = console::command_input(&test.command, &[]);
    let display = console::execute(&mut tester, input, ExecuteOptions::default()).1;

    let question =
        format!("\n Which entity do you want to list listeners for?:\n  [0] {SELF_CLASS}\n > \n");
    let error = format!("\n {:<119}\n", "[ERROR] Value \"nope\" is invalid");
    let title = format!("Entity listeners for {SELF_CLASS}\n");
    assert!(
        display.starts_with(&format!("{question}{error}{question}{title}")),
        "{display}"
    );
}

#[test]
fn testComplete() {
    let cases: [(&[&str], usize, &[&str]); 3] = [
        (&["console"], 1, &[SELF_CLASS]),
        (&["console", SELF_CLASS], 2, &["preUpdate", "postPersist"]),
        (&["console", "NonExistentEntity"], 2, &[]),
    ];
    for (args, current_index, expected_suggestions) in cases {
        let test = set_up();
        assert_eq!(
            expected_suggestions,
            test.complete(args, current_index),
            "{args:?}"
        );
    }
}

/// `$this->createStub(MappingDriver::class)` with `getAllClassNames()`.
struct MappingDriverStub;

impl MappingDriver for MappingDriverStub {
    fn load_metadata_for_class(
        &self,
        _class_name: &str,
        _metadata: &dyn PersistenceClassMetadata,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    fn get_all_class_names(&self) -> Result<Vec<String>, Thrown> {
        Ok(vec![SELF_CLASS.to_owned()])
    }

    fn is_transient(&self, _class_name: &str) -> Result<bool, Thrown> {
        Ok(false)
    }
}

/// `getMockManagerRegistry()`.
fn get_mock_manager_registry() -> Arc<ManagerRegistryStub> {
    // The test case class, which the stub maps.
    register_class(ClassInfo::class(SELF_CLASS));
    register_fixtures();

    let wrapped = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_driver_impl(Arc::new(MappingDriverStub));
    });

    let class_metadata = ClassMetadata::new(SELF_CLASS, None, None);
    {
        let mut info = class_metadata.write();
        info.add_entity_listener("preUpdate", FOO_LISTENER, "preUpdate")
            .unwrap();
        info.add_entity_listener("preUpdate", BAR_LISTENER, "__invoke")
            .unwrap();
        info.add_entity_listener("postPersist", BAZ_LISTENER, "postPersist")
            .unwrap();
    }

    let em_stub = object_manager(EntityManagerStub {
        wrapped,
        event_manager: Arc::new(EventManager::new()),
        class_metadata: Some(Arc::new(class_metadata)),
    });

    Arc::new(ManagerRegistryStub {
        default_manager_name: String::new(),
        manager_names: vec![("default".to_owned(), "entity_manager.default".to_owned())],
        manager: Arc::clone(&em_stub),
        manager_for_class: Some(em_stub),
    })
}
