use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct TaskView {
    pub id: i64,
    pub title: String,
    pub note: String,
    pub quadrant: i64,
    pub done: bool,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub scheduled_on: Option<String>,
    pub total_seconds: i64,
    pub running: bool,
    pub running_since: Option<String>,
    pub session_count: i64,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub id: i64,
    pub task_id: i64,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub seconds: i64,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BoardView {
    pub now: String,
    pub active_task_id: Option<i64>,
    pub today_seconds: i64,
    pub tasks: Vec<TaskView>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTask {
    pub title: String,
    pub note: Option<String>,
    pub quadrant: i64,
    pub scheduled_on: Option<String>,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTask {
    pub title: Option<String>,
    pub note: Option<String>,
    pub quadrant: Option<i64>,
    pub done: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_nullable_patch")]
    pub scheduled_on: Option<Option<String>>,
}

fn deserialize_nullable_patch<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct StatsQuery {
    pub range: Option<String>,
    pub tz_offset: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuadrantStat {
    pub quadrant: i64,
    pub seconds: i64,
    pub task_count: i64,
    pub completed_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DailyStat {
    pub date: String,
    pub seconds: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskStat {
    pub id: i64,
    pub title: String,
    pub quadrant: i64,
    pub seconds: i64,
    pub session_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsView {
    pub range: String,
    pub total_seconds: i64,
    pub session_count: i64,
    pub completed_count: i64,
    pub open_count: i64,
    pub by_quadrant: Vec<QuadrantStat>,
    pub daily: Vec<DailyStat>,
    pub top_tasks: Vec<TaskStat>,
}

pub fn validate_title(title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("请填写事项名称".into());
    }
    if title.chars().count() > 80 {
        return Err("事项名称最多 80 个字".into());
    }
    Ok(title.to_string())
}

pub fn validate_note(note: &str) -> Result<String, String> {
    let note = note.trim();
    if note.chars().count() > 500 {
        return Err("备注最多 500 个字".into());
    }
    Ok(note.to_string())
}

pub fn validate_quadrant(quadrant: i64) -> Result<i64, String> {
    if (1..=4).contains(&quadrant) {
        Ok(quadrant)
    } else {
        Err("象限只能是 1 到 4".into())
    }
}

pub fn validate_scheduled_on(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("日期格式应为 YYYY-MM-DD".into());
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map(|date| date.to_string())
        .map_err(|_| "日期格式应为 YYYY-MM-DD".into())
}
