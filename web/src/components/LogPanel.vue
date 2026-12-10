<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { ElButton } from "element-plus/es/components/button/index";
import { ElInput } from "element-plus/es/components/input/index";

import {
  exportSessionToFile,
  fillSendEditor,
  listSessions,
  removeSession,
  resendFrameHex,
  resetTrafficCounters,
  setPreference,
  state,
  switchSessionView,
} from "../stores";
import AppSelect from "./AppSelect.vue";
import { foldByGap } from "../shared/frame-fold";
import { decodeText, normalizeHex, parseHex } from "../shared/hex";
import type { SessionSummary, TextEncoding } from "../shared/protocol";

const RENDER_WINDOW = 250;

const encoding = ref<TextEncoding>("utf-8");
const display = ref<"both" | "hex" | "text">("both");
const dirFilter = ref<"all" | "in" | "out">("all");
const collapse = ref(true);
const foldWindowSec = ref(30);
const filterText = ref("");

const atBottom = ref(true);
const unread = ref(0);
const renderLimit = ref(RENDER_WINDOW);
const logEl = ref<HTMLElement>();

const historyOpen = ref(false);
const sessions = ref<SessionSummary[]>([]);
let prefsHydrated = false;

/** 从 SQLite 偏好中恢复日志显示设置 */
watch(
  () => state.storageReady,
  (ready) => {
    if (!ready || prefsHydrated) return;
    prefsHydrated = true;
    const saved = state.preferences.logPrefs as Record<string, unknown> | undefined;
    if (!saved || typeof saved !== "object") return;
    if (saved.encoding === "utf-8" || saved.encoding === "gbk" || saved.encoding === "gb18030") {
      encoding.value = saved.encoding;
    }
    if (saved.display === "both" || saved.display === "hex" || saved.display === "text") {
      display.value = saved.display;
    }
    if (saved.dirFilter === "all" || saved.dirFilter === "in" || saved.dirFilter === "out") {
      dirFilter.value = saved.dirFilter;
    }
    if (typeof saved.collapse === "boolean") collapse.value = saved.collapse;
    if (typeof saved.foldWindowSec === "number" && Number.isFinite(saved.foldWindowSec)) {
      foldWindowSec.value = saved.foldWindowSec;
    }
  },
  { immediate: true },
);

watch([encoding, display, dirFilter, collapse, foldWindowSec], () => {
  if (!prefsHydrated) return;
  void setPreference("logPrefs", {
    encoding: encoding.value,
    display: display.value,
    dirFilter: dirFilter.value,
    collapse: collapse.value,
    foldWindowSec: foldWindowSec.value,
  });
});

function onScroll(): void {
  const el = logEl.value;
  if (!el) return;
  atBottom.value = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
  if (atBottom.value) {
    unread.value = 0;
    // 贴底时自动收回窗口上限，保持 DOM 节点轻盈
    if (renderLimit.value > RENDER_WINDOW) renderLimit.value = RENDER_WINDOW;
  } else if (el.scrollTop < 120 && renderLimit.value < rows.value.length) {
    // 向上滚动接近顶部时按需增量加载更早日志
    const prevHeight = el.scrollHeight;
    renderLimit.value = Math.min(rows.value.length, renderLimit.value + RENDER_WINDOW);
    void nextTick(() => {
      if (logEl.value) {
        logEl.value.scrollTop += logEl.value.scrollHeight - prevHeight;
      }
    });
  }
}

function jumpToBottom(): void {
  const el = logEl.value;
  if (!el) return;
  renderLimit.value = RENDER_WINDOW;
  void nextTick(() => {
    if (!logEl.value) return;
    logEl.value.scrollTop = logEl.value.scrollHeight;
    atBottom.value = true;
    unread.value = 0;
  });
}

interface Row {
  key: string;
  ts: number;
  time: string;
  firstTime: string;
  count: number;
  dir: "in" | "out";
  label: string;
  peer?: string;
  hex: string;
  len: number;
  hexLines: string[];
  text: string;
}

function hexLinesOf(hex: string): string[] {
  if (hex === "") return [];
  const words = hex.split(" ");
  const lines: string[] = [];
  for (let i = 0; i < words.length; i += 16) {
    lines.push(words.slice(i, i + 16).join(" "));
  }
  return lines;
}

