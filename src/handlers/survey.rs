use axum::{Json, Router, extract::State, routing::get};
use chrono::{Days, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait, QueryOrder};
use validator::Validate;

use crate::{
    dtos::survey_dto::CreateSurveyRequest, entities::surveys::{self, Entity as Survey, Model}, errors::ApiError, state::{AppJson, SharedState},
};

pub fn survey_routes() -> Router<SharedState> {
    Router::new().route("/surveys", get(get_surveys).post(create_survey))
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
