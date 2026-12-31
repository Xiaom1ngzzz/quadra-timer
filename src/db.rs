use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration as StdDuration;

use chrono::{DateTime, Datelike, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::{
    validate_note, validate_quadrant, validate_scheduled_on, validate_title, BoardView, CreateTask,
    DailyStat, QuadrantStat, SessionView, StatsView, TaskStat, TaskView, UpdateTask,
};
use crate::timeutil::{
    clamp_offset, local_date, local_midnight_utc, now_utc, overlap_seconds, parse_rfc3339,
    to_rfc3339,
};

#[derive(Clone)]
pub struct AppState {
    db: Arc<Mutex<Connection>>,
}

impl AppState {
    pub fn new(conn: Connection) -> Self {
        Self {
            db: Arc::new(Mutex::new(conn)),
        }
    }

    fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.db.lock().map_err(|_| AppError::Lock)
    }
}

pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let conn = if path == ":memory:" {
        Connection::open_in_memory()?
    } else {
        Connection::open(path)?
    };
    init(&conn)?;
    Ok(conn)
}

pub fn open_path(path: &Path) -> rusqlite::Result<Connection> {
    open(path.to_str().unwrap_or("data/quadrant.db"))
}

fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(StdDuration::from_secs(3))?;
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        CREATE TABLE IF NOT EXISTS tasks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            quadrant INTEGER NOT NULL CHECK (quadrant BETWEEN 1 AND 4),
            done INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            completed_at TEXT,
            updated_at TEXT NOT NULL,
            owner_id TEXT NOT NULL DEFAULT 'local-owner'
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            started_at TEXT NOT NULL,
            ended_at TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_sessions_task ON sessions(task_id);
        CREATE INDEX IF NOT EXISTS idx_sessions_open ON sessions(ended_at);
        ",
    )?;
    ensure_scheduled_on(conn)?;
    ensure_owner_id(conn)?;
    ensure_parent_id(conn)?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tasks_owner ON tasks(owner_id);
         CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id);
         PRAGMA wal_checkpoint(TRUNCATE);",
    )?;
    Ok(())
}

fn ensure_scheduled_on(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(tasks)")?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let has_column = columns
        .filter_map(Result::ok)
        .any(|name| name == "scheduled_on");
    if !has_column {
        conn.execute("ALTER TABLE tasks ADD COLUMN scheduled_on TEXT", [])?;
        conn.execute(
            "UPDATE tasks SET scheduled_on = substr(created_at, 1, 10) WHERE scheduled_on IS NULL",
            [],
        )?;
    }
    Ok(())
}

fn ensure_parent_id(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(tasks)")?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let has_column = columns
        .filter_map(Result::ok)
        .any(|name| name == "parent_id");
    if !has_column {
        conn.execute(
            "ALTER TABLE tasks ADD COLUMN parent_id INTEGER REFERENCES tasks(id) ON DELETE CASCADE",
            [],
        )?;
    }
    Ok(())
}

fn ensure_owner_id(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(tasks)")?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let has_column = columns
        .filter_map(Result::ok)
        .any(|name| name == "owner_id");
    if !has_column {
        conn.execute(
            "ALTER TABLE tasks ADD COLUMN owner_id TEXT NOT NULL DEFAULT 'local-owner'",
            [],
        )?;
    }
    conn.execute(
        "UPDATE tasks SET owner_id = 'local-owner' WHERE owner_id IS NULL OR owner_id = ''",
        [],
    )?;
    Ok(())
}

struct TaskRow {
    id: i64,
    title: String,
    note: String,
    quadrant: i64,
    done: bool,
    created_at: String,
    completed_at: Option<String>,
    scheduled_on: Option<String>,
    parent_id: Option<i64>,
}

const TASK_COLUMNS: &str =
    "id, title, note, quadrant, done, created_at, completed_at, scheduled_on, parent_id";

fn task_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok(TaskRow {
        id: row.get(0)?,
        title: row.get(1)?,
        note: row.get(2)?,
        quadrant: row.get(3)?,
        done: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
        completed_at: row.get(6)?,
        scheduled_on: row.get(7)?,
        parent_id: row.get(8)?,
    })
}