const timeOf = (ts: number) => new Date(ts).toISOString().slice(11, 23);

function parseHexSafe(hex: string): Uint8Array {
  try {
    return parseHex(hex);
  } catch {
    return new Uint8Array(0);
  }
}

const visibleEntries = computed(() => {
  const keyword = filterText.value.trim().toLowerCase();
  const keywordHex = keyword === "" ? "" : normalizeHex(keyword);
  return state.logs.filter((entry) => {
    if (dirFilter.value !== "all" && entry.dir !== dirFilter.value) return false;
    if (keyword === "") return true;
    if (entry.peer && entry.peer.toLowerCase().includes(keyword)) return true;
    if (keywordHex.length >= 2 && normalizeHex(entry.hex).includes(keywordHex)) return true;
    return decodeText(parseHexSafe(entry.hex), encoding.value).toLowerCase().includes(keyword);
  });
});

const rows = computed<Row[]>(() => {
  const labels = new Map<string, string>();
  for (const [id, conn] of state.connections) labels.set(id, conn.label);

  const toRow = (
    entry: (typeof state.logs)[number],
    count: number,
    firstTs: number,
    lastTs: number,
    index: number,
  ): Row => ({
    key: `${firstTs}-${index}-${entry.id}-${entry.dir}`,
    ts: lastTs,
    time: timeOf(lastTs),
    firstTime: timeOf(firstTs),
    count,
    dir: entry.dir,
    label: labels.get(entry.id) ?? `${entry.kind} (${entry.id.slice(0, 6)})`,
    peer: entry.peer,
    hex: entry.hex,
    len: entry.hex === "" ? 0 : entry.hex.split(" ").length,
    hexLines: hexLinesOf(entry.hex),
    text: decodeText(parseHexSafe(entry.hex), encoding.value),
  });

  if (!collapse.value) {
    return visibleEntries.value.map((entry, idx) => toRow(entry, 1, entry.ts, entry.ts, idx));
  }

  const keyed = visibleEntries.value.map((entry) => ({
    ...entry,
    key: `${entry.id}|${entry.dir}|${entry.peer ?? ""}|${entry.hex}`,
  }));
  return foldByGap(keyed, foldWindowSec.value * 1000).map((group, idx) =>
    toRow(group.items[0], group.count, group.firstTs, group.lastTs, idx),
  );
});

/** 仅渲染窗口内最新 N 行，避免数千条日志撑爆 DOM */
const displayedRows = computed(() => {
  const all = rows.value;
  if (all.length <= renderLimit.value) return all;
  return all.slice(all.length - renderLimit.value);
});

const hiddenCount = computed(() => Math.max(0, rows.value.length - displayedRows.value.length));

const isViewingHistory = computed(
  () => Boolean(state.viewingSessionId && state.viewingSessionId !== state.currentSessionId),
);

const totalShown = computed(() =>
  collapse.value
    ? `${rows.value.length} 种 / ${visibleEntries.value.length} 帧`
    : `${rows.value.length} 帧`,
);

watch(
  () => state.logs.length,
  (n, o) => {
    const delta = n - (o ?? n);
    if (delta <= 0) return;
    if (atBottom.value) {
      void nextTick(() => {
        if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight;
      });
    } else {
      unread.value += delta;
    }
  },
);

function clear(): void {
  state.logs.splice(0, state.logs.length);
  unread.value = 0;
}

async function toggleHistory(): Promise<void> {
  historyOpen.value = !historyOpen.value;
  if (historyOpen.value) {
    sessions.value = await listSessions(30);
  }
}

async function selectSession(sessionId: string): Promise<void> {
  await switchSessionView(sessionId);
  historyOpen.value = false;
  jumpToBottom();
}

async function deleteHistorySession(sessionId: string): Promise<void> {
  if (await removeSession(sessionId)) {
    sessions.value = await listSessions(30);
  }
}

async function handleExportJsonl(): Promise<void> {
  const savedPath = await exportSessionToFile();
  if (!savedPath) return;
  state.lastNotice = `日志已导出至：${savedPath}`;
}

async function handleResend(hex: string): Promise<void> {
  const ok = await resendFrameHex(hex);
  if (ok) {
    state.lastNotice = "已重新发送该条报文";
  }
}

