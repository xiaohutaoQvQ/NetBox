<script setup lang="ts">
import { computed, reactive, ref } from "vue";

import { persistSendItems, state, stopTask } from "../stores";
import type { StoredSendItem } from "../shared/protocol";
import { analyzeHex, sanitizeHexInput } from "../hex-status";
import AppSelect from "./AppSelect.vue";

const FORMAT_OPTIONS = [
  { value: "hex" as const, label: "HEX" },
  { value: "text" as const, label: "文本" },
];
const ENCODING_OPTIONS = [
  { value: "utf-8" as const, label: "UTF-8" },
  { value: "gbk" as const, label: "GBK" },
  { value: "gb18030" as const, label: "GB18030" },
];

const searchText = ref("");
/** 仅按报文格式筛选：全部 / HEX / 文本 */
const modeFilter = ref<"all" | "hex" | "text">("all");
/** 已展开查看/编辑详情的报文 ID */
const expandedIds = reactive(new Set<string>());

const modeCounts = computed(() => {
  let hex = 0;
  let text = 0;
  for (const item of state.sendItems) {
    if (item.mode === "hex") hex += 1;
    else text += 1;
  }
  return { all: state.sendItems.length, hex, text };
});

const filteredItems = computed(() => {
  const kw = searchText.value.trim().toLowerCase();
  return state.sendItems.filter((item) => {
    if (modeFilter.value !== "all" && item.mode !== modeFilter.value) return false;
    if (!kw) return true;
    return item.label.toLowerCase().includes(kw) || item.content.toLowerCase().includes(kw);
  });
});

const allExpanded = computed(
  () =>
    filteredItems.value.length > 0 &&
    filteredItems.value.every((item) => expandedIds.has(item.id)),
);

function toggleExpand(id: string): void {
  if (expandedIds.has(id)) expandedIds.delete(id);
  else expandedIds.add(id);
}

function toggleExpandAll(): void {
  if (allExpanded.value) {
    for (const item of filteredItems.value) expandedIds.delete(item.id);
  } else {
    for (const item of filteredItems.value) expandedIds.add(item.id);
  }
}

function contentSummary(item: StoredSendItem): { text: string; kind: "error" | "ok" | "dim" } | null {
  if (!item.content.trim()) return null;
  if (item.mode === "hex") {
    const a = analyzeHex(item.content);
    if (!a) return null;
    if (a.danglingNibble) return { text: "缺半字节", kind: "error" };
    if (a.crcTail?.match) return { text: `${a.bytes.length} B · CRC✓`, kind: "ok" };
    return { text: `${a.bytes.length} B`, kind: "dim" };
  }
  const lines = item.content.split("\n").length;
  return {
    text: lines > 1 ? `${lines} 行 · ${item.content.length} 字` : `${item.content.length} 字`,
    kind: "dim",
  };
}

function previewSnippet(content: string): string {
  const singleLine = content.replace(/\r?\n/g, " ↵ ");
  return singleLine.length > 160 ? `${singleLine.slice(0, 160)}…` : singleLine;
}

function saveItems(): void {
  void persistSendItems([...state.sendItems]);
}

function onItemInput(item: StoredSendItem, event: Event): void {
  if (item.mode === "hex") {
    const cleaned = sanitizeHexInput((event.target as HTMLTextAreaElement).value);
    if (cleaned !== item.content) item.content = cleaned;
  }
  saveItems();
}

function addItem(): void {
  const id = crypto.randomUUID();
  const next: StoredSendItem[] = [
    ...state.sendItems,
    {
      id,
      label: "",
      category: "",
      mode: modeFilter.value === "text" ? "text" : "hex",
      content: "",
      encoding: "utf-8",
      loopMs: 1000,
      sortOrder: state.sendItems.length,
    },
  ];
  expandedIds.add(id);
  void persistSendItems(next);
}

function removeItemById(id: string): void {
  const taskId = `item:${id}`;
  if (state.activeTasks.has(taskId)) {
    void stopTask(taskId);
  }
  expandedIds.delete(id);
  const next = state.sendItems.filter((item) => item.id !== id);
  void persistSendItems(next);
}

async function copyContent(content: string): Promise<void> {
  if (!content) return;
  try {
    await navigator.clipboard.writeText(content);
    state.lastNotice = "已复制报文内容";
  } catch {
    state.lastError = "复制失败";
  }
}
</script>

