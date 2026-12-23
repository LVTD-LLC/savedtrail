//! Keep pasted transcripts and any earlier transcripts in the signed-in library.
use crate::{AppError, SharedState};
use app_auth::CurrentUser;
use axum::{
    extract::{Form, State},
    http::StatusCode,
    response::Redirect,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Input {
    url: String,
    body: String,
}
pub async fn save(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Input>,
) -> Result<Redirect, AppError> {
    let body = input.body.trim();
    if body.len() > 500000 || body.contains('\0') {
        return Err(AppError::Status(StatusCode::UNPROCESSABLE_ENTITY, "Use up to 500 KB of transcript text.".into()));
    }
    let updated = sqlx::query!(
        "UPDATE youtube_videos SET body=nullif($3,''),manual=$3<>'',lease=NULL,attempts=3 WHERE user_id=$1 AND url=$2",
        user.id,
        input.url,
        body
    )
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::Status(StatusCode::NOT_FOUND, "Video not found.".into()));
    }
    Ok(Redirect::to("/library?source=youtube"))
}

// Accept model timestamps and the start time of pasted WebVTT/SRT cues.
pub(crate) fn timestamp(text: &str) -> Option<u32> {
    text.split_whitespace().find_map(|token| {
        let stamp = token.trim_matches(['[', ']', '(', ')']).split(['.', ',']).next()?;
        let parts: Vec<_> = stamp.split(':').collect();
        let (hours, minutes, seconds) = match parts.as_slice() {
            [h, m, s] => (*h, *m, *s),
            [m, s] => ("0", *m, *s),
            _ => return None,
        };
        if hours.len() > 2 || minutes.len() > 2 || seconds.len() != 2 {
            return None;
        }
        let (h, m, s) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?, seconds.parse::<u32>().ok()?);
        (m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
    })
}
#[cfg(test)]
mod tests {
    #[test]
    fn caption_times() {
        assert_eq!(super::timestamp("00:01:23.400 --> 00:01:25.100"), Some(83));
        assert_eq!(super::timestamp("[1:02:03] Hello"), Some(3723));
        assert_eq!(super::timestamp("12:72"), None);
    }
}