function handleFill(hex: string): void {
  fillSendEditor(hex);
  state.lastNotice = "已填入右侧发送区";
}

async function handleCopyHex(hex: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(hex);
    state.lastNotice = "已复制 HEX 报文";
  } catch {
    state.lastError = "复制失败";
  }
}

function formatSessionTime(ts: number): string {
  return new Date(ts).toLocaleString();
}
</script>

<template>
  <section class="log" aria-label="通信日志">
    <div class="log-heading">
      <div class="heading-title">
        <h1>通信日志</h1>
        <span class="heading-sub">{{ isViewingHistory ? `历史回放：${state.viewingSessionId}` : "实时监控收发数据与连接活动" }}</span>
      </div>
      <div class="heading-right">
        <button v-if="isViewingHistory" type="button" class="primary" @click="selectSession(state.currentSessionId)">
          返回实时
        </button>
        <div class="history-wrap">
          <button type="button" @click="toggleHistory">历史会话</button>
          <div v-if="historyOpen" class="history-overlay" @click="historyOpen = false" />
          <div v-if="historyOpen" class="history-pop">
            <div class="history-head">
              <strong>历史会话记录</strong>
              <button type="button" @click="historyOpen = false">✕</button>
            </div>
            <p v-if="sessions.length === 0" class="dim">暂无历史会话</p>
            <div
              v-for="s in sessions"
              :key="s.id"
              class="session-row"
              :class="{ active: s.id === state.viewingSessionId }"
            >
              <button type="button" class="session-pick" @click="selectSession(s.id)">
                <strong>{{ s.id === state.currentSessionId ? "当前会话" : formatSessionTime(s.startedAt) }}</strong>
                <span>{{ s.frameCount }} 帧 · {{ s.id }}</span>
              </button>
              <button
                v-if="s.id !== state.currentSessionId"
                type="button"
                class="session-del"
                title="删除此会话记录"
                @click="deleteHistorySession(s.id)"
              >
                ✕
              </button>
            </div>
          </div>
        </div>
        <button type="button" title="将当前会话导出为 JSONL 文件" @click="handleExportJsonl">导出 JSONL</button>
        <span class="log-count">{{ totalShown }}</span>
      </div>
    </div>

    <div class="toolbar">
      <div class="toolbar-row">
        <ElInput v-model="filterText" class="filter" placeholder="搜索 HEX、文本或对端地址" aria-label="过滤日志" clearable />
        <AppSelect
          v-model="dirFilter"
          class="dir-select"
          title="日志方向"
          :options="[
            { value: 'all', label: '全部方向' },
            { value: 'in', label: '仅接收' },
            { value: 'out', label: '仅发送' },
          ]"
        />
        <ElButton @click="clear">清空</ElButton>
      </div>
      <div class="toolbar-row toolbar-options">
        <span class="tool-group">
          <label>显示</label>
          <AppSelect
            v-model="display"
            class="opt-select"
            title="日志显示格式"
            :options="[
              { value: 'both', label: 'HEX+文本' },
              { value: 'hex', label: '仅 HEX' },
              { value: 'text', label: '仅文本' },
            ]"
          />
        </span>
        <span class="tool-group">
          <label>编码</label>
          <AppSelect
            v-model="encoding"
            class="opt-select"
            title="日志文本编码"
            :options="[
              { value: 'utf-8', label: 'UTF-8' },
              { value: 'gbk', label: 'GBK' },
              { value: 'gb18030', label: 'GB18030' },
            ]"
          />
        </span>
        <span class="tool-group fold-group">
          <label><input v-model="collapse" type="checkbox" /> 折叠重复帧</label>
          <label class="window-label" :class="{ disabled: !collapse }">
            窗口
            <input
              v-model.number="foldWindowSec"
              class="fold-window"
              type="number"
              min="0"
              step="5"
              :disabled="!collapse"
            />
            s
          </label>
        </span>
      </div>
    </div>

    <div ref="logEl" class="entries" @scroll.passive="onScroll">
      <div v-if="rows.length === 0" class="placeholder">
        <div class="empty-icon" aria-hidden="true">
          <svg viewBox="0 0 32 32" fill="none">
            <path
              d="M4 16h6l3-7 5 14 3-7h7"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </div>
        <strong>{{ state.logs.length ? "没有匹配的报文" : "等待通信数据" }}</strong>
        <span>{{ state.logs.length ? "试试调整搜索条件或方向筛选。" : "在操作台建立连接，收发的报文会显示在这里。" }}</span>
      </div>

      <button
        v-if="hiddenCount > 0"
        type="button"
        class="load-more"
        @click="renderLimit += RENDER_WINDOW"
      >
        还有 {{ hiddenCount }} 条更早记录，点击或继续向上滚动加载
      </button>

      <div v-for="row in displayedRows" :key="row.key" class="entry" :class="row.dir">
        <div class="meta">
          <span class="time">{{ row.time }}</span>
          <span class="arrow">{{ row.dir === "in" ? "↓ 收" : "↑ 发" }}</span>
          <span class="peer">{{ row.label }}</span>
          <span v-if="row.peer" class="peer-addr">{{ row.peer }}</span>
          <span class="dim">{{ row.len }} B</span>
          <span
            v-if="row.count > 1"
            class="fold"
            title="窗口内相同内容的高频帧已折叠，间隔超窗会分段"
          >
            ×{{ row.count }}（{{ row.firstTime }} ~ {{ row.time }}）
          </span>
          <span class="meta-spacer" />
          <span class="row-actions">
            <button type="button" class="row-act" title="直接重发到当前活跃连接" @click="handleResend(row.hex)">
              重发
            </button>
            <button type="button" class="row-act" title="填入右侧发送区继续编辑" @click="handleFill(row.hex)">
              填入
            </button>
            <button type="button" class="row-act" title="复制 HEX 到剪贴板" @click="handleCopyHex(row.hex)">
              复制
            </button>
          </span>
        </div>
        <div v-if="display !== 'text'" class="hex">
          <div v-for="(line, i) in row.hexLines" :key="i">{{ line }}</div>
        </div>
        <div v-if="display !== 'hex'" class="text">{{ row.text }}</div>
      </div>
    </div>

    <button v-if="unread > 0" class="unread-pill" title="回到最新" @click="jumpToBottom">
      ↓ {{ unread }} 条新帧
    </button>

    <footer class="stats-bar" aria-label="实时收发统计">
      <span class="stat in">↓ 收 {{ state.rxFrames }} 帧 · {{ state.rxBytes }} B</span>
      <span class="stat out">↑ 发 {{ state.txFrames }} 帧 · {{ state.txBytes }} B</span>
      <span class="meta-spacer" />
      <button type="button" class="reset-stat" @click="resetTrafficCounters">清零计数</button>
    </footer>
  </section>
