//! Port of `DebugEventManagerDoctrineCommandTest`. The entity manager
//! stub is an entity manager decorator whose `getEventManager()` is the
//! test's event manager.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/Debug/DebugEventManagerDoctrineCommandTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_event_manager::{EventListenerRegistry, EventManager};
use php2rs_doctrine_orm::tools::console::command::debug::DebugEventManagerDoctrineCommand;
use symfony_console::application::{Application, SharedCommand};
use symfony_console::completion::completion_input::CompletionInput;
use symfony_console::completion::suggestion::CompletionSuggestions;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

use crate::debug_command::{
    BarListener, BazListener, EntityManagerStub, FooListener, ManagerRegistryStub, object_manager,
};
use crate::{console, orm};

struct Test {
    _application: Application,
    command: SharedCommand,
}

/// `setUp()`.
fn set_up() -> Test {
    let mut application = Application::default();
    let command = console::add_command_to_application(
        &mut application,
        DebugEventManagerDoctrineCommand::command(get_mock_manager_registry()).unwrap(),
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
Event listeners for default entity manager
==========================================

 ------------- ------- ------------------------------------------------------------------------------------ 
  Event         Order   Listener                                                                            
 ------------- ------- ------------------------------------------------------------------------------------ 
  postPersist   #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BazListener::postPersist()  
 ------------- ------- ------------------------------------------------------------------------------------ 
  preUpdate     #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\FooListener::preUpdate()    
                #2      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BarListener::__invoke()     
 ------------- ------- ------------------------------------------------------------------------------------ 

",
        test.execute(&[])
    );
}

#[test]
fn testExecuteWithEvent() {
    let test = set_up();
    assert_eq!(
        r"
Event listeners for default entity manager
==========================================

 ------------- ------- ------------------------------------------------------------------------------------ 
  Event         Order   Listener                                                                            
 ------------- ------- ------------------------------------------------------------------------------------ 
  postPersist   #1      Doctrine\Tests\ORM\Tools\Console\Command\Debug\Fixtures\BazListener::postPersist()  
 ------------- ------- ------------------------------------------------------------------------------------ 

",
        test.execute(&[("event", Value::from("postPersist"))])
    );
}

#[test]
fn testExecuteWithMissingEvent() {
    let test = set_up();
    assert_eq!(
        r#"
 [INFO] No listeners are configured for the "preRemove" event.                                                          

"#,
        test.execute(&[("event", Value::from("preRemove"))])
    );
}

#[test]
fn testComplete() {
    let cases: [(&[&str], usize, &[&str]); 2] = [
        (&["console"], 1, &["preUpdate", "postPersist"]),
        (&["console", "--em"], 1, &["default"]),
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

/// `getMockManagerRegistry()`.
fn get_mock_manager_registry() -> Arc<ManagerRegistryStub> {
    let event_manager = EventManager::new();
    event_manager.add_event_listener(&["preUpdate"], Arc::new(FooListener));
    event_manager.add_event_listener(&["preUpdate"], Arc::new(BarListener));
    event_manager.add_event_listener(&["postPersist"], Arc::new(BazListener));

    let em_stub = object_manager(EntityManagerStub {
        wrapped: orm::entity_manager(orm::connection(), None),
        event_manager: Arc::new(event_manager),
        class_metadata: None,
    });

    Arc::new(ManagerRegistryStub {
        default_manager_name: "default".to_owned(),
        manager_names: vec![("default".to_owned(), "entity_manager.default".to_owned())],
        manager: em_stub,
        manager_for_class: None,
    })
}
