use std::borrow::Cow;

use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use validator::{Validate, ValidationError};

use crate::entities::{questions, sections};

#[derive(Debug, Deserialize, Validate)]
pub struct CreateSurveyRequest {
    #[validate(length(
        min = 5,
        max = 100,
        message = "Title must be between 5 and 100 characters"
    ))]
    pub title: String,
    #[validate(length(min = 2, max = 30), custom(function = "ensure_no_spaces"))]
    pub slug: String,
    #[validate(custom(function = "ensure_valid_year"))]
    pub year: i32,
    pub opens_at: Option<DateTime<Utc>>,
    pub closes_at: Option<DateTime<Utc>>,
}

fn ensure_no_spaces(slug: &str) -> Result<(), ValidationError> {
    if slug.contains(char::is_whitespace) {
        return Err(ValidationError::new("invalid_slug")
            .with_message(Cow::Owned(format!("Slug must not contain white spaces"))));
    }
    Ok(())
}

fn ensure_valid_year(year: i32) -> Result<(), ValidationError> {
    let this_year = Utc::now().year();

    if year < this_year || year > this_year + 1 {
        return Err(
            ValidationError::new("invalid_year").with_message(Cow::Owned(format!(
                "Year must be either {} or {next_year}",
                this_year,
                next_year = this_year + 1
            ))),
        );
    }
    Ok(())
}

#[derive(Serialize)]
pub struct GetSectionWithQuestions {
    #[serde(flatten)]
    pub section: sections::Model,
    pub questions: Vec<questions::Model>,
}