<template>
  <section class="manager-card" aria-label="常用报文管理">
    <div class="manager-head">
      <div>
        <h2>常用报文（{{ filteredItems.length }} / {{ state.sendItems.length }}）</h2>
        <p>统一管理常用 HEX 与文本报文，可在工作台发送区一键载入、单发或顺序批量发送。</p>
      </div>
      <button type="button" class="primary" @click="addItem">＋ 新增报文</button>
    </div>

    <div class="items-toolbar">
      <div class="mode-pills" role="group" aria-label="按格式筛选">
        <button type="button" class="pill" :class="{ active: modeFilter === 'all' }" @click="modeFilter = 'all'">
          全部 {{ modeCounts.all }}
        </button>
        <button type="button" class="pill" :class="{ active: modeFilter === 'hex' }" @click="modeFilter = 'hex'">
          HEX {{ modeCounts.hex }}
        </button>
        <button type="button" class="pill" :class="{ active: modeFilter === 'text' }" @click="modeFilter = 'text'">
          文本 {{ modeCounts.text }}
        </button>
      </div>

      <input
        v-model="searchText"
        type="search"
        class="search-input"
        placeholder="搜索备注或内容…"
        aria-label="搜索常用报文"
      />

      <button v-if="filteredItems.length > 0" type="button" @click="toggleExpandAll">
        {{ allExpanded ? "全部收起" : "全部展开" }}
      </button>
    </div>

    <div class="items-list">
      <div v-if="filteredItems.length === 0" class="empty-state">
        <strong>{{ state.sendItems.length ? "没有匹配的报文" : "暂无常用报文" }}</strong>
        <span>{{ state.sendItems.length ? "试试切换格式或清空搜索词。" : "点击右上角「＋ 新增报文」，或在工作台发送区保存报文。" }}</span>
      </div>

      <article
        v-for="(item, idx) in filteredItems"
        :key="item.id"
        class="msg-card"
        :class="{ 'is-expanded': expandedIds.has(item.id) }"
      >
        <div class="card-header">
          <button
            type="button"
            class="header-main"
            :title="expandedIds.has(item.id) ? '点击收起详情' : '点击展开完整内容与编辑'"
            @click="toggleExpand(item.id)"
          >
            <span class="expand-icon" :class="{ open: expandedIds.has(item.id) }" aria-hidden="true">
              <svg viewBox="0 0 16 16" fill="none">
                <path
                  d="M5.5 3.5L10.5 8L5.5 12.5"
                  stroke="currentColor"
                  stroke-width="2.1"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </span>
            <span class="mode-badge" :class="item.mode">
              {{ item.mode === "hex" ? "HEX" : `文本·${item.encoding.toUpperCase()}` }}
            </span>
            <span class="item-title" :class="{ untitled: !item.label.trim() }">
              {{ item.label.trim() || `报文 #${idx + 1}` }}
            </span>
            <span v-if="contentSummary(item)" class="meta-tag" :class="contentSummary(item)?.kind">
              {{ contentSummary(item)?.text }}
            </span>
          </button>

          <div class="header-actions">
            <button
              type="button"
              class="toggle-text-btn"
              :class="{ open: expandedIds.has(item.id) }"
              @click="toggleExpand(item.id)"
            >
              {{ expandedIds.has(item.id) ? "收起" : "展开" }}
            </button>
            <button type="button" :disabled="!item.content.trim()" @click="copyContent(item.content)">复制</button>
            <button type="button" class="del-btn" @click="removeItemById(item.id)">删除</button>
          </div>
        </div>

        <button
          v-if="!expandedIds.has(item.id)"
          type="button"
          class="card-preview"
          :class="{ empty: !item.content.trim() }"
          title="点击展开查看完整内容或编辑"
          @click="toggleExpand(item.id)"
        >
          {{ item.content.trim() ? previewSnippet(item.content) : "空报文，点击展开编辑内容…" }}
        </button>

        <div v-else class="card-detail">
          <div class="edit-meta">
            <label class="inline-field">
              <span>格式</span>
              <AppSelect
                :model-value="item.mode"
                class="sel-format"
                title="报文格式"
                :options="FORMAT_OPTIONS"
                @update:model-value="item.mode = $event; saveItems()"
              />
            </label>
            <label v-if="item.mode === 'text'" class="inline-field">
              <span>编码</span>
              <AppSelect
                :model-value="item.encoding"
                class="sel-encoding"
                title="文本编码"
                :options="ENCODING_OPTIONS"
                @update:model-value="item.encoding = $event; saveItems()"
              />
            </label>
            <label class="inline-field name-field">
              <span>备注</span>
              <input
                v-model="item.label"
                placeholder="输入备注"
                aria-label="报文备注"
                @change="saveItems"
              />
            </label>
            <label class="inline-field" title="工作台循环发送默认间隔（毫秒）">
              <span>循环周期</span>
              <input
                v-model.number="item.loopMs"
                class="loop-input"
                type="number"
                min="20"
                step="100"
                @change="saveItems"
              />
              <span>ms</span>
            </label>
          </div>

          <textarea
            v-model="item.content"
            class="payload-textarea"
            rows="5"
            aria-label="完整报文内容"
            :placeholder="item.mode === 'hex' ? '输入 HEX 字节，例如：01 03 00 00 00 02 C4 0B' : '输入多行文本内容'"
            @input="onItemInput(item, $event)"
          />
        </div>
      </article>
    </div>
  </section>
