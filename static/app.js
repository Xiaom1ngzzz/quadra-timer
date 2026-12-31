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
  showDone: true,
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

function toDateString(date) {
  const year = String(date.getFullYear()).padStart(4, "0");
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function localDateString(offsetDays = 0) {
  const date = new Date();
  date.setHours(12, 0, 0, 0);
  date.setDate(date.getDate() + offsetDays);
  return toDateString(date);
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

function ownSeconds(task) {
  if (!task.running) return task.total_seconds;
  return task.total_seconds + (Date.now() - state.fetchedAt) / 1000;
}

function descendantsOf(parentId) {
  const result = [];
  const walk = (id) => {
    childrenOf(id).forEach((child) => {
      result.push(child);
      walk(child.id);
    });
  };
  walk(parentId);
  return result;
}

function liveSeconds(task) {
  return [task, ...descendantsOf(task.id)].reduce((sum, item) => sum + ownSeconds(item), 0);
}

function familyRunning(task) {
  return task.running || descendantsOf(task.id).some((item) => item.running);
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
  if (state.busy) return false;
  state.busy = true;
  try {
    const board = await api(path, options);
    setBanner("");
    applyBoard(board);
    if (state.view === "stats") await loadStats();
    return true;
  } catch (error) {
    setBanner(error.message || "操作失败", true);
    return false;
  } finally {
    state.busy = false;
  }
}

function childrenOf(parentId) {
  return state.board.tasks
    .filter((task) => task.parent_id === parentId)
    .sort((a, b) => a.id - b.id);
}

function openChildCount(parentId) {
  return descendantsOf(parentId).filter((task) => !task.done).length;
}

function visibleTasks() {
  return state.board.tasks.filter(
    (task) => !task.parent_id && (state.showDone || !task.done)
  );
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
    if (familyRunning(a) !== familyRunning(b)) return familyRunning(a) ? -1 : 1;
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
  setDateValue(els.listDate, getDateValue(els.listDate) || localDateString(0));
  if (state.view === "list") renderList();
  if (state.view === "board") renderBoard();
  if (state.view === "stats") renderStats();
}

function captureSubtaskDrafts(root) {
  const drafts = {};
  root.querySelectorAll("input[data-subtask-draft]").forEach((input) => {
    drafts[input.dataset.subtaskDraft] = input.value;
  });
  return drafts;
}

function restoreSubtaskDrafts(root, drafts) {
  Object.entries(drafts).forEach(([parentId, value]) => {
    const input = root.querySelector(`input[data-subtask-draft="${parentId}"]`);
    if (input) input.value = value;
  });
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

  const drafts = captureSubtaskDrafts(els.todoList);
  els.todoList.innerHTML = groups
    .map(
      (group) => `
      <section class="time-group" data-group="${group.id}">
        <h2>${group.title}<span>${group.tasks.length}</span></h2>
        <div class="task-list">${group.tasks.map((task) => renderTask(task, true)).join("")}</div>
      </section>`
    )
    .join("");
  restoreSubtaskDrafts(els.todoList, drafts);
}

function renderBoard() {
  const drafts = {};
  els.board.querySelectorAll("input[data-draft]").forEach((input) => {
    drafts[input.dataset.draft] = input.value;
  });
  const subtaskDrafts = captureSubtaskDrafts(els.board);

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
  restoreSubtaskDrafts(els.board, subtaskDrafts);
}

function renderSubtaskNode(task) {
  const children = childrenOf(task.id);
  const blocked = openChildCount(task.id) > 0;
  const timerLabel = task.done ? "已完成" : task.running ? "暂停" : "开始计时";
  return `
    <li class="subtask ${task.done ? "is-done" : ""} ${task.running ? "is-running" : ""}" data-id="${task.id}">
      <div class="subtask-row">
        <label>
          <input type="checkbox" data-action="subtask-toggle" ${task.done ? "checked" : ""} ${!task.done && blocked ? "disabled" : ""} />
          <span>${escapeHtml(task.title)}</span>
        </label>
        <span class="timer" data-own-timer="${task.id}">${formatDuration(ownSeconds(task))}</span>
        <button type="button" class="timer-btn ${task.running ? "is-running" : ""}" data-action="timer" ${task.done ? "disabled" : ""}>${timerLabel}</button>
        <button type="button" class="ghost" data-action="subtask-delete" aria-label="删除子任务">删除</button>
      </div>
      ${children.length ? `<ul>${children.map(renderSubtaskNode).join("")}</ul>` : ""}
    </li>`;
}

function renderSubtasks(task) {
  const children = childrenOf(task.id);
  const all = descendantsOf(task.id);
  const doneCount = all.filter((child) => child.done).length;
  const progress = all.length ? `<p class="subtask-progress">子任务 ${doneCount}/${all.length}</p>` : "";
  return `
    <div class="subtasks">
      ${progress}
      ${children.length ? `<ul class="task-tree">${children.map(renderSubtaskNode).join("")}</ul>` : ""}
      <form class="subtask-add" data-parent="${task.id}">
        <input maxlength="80" placeholder="添加子任务" data-subtask-draft="${task.id}" />
        <button class="ghost" type="submit">添加</button>
      </form>
    </div>`;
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
  const blocked = openChildCount(task.id) > 0;
  return `
    <article class="task q${task.quadrant} ${familyRunning(task) ? "is-running" : ""} ${task.done ? "is-done" : ""}" data-id="${task.id}">
      <div class="task-title">
        <strong>${escapeHtml(task.title)}</strong>
        <span class="timer" data-timer="${task.id}" title="自己和全部子任务的合计">${formatDuration(liveSeconds(task))}</span>
      </div>
      ${meta}
      ${note}
      ${renderSubtasks(task)}
      <div class="task-actions">
        <button type="button" class="timer-btn ${task.running ? "is-running" : ""}" data-action="timer" ${task.done ? "disabled" : ""}>${timerLabel}</button>
        <button type="button" class="ghost" data-action="toggle" ${!task.done && blocked ? "disabled" : ""} title="${
          !task.done && blocked ? "请先完成全部子任务" : ""
        }">${task.done ? "恢复" : "完成"}</button>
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
    document.querySelectorAll(`[data-own-timer="${task.id}"]`).forEach((node) => {
      node.textContent = formatDuration(ownSeconds(task));
    });
  });
}

async function openEditor(task) {
  state.editingId = task.id;
  els.editTitle.value = task.title;
  els.editNote.value = task.note;
  setDateValue(els.editDate, task.scheduled_on || "");
  els.editQuadrant.value = String(task.quadrant);
  els.sessionList.innerHTML = "";
  els.sessionEmpty.hidden = false;
  els.editor.showModal();
  document.documentElement.classList.add("editor-open");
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
  if (!button || !state.board) return;
  const subtask = event.target.closest(".subtask");
  const card = subtask || event.target.closest(".task");
  if (!card) return;
  const task = state.board.tasks.find((item) => item.id === Number(card.dataset.id));
  if (!task) return;
  if (button.dataset.action === "timer") {
    const path = task.running ? `/api/tasks/${task.id}/timer/stop` : `/api/tasks/${task.id}/timer/start`;
    await mutate(path, { method: "POST", body: "{}" });
  } else if (button.dataset.action === "subtask-toggle" || button.dataset.action === "toggle") {
    const nextDone = button.dataset.action === "subtask-toggle" ? button.checked : !task.done;
    if (nextDone && openChildCount(task.id) > 0) {
      setBanner("还有未完成的子任务，不能完成这项事项", true);
      render();
      return;
    }
    await mutate(`/api/tasks/${task.id}`, {
      method: "PATCH",
      body: JSON.stringify({ done: nextDone }),
    });
  } else if (button.dataset.action === "subtask-delete") {
    const extra = childrenOf(task.id).length ? "它下面的子任务也会一起去掉。" : "";
    if (window.confirm(`删除子任务「${task.title}」？${extra}`)) {
      await mutate(`/api/tasks/${task.id}`, { method: "DELETE" });
    }
  } else if (button.dataset.action === "edit") {
    await openEditor(task);
  } else if (button.dataset.action === "delete") {
    const extra = childrenOf(task.id).length ? "子任务也会一起去掉。" : "";
    if (window.confirm(`删除「${task.title}」？${extra}计时记录也会一起去掉。`)) {
      await mutate(`/api/tasks/${task.id}`, { method: "DELETE" });
    }
  }
}

async function handleSubtaskSubmit(event) {
  const form = event.target.closest(".subtask-add");
  if (!form) return;
  event.preventDefault();
  const input = form.querySelector("input");
  const title = input.value.trim();
  if (!title) {
    setBanner("请填写子任务名称", true);
    return;
  }
  const parent = state.board.tasks.find((item) => item.id === Number(form.dataset.parent));
  if (!parent) return;
  if (parent.parent_id) {
    setBanner("子任务只能添加一层", true);
    return;
  }
  const saved = await mutate("/api/tasks", {
    method: "POST",
    body: JSON.stringify({
      title,
      quadrant: parent.quadrant,
      scheduled_on: parent.scheduled_on || "",
      parent_id: parent.id,
    }),
  });
  if (!saved) return;
  document.querySelectorAll(`input[data-subtask-draft="${parent.id}"]`).forEach((field) => {
    field.value = "";
  });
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
      scheduled_on: getDateValue(els.listDate),
    }),
  });
  els.listTitle.value = "";
  setDateValue(els.listDate, localDateString(0));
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
els.todoList.addEventListener("change", handleTaskAction);
els.board.addEventListener("change", handleTaskAction);
els.todoList.addEventListener("submit", handleSubtaskSubmit);
els.board.addEventListener("submit", handleSubtaskSubmit);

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
      scheduled_on: getDateValue(els.editDate),
    }),
  });
  els.editor.close();
});

const WEEKDAYS = ["一", "二", "三", "四", "五", "六", "日"];
const CALENDAR_ICON = `<svg class="date-field-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="15.5" rx="3"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg>`;

const datePicker = {
  field: null,
  cursor: null,
  layer: null,
  panel: null,
  title: null,
  grid: null,
  clear: null,
};

function parseDate(value) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value || "");
  if (!match) return null;
  return makeDate(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
}

function makeDate(year, month, day) {
  const date = new Date(2000, 0, 1, 12);
  date.setFullYear(year, month, day);
  return date;
}

function addDays(date, days) {
  return makeDate(date.getFullYear(), date.getMonth(), date.getDate() + days);
}

function addMonths(date, months) {
  const first = makeDate(date.getFullYear(), date.getMonth() + months, 1);
  const lastDay = makeDate(first.getFullYear(), first.getMonth() + 1, 0).getDate();
  return makeDate(first.getFullYear(), first.getMonth(), Math.min(date.getDate(), lastDay));
}

function weekdayIndex(date) {
  return (date.getDay() + 6) % 7;
}

function getDateValue(field) {
  return field.dataset.value || "";
}

function setDateValue(field, value) {
  const date = parseDate(value);
  field.dataset.value = date ? value : "";
  field.classList.toggle("is-empty", !date);

  let text = "未安排";
  let tag = "";
  if (date) {
    const year = date.getFullYear() === new Date().getFullYear() ? "" : `${date.getFullYear()}年`;
    text = `${year}${date.getMonth() + 1}月${date.getDate()}日`;
    const relative = {
      [localDateString(-1)]: "昨天",
      [localDateString(0)]: "今天",
      [localDateString(1)]: "明天",
    };
    tag = relative[value] || (year ? "" : `周${WEEKDAYS[weekdayIndex(date)]}`);
  }
  field.innerHTML = `${CALENDAR_ICON}<span class="date-field-text">${text}</span>${
    tag ? `<span class="date-field-tag">${tag}</span>` : ""
  }`;
  field.setAttribute("aria-label", `安排日期：${date ? value : "未安排"}`);
}

function buildDatePicker() {
  const layer = document.createElement("div");
  layer.className = "date-layer";
  layer.hidden = true;
  layer.innerHTML = `
    <div class="date-panel" role="dialog" aria-label="选择日期" tabindex="-1">
      <div class="date-shortcuts">
        <button type="button" class="date-shortcut" data-shortcut="today">今天</button>
        <button type="button" class="date-shortcut" data-shortcut="tomorrow">明天</button>
        <button type="button" class="date-shortcut" data-shortcut="next-week">下周一</button>
      </div>
      <div class="date-head">
        <button type="button" class="date-nav" data-shift="-12" aria-label="上一年">«</button>
        <button type="button" class="date-nav" data-shift="-1" aria-label="上个月">‹</button>
        <strong class="date-title" aria-live="polite"></strong>
        <button type="button" class="date-nav" data-shift="1" aria-label="下个月">›</button>
        <button type="button" class="date-nav" data-shift="12" aria-label="下一年">»</button>
      </div>
      <div class="date-week" aria-hidden="true">${WEEKDAYS.map((day) => `<span>${day}</span>`).join("")}</div>
      <div class="date-grid"></div>
      <div class="date-foot">
        <button type="button" class="date-link" data-date-action="clear">清除日期</button>
        <button type="button" class="date-link" data-date-action="close">关闭</button>
      </div>
    </div>`;

  datePicker.layer = layer;
  datePicker.panel = layer.querySelector(".date-panel");
  datePicker.title = layer.querySelector(".date-title");
  datePicker.grid = layer.querySelector(".date-grid");
  datePicker.clear = layer.querySelector('[data-date-action="clear"]');
  layer.addEventListener("click", handleDatePickerClick);
  layer.addEventListener("keydown", handleDatePickerKey);
  document.body.appendChild(layer);
}

function renderDatePicker() {
  const cursor = datePicker.cursor;
  const cursorValue = toDateString(cursor);
  const selected = getDateValue(datePicker.field);
  const today = localDateString(0);
  const first = makeDate(cursor.getFullYear(), cursor.getMonth(), 1);
  const start = addDays(first, -weekdayIndex(first));

  datePicker.title.textContent = `${cursor.getFullYear()}年${cursor.getMonth() + 1}月`;
  datePicker.clear.hidden = !datePicker.field.hasAttribute("data-clearable") || !selected;

  let cells = "";
  for (let i = 0; i < 42; i += 1) {
    const date = addDays(start, i);
    const value = toDateString(date);
    const classes = ["date-day"];
    if (date.getMonth() !== cursor.getMonth()) classes.push("is-outside");
    if (weekdayIndex(date) >= 5) classes.push("is-weekend");
    if (value === today) classes.push("is-today");
    if (value === selected) classes.push("is-selected");
    cells += `<button type="button" class="${classes.join(" ")}" data-date="${value}" tabindex="${
      value === cursorValue ? 0 : -1
    }" aria-label="${value}" aria-pressed="${value === selected}"${
      value === today ? ' aria-current="date"' : ""
    }>${date.getDate()}</button>`;
  }
  datePicker.grid.innerHTML = cells;
}

function focusDateCursor() {
  const cell = datePicker.grid.querySelector('[tabindex="0"]');
  if (cell) cell.focus({ preventScroll: true });
}

// The stylesheet decides whether the picker hangs below the field or is a bottom sheet.
function isAnchoredPicker() {
  return getComputedStyle(datePicker.layer).getPropertyValue("--date-picker-mode").trim() === "popover";
}

// Vertical placement is pure CSS, so the popup stays below the field at any window height.
function alignDatePicker() {
  const { layer, panel } = datePicker;
  if (!datePicker.field) return;
  panel.style.left = "";
  if (!isAnchoredPicker() || layer.classList.contains("in-dialog")) return;
  const left = layer.getBoundingClientRect().left;
  const overflow = left + panel.offsetWidth - (document.documentElement.clientWidth - 12);
  if (overflow > 0) panel.style.left = `${-Math.min(overflow, Math.max(0, left - 12))}px`;
}

function revealDatePicker() {
  if (datePicker.field && isAnchoredPicker()) {
    datePicker.panel.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}

function openDatePicker(field, viaKeyboard) {
  closeDatePicker(false);
  datePicker.field = field;
  datePicker.cursor = parseDate(getDateValue(field)) || parseDate(localDateString(0));
  // The anchor is inside the modal dialog when needed, which keeps the picker in the top layer.
  const { layer, panel } = datePicker;
  layer.classList.toggle("in-dialog", Boolean(field.closest("dialog")));
  field.parentNode.appendChild(layer);
  renderDatePicker();
  layer.hidden = false;
  field.setAttribute("aria-expanded", "true");
  alignDatePicker();
  revealDatePicker();
  if (viaKeyboard) focusDateCursor();
  else panel.focus({ preventScroll: true });
}

function closeDatePicker(restoreFocus) {
  const field = datePicker.field;
  if (!field) return;
  datePicker.field = null;
  datePicker.layer.hidden = true;
  field.setAttribute("aria-expanded", "false");
  if (restoreFocus) field.focus({ preventScroll: true });
}

function chooseDate(value) {
  setDateValue(datePicker.field, value);
  closeDatePicker(true);
}

function handleDatePickerClick(event) {
  if (!datePicker.field) return;
  const button = event.target.closest("button");
  if (!button) return;
  const { date, shift, shortcut, dateAction } = button.dataset;
  if (date) {
    chooseDate(date);
  } else if (shift) {
    datePicker.cursor = addMonths(datePicker.cursor, Number(shift));
    renderDatePicker();
  } else if (shortcut) {
    const today = parseDate(localDateString(0));
    const offsets = { today: 0, tomorrow: 1, "next-week": 7 - weekdayIndex(today) };
    chooseDate(localDateString(offsets[shortcut]));
  } else if (dateAction === "clear") {
    chooseDate("");
  } else if (dateAction === "close") {
    closeDatePicker(true);
  }
}

function handleDatePickerKey(event) {
  if (!datePicker.field) return;
  if (!event.target.dataset.date && event.target !== datePicker.panel) return;
  const cursor = datePicker.cursor;
  const moves = {
    ArrowLeft: () => addDays(cursor, -1),
    ArrowRight: () => addDays(cursor, 1),
    ArrowUp: () => addDays(cursor, -7),
    ArrowDown: () => addDays(cursor, 7),
    PageUp: () => addMonths(cursor, -1),
    PageDown: () => addMonths(cursor, 1),
  };
  if (!moves[event.key]) return;
  event.preventDefault();
  datePicker.cursor = moves[event.key]();
  renderDatePicker();
  focusDateCursor();
}

buildDatePicker();

[els.listDate, els.editDate].forEach((field) => {
  field.addEventListener("click", (event) => {
    if (datePicker.field === field) closeDatePicker(true);
    else openDatePicker(field, event.detail === 0);
  });
});

// Capture phase runs before the grid re-renders and detaches the clicked cell.
document.addEventListener(
  "click",
  (event) => {
    if (!datePicker.field) return;
    if (datePicker.panel.contains(event.target) || datePicker.field.contains(event.target)) return;
    closeDatePicker(false);
  },
  true
);

document.addEventListener(
  "keydown",
  (event) => {
    if (!datePicker.field || (event.key !== "Escape" && event.key !== "Esc")) return;
    event.preventDefault();
    event.stopPropagation();
    closeDatePicker(true);
  },
  true
);

// Only keyboard focus leaving the picker closes it here. Pointer presses are left to
// the click handler so the page does not shift between press and release.
document.addEventListener("keyup", (event) => {
  if (!datePicker.field || event.key !== "Tab") return;
  if (datePicker.panel.contains(event.target) || datePicker.field.contains(event.target)) return;
  closeDatePicker(false);
});

els.editor.addEventListener("cancel", (event) => {
  if (!datePicker.field) return;
  event.preventDefault();
  closeDatePicker(true);
});
els.editor.addEventListener("close", () => {
  document.documentElement.classList.remove("editor-open");
  closeDatePicker(false);
});
window.addEventListener("resize", () => {
  alignDatePicker();
  revealDatePicker();
});

setDateValue(els.listDate, localDateString(0));
setDateValue(els.editDate, "");
setInterval(tick, 250);
loadBoard();
