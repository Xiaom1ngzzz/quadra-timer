const QUADRANTS = [
  { id: 1, title: "重要且紧急", hint: "先处理，避免继续拖延" },
  { id: 2, title: "重要不紧急", hint: "留出整块时间推进" },
  { id: 3, title: "紧急不重要", hint: "尽快了结，或交给别人" },
  { id: 4, title: "不重要不紧急", hint: "有空再看，避免占满注意力" },
];

const SAMPLE_TASKS = [
  { title: "回复客户的紧急邮件", quadrant: 1, dayOffset: 0 },
  { title: "整理下周的学习计划", quadrant: 2, dayOffset: 1 },
  { title: "处理报销流程", quadrant: 3, dayOffset: 0 },
  { title: "清理桌面和下载文件夹", quadrant: 4, dayOffset: 3 },
];

const TIME_GROUPS = [
  { id: "overdue", title: "已逾期" },
  { id: "today", title: "今天" },
  { id: "tomorrow", title: "明天" },
  { id: "later", title: "以后" },
  { id: "unscheduled", title: "未安排" },
  { id: "done", title: "已完成" },
];

const state = {
  view: "list",
  range: "today",
  board: null,
  stats: null,
  showDone: false,
  listQuadrant: 1,
  fetchedAt: 0,
  editingId: null,
  busy: false,
};

const els = {
  banner: document.getElementById("banner"),
  status: document.getElementById("status"),
  listView: document.getElementById("list-view"),
  boardView: document.getElementById("board-view"),
  statsView: document.getElementById("stats-view"),
  todoList: document.getElementById("todo-list"),
  board: document.getElementById("board"),
  stats: document.getElementById("stats"),
  todayTotal: document.getElementById("today-total"),
  listAdd: document.getElementById("list-add"),
  listTitle: document.getElementById("list-title"),
  listDate: document.getElementById("list-date"),
  listQuadrant: document.getElementById("list-quadrant"),
  editor: document.getElementById("editor"),
  editorForm: document.getElementById("editor-form"),
  editTitle: document.getElementById("edit-title"),
  editNote: document.getElementById("edit-note"),
  editDate: document.getElementById("edit-date"),
  editQuadrant: document.getElementById("edit-quadrant"),
  sessionList: document.getElementById("session-list"),
  sessionEmpty: document.getElementById("session-empty"),
};

function tzOffset() {
  return -new Date().getTimezoneOffset();
}

function withTz(path) {
  const join = path.includes("?") ? "&" : "?";
  return `${path}${join}tz_offset=${tzOffset()}`;
}

