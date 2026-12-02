//! Port of `Doctrine\ORM\Tools\Console\Command\Debug\DebugEntityListenersDoctrineCommand`:
//! lists the entity listeners of an entity.
//!
//! symfony-console's port has no `SymfonyStyle::choice()`: without the
//! `entity` argument, a non-interactive run takes the question's default
//! answer (`null`, so the entity name `''`), as PHP does, and an
//! interactive run fails with a `LogicException`.
//!
//! Upstream: doctrine/orm src/Tools/Console/Command/Debug/DebugEntityListenersDoctrineCommand.php

use std::sync::Arc;

use php_value::Value;
use php2rust_doctrine_persistence::{ManagerRegistry, php_reflection};
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::completion::completion_input::CompletionInput;
use symfony_console::completion::suggestion::CompletionSuggestions;
use symfony_console::exception::Result;
use symfony_console::helper::table::Row;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_argument::OPTIONAL;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::abstract_command::{AbstractCommand, ksort};
use crate::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use crate::mapping::class_metadata::EntityListener;
use crate::tools::console::command::abstract_entity_manager_command::{
    exception, thrown, to_string,
};

/// `DebugEntityListenersDoctrineCommand::class`.
pub const CLASS: &str =
    "Doctrine\\ORM\\Tools\\Console\\Command\\Debug\\DebugEntityListenersDoctrineCommand";

const HELP: &str =
    "The <info>%command.name%</info> command lists all entity listeners for a given entity:

    <info>php %command.full_name% 'App\\Entity\\User'</info>

To show only listeners for a specific event, pass the event name:

    <info>php %command.full_name% 'App\\Entity\\User' postPersist</info>";

/// `DebugEntityListenersDoctrineCommand`.
pub struct DebugEntityListenersDoctrineCommand(AbstractCommand);

impl DebugEntityListenersDoctrineCommand {
    /// `new DebugEntityListenersDoctrineCommand($managerRegistry)`: the
    /// command with this handler.
    pub fn command(manager_registry: Arc<dyn ManagerRegistry>) -> Result<Command> {
        Command::with_handler(Self(AbstractCommand::new(manager_registry)), None)
    }

    /// `getManagerRegistry()->getManagerForClass($entityName)`, as an
    /// entity manager.
    fn get_manager_for_class(
        &self,
        entity_name: &str,
    ) -> Result<Option<Arc<dyn EntityManagerInterface>>> {
        let Some(manager) = self
            .0
            .get_manager_registry()
            .get_manager_for_class(entity_name)
            .map_err(thrown)?
        else {
            return Ok(None);
        };

        // assert($classMetadata instanceof ClassMetadata)
        entity_manager_of(manager).map(Some).ok_or_else(|| {
            exception(
                "AssertionError",
                "assert($classMetadata instanceof ClassMetadata)",
            )
        })
    }

    /// `listAllEntities()`.
    fn list_all_entities(&self) -> Result<Vec<String>> {
        let mut entities = Vec::new();
        for (manager_name, _) in self.0.get_manager_registry().get_manager_names() {
            let class_names = self
                .0
                .get_entity_manager(&manager_name)?
                .get_configuration()
                .get_metadata_driver_impl()
                .ok_or_else(|| {
                    exception(
                        "Error",
                        "Call to a member function getAllClassNames() on null",
                    )
                })?
                .get_all_class_names()
                .map_err(thrown)?;
            entities.extend(class_names);
        }

        // array_values(array_unique(array_merge(...))) and sort()
        entities.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        entities.dedup();

        Ok(entities)
    }
}

