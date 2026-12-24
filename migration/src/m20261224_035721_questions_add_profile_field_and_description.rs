use sea_orm_migration::{prelude::*};

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261224_035721_questions_add_profile_field_and_description"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
         manager
            .alter_table(
                Table::alter()
                    .table("questions")
                    .add_column(ColumnDef::new("description").string_len(1000))
                    .add_column(ColumnDef::new("profile_field").string_len(50))
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
         manager
            .alter_table(
                Table::alter()
                    .table("questions")
                    .drop_column_if_exists("description")
                    .drop_column_if_exists("profile_field")
                    .to_owned(),
            )
            .await?;

        Ok(())
    }
}