function localDateString(offsetDays = 0) {
  const date = new Date();
  date.setHours(12, 0, 0, 0);
  date.setDate(date.getDate() + offsetDays);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function formatDuration(totalSeconds) {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = seconds % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatHuman(totalSeconds) {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (h === 0 && m === 0) return `${seconds} 秒`;
  if (h === 0) return `${m} 分钟`;
  if (m === 0) return `${h} 小时`;
  return `${h} 小时 ${m} 分钟`;
}

function liveSeconds(task) {
  if (!task.running) return task.total_seconds;
  return task.total_seconds + (Date.now() - state.fetchedAt) / 1000;
}

function liveTodaySeconds() {
  if (!state.board) return 0;
  const running = state.board.tasks.some((task) => task.running);
  if (!running) return state.board.today_seconds;
  return state.board.today_seconds + (Date.now() - state.fetchedAt) / 1000;
}

function setBanner(message, isError = false) {
  els.banner.hidden = !message;
  els.banner.textContent = message || "";
  els.banner.classList.toggle("is-error", Boolean(isError));
}

function setStatus(message) {
  els.status.hidden = !message;
  els.status.textContent = message || "";
}

async function api(path, options = {}) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch(withTz(path), {
      headers: { "Content-Type": "application/json", ...(options.headers || {}) },
      ...options,
      signal: controller.signal,
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) {
      throw new Error(data.error || "请求失败");
    }
    return data;
  } catch (error) {
    if (error && error.name === "AbortError") {
      throw new Error("请求超时，请重试");
    }
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

function readBootstrap() {
  const node = document.getElementById("bootstrap-board");
  if (!node || !node.textContent.trim() || node.textContent.includes("__BOOTSTRAP__")) return null;
  try {
    return JSON.parse(node.textContent);
  } catch {
    return null;
  }
}

function applyBoard(board) {
  state.board = board;
  state.fetchedAt = Date.now();
  render();
}

async function loadBoard() {
  const boot = readBootstrap();
  if (boot && !state.board) {
    setStatus("");
    applyBoard(boot);
  } else if (!state.board) {
    setStatus("正在读取清单…");
  }
  try {
    const board = await api("/api/board");
    setBanner("");
    setStatus("");
    applyBoard(board);
  } catch (error) {
    setStatus("");
    if (!state.board) {
      setBanner(error.message || "清单读取失败，请稍后重试", true);
    }
  }
}

async function loadStats() {
  try {
    state.stats = await api(`/api/stats?range=${state.range}`);
    setBanner("");
    renderStats();
  } catch (error) {
    setBanner(error.message || "统计读取失败，请稍后重试", true);
  }
}

async function mutate(path, options) {
  if (state.busy) return;
  state.busy = true;
  try {
    const board = await api(path, options);
    setBanner("");
    applyBoard(board);
    if (state.view === "stats") await loadStats();
  } catch (error) {
    setBanner(error.message || "操作失败", true);
  } finally {
    state.busy = false;
  }
}

function visibleTasks() {
  return state.board.tasks.filter((task) => state.showDone || !task.done);
}

function timeGroupId(task) {
  if (task.done) return "done";
  if (!task.scheduled_on) return "unscheduled";
  const today = localDateString(0);
  const tomorrow = localDateString(1);
  if (task.scheduled_on < today) return "overdue";
  if (task.scheduled_on === today) return "today";
  if (task.scheduled_on === tomorrow) return "tomorrow";
  return "later";
}

function sortTasks(tasks) {
  return [...tasks].sort((a, b) => {
    if (a.running !== b.running) return a.running ? -1 : 1;
    const dateA = a.scheduled_on || "9999-99-99";
    const dateB = b.scheduled_on || "9999-99-99";
    if (dateA !== dateB) return dateA.localeCompare(dateB);
    return b.id - a.id;
  });
}

function render() {
  document.querySelectorAll(".tab").forEach((tab) => {
    tab.classList.toggle("is-active", tab.dataset.view === state.view);
  });
  els.listView.hidden = state.view !== "list";
  els.boardView.hidden = state.view !== "board";
  els.statsView.hidden = state.view !== "stats";
  if (!state.board) return;

  els.todayTotal.textContent = `今日专注 ${formatHuman(liveTodaySeconds())}`;
  document.querySelectorAll(".show-done").forEach((input) => {
    input.checked = state.showDone;
  });
  document.querySelectorAll(".seed-btn").forEach((button) => {
    button.hidden = state.board.tasks.length > 0;
  });
  if (!els.listDate.value) els.listDate.value = localDateString(0);
  if (state.view === "list") renderList();
  if (state.view === "board") renderBoard();
  if (state.view === "stats") renderStats();
}

function renderList() {
  const groups = TIME_GROUPS.map((group) => ({
    ...group,
    tasks: sortTasks(visibleTasks().filter((task) => timeGroupId(task) === group.id)),
  })).filter((group) => group.tasks.length > 0);

  if (!groups.length) {
    els.todoList.innerHTML = `<p class="empty">清单还是空的。先加一件今天要做的事。</p>`;
    return;
  }

  els.todoList.innerHTML = groups
    .map(
      (group) => `
      <section class="time-group" data-group="${group.id}">
        <h2>${group.title}<span>${group.tasks.length}</span></h2>
        <div class="task-list">${group.tasks.map((task) => renderTask(task, true)).join("")}</div>
      </section>`
    )
    .join("");
}

function renderBoard() {
  const drafts = {};
  els.board.querySelectorAll("input[data-draft]").forEach((input) => {
    drafts[input.dataset.draft] = input.value;
  });

  els.board.innerHTML = QUADRANTS.map((quadrant) => {
    const tasks = sortTasks(
      visibleTasks().filter((task) => task.quadrant === quadrant.id)
    );
    const body = tasks.length
      ? `<div class="task-list">${tasks.map((task) => renderTask(task, false)).join("")}</div>`
      : `<p class="empty">这一格还是空的。把要做的事记在这里。</p>`;
    return `
      <article class="quadrant" data-q="${quadrant.id}">
        <div class="quadrant-head">
          <div>
            <h2>${quadrant.title}</h2>
            <p class="hint">${quadrant.hint}</p>
          </div>
        </div>
        <form class="add-form" data-quadrant="${quadrant.id}">
          <input data-draft="${quadrant.id}" maxlength="80" placeholder="添加一项事务" />
          <button class="primary" type="submit">添加</button>
        </form>
        ${body}
      </article>
    `;
  }).join("");

  Object.entries(drafts).forEach(([quadrant, value]) => {
    const input = els.board.querySelector(`input[data-draft="${quadrant}"]`);
    if (input) input.value = value;
  });
}

function renderTask(task, showDate) {
  const quadrant = QUADRANTS.find((item) => item.id === task.quadrant);
  const note = task.note ? `<p class="task-note">${escapeHtml(task.note)}</p>` : "";
  const meta = showDate
    ? `<p class="task-meta"><span class="swatch q${task.quadrant}" title="${quadrant.title}"></span>${escapeHtml(task.scheduled_on || "未安排")}</p>`
    : task.scheduled_on
      ? `<p class="task-meta">${escapeHtml(task.scheduled_on)}</p>`
      : "";
  const timerLabel = task.done ? "已完成" : task.running ? "暂停" : "开始计时";
  return `
    <article class="task q${task.quadrant} ${task.running ? "is-running" : ""} ${task.done ? "is-done" : ""}" data-id="${task.id}">
      <div class="task-title">
        <strong>${escapeHtml(task.title)}</strong>
        <span class="timer" data-timer="${task.id}">${formatDuration(liveSeconds(task))}</span>
      </div>
      ${meta}
      ${note}
      <div class="task-actions">
        <button type="button" class="timer-btn ${task.running ? "is-running" : ""}" data-action="timer" ${task.done ? "disabled" : ""}>${timerLabel}</button>
        <button type="button" class="ghost" data-action="toggle">${task.done ? "恢复" : "完成"}</button>
        <button type="button" class="ghost" data-action="edit">详情</button>
        <button type="button" class="ghost" data-action="delete">删除</button>
      </div>
    </article>
  `;
}

function renderStats() {
  if (!state.stats) {
    els.stats.innerHTML = `<p class="status">正在汇总统计…</p>`;
    return;
  }
  const stats = state.stats;
  const maxQuadrant = Math.max(1, ...stats.by_quadrant.map((item) => item.seconds));
  const maxDay = Math.max(1, ...stats.daily.map((item) => item.seconds));
  const maxTask = Math.max(1, ...stats.top_tasks.map((item) => item.seconds));
  const names = Object.fromEntries(QUADRANTS.map((item) => [item.id, item.title]));

  els.stats.innerHTML = `
    <section class="stat-grid">
      <article class="stat-card"><span>专注时长</span><strong>${formatHuman(stats.total_seconds)}</strong></article>
      <article class="stat-card"><span>计时段数</span><strong>${stats.session_count}</strong></article>
      <article class="stat-card"><span>完成事项</span><strong>${stats.completed_count}</strong></article>
      <article class="stat-card"><span>未完成事项</span><strong>${stats.open_count}</strong></article>
    </section>
    <section class="panel">
      <h2>四象限耗时</h2>
      <div class="bars">
        ${stats.by_quadrant
          .map(
            (item) => `
          <div class="bar-row">
            <span>${names[item.quadrant]}</span>
            <div class="track"><div class="fill q${item.quadrant}" style="width:${(item.seconds / maxQuadrant) * 100}%"></div></div>
            <strong>${formatHuman(item.seconds)}</strong>
          </div>`
          )
          .join("")}
      </div>
    </section>
    <section class="panel">
      <h2>近七日</h2>
      <div class="days">
        ${stats.daily
          .map(
            (item) => `
          <div class="day-row">
            <span>${item.date.slice(5)}</span>
            <div class="track"><div class="fill day" style="width:${(item.seconds / maxDay) * 100}%"></div></div>
            <strong>${formatHuman(item.seconds)}</strong>
          </div>`
          )
          .join("")}
      </div>
    </section>
    <section class="panel">
      <h2>事项排行</h2>
      ${
        stats.top_tasks.length
          ? `<div class="rank">${stats.top_tasks
              .map(
                (item) => `
            <div class="rank-row">
              <span title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</span>
              <div class="track"><div class="fill q${item.quadrant}" style="width:${(item.seconds / maxTask) * 100}%"></div></div>
              <strong>${formatHuman(item.seconds)}</strong>
            </div>`
              )
              .join("")}</div>`
          : `<p class="empty">这个范围内还没有计时。回到清单，给一件事按下开始。</p>`
      }
    </section>
  `;
}

function escapeHtml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function tick() {
  if (!state.board) return;
  els.todayTotal.textContent = `今日专注 ${formatHuman(liveTodaySeconds())}`;
  state.board.tasks.forEach((task) => {
    document.querySelectorAll(`[data-timer="${task.id}"]`).forEach((node) => {
      node.textContent = formatDuration(liveSeconds(task));
    });
  });
}

async function openEditor(task) {
  state.editingId = task.id;
  els.editTitle.value = task.title;
  els.editNote.value = task.note;
  els.editDate.value = task.scheduled_on || "";
  els.editQuadrant.value = String(task.quadrant);
  els.sessionList.innerHTML = "";
  els.sessionEmpty.hidden = false;
  els.editor.showModal();
  try {
    const sessions = await api(`/api/tasks/${task.id}/sessions`);
    els.sessionEmpty.hidden = sessions.length > 0;
    els.sessionList.innerHTML = sessions
      .map((session) => {
        const end = session.running ? "进行中" : formatClock(session.ended_at);
        return `<li>${formatClock(session.started_at)} 至 ${end} · ${formatDuration(session.seconds)}</li>`;
      })
      .join("");
  } catch (error) {
    setBanner(error.message || "计时记录读取失败", true);
  }
}

function formatClock(value) {
  if (!value) return "";
  const date = new Date(value);
  return `${date.getMonth() + 1}/${date.getDate()} ${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

async function handleTaskAction(event) {
  const button = event.target.closest("[data-action]");
  const card = event.target.closest(".task");
  if (!button || !card || !state.board) return;
  const task = state.board.tasks.find((item) => item.id === Number(card.dataset.id));
  if (!task) return;
  if (button.dataset.action === "timer") {
    const path = task.running ? `/api/tasks/${task.id}/timer/stop` : `/api/tasks/${task.id}/timer/start`;
    await mutate(path, { method: "POST", body: "{}" });
  } else if (button.dataset.action === "toggle") {
    await mutate(`/api/tasks/${task.id}`, {
      method: "PATCH",
      body: JSON.stringify({ done: !task.done }),
    });
  } else if (button.dataset.action === "edit") {
    await openEditor(task);
  } else if (button.dataset.action === "delete") {
    if (window.confirm(`删除「${task.title}」？计时记录也会一起去掉。`)) {
      await mutate(`/api/tasks/${task.id}`, { method: "DELETE" });
    }
  }
}

document.querySelectorAll(".tab").forEach((tab) => {
  tab.addEventListener("click", async () => {
    state.view = tab.dataset.view;
    render();
    if (state.view === "stats") await loadStats();
  });
});

document.getElementById("range-tabs").addEventListener("click", async (event) => {
  const button = event.target.closest("[data-range]");
  if (!button) return;
  state.range = button.dataset.range;
  document.querySelectorAll("[data-range]").forEach((chip) => {
    chip.classList.toggle("is-active", chip.dataset.range === state.range);
  });
  await loadStats();
});

document.querySelectorAll(".show-done").forEach((input) => {
  input.addEventListener("change", () => {
    state.showDone = input.checked;
    render();
  });
});

document.querySelectorAll(".seed-btn").forEach((button) => {
  button.addEventListener("click", async () => {
    for (const task of SAMPLE_TASKS) {
      await mutate("/api/tasks", {
        method: "POST",
        body: JSON.stringify({
          title: task.title,
          quadrant: task.quadrant,
          scheduled_on: localDateString(task.dayOffset),
        }),
      });
    }
  });
});

els.listQuadrant.addEventListener("click", (event) => {
  const button = event.target.closest("[data-quadrant]");
  if (!button) return;
  state.listQuadrant = Number(button.dataset.quadrant);
  els.listQuadrant.querySelectorAll(".pick").forEach((pick) => {
    pick.classList.toggle("is-active", Number(pick.dataset.quadrant) === state.listQuadrant);
  });
});

els.listAdd.addEventListener("submit", async (event) => {
  event.preventDefault();
  const title = els.listTitle.value.trim();
  if (!title) {
    setBanner("请填写事项名称", true);
    return;
  }
  await mutate("/api/tasks", {
    method: "POST",
    body: JSON.stringify({
      title,
      quadrant: state.listQuadrant,
      scheduled_on: els.listDate.value || "",
    }),
  });
  els.listTitle.value = "";
  els.listDate.value = localDateString(0);
});

els.board.addEventListener("submit", async (event) => {
  const form = event.target.closest(".add-form");
  if (!form) return;
  event.preventDefault();
  const input = form.querySelector("input");
  const title = input.value.trim();
  if (!title) {
    setBanner("请填写事项名称", true);
    return;
  }
  await mutate("/api/tasks", {
    method: "POST",
    body: JSON.stringify({
      title,
      quadrant: Number(form.dataset.quadrant),
      scheduled_on: localDateString(0),
    }),
  });
});

els.todoList.addEventListener("click", handleTaskAction);
els.board.addEventListener("click", handleTaskAction);

els.editorForm.addEventListener("submit", async (event) => {
  const submitter = event.submitter;
  if (!submitter || submitter.value !== "save") return;
  event.preventDefault();
  if (!state.editingId) return;
  await mutate(`/api/tasks/${state.editingId}`, {
    method: "PATCH",
    body: JSON.stringify({
      title: els.editTitle.value,
      note: els.editNote.value,
      quadrant: Number(els.editQuadrant.value),
      scheduled_on: els.editDate.value || "",
    }),
  });
  els.editor.close();
});

els.listDate.value = localDateString(0);
setInterval(tick, 250);
loadBoard();
