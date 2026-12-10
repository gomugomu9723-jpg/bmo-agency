//! The record of the bundles a role's declaration has given it, so one the policy adds reaches a role already
//! held (docs/agent-roles.md, 「The bundles」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271219_000001_role_bundles_given";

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
      .execute_unprepared(include_str!("role_bundles_given.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
