<script setup lang="ts">
import { computed, nextTick, reactive, ref } from "vue";

import {
  persistSendItems,
  sendPayload,
  startLoopTask,
  startSequenceTask,
  state,
  stopTask,
} from "../stores";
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

const MIN_LOOP_MS = 20;
const SEQUENCE_TASK_ID = "favorites:sequence";

const props = defineProps<{
  open: boolean;
  isSideDock: boolean;
  targetId: string;
  clientId?: string;
  targetReady: boolean;
  gapMs: number;
  expandMacros?: boolean;
}>();

const emit = defineEmits<{
  close: [];
  "update:gapMs": [value: number];
  load: [item: StoredSendItem];
}>();

const closeButton = ref<HTMLButtonElement>();
const searchText = ref("");
/** 仅按报文格式筛选：全部 / HEX / 文本 */
const modeFilter = ref<"all" | "hex" | "text">("all");
/** 已展开查看/编辑详情的报文 ID */
const expandedIds = reactive(new Set<string>());

function focusClose(): void {
  void nextTick(() => closeButton.value?.focus());
}
defineExpose({ focusClose });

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

function taskIdFor(itemId: string): string {
  return `item:${itemId}`;
}

function isLooping(itemId: string): boolean {
  return state.activeTasks.has(taskIdFor(itemId));
}

const isSequenceRunning = computed(() => state.activeTasks.has(SEQUENCE_TASK_ID));

function sendItem(item: StoredSendItem): void {
  if (!props.targetId) {
    state.lastError = "请先选择目标连接";
    return;
  }
  if (item.content.trim() === "") {
    state.lastError = "报文内容为空";
    return;
  }
  if (item.mode === "hex" && analyzeHex(item.content)?.danglingNibble) {
    state.lastError = "帧不完整：多出半个字节，请补一位或删一位";
    return;
  }
  void sendPayload({
    id: props.targetId,
    hex: item.mode === "hex" ? item.content : undefined,
    text: item.mode === "text" ? item.content : undefined,
    encoding: item.mode === "text" ? item.encoding : undefined,
    clientId: props.clientId || undefined,
    expandMacros: item.mode === "text" && Boolean(props.expandMacros),
  });
}

async function toggleItemLoop(item: StoredSendItem): Promise<void> {
  const tid = taskIdFor(item.id);
  if (isLooping(item.id)) {
    await stopTask(tid);
    return;
  }
  if (item.content.trim() === "") {
    state.lastError = "报文内容为空";
    return;
  }
  if (item.loopMs < MIN_LOOP_MS) {
    state.lastError = `循环间隔需 ≥ ${MIN_LOOP_MS}ms`;
    return;
  }
  if (item.mode === "hex" && analyzeHex(item.content)?.danglingNibble) {
    state.lastError = "帧不完整：多出半个字节，请补一位或删一位";
    return;
  }
  await startLoopTask({
    taskId: tid,
    targetId: props.targetId,
    clientId: props.clientId || undefined,
    mode: item.mode,
    content: item.content,
    encoding: item.encoding,
    intervalMs: item.loopMs,
    expandMacros: item.mode === "text" && Boolean(props.expandMacros),
  });
}

async function toggleSequence(): Promise<void> {
  if (isSequenceRunning.value) {
    await stopTask(SEQUENCE_TASK_ID);
    return;
  }
  const source = filteredItems.value.length > 0 ? filteredItems.value : state.sendItems;
  await startSequenceTask({
    taskId: SEQUENCE_TASK_ID,
    targetId: props.targetId,
    clientId: props.clientId || undefined,
    gapMs: Math.max(0, Number(props.gapMs) || 0),
    items: source.map((item) => ({
      mode: item.mode,
      content: item.content,
      encoding: item.encoding,
      expandMacros: item.mode === "text" && Boolean(props.expandMacros),
    })),
  });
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
  if (isLooping(id)) {
    void stopTask(taskIdFor(id));
  }
  expandedIds.delete(id);
  const next = state.sendItems.filter((item) => item.id !== id);
  void persistSendItems(next);
}

function trapFocus(event: KeyboardEvent): void {
  if (!props.isSideDock || !props.open || event.key !== "Tab") return;
  const dialog = event.currentTarget as HTMLElement;
  const focusable = [
    ...dialog.querySelectorAll<HTMLElement>(
      'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
    ),
  ].filter((el) => el.getClientRects().length > 0);
  if (!focusable.length) return;
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last?.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first?.focus();
  }
}
</script>

