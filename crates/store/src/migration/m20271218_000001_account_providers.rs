//! Every account names the provider whose logins it is one of, so a provider that holds logins beside Claude
//! Code keeps its own (docs/cache-fallback.md, 「A provider that holds logins」). Every account already held is a
//! Claude Code login.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271218_000001_account_providers";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("account_providers.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