impl CommandHandler for DebugEntityListenersDoctrineCommand {
    fn class(&self) -> &str {
        CLASS
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        command
            .set_name("orm:debug:entity-listeners")?
            .set_description("Lists entity listeners for a given entity")
            .add_argument(
                "entity",
                Some(OPTIONAL),
                "The fully-qualified entity class name",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_argument(
                "event",
                Some(OPTIONAL),
                "The event name to filter by (e.g. postPersist)",
                Value::Null,
                SuggestedValues::None,
            )?
            .set_help(HELP);
        Ok(())
    }

    fn execute(
        &mut self,
        _command: &mut Command,
        input: &mut Input,
        output: &mut dyn OutputInterface,
    ) -> Result<i64> {
        let entity = input.get_argument("entity")?;
        let event_name = input.get_argument("event")?;
        let interactive = input.is_interactive();
        let mut ui = SymfonyStyle::new(input, output)?;

        let entity_name = if entity.is_null() {
            let choices = self.list_all_entities()?;

            if choices.is_empty() {
                ui.error(&["No entities are configured."])?;

                return Ok(1);
            }

            // $io->choice('Which entity do you want to list listeners for?', $choices)
            if interactive {
                return Err(exception(
                    "LogicException",
                    "Which entity do you want to list listeners for? (the port cannot ask: pass the entity argument)",
                ));
            }
            String::new()
        } else {
            to_string(&entity)
        };

        let entity_name = entity_name.trim_start_matches('\\');
        let Some(entity_manager) = self.get_manager_for_class(entity_name)? else {
            ui.error(&[&format!(
                "No entity manager found for class \"{entity_name}\"."
            )])?;

            return Ok(1);
        };

        let class_metadata = entity_manager
            .get_class_metadata(entity_name)
            .map_err(thrown)?;
        let entity_listeners = class_metadata.read().entity_listeners.clone();

        let all_listeners: Vec<(String, Vec<EntityListener>)> = if event_name.is_null() {
            let mut all_listeners: Vec<(String, Vec<EntityListener>)> = entity_listeners
                .iter()
                .map(|(event, listeners)| (event.to_owned(), listeners.clone()))
                .collect();
            if all_listeners.is_empty() {
                ui.info(&[&format!(
                    "No listeners are configured for the \"{entity_name}\" entity."
                )])?;

                return Ok(0);
            }

            ksort(&mut all_listeners);
            all_listeners
        } else {
            let event_name = to_string(&event_name);
            let Some(listeners) = entity_listeners.get(&event_name) else {
                ui.info(&[&format!(
                    "No listeners are configured for the \"{event_name}\" event."
                )])?;

                return Ok(0);
            };

            vec![(event_name, listeners.clone())]
        };

        ui.title(&format!("Entity listeners for <info>{entity_name}</info>"))?;

        let mut rows = Vec::new();
        for (event, listeners) in &all_listeners {
            if !rows.is_empty() {
                rows.push(Row::separator());
            }

            for (order, listener) in listeners.iter().enumerate() {
                rows.push(Row::cells([
                    if order == 0 {
                        event.clone()
                    } else {
                        String::new()
                    },
                    format!("#{}", order + 1),
                    format!("{}::{}()", listener.class, listener.method),
                ]));
            }
        }

        ui.table(
            vec![
                Cell::from("Event"),
                Cell::from("Order"),
                Cell::from("Listener"),
            ],
            rows,
        )?;

        Ok(0)
    }

    fn complete(
        &mut self,
        _command: &mut Command,
        input: &CompletionInput,
        suggestions: &mut CompletionSuggestions,
    ) -> Result<()> {
        if input.must_suggest_argument_values_for("entity") {
            let entities: Vec<Value> = self
                .list_all_entities()?
                .into_iter()
                .map(Value::from)
                .collect();
            suggestions.suggest_values(&entities);

            return Ok(());
        }

        if input.must_suggest_argument_values_for("event") {
            let entity = to_string(&input.input().get_argument("entity")?);
            let entity_name = entity.trim_start_matches('\\');

            if !php_reflection::class_exists(entity_name) {
                return Ok(());
            }

            let Some(entity_manager) = self.get_manager_for_class(entity_name)? else {
                return Ok(());
            };

            let class_metadata = entity_manager
                .get_class_metadata(entity_name)
                .map_err(thrown)?;
            let events: Vec<Value> = class_metadata
                .read()
                .entity_listeners
                .keys()
                .map(Value::from)
                .collect();
            suggestions.suggest_values(&events);
        }

        Ok(())
    }
}
