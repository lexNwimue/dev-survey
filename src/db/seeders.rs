use std::{fs, io, vec};

use chrono::{Datelike, Days, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, DatabaseConnection, DbErr};

use crate::entities::surveys::{self, Entity as Survey};

struct SectionsWithQuestions {
  title: String,
  description: String,
  order_index: u8,
  questions: 
}

pub async fn seed_db(db: &DatabaseConnection) -> Result<(), DbErr> {
    let now = Utc::now();
    let year = now.year();

    let existing_survey = Survey::find_by_year(year).one(db).await?;
    if existing_survey.is_none() {
        let new_survey = surveys::ActiveModel {
            slug: Set(format!("nds-{year}")),
            year: Set(year),
            title: Set(format!("Nigeria Developer Survey {year}")),
            opens_at: Set(Some(
                now.checked_add_days(Days::new(30)).unwrap().fixed_offset(),
            )),
            closes_at: Set(Some(
                now.checked_add_days(Days::new(90)).unwrap().fixed_offset(),
            )),
            ..Default::default()
        };

        let survey = new_survey.insert(db).await?;

        tracing::debug!("Insert survey {:?}", survey);
    }
    Ok(())
}

async fn seed_sections_and_questions() -> Result<(), io::Error> {
    let all_seed_data = fs::read_dir("./seeds")?;
    let section_with_questions: Vec<SectionsWithQuestions>  = vec![];
    for entry in all_seed_data {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {

        }
    }

    Ok(())
}
