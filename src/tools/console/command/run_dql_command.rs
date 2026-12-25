//! Port of `Doctrine\ORM\Tools\Console\Command\RunDqlCommand`: command to
//! execute DQL queries in a given `EntityManager`.
//!
//! Upstream: doctrine/orm src/Tools/Console/Command/RunDqlCommand.php

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::numeric::{int_cast, is_numeric};
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::exception::Result;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_argument::REQUIRED;
use symfony_console::input::input_option::{Shortcut, VALUE_NONE, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use super::abstract_entity_manager_command::{
    AbstractEntityManagerCommand, block_on, connect, exception, thrown, to_string,
};
use crate::query::context::{
    HYDRATE_ARRAY, HYDRATE_OBJECT, HYDRATE_SCALAR, HYDRATE_SCALAR_COLUMN, HYDRATE_SIMPLEOBJECT,
    HYDRATE_SINGLE_SCALAR,
};
use crate::query::exec::SqlStatements;
use crate::tools::console::entity_manager_provider::EntityManagerProvider;
use crate::tools::debug;

/// `RunDqlCommand::class`.
pub const CLASS: &str = "Doctrine\\ORM\\Tools\\Console\\Command\\RunDqlCommand";

const HELP: &str = r#"The <info>%command.name%</info> command executes the given DQL query and
outputs the results:

<info>php %command.full_name% "SELECT u FROM App\Entity\User u"</info>

You can also optionally specify some additional options like what type of
hydration to use when executing the query:

<info>php %command.full_name% "SELECT u FROM App\Entity\User u" --hydrate=array</info>

Additionally you can specify the first result and maximum amount of results to
show:

<info>php %command.full_name% "SELECT u FROM App\Entity\User u" --first-result=0 --max-result=30</info>"#;

/// `is_numeric($value)`.
fn numeric(value: &Value) -> bool {
    match value {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(s) => is_numeric(s.as_bytes()),
        _ => false,
    }
}

/// `constant('Doctrine\ORM\Query::HYDRATE_' . $name)`, when it is defined.
fn hydration_mode(name: &str) -> Option<i64> {
    match name {
        "OBJECT" => Some(HYDRATE_OBJECT),
        "ARRAY" => Some(HYDRATE_ARRAY),
        "SCALAR" => Some(HYDRATE_SCALAR),
        "SINGLE_SCALAR" => Some(HYDRATE_SINGLE_SCALAR),
        "SIMPLEOBJECT" => Some(HYDRATE_SIMPLEOBJECT),
        "SCALAR_COLUMN" => Some(HYDRATE_SCALAR_COLUMN),
        _ => None,
    }
}

/// `RunDqlCommand`.
pub struct RunDqlCommand(AbstractEntityManagerCommand);

impl RunDqlCommand {
    /// `new RunDqlCommand($entityManagerProvider)`: the command with this
    /// handler.
    pub fn command(entity_manager_provider: Arc<dyn EntityManagerProvider>) -> Result<Command> {
        Command::with_handler(
            Self(AbstractEntityManagerCommand::new(entity_manager_provider)),
            None,
        )
    }
}

impl CommandHandler for RunDqlCommand {
    fn class(&self) -> &str {
        CLASS
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        command
            .set_name("orm:run-dql")?
            .set_description("Executes arbitrary DQL directly from the command line")
            .add_argument(
                "dql",
                Some(REQUIRED),
                "The DQL to execute.",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "em",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "Name of the entity manager to operate on",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "hydrate",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "Hydration mode of result set. Should be either: object, array, scalar or single-scalar.",
                Value::from("object"),
                SuggestedValues::None,
            )?
            .add_option(
                "first-result",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "The first result in the result set.",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "max-result",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "The maximum number of results in the result set.",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "depth",
                Shortcut::None,
                Some(VALUE_REQUIRED),
                "Dumping depth of Entity graph.",
                Value::Int(7),
                SuggestedValues::None,
            )?
            .add_option(
                "show-sql",
                Shortcut::None,
                Some(VALUE_NONE),
                "Dump generated SQL instead of executing query",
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
        let em = self.0.get_entity_manager(input)?;
        connect(&*em)?;

        let dql = input.get_argument("dql")?;
        if dql.is_null() {
            return Err(exception(
                "RuntimeException",
                "Argument 'dql' is required in order to execute this command correctly.",
            ));
        }

        let depth = input.get_option("depth")?;
        if !numeric(&depth) {
            return Err(exception(
                "LogicException",
                "Option 'depth' must contain an integer value",
            ));
        }

        let hydration_mode_name = to_string(&input.get_option("hydrate")?);
        let Some(hydration_mode) =
            hydration_mode(&hydration_mode_name.replace('-', "_").to_ascii_uppercase())
        else {
            return Err(exception(
                "RuntimeException",
                format!(
                    "Hydration mode '{hydration_mode_name}' does not exist. It should be either: object. array, scalar or single-scalar."
                ),
            ));
        };

        let query = em.create_query(&to_string(&dql));

        let first_result = input.get_option("first-result")?;
        if !first_result.is_null() {
            if !numeric(&first_result) {
                return Err(exception(
                    "LogicException",
                    "Option 'first-result' must contain an integer value",
                ));
            }

            query.set_first_result(int_cast(&first_result));
        }

        let max_result = input.get_option("max-result")?;
        if !max_result.is_null() {
            if !numeric(&max_result) {
                return Err(exception(
                    "LogicException",
                    "Option 'max-result' must contain an integer value",
                ));
            }

            query.set_max_results(Some(int_cast(&max_result)));
        }

        let show_sql = input.get_option("show-sql")?.is_truthy();
        let mut ui = SymfonyStyle::new(input, output)?;

        if show_sql {
            match query.get_sql().map_err(thrown)? {
                SqlStatements::One(sql) => ui.text(&[&sql])?,
                SqlStatements::Many(sqls) => {
                    let lines: Vec<&str> = sqls.iter().map(String::as_str).collect();
                    ui.text(&lines)?;
                }
            }

            return Ok(0);
        }

        let result_set = block_on(query.execute(None, Some(hydration_mode)))?.map_err(thrown)?;
        let dump = block_on(debug::dump(&result_set, int_cast(&depth)))?.map_err(thrown)?;
        ui.text(&[&dump])?;

        Ok(0)
    }
}
