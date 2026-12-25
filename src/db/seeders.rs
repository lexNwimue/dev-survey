use std::{fs, vec};

use anyhow::Context;
use chrono::{Datelike, Days, Utc};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, DatabaseConnection, DbErr, EntityTrait, TransactionTrait,
    prelude::Uuid,
};
use serde::Deserialize;

use crate::entities::{
    questions::{self, Entity as Question},
    sections::{self, Entity as Section},
    surveys::{self, Entity as Survey},
};

#[derive(Deserialize)]
struct SectionsWithQuestions {
    title: String,
    description: String,
    order_index: i32,
    questions: Vec<serde_json::Value>,
}

pub async fn seed_db(db: &DatabaseConnection) -> anyhow::Result<()> {
    let now = Utc::now();
    let year = now.year();

    let survey_id: Uuid;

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
        survey_id = survey.id;
    } else {
        survey_id = existing_survey.unwrap().id;
    }

    seed_sections_and_questions(db, survey_id).await?;
    Ok(())
}

async fn seed_sections_and_questions(
    db: &DatabaseConnection,
    survey_id: Uuid,
) -> anyhow::Result<()> {
    let all_seed_data = fs::read_dir("src/db/seeds")?;
    let mut section_with_questions: Vec<SectionsWithQuestions> = vec![];
    for entry in all_seed_data {
        let entry = entry?;
        let path = entry.path();
        let is_matching_file = path.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("_questions_seed.json"));

        if is_matching_file {
            let seed_data = fs::read_to_string(&path)
                .with_context(|| format!("reading seed file {}", path.display()))?;
            let parsed_seed_data = serde_json::from_str(&seed_data)
                .with_context(|| format!("parsing seed file for path {}", path.display()))?;
            section_with_questions.push(parsed_seed_data);
        }
    }

    section_with_questions.sort_by_key(|x| x.order_index);

    db.transaction::<_, (), DbErr>(|txn| {
        Box::pin(async move {
            Question::delete_many().exec(txn).await?;
            Section::delete_many().exec(txn).await?;
            for item in section_with_questions {
                let section = sections::ActiveModel {
                    survey_id: Set(survey_id),
                    title: Set(item.title),
                    description: Set(Some(item.description)),
                    order_index: Set(item.order_index),
                    ..Default::default()
                }
                .insert(txn)
                .await?;

                let questions = item.questions.iter().map(|q| questions::ActiveModel {
                    survey_id: Set(survey_id),
                    section_id: Set(section.id),
                    text: Set(q["text"].as_str().unwrap().to_owned()),
                    r#type: Set(q["type"].as_str().unwrap().to_owned()),
                    description: Set(q["description"].as_str().map(String::from)),
                    profile_field: Set(q["profile_field"].as_str().map(String::from)),
                    options: Set(Some(q["options"].clone())),
                    required: Set(q["required"].as_bool().unwrap()),
                    order_index: Set(q["order_index"].as_i64().unwrap() as i32),
                    ..Default::default()
                });

                Question::insert_many(questions).exec(txn).await?;
            }
            Ok(())
        })
    })
    .await?;

    Ok(())
}
