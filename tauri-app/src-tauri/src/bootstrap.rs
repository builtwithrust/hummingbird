use std::sync::Arc;

use anyhow::Result;
use hummingbird_probing::IcmpMonitorEngine;
use hummingbird_storage::{
    BufferedSampleWriter, DatabaseBackupService, HostRepository, JsonAppConfigStore,
    SampleRepository, SchemaInitializer, SqliteConnectionFactory, SqlitePaths,
};

pub struct AppServices {
    pub config_store: Arc<JsonAppConfigStore>,
    pub factory: SqliteConnectionFactory,
    pub hosts: Arc<HostRepository>,
    pub samples: Arc<SampleRepository>,
    pub backups: Arc<DatabaseBackupService>,
    pub engine: Arc<IcmpMonitorEngine>,
    _writer: Arc<BufferedSampleWriter>,
}

pub fn build_services() -> Result<AppServices> {
    let config_store = Arc::new(JsonAppConfigStore::new(None));
    // Materialize hummingbird.json on first run so settings are clearly file-backed.
    if !config_store.path().exists() {
        config_store.save(hummingbird_core::AppConfig::default())?;
    }
    let config = config_store.load();
    let db_path = config
        .database_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(SqlitePaths::get_default_database_path);

    let factory = SqliteConnectionFactory::new(db_path);
    let schema = SchemaInitializer::new(factory.clone());
    schema.initialize()?;

    let hosts = Arc::new(HostRepository::new(factory.clone()));
    let samples = Arc::new(SampleRepository::new(factory.clone()));
    let backups = Arc::new(DatabaseBackupService::new(
        factory.clone(),
        Arc::clone(&config_store),
    ));
    let writer = Arc::new(BufferedSampleWriter::start(
        Arc::clone(&samples),
        Arc::clone(&config_store),
    ));
    let engine = IcmpMonitorEngine::new(
        Arc::clone(&hosts),
        Arc::clone(&config_store),
        Arc::clone(&writer),
    );

    Ok(AppServices {
        config_store,
        factory,
        hosts,
        samples,
        backups,
        engine,
        _writer: writer,
    })
}

pub async fn initialize(services: &AppServices) -> Result<()> {
    services.engine.start().await?;
    let _ = services.backups.run_if_due();
    Ok(())
}
