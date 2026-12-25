use axum::{Json, Router, extract::State, routing::get};
use chrono::{Days, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait, QueryFilter, QueryOrder};
use validator::Validate;

use crate::{
    dtos::survey_dto::{CreateSurveyRequest, GetSectionWithQuestions},
    entities::{
        questions::{self, Entity as Question},
        sections::{self, Entity as Section},
        surveys::{self, Entity as Survey, Model},
    },
    enums::survey_status::SurveyStatus,
    errors::ApiError,
    state::{AppJson, SharedState},
};

pub fn survey_routes() -> Router<SharedState> {
    Router::new()
        .route("/surveys", get(get_surveys).post(create_survey))
        .route("/sections", get(get_sections_with_questions))
}

pub async fn get_surveys(
    State(app_state): State<SharedState>,
) -> Result<Json<Vec<Model>>, ApiError> {
    let surveys = Survey::find()
        .order_by_desc(surveys::COLUMN.year)
        .all(&app_state.db)
        .await?;
    return Ok(Json(surveys));
}

pub async fn create_survey(
    State(app_state): State<SharedState>,
    AppJson(payload): AppJson<CreateSurveyRequest>,
) -> Result<Json<Model>, ApiError> {
    if let Err(errors) = payload.validate() {
        return Err(ApiError::BadRequest {
            message: errors.to_string(),
        });
    }
    let survey = Survey::find().one(&app_state.db).await?;
    if survey.is_some() {
        return Err(ApiError::Conflict {
            message: String::from("Survey already exists for year/slug"),
        });
    }

    let CreateSurveyRequest {
        title,
        slug,
        year,
        opens_at,
        closes_at,
    } = payload;

    let now = Utc::now();
    let survey = surveys::ActiveModel {
        slug: Set(slug),
        year: Set(year),
        title: Set(title),
        opens_at: Set(Some(
            opens_at
                .unwrap_or(now.checked_add_days(Days::new(30)).unwrap())
                .fixed_offset(),
        )),
        closes_at: Set(Some(
            closes_at
                .unwrap_or(now.checked_add_days(Days::new(90)).unwrap())
                .fixed_offset()
                .fixed_offset(),
        )),
        ..Default::default()
    };

    let survey = survey.insert(&app_state.db).await?;

    Ok(Json(survey))
}

pub async fn get_sections_with_questions(
    State(app_state): State<SharedState>,
) -> Result<Json<Vec<GetSectionWithQuestions>>, ApiError> {
    let active_survey = Survey::find()
        .filter(surveys::COLUMN.status.eq(SurveyStatus::Active.as_str()))
        .one(&app_state.db)
        .await?;

    if let None = active_survey {
        return Ok(Json(vec![]));
    }

    let sections_with_questions = Section::find()
        .filter(sections::COLUMN.survey_id.eq(active_survey.unwrap().id))
        .order_by_asc(sections::COLUMN.order_index)
        .find_with_related(Question)
        .order_by_asc(questions::COLUMN.order_index)
        .all(&app_state.db)
        .await?;

    let response_body = sections_with_questions
        .into_iter()
        .map(|(section, questions)| GetSectionWithQuestions { section, questions })
        .collect();

    Ok(Json(response_body))
}
