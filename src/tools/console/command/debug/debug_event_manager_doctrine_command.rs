//! Port of `Doctrine\ORM\Tools\Console\Command\Debug\DebugEventManagerDoctrineCommand`:
//! lists the event listeners of an entity manager.
//!
//! Upstream: doctrine/orm src/Tools/Console/Command/Debug/DebugEventManagerDoctrineCommand.php

use std::sync::Arc;

use php_value::Value;
use php2rust_doctrine_event_manager::{EventListenerIntrospector, Listeners};
use php2rust_doctrine_persistence::ManagerRegistry;
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::completion::completion_input::CompletionInput;
use symfony_console::completion::suggestion::CompletionSuggestions;
use symfony_console::exception::Result;
use symfony_console::helper::table::Row;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_argument::OPTIONAL;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::abstract_command::{AbstractCommand, ksort, or_default};
use crate::tools::console::command::abstract_entity_manager_command::to_string;

/// `DebugEventManagerDoctrineCommand::class`.
pub const CLASS: &str =
    "Doctrine\\ORM\\Tools\\Console\\Command\\Debug\\DebugEventManagerDoctrineCommand";

const HELP: &str = "The <info>%command.name%</info> command lists all event listeners for the default entity manager:

    <info>php %command.full_name%</info>

You can also specify an entity manager:

    <info>php %command.full_name% --em=default</info>

To show only listeners for a specific event, pass the event name as an argument:

    <info>php %command.full_name% postPersist</info>";

/// `DebugEventManagerDoctrineCommand`.
pub struct DebugEventManagerDoctrineCommand(AbstractCommand);

impl DebugEventManagerDoctrineCommand {
    /// `new DebugEventManagerDoctrineCommand($managerRegistry)`: the
    /// command with this handler.
    pub fn command(manager_registry: Arc<dyn ManagerRegistry>) -> Result<Command> {
        Command::with_handler(Self(AbstractCommand::new(manager_registry)), None)
    }

    /// `$input->getOption('em') ?: $this->getManagerRegistry()->getDefaultManagerName()`.
    fn entity_manager_name(&self, input: &Input) -> Result<String> {
        Ok(or_default(&input.get_option("em")?, || {
            self.0.get_manager_registry().get_default_manager_name()
        }))
    }
}

impl CommandHandler for DebugEventManagerDoctrineCommand {
    fn class(&self) -> &str {
        CLASS
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        command
            .set_name("orm:debug:event-manager")?
            .set_description("Lists event listeners for an entity manager")
            .add_argument(
                "event",
                Some(OPTIONAL),
                "The event name to filter by (e.g. postPersist)",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "em",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "The entity manager to use for this command",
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
        let entity_manager_name = self.entity_manager_name(input)?;
        let event_manager = self
            .0
            .get_entity_manager(&entity_manager_name)?
            .get_event_manager();

        let event_name = input.get_argument("event")?;
        let mut ui = SymfonyStyle::new(input, output)?;

        let all_listeners: Vec<(String, Listeners)> = if event_name.is_null() {
            let mut all_listeners = event_manager.get_all_listeners();
            if all_listeners.is_empty() {
                ui.info(&[&format!(
                    "No listeners are configured for the \"{entity_manager_name}\" entity manager."
                )])?;

                return Ok(0);
            }

            ksort(&mut all_listeners);
            all_listeners
        } else {
            let event_name = to_string(&event_name);
            let listeners = event_manager.get_listeners(&event_name);
            if listeners.is_empty() {
                ui.info(&[&format!(
                    "No listeners are configured for the \"{event_name}\" event."
                )])?;

                return Ok(0);
            }

            vec![(event_name, listeners)]
        };

        ui.title(&format!(
            "Event listeners for <info>{entity_manager_name}</info> entity manager"
        ))?;

        let mut rows = Vec::new();
        for (event, listeners) in &all_listeners {
            if !rows.is_empty() {
                rows.push(Row::separator());
            }

            for (order, (_, listener)) in listeners.iter().enumerate() {
                let method = if listener.is_invokable() {
                    "__invoke"
                } else {
                    event.as_str()
                };
                rows.push(Row::cells([
                    if order == 0 {
                        event.clone()
                    } else {
                        String::new()
                    },
                    format!("#{}", order + 1),
                    format!("{}::{method}()", listener.class()),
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
        if input.must_suggest_argument_values_for("event") {
            let entity_manager_name = self.entity_manager_name(input.input())?;
            let event_manager = self
                .0
                .get_entity_manager(&entity_manager_name)?
                .get_event_manager();

            let events: Vec<Value> = event_manager
                .get_all_listeners()
                .into_iter()
                .map(|(event, _)| Value::from(event))
                .collect();
            suggestions.suggest_values(&events);

            return Ok(());
        }

        if input.must_suggest_option_values_for("em") {
            let names: Vec<Value> = self
                .0
                .get_manager_registry()
                .get_manager_names()
                .into_iter()
                .map(|(name, _)| Value::from(name))
                .collect();
            suggestions.suggest_values(&names);
        }

        Ok(())
    }
}