struct SessionRow {
    id: i64,
    task_id: i64,
    started_at: String,
    ended_at: Option<String>,
}

fn load_tasks(conn: &Connection, owner: &str) -> AppResult<Vec<TaskRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS}
             FROM tasks
             WHERE owner_id = ?1
             ORDER BY done ASC, id DESC"
    ))?;
    let rows = stmt.query_map(params![owner], task_row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn load_sessions(conn: &Connection, owner: &str) -> AppResult<Vec<SessionRow>> {
    let mut stmt = conn.prepare(
        "SELECT sessions.id, sessions.task_id, sessions.started_at, sessions.ended_at
         FROM sessions
         JOIN tasks ON tasks.id = sessions.task_id
         WHERE tasks.owner_id = ?1
         ORDER BY sessions.started_at ASC, sessions.id ASC",
    )?;
    let rows = stmt.query_map(params![owner], |row| {
        Ok(SessionRow {
            id: row.get(0)?,
            task_id: row.get(1)?,
            started_at: row.get(2)?,
            ended_at: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn require_task(conn: &Connection, id: i64, owner: &str) -> AppResult<TaskRow> {
    conn.query_row(
        &format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = ?1 AND owner_id = ?2"),
        params![id, owner],
        task_row,
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

fn session_bounds(session: &SessionRow) -> Option<(DateTime<Utc>, Option<DateTime<Utc>>)> {
    let start = parse_rfc3339(&session.started_at)?;
    let end = match &session.ended_at {
        Some(value) => Some(parse_rfc3339(value)?),
        None => None,
    };
    Some((start, end))
}

fn close_open_sessions(conn: &Connection, owner: &str, now: DateTime<Utc>) -> AppResult<()> {
    conn.execute(
        "UPDATE sessions SET ended_at = ?1
         WHERE ended_at IS NULL
           AND task_id IN (SELECT id FROM tasks WHERE owner_id = ?2)",
        params![to_rfc3339(now), owner],
    )?;
    Ok(())
}

struct ParsedSession {
    task_id: i64,
    started_at: String,
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
}

fn parse_sessions(sessions: Vec<SessionRow>) -> Vec<ParsedSession> {
    sessions
        .into_iter()
        .filter_map(|session| {
            let (start, end) = session_bounds(&session)?;
            Some(ParsedSession {
                task_id: session.task_id,
                started_at: session.started_at,
                start,
                end,
            })
        })
        .collect()
}

fn group_sessions(sessions: &[ParsedSession]) -> HashMap<i64, Vec<&ParsedSession>> {
    let mut grouped = HashMap::new();
    for session in sessions {
        grouped
            .entry(session.task_id)
            .or_insert_with(Vec::new)
            .push(session);
    }
    grouped
}

fn task_view(task: TaskRow, sessions: &[&ParsedSession], now: DateTime<Utc>) -> TaskView {
    let mut total_seconds = 0;
    let mut running = false;
    let mut running_since = None;
    for session in sessions {
        total_seconds += overlap_seconds(session.start, session.end, None, now);
        if session.end.is_none() {
            running = true;
            running_since = Some(session.started_at.clone());
        }
    }
    TaskView {
        id: task.id,
        title: task.title,
        note: task.note,
        quadrant: task.quadrant,
        done: task.done,
        created_at: task.created_at,
        completed_at: task.completed_at,
        scheduled_on: task.scheduled_on,
        total_seconds,
        running,
        running_since,
        session_count: sessions.len() as i64,
        parent_id: task.parent_id,
    }
}

fn descendant_of(task: &TaskRow, root_id: i64, tasks: &[TaskRow]) -> bool {
    let mut parent_id = task.parent_id;
    while let Some(id) = parent_id {
        if id == root_id {
            return true;
        }
        parent_id = tasks
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.parent_id);
    }
    false
}

fn open_descendant_count(conn: &Connection, root_id: i64) -> AppResult<i64> {
    Ok(conn.query_row(
        "WITH RECURSIVE tree(id) AS (
             SELECT id FROM tasks WHERE parent_id = ?1
             UNION ALL
             SELECT tasks.id FROM tasks JOIN tree ON tasks.parent_id = tree.id
         )
         SELECT COUNT(*) FROM tasks
         WHERE done = 0 AND id IN (SELECT id FROM tree)",
        params![root_id],
        |row| row.get(0),
    )?)
}

fn reopen_ancestors(
    conn: &Connection,
    mut id: Option<i64>,
    owner: &str,
    now: &str,
) -> AppResult<()> {
    while let Some(current) = id {
        let task = require_task(conn, current, owner)?;
        if task.done {
            conn.execute(
                "UPDATE tasks SET done = 0, completed_at = NULL, updated_at = ?1
                 WHERE id = ?2 AND owner_id = ?3",
                params![now, current, owner],
            )?;
        }
        id = task.parent_id;
    }
    Ok(())
}

fn cascade_group(
    conn: &Connection,
    root_id: i64,
    owner: &str,
    quadrant: i64,
    scheduled_on: &Option<String>,
    now: &str,
) -> AppResult<()> {
    conn.execute(
        "WITH RECURSIVE tree(id) AS (
             SELECT id FROM tasks WHERE parent_id = ?1
             UNION ALL
             SELECT tasks.id FROM tasks JOIN tree ON tasks.parent_id = tree.id
         )
         UPDATE tasks SET quadrant = ?2, scheduled_on = ?3, updated_at = ?4
         WHERE owner_id = ?5 AND id IN (SELECT id FROM tree)",
        params![root_id, quadrant, scheduled_on, now, owner],
    )?;
    Ok(())
}

pub fn board(state: &AppState, owner: &str, tz_offset: i32) -> AppResult<BoardView> {
    let conn = state.lock()?;
    let now = now_utc();
    let tasks = load_tasks(&conn, owner)?;
    let sessions = parse_sessions(load_sessions(&conn, owner)?);
    let grouped = group_sessions(&sessions);
    let views: Vec<TaskView> = tasks
        .into_iter()
        .map(|task| {
            let task_sessions = grouped.get(&task.id).map(Vec::as_slice).unwrap_or(&[]);
            task_view(task, task_sessions, now)
        })
        .collect();
    let active_task_id = views.iter().find(|task| task.running).map(|task| task.id);
    let today_start = local_midnight_utc(
        local_date(now, clamp_offset(tz_offset)),
        clamp_offset(tz_offset),
    );
    let today_seconds = sessions
        .iter()
        .map(|session| overlap_seconds(session.start, session.end, Some(today_start), now))
        .sum();
    Ok(BoardView {
        now: to_rfc3339(now),
        active_task_id,
        today_seconds,
        tasks: views,
    })
}

pub fn create_task(
    state: &AppState,
    owner: &str,
    input: CreateTask,
    tz_offset: i32,
) -> AppResult<BoardView> {
    let title = validate_title(&input.title).map_err(AppError::BadRequest)?;
    let note = validate_note(input.note.as_deref().unwrap_or("")).map_err(AppError::BadRequest)?;
    let mut quadrant = validate_quadrant(input.quadrant).map_err(AppError::BadRequest)?;
    let mut scheduled_on = match input.scheduled_on.as_deref() {
        None => Some(
            local_date(now_utc(), clamp_offset(tz_offset))
                .format("%Y-%m-%d")
                .to_string(),
        ),
        Some("") => None,
        Some(value) => Some(validate_scheduled_on(value).map_err(AppError::BadRequest)?),
    };
    let conn = state.lock()?;
    if let Some(parent_id) = input.parent_id {
        let parent = require_task(&conn, parent_id, owner)?;
        if parent.parent_id.is_some() {
            return Err(AppError::BadRequest("子任务只能添加一层".into()));
        }
        // Subtasks stay with their parent in the same quadrant and date group.
        quadrant = parent.quadrant;
        scheduled_on = parent.scheduled_on.clone();
        reopen_ancestors(&conn, Some(parent.id), owner, &to_rfc3339(now_utc()))?;
    }
    let now = to_rfc3339(now_utc());
    conn.execute(
        "INSERT INTO tasks (title, note, quadrant, done, created_at, updated_at, scheduled_on, owner_id, parent_id)
         VALUES (?1, ?2, ?3, 0, ?4, ?4, ?5, ?6, ?7)",
        params![title, note, quadrant, now, scheduled_on, owner, input.parent_id],
    )?;
    drop(conn);
    board(state, owner, tz_offset)
}

pub fn update_task(
    state: &AppState,
    owner: &str,
    id: i64,
    input: UpdateTask,
    tz_offset: i32,
) -> AppResult<BoardView> {
    let conn = state.lock()?;
    let current = require_task(&conn, id, owner)?;
    let title = match input.title {
        Some(value) => validate_title(&value).map_err(AppError::BadRequest)?,
        None => current.title,
    };
    let note = match input.note {
        Some(value) => validate_note(&value).map_err(AppError::BadRequest)?,
        None => current.note,
    };
    let mut quadrant = match input.quadrant {
        Some(value) => validate_quadrant(value).map_err(AppError::BadRequest)?,
        None => current.quadrant,
    };
    let done = input.done.unwrap_or(current.done);
    let mut scheduled_on = match input.scheduled_on {
        None => current.scheduled_on,
        Some(None) => None,
        Some(Some(value)) if value.trim().is_empty() => None,
        Some(Some(value)) => Some(validate_scheduled_on(&value).map_err(AppError::BadRequest)?),
    };
    if current.parent_id.is_some() {
        // Keep a subtask aligned with its parent.
        let parent = require_task(&conn, current.parent_id.unwrap(), owner)?;
        quadrant = parent.quadrant;
        scheduled_on = parent.scheduled_on.clone();
    }
    if done && !current.done && open_descendant_count(&conn, id)? > 0 {
        return Err(AppError::BadRequest(
            "还有未完成的子任务，不能完成这项事项".into(),
        ));
    }
    let now = now_utc();
    let now_text = to_rfc3339(now);
    let completed_at = if done {
        current.completed_at.or(Some(now_text.clone()))
    } else {
        None
    };
    if done && !current.done {
        conn.execute(
            "UPDATE sessions SET ended_at = ?1 WHERE task_id = ?2 AND ended_at IS NULL",
            params![now_text, id],
        )?;
    }
    conn.execute(
        "UPDATE tasks
         SET title = ?1, note = ?2, quadrant = ?3, done = ?4, completed_at = ?5, updated_at = ?6, scheduled_on = ?7
         WHERE id = ?8 AND owner_id = ?9",
        params![
            title,
            note,
            quadrant,
            done as i64,
            completed_at,
            now_text,
            scheduled_on.clone(),
            id,
            owner
        ],
    )?;
    cascade_group(&conn, id, owner, quadrant, &scheduled_on, &now_text)?;
    if !done {
        reopen_ancestors(&conn, current.parent_id, owner, &now_text)?;
    }
    drop(conn);
    board(state, owner, tz_offset)
}

pub fn delete_task(state: &AppState, owner: &str, id: i64, tz_offset: i32) -> AppResult<BoardView> {
    let conn = state.lock()?;
    require_task(&conn, id, owner)?;
    conn.execute(
        "DELETE FROM tasks WHERE id = ?1 AND owner_id = ?2",
        params![id, owner],
    )?;
    drop(conn);
    board(state, owner, tz_offset)
}

pub fn start_timer(state: &AppState, owner: &str, id: i64, tz_offset: i32) -> AppResult<BoardView> {
    let conn = state.lock()?;
    let task = require_task(&conn, id, owner)?;
    if task.done {
        return Err(AppError::BadRequest(
            "已完成的事项不能开始计时，请先恢复".into(),
        ));
    }
    let already_running: Option<i64> = conn
        .query_row(
            "SELECT sessions.task_id
             FROM sessions
             JOIN tasks ON tasks.id = sessions.task_id
             WHERE sessions.ended_at IS NULL AND tasks.owner_id = ?1
             LIMIT 1",
            params![owner],
            |row| row.get(0),
        )
        .optional()?;
    if already_running == Some(id) {
        drop(conn);
        return board(state, owner, tz_offset);
    }
    let now = now_utc();
    close_open_sessions(&conn, owner, now)?;
    conn.execute(
        "INSERT INTO sessions (task_id, started_at, ended_at) VALUES (?1, ?2, NULL)",
        params![id, to_rfc3339(now)],
    )?;
    drop(conn);
    board(state, owner, tz_offset)
}

pub fn stop_timer(state: &AppState, owner: &str, id: i64, tz_offset: i32) -> AppResult<BoardView> {
    let conn = state.lock()?;
    require_task(&conn, id, owner)?;
    let now = to_rfc3339(now_utc());
    conn.execute(
        "UPDATE sessions SET ended_at = ?1 WHERE task_id = ?2 AND ended_at IS NULL",
        params![now, id],
    )?;
    drop(conn);
    board(state, owner, tz_offset)
}

pub fn list_sessions(state: &AppState, owner: &str, id: i64) -> AppResult<Vec<SessionView>> {
    let conn = state.lock()?;
    require_task(&conn, id, owner)?;
    let now = now_utc();
    let sessions = load_sessions(&conn, owner)?;
    Ok(sessions
        .into_iter()
        .filter(|session| session.task_id == id)
        .rev()
        .filter_map(|session| {
            let (start, end) = session_bounds(&session)?;
            Some(SessionView {
                id: session.id,
                task_id: session.task_id,
                started_at: session.started_at,
                ended_at: session.ended_at,
                seconds: overlap_seconds(start, end, None, now),
                running: end.is_none(),
            })
        })
        .collect())
}

fn range_start(
    range: &str,
    now: DateTime<Utc>,
    offset: i32,
) -> AppResult<(String, Option<DateTime<Utc>>)> {
    let today = local_date(now, offset);
    match range {
        "today" => Ok(("today".into(), Some(local_midnight_utc(today, offset)))),
        "week" => {
            let weekday = today.weekday().num_days_from_monday();
            let start = today - Duration::days(i64::from(weekday));
            Ok(("week".into(), Some(local_midnight_utc(start, offset))))
        }
        "month" => {
            let start = today.with_day(1).expect("first day");
            Ok(("month".into(), Some(local_midnight_utc(start, offset))))
        }
        "all" => Ok(("all".into(), None)),
        _ => Err(AppError::BadRequest(
            "统计范围只能是 today、week、month 或 all".into(),
        )),
    }
}

pub fn stats(state: &AppState, owner: &str, range: &str, tz_offset: i32) -> AppResult<StatsView> {
    let conn = state.lock()?;
    let now = now_utc();
    let offset = clamp_offset(tz_offset);
    let (range_name, window_start) = range_start(range, now, offset)?;
    let tasks = load_tasks(&conn, owner)?;
    let sessions = parse_sessions(load_sessions(&conn, owner)?);
    let grouped = group_sessions(&sessions);

    let mut by_quadrant = (1..=4)
        .map(|quadrant| QuadrantStat {
            quadrant,
            seconds: 0,
            task_count: 0,
            completed_count: 0,
        })
        .collect::<Vec<_>>();

    let mut top_tasks = Vec::new();
    let mut total_seconds = 0;
    let mut session_count = 0;
    let mut completed_count = 0;
    let parents: Vec<&TaskRow> = tasks
        .iter()
        .filter(|task| task.parent_id.is_none())
        .collect();
    let open_count = parents.iter().filter(|task| !task.done).count() as i64;

    for task in &parents {
        let quadrant = &mut by_quadrant[(task.quadrant - 1) as usize];
        quadrant.task_count += 1;
        if task.done {
            if let Some(completed_at) = task.completed_at.as_deref().and_then(parse_rfc3339) {
                let in_range = window_start
                    .map(|start| completed_at >= start)
                    .unwrap_or(true)
                    && completed_at <= now;
                if in_range {
                    completed_count += 1;
                    quadrant.completed_count += 1;
                }
            }
        }

        let mut task_seconds = 0;
        let mut task_sessions = 0;
        let family: Vec<i64> = tasks
            .iter()
            .filter(|item| item.id == task.id || descendant_of(item, task.id, &tasks))
            .map(|item| item.id)
            .collect();
        for family_id in family {
            if let Some(task_session_rows) = grouped.get(&family_id) {
                for session in task_session_rows {
                    let seconds = overlap_seconds(session.start, session.end, window_start, now);
                    let end_point = session.end.unwrap_or(now).min(now);
                    let overlaps = end_point >= session.start
                        && session.start <= now
                        && window_start.map(|bound| end_point >= bound).unwrap_or(true);
                    if overlaps {
                        task_sessions += 1;
                    }
                    task_seconds += seconds;
                }
            }
        }
        total_seconds += task_seconds;
        session_count += task_sessions;
        quadrant.seconds += task_seconds;
        if task_seconds > 0 {
            top_tasks.push(TaskStat {
                id: task.id,
                title: task.title.clone(),
                quadrant: task.quadrant,
                seconds: task_seconds,
                session_count: task_sessions,
            });
        }
    }

    top_tasks.sort_by(|a, b| b.seconds.cmp(&a.seconds).then(a.id.cmp(&b.id)));
    top_tasks.truncate(8);

    let today = local_date(now, offset);
    let mut daily = Vec::new();
    for delta in (0..7).rev() {
        let date = today - Duration::days(delta);
        let day_start = local_midnight_utc(date, offset);
        let day_end = day_start + Duration::days(1);
        let seconds = sessions
            .iter()
            .map(|session| {
                overlap_seconds(
                    session.start,
                    session.end,
                    Some(day_start),
                    day_end.min(now),
                )
            })
            .sum();
        daily.push(DailyStat {
            date: date.to_string(),
            seconds,
        });
    }

    Ok(StatsView {
        range: range_name,
        total_seconds,
        session_count,
        completed_count,
        open_count,
        by_quadrant,
        daily,
        top_tasks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CreateTask, UpdateTask};

    fn state() -> AppState {
        AppState::new(open(":memory:").unwrap())
    }

    #[test]
    fn timer_can_start_and_stop_repeatedly() {
        let state = state();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "写方案".into(),
                note: None,
                quadrant: 2,
                scheduled_on: None,
                parent_id: None,
            },
            480,
        )
        .unwrap();
        let id = board(&state, "owner-a", 480).unwrap().tasks[0].id;
        start_timer(&state, "owner-a", id, 480).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        stop_timer(&state, "owner-a", id, 480).unwrap();
        start_timer(&state, "owner-a", id, 480).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let board = stop_timer(&state, "owner-a", id, 480).unwrap();
        let task = &board.tasks[0];
        assert_eq!(task.session_count, 2);
        assert!(task.total_seconds >= 2);
        assert!(!task.running);
        let sessions = list_sessions(&state, "owner-a", id).unwrap();
        assert_eq!(sessions.len(), 2);
        assert!(sessions.iter().all(|session| !session.running));
    }

    #[test]
    fn starting_another_task_closes_the_open_session() {
        let state = state();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "事项甲".into(),
                note: None,
                quadrant: 1,
                scheduled_on: None,
                parent_id: None,
            },
            480,
        )
        .unwrap();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "事项乙".into(),
                note: None,
                quadrant: 3,
                scheduled_on: None,
                parent_id: None,
            },
            480,
        )
        .unwrap();
        let tasks = board(&state, "owner-a", 480).unwrap().tasks;
        let first = tasks.iter().find(|task| task.title == "事项甲").unwrap().id;
        let second = tasks.iter().find(|task| task.title == "事项乙").unwrap().id;
        start_timer(&state, "owner-a", first, 480).unwrap();
        let board = start_timer(&state, "owner-a", second, 480).unwrap();
        assert_eq!(board.active_task_id, Some(second));
        let first_task = board.tasks.iter().find(|task| task.id == first).unwrap();
        assert!(!first_task.running);
        assert_eq!(first_task.session_count, 1);
    }

    #[test]
    fn owners_cannot_see_or_change_each_others_tasks() {
        let state = state();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "甲的事项".into(),
                note: None,
                quadrant: 1,
                scheduled_on: None,
                parent_id: None,
            },
            480,
        )
        .unwrap();
        let id = board(&state, "owner-a", 480).unwrap().tasks[0].id;
        assert!(board(&state, "owner-b", 480).unwrap().tasks.is_empty());
        assert!(delete_task(&state, "owner-b", id, 480).is_err());
        assert!(start_timer(&state, "owner-b", id, 480).is_err());
        assert_eq!(board(&state, "owner-a", 480).unwrap().tasks.len(), 1);
    }

    #[test]
    fn parent_waits_for_every_subtask() {
        let state = state();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "准备出差".into(),
                note: None,
                quadrant: 2,
                scheduled_on: Some("2026-12-30".into()),
                parent_id: None,
            },
            480,
        )
        .unwrap();
        let parent_id = board(&state, "owner-a", 480).unwrap().tasks[0].id;
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "订车票".into(),
                note: None,
                quadrant: 1,
                scheduled_on: None,
                parent_id: Some(parent_id),
            },
            480,
        )
        .unwrap();
        let child = board(&state, "owner-a", 480)
            .unwrap()
            .tasks
            .into_iter()
            .find(|task| task.parent_id == Some(parent_id))
            .unwrap();
        let nested = create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "核对护照".into(),
                note: None,
                quadrant: 1,
                scheduled_on: None,
                parent_id: Some(child.id),
            },
            480,
        );
        assert!(nested.is_err());
        assert_eq!(child.quadrant, 2);
        assert_eq!(child.scheduled_on.as_deref(), Some("2026-12-30"));

        let blocked = update_task(
            &state,
            "owner-a",
            parent_id,
            UpdateTask {
                title: None,
                note: None,
                quadrant: None,
                done: Some(true),
                scheduled_on: None,
            },
            480,
        );
        assert!(blocked.is_err());

        update_task(
            &state,
            "owner-a",
            child.id,
            UpdateTask {
                title: None,
                note: None,
                quadrant: None,
                done: Some(true),
                scheduled_on: None,
            },
            480,
        )
        .unwrap();
        let parent = update_task(
            &state,
            "owner-a",
            parent_id,
            UpdateTask {
                title: None,
                note: None,
                quadrant: None,
                done: Some(true),
                scheduled_on: None,
            },
            480,
        )
        .unwrap()
        .tasks
        .into_iter()
        .find(|task| task.id == parent_id)
        .unwrap();
        assert!(parent.done);

        let reopened = update_task(
            &state,
            "owner-a",
            child.id,
            UpdateTask {
                title: None,
                note: None,
                quadrant: None,
                done: Some(false),
                scheduled_on: None,
            },
            480,
        )
        .unwrap()
        .tasks
        .into_iter()
        .find(|task| task.id == parent_id)
        .unwrap();
        assert!(!reopened.done);
    }

    #[test]
    fn parent_total_includes_subtask_time() {
        let state = state();
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "写方案".into(),
                note: None,
                quadrant: 2,
                scheduled_on: None,
                parent_id: None,
            },
            480,
        )
        .unwrap();
        let parent_id = board(&state, "owner-a", 480).unwrap().tasks[0].id;
        create_task(
            &state,
            "owner-a",
            CreateTask {
                title: "列提纲".into(),
                note: None,
                quadrant: 2,
                scheduled_on: None,
                parent_id: Some(parent_id),
            },
            480,
        )
        .unwrap();
        let child_id = board(&state, "owner-a", 480)
            .unwrap()
            .tasks
            .into_iter()
            .find(|task| task.parent_id == Some(parent_id))
            .unwrap()
            .id;
        start_timer(&state, "owner-a", child_id, 480).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        stop_timer(&state, "owner-a", child_id, 480).unwrap();
        let stats = stats(&state, "owner-a", "all", 480).unwrap();
        assert!(stats.total_seconds >= 1);
        assert_eq!(stats.top_tasks[0].id, parent_id);
        assert!(stats.top_tasks[0].seconds >= 1);
    }
}
