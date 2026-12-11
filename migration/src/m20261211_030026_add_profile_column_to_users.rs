use sea_orm_migration::prelude::*;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261211_030026_add_profile_column_to_users"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table("users")
                    .add_column(ColumnDef::new("state_of_origin").string_len(50))
                    .add_column(ColumnDef::new("state_of_residence").string_len(50))
                    .add_column(ColumnDef::new("developer_status").string_len(50))
                    .drop_column("state")
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table("users")
                    .drop_column("state_of_origin")
                    .drop_column("state_of_residence")
                    .drop_column("developer_status")
                    .add_column(ColumnDef::new("state").string_len(50))
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}