</template>

<style scoped>
.manager-card {
  width: min(860px, 100%);
  padding: 20px 24px 24px;
  border-radius: 18px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--card-shadow);
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.manager-head {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 16px;
  padding-bottom: 14px;
  border-bottom: 1px solid var(--separator);
}
.manager-head h2 {
  margin: 0;
  font-size: 16px;
  color: var(--text);
}
.manager-head p {
  margin: 4px 0 0;
  font-size: 12px;
  color: var(--text-dim);
}
.items-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}
.mode-pills {
  display: inline-flex;
  padding: 2px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--panel-2);
  flex-shrink: 0;
}
.pill {
  border: 0;
  background: transparent;
  box-shadow: none;
  min-height: 26px;
  padding: 2px 10px;
  border-radius: 6px;
  font-size: 12px;
  color: var(--text-dim);
}
.pill.active {
  background: var(--accent);
  color: var(--on-accent);
  font-weight: 600;
}
.search-input {
  flex: 1 1 180px;
  min-width: 140px;
}
.items-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.empty-state {
  padding: 36px 20px;
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 6px;
  color: var(--text-dim);
}
.empty-state strong {
  color: var(--text);
  font-size: 14px;
}
.msg-card {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg);
  overflow: hidden;
  transition: border-color 140ms ease;
}
.msg-card:hover {
  border-color: var(--control-border);
}
.msg-card.is-expanded {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.card-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 12px;
}
.header-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0;
  border: 0;
  background: transparent;
  box-shadow: none;
  text-align: left;
  min-height: 26px;
}
.expand-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--panel-2);
  color: var(--text);
  flex-shrink: 0;
  transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}
.expand-icon svg {
  width: 14px;
  height: 14px;
  transition: transform 160ms ease;
}
.header-main:hover .expand-icon,
.expand-icon.open {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
}
.expand-icon.open svg {
  transform: rotate(90deg);
}
.mode-badge {
  flex-shrink: 0;
  font-size: 11px;
  font-weight: 600;
  padding: 2px 7px;
  border-radius: 5px;
}
.mode-badge.hex {
  color: var(--in);
  background: color-mix(in srgb, var(--in) 12%, var(--panel));
}
.mode-badge.text {
  color: var(--out);
  background: color-mix(in srgb, var(--out) 14%, var(--panel));
}
.item-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.item-title.untitled {
  color: var(--text-dim);
  font-weight: 500;
}
.meta-tag {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 10px;
  white-space: nowrap;
  flex-shrink: 0;
}
.meta-tag.dim {
  color: var(--text-dim);
  background: var(--panel-2);
}
.meta-tag.ok {
  color: var(--in);
  background: color-mix(in srgb, var(--in) 12%, var(--panel));
}
.meta-tag.error {
  color: var(--error);
  background: var(--error-soft);
}
.header-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.toggle-text-btn {
  color: var(--text-dim);
}
.toggle-text-btn.open {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.del-btn {
  color: var(--error);
}
.card-preview {
  display: block;
  width: 100%;
  padding: 8px 14px 10px 44px;
  border: 0;
  border-top: 1px solid var(--separator);
  border-radius: 0;
  background: var(--panel);
  color: var(--text-dim);
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 12px;
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  box-shadow: none;
}
.card-preview:hover {
  color: var(--text);
  background: var(--panel-2);
}
.card-preview.empty {
  font-style: italic;
}
.card-detail {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  border-top: 1px solid var(--separator);
  background: var(--panel);
}
.edit-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}
.inline-field {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.sel-format {
  width: 84px;
}
.sel-encoding {
  width: 112px;
}
.name-field {
  flex: 1 1 200px;
  min-width: 150px;
}
.name-field input {
  flex: 1;
  min-width: 0;
}
.loop-input {
  width: 72px;
}
.payload-textarea {
  width: 100%;
  min-height: 110px;
  max-height: 360px;
  resize: vertical;
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--control);
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 13px;
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