</template>

<style scoped>
.log {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
  position: relative;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--panel);
  box-shadow: var(--card-shadow);
}
.log-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 18px 10px;
  background: var(--panel);
}
.heading-title {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}
.log-heading h1 {
  margin: 0;
  font-size: 17px;
  white-space: nowrap;
  flex-shrink: 0;
}
.heading-sub {
  color: var(--text-dim);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.heading-right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.history-wrap {
  position: relative;
}
.history-overlay {
  position: fixed;
  inset: 0;
  z-index: 30;
}
.history-pop {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 35;
  width: 310px;
  max-height: 360px;
  overflow-y: auto;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--panel);
  box-shadow: var(--shadow-pop);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.history-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 13px;
  padding-bottom: 6px;
  border-bottom: 1px solid var(--separator);
}
.session-row {
  display: flex;
  align-items: center;
  gap: 6px;
  border-radius: 6px;
}
.session-row.active {
  background: var(--panel-2);
}
.session-pick {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  padding: 6px 8px;
  border: 0;
  background: transparent;
  box-shadow: none;
  text-align: left;
}
.session-pick span {
  font-size: 11px;
  color: var(--text-dim);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.session-del {
  border: 0;
  background: transparent;
  box-shadow: none;
  color: var(--text-dim);
}
.log-count {
  background: var(--panel-2);
  border-radius: 20px;
  padding: 4px 10px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.toolbar {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px 18px 12px;
  background: var(--panel);
  border-bottom: 1px solid var(--separator);
}
.toolbar-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.toolbar-options {
  flex-wrap: wrap;
  row-gap: 6px;
}
.toolbar .filter {
  flex: 1 1 160px;
  min-width: 120px;
}
.dir-select {
  width: 110px;
  flex-shrink: 0;
}
.opt-select {
  width: 120px;
  flex-shrink: 0;
}
.toolbar label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
  font-size: 12px;
  color: var(--text-dim);
}
.tool-group {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
  flex-shrink: 0;
}
.fold-group {
  margin-left: auto;
  gap: 10px;
}
.window-label.disabled {
  opacity: 0.45;
}
.toolbar .fold-window {
  width: 54px;
}
.entries {
  flex: 1;
  overflow-y: auto;
  padding: 0 18px 14px;
  background: var(--panel);
}
.load-more {
  width: 100%;
  margin: 10px 0 4px;
  padding: 6px;
  font-size: 12px;
  color: var(--text-dim);
  background: var(--panel-2);
}
.placeholder {
  min-height: 190px;
  height: 100%;
  padding: 24px;
  text-align: center;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-dim);
}
.placeholder strong {
  color: var(--text);
  font-size: 14px;
}
.empty-icon {
  display: grid;
  place-items: center;
  width: 48px;
  height: 48px;
  margin-bottom: 5px;
  border-radius: 12px;
  background: var(--panel-2);
  color: var(--text-dim);
}
.empty-icon svg {
  width: 28px;
  height: 28px;
}
.entry {
  border-bottom: 1px solid var(--separator);
  padding: 11px 10px;
  transition: background-color 150ms ease;
}
.entry:hover {
  background: var(--panel-2);
  border-radius: 8px;
}
.meta {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}
.time {
  color: var(--text-dim);
  font-size: 12px;
}
.arrow {
  font-weight: 700;
  min-width: 38px;
  padding: 2px 8px;
  border-radius: 8px;
}
.entry.in .arrow {
  color: var(--in);
  background: color-mix(in srgb, var(--in) 12%, var(--panel));
}
.entry.out .arrow {
  color: var(--accent);
  background: var(--accent-soft);
}
.peer {
  color: var(--accent);
  font-size: 12px;
}
.peer-addr {
  color: var(--text-dim);
  font-size: 11px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--panel-2);
}
.dim {
  color: var(--text-dim);
  font-size: 12px;
}
.fold {
  color: var(--out);
  font-size: 12px;
  font-weight: 600;
}
.meta-spacer {
  flex: 1;
}
.row-actions {
  display: inline-flex;
  gap: 4px;
  opacity: 0;
  transition: opacity 120ms ease;
}
.entry:hover .row-actions,
.entry:focus-within .row-actions {
  opacity: 1;
}
.row-act {
  min-height: 22px;
  padding: 1px 7px;
  font-size: 11px;
  border-radius: 5px;
  color: var(--text-dim);
  background: var(--panel);
  border: 1px solid var(--border);
  box-shadow: none;
}
.row-act:hover {
  color: var(--accent);
  border-color: var(--accent);
}
.hex,
.text,
.time {
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
.hex {
  white-space: pre;
  margin-top: 4px;
  letter-spacing: 0.5px;
  overflow-x: auto;
  color: var(--text);
}
.text {
  color: var(--text-dim);
  word-break: break-all;
  margin-top: 2px;
}
.unread-pill {
  position: absolute;
  right: 18px;
  bottom: 42px;
  z-index: 10;
  background: var(--accent);
  color: var(--on-accent);
  border-color: var(--accent);
  border-radius: 14px;
  padding: 4px 12px;
  font-weight: 600;
  box-shadow: var(--shadow-pop);
}
.stats-bar {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 6px 18px;
  border-top: 1px solid var(--separator);
  background: var(--panel-2);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.stat.in {
  color: var(--in);
}
.stat.out {
  color: var(--accent);
}
.reset-stat {
  min-height: 22px;
  padding: 1px 8px;
  font-size: 11px;
  color: var(--text-dim);
  background: var(--panel);
  border: 1px solid var(--border);
  box-shadow: none;
}
@media (max-width: 850px) {
  .log-heading,
  .toolbar {
    padding-left: 12px;
    padding-right: 12px;
  }
  .log-heading span:not(.log-count) {
    display: none;
  }
}
</style>
