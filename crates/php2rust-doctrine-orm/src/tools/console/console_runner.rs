//! Port of `Doctrine\ORM\Tools\Console\ConsoleRunner`: the console
//! application with the ORM's commands and DBAL's `dbal:run-sql`.
//!
//! symfony-console's `Application` has no `run()` and no
//! `setCatchExceptions()`, so `ConsoleRunner::run()` is not ported and
//! the application keeps its default. DBAL 4 has no `ReservedWordsCommand`
//! (`class_exists()` is false). The version is
//! `InstalledVersions::getVersion('doctrine/orm')` of the ported release.
//! The DBAL connection provider is made here, so a provider whose
//! `getDefaultManager()` throws throws from [`add_commands`] (see
//! [`ConnectionFromManagerProvider`]).
//!
//! Upstream: doctrine/orm src/Tools/Console/ConsoleRunner.php

use std::sync::Arc;

use php2rust_doctrine_dbal::tools::console::command::RunSqlCommand;
use symfony_console::application::Application;
use symfony_console::command::command::Command;
use symfony_console::exception::Result;

use super::command::abstract_entity_manager_command::thrown;
use super::command::clear_cache::{
    CollectionRegionCommand, EntityRegionCommand, MetadataCommand, QueryCommand,
    QueryRegionCommand, ResultCommand,
};
use super::command::schema_tool::{CreateCommand, DropCommand, UpdateCommand};
use super::command::{
    GenerateProxiesCommand, InfoCommand, MappingDescribeCommand, RunDqlCommand,
    ValidateSchemaCommand,
};
use super::connection_from_manager_provider::ConnectionFromManagerProvider;
use super::entity_manager_provider::EntityManagerProvider;

/// `InstalledVersions::getVersion('doctrine/orm')`: the ported release
/// (3.7.5), normalized.
pub const VERSION: &str = "3.7.5.0";

/// `ConsoleRunner::createApplication($entityManagerProvider, $commands)`:
/// creates a console application with the given commands after the
/// ORM's.
pub fn create_application(
    entity_manager_provider: Arc<dyn EntityManagerProvider>,
    commands: Vec<Command>,
) -> Result<Application> {
    let mut cli = Application::new("Doctrine Command Line Interface", VERSION);

    add_commands(&mut cli, entity_manager_provider)?;
    cli.add_commands(commands.into_iter().map(Into::into).collect())?;

    Ok(cli)
}

/// `ConsoleRunner::addCommands($cli, $entityManagerProvider)`.
pub fn add_commands(
    cli: &mut Application,
    entity_manager_provider: Arc<dyn EntityManagerProvider>,
) -> Result<()> {
    let connection_provider = Arc::new(
        ConnectionFromManagerProvider::new(Arc::clone(&entity_manager_provider)).map_err(thrown)?,
    );

    let p = || Arc::clone(&entity_manager_provider);
    cli.add_commands(
        [
            // DBAL Commands
            RunSqlCommand::command(connection_provider)?,
            // ORM Commands
            CollectionRegionCommand::command(p())?,
            EntityRegionCommand::command(p())?,
            MetadataCommand::command(p())?,
            QueryCommand::command(p())?,
            QueryRegionCommand::command(p())?,
            ResultCommand::command(p())?,
            CreateCommand::command(p())?,
            UpdateCommand::command(p())?,
            DropCommand::command(p())?,
            GenerateProxiesCommand::command(p())?,
            RunDqlCommand::command(p())?,
            ValidateSchemaCommand::command(p())?,
            InfoCommand::command(p())?,
            MappingDescribeCommand::command(p())?,
        ]
        .into_iter()
        .map(Into::into)
        .collect(),
    )
}
