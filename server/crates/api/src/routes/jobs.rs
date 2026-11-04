//! Reading background jobs. Progress events come with SRV-022.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_db::JobRow;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{Need, ViewJobs};
use crate::problem::{ApiError, Problem};
use crate::routes::rfc3339;

/// Where a job stands.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JobState {
    /// Waiting for a worker.
    Queued,
    /// A worker has it.
    Running,
    /// Finished.
    Succeeded,
    /// Gave up. `error_code` says why.
    Failed,
    /// A state this build doesn't know.
    Unknown,
}

/// A background job.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "job_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "kind": "library.scan",
    "state": "succeeded",
    "attempts": 1,
    "created_at": "2026-11-04T12:00:00Z",
    "started_at": "2026-11-04T12:00:01Z",
    "finished_at": "2026-11-04T12:00:09Z",
    "result": {"files_seen": 61, "probed": 60, "probe_failures": 1}
}))]
pub(crate) struct Job {
    /// The job's ID.
    pub id: String,
    /// What sort of work it is.
    pub kind: String,
    /// Where it stands.
    pub state: JobState,
    /// How many times a worker has started it.
    pub attempts: i64,
    /// When it was queued.
    pub created_at: String,
    /// When a worker last started it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    /// When it ended for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    /// What it produced, as a JSON object specific to its kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    /// Why the last attempt failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

impl From<JobRow> for Job {
    fn from(row: JobRow) -> Self {
        Job {
            id: row.id,
            kind: row.kind,
            state: match row.state.as_str() {
                "queued" => JobState::Queued,
                "running" => JobState::Running,
                "succeeded" => JobState::Succeeded,
                "failed" => JobState::Failed,
                _ => JobState::Unknown,
            },
            attempts: row.attempts,
            created_at: rfc3339(row.created_at_ms),
            started_at: row.started_at_ms.map(rfc3339),
            finished_at: row.finished_at_ms.map(rfc3339),
            result: row.result_json.and_then(|r| serde_json::from_str(&r).ok()),
            error_code: row.error_code,
        }
    }
}

/// Read one job.
///
/// Clients poll this for now. Progress events come with the WebSocket channel.
#[utoipa::path(
    get,
    path = "/api/v1/jobs/{job_id}",
    operation_id = "get_job",
    tag = "jobs",
    security(("access_token" = [])),
    params(("job_id" = String, Path, description = "The job's ID")),
    responses(
        (status = 200, description = "The job", body = Job),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such job", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_job(
    _: Need<ViewJobs>,
    State(state): State<AppState>,
    Path(job_id): Path<String>,
) -> Result<Json<Job>, ApiError> {
    let job = state.queue.get(&job_id).await?;
    job.map(|row| Json(row.into())).ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "JOB.NOT_FOUND",
            "That job doesn't exist.",
        )
    })
}