<template>
  <Teleport to="body" :disabled="!isSideDock">
    <div
      v-show="!isSideDock || open"
      class="favorites-shell"
      :class="{ 'favorites-modal': isSideDock }"
      @click.self="emit('close')"
      @keydown.esc.stop="emit('close')"
    >
      <div
        class="favorites-dialog"
        :role="isSideDock ? 'dialog' : undefined"
        :aria-modal="isSideDock ? 'true' : undefined"
        :aria-labelledby="isSideDock ? 'favorites-title' : undefined"
        @keydown="trapFocus"
      >
        <div v-if="isSideDock" class="favorites-titlebar">
          <div>
            <h2 id="favorites-title">常用报文（{{ filteredItems.length }} / {{ state.sendItems.length }}）</h2>
            <p class="subtitle">点击任意报文展开完整内容、编辑或设置循环发送。</p>
          </div>
          <button ref="closeButton" type="button" class="close-btn" aria-label="关闭常用报文" @click="emit('close')">
            ✕
          </button>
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

          <div class="toolbar-actions">
            <button v-if="filteredItems.length > 0" type="button" @click="toggleExpandAll">
              {{ allExpanded ? "全部收起" : "全部展开" }}
            </button>
            <label class="gap-field" for="sequence-gap" title="按顺序批量发送时的帧间隔">
              <span>间隔</span>
              <input
                id="sequence-gap"
                :value="gapMs"
                class="gap-input"
                type="number"
                min="0"
                step="50"
                @input="emit('update:gapMs', Number(($event.target as HTMLInputElement).value) || 0)"
              />
              <span>ms</span>
            </label>
            <button
              class="primary"
              :class="{ looping: isSequenceRunning }"
              :disabled="(!targetReady || !filteredItems.length) && !isSequenceRunning"
              @click="toggleSequence"
            >
              {{ isSequenceRunning ? "停止" : "顺序发送" }}
            </button>
            <button type="button" @click="addItem">＋ 新增</button>
          </div>
        </div>

        <div class="items-list">
          <div v-if="filteredItems.length === 0" class="empty-state">
            <strong>{{ state.sendItems.length ? "没有匹配的报文" : "暂无常用报文" }}</strong>
            <span>{{ state.sendItems.length ? "试试切换格式或清空搜索词。" : "点击右上角「＋ 新增」，或在发送区点击「保存报文」。" }}</span>
          </div>

          <article
            v-for="(item, idx) in filteredItems"
            :key="item.id"
            class="msg-card"
            :class="{ 'is-looping': isLooping(item.id), 'is-expanded': expandedIds.has(item.id) }"
          >
            <!-- 精简摘要头：显眼圆角展开图标 + 格式徽标 + 名称 + 大小 + 高频操作 -->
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
                <span v-if="isLooping(item.id)" class="loop-tag">循环中 {{ item.loopMs }}ms</span>
              </button>

              <div class="header-actions">
                <button
                  v-if="isLooping(item.id)"
                  type="button"
                  class="looping"
                  @click="toggleItemLoop(item)"
                >
                  停循环
                </button>
                <button
                  type="button"
                  class="toggle-text-btn"
                  :class="{ open: expandedIds.has(item.id) }"
                  @click="toggleExpand(item.id)"
                >
                  {{ expandedIds.has(item.id) ? "收起" : "展开" }}
                </button>
                <button type="button" title="载入到右侧发送区" @click="emit('load', item)">载入</button>
                <button type="button" class="primary" :disabled="!targetReady" @click="sendItem(item)">发送</button>
              </div>
            </div>

            <!-- 收起态：干净的一行等宽内容预览，点击即展开全文 -->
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

            <!-- 展开态：结构清晰的编辑区（格式/备注 + 多行全文 + 循环与删除） -->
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
              </div>

              <textarea
                v-model="item.content"
                class="payload-textarea"
                rows="6"
                aria-label="完整报文内容"
                :placeholder="item.mode === 'hex' ? '输入 HEX 字节，例如：01 03 00 00 00 02 C4 0B' : '输入多行文本内容'"
                @input="onItemInput(item, $event)"
              />

              <div class="detail-footer">
                <div class="loop-controls">
                  <label class="inline-field" title="循环间隔（毫秒），至少 20ms">
                    <span>循环周期</span>
                    <input
                      v-model.number="item.loopMs"
                      class="loop-input"
                      type="number"
                      min="0"
                      step="100"
                      @change="saveItems"
                    />
                    <span>ms</span>
                  </label>
                  <button
                    type="button"
                    :class="{ looping: isLooping(item.id) }"
                    :disabled="!targetReady && !isLooping(item.id)"
                    @click="toggleItemLoop(item)"
                  >
                    {{ isLooping(item.id) ? "停止循环" : "开始循环" }}
                  </button>
                </div>

                <div class="footer-right">
                  <button type="button" class="del-btn" @click="removeItemById(item.id)">删除报文</button>
                  <button type="button" @click="toggleExpand(item.id)">收起</button>
                </div>
              </div>
            </div>
          </article>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.favorites-shell,
.favorites-dialog {
  display: contents;
}
.favorites-shell.favorites-modal {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgb(0 0 0 / 48%);
}
.favorites-modal .favorites-dialog {
  display: flex;
  flex-direction: column;
  width: min(860px, 100%);
  max-height: min(760px, 88vh);
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--panel);
  box-shadow: var(--shadow-pop);
}
.favorites-titlebar {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 20px;
  border-bottom: 1px solid var(--separator);
}
.favorites-titlebar h2 {
  margin: 0;
  color: var(--text);
  font-size: 16px;
}
.subtitle {
  margin: 4px 0 0;
  color: var(--text-dim);
  font-size: 12px;
}
.close-btn {
  border: 0;
  background: transparent;
  box-shadow: none;
  color: var(--text-dim);
}
.items-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  padding: 12px 20px;
  background: var(--panel-2);
  border-bottom: 1px solid var(--separator);
}
.mode-pills {
  display: inline-flex;
  padding: 2px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--panel);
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
  flex: 1 1 160px;
  min-width: 140px;
}
.toolbar-actions {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.gap-field {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.gap-input {
  width: 62px;
}
.items-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 14px 20px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.empty-state {
  padding: 40px 20px;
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
.msg-card.is-looping {
  border-color: var(--accent);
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
.toggle-text-btn {
  color: var(--text-dim);
}
.toggle-text-btn.open {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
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
.loop-tag {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 10px;
  color: var(--accent);
  background: var(--accent-soft);
  white-space: nowrap;
  flex-shrink: 0;
}
.header-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.card-preview {
  display: block;
  width: 100%;
  padding: 8px 14px 10px 32px;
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
  min-width: 160px;
}
.name-field input {
  flex: 1;
  min-width: 0;
}
.payload-textarea {
  width: 100%;
  min-height: 120px;
  max-height: 380px;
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
.detail-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.loop-controls,
.footer-right {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.loop-input {
  width: 70px;
}
.del-btn {
  color: var(--error);
}
</style>
