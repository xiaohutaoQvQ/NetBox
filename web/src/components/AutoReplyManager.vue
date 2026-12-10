<script setup lang="ts">
import { nextTick, reactive } from "vue";

import { saveAutoReplyRules, state } from "../stores";
import type { AutoReplyRule, ReplyScope } from "../shared/protocol";
import { sanitizeHexInput } from "../hex-status";
import AppSelect from "./AppSelect.vue";
import MacroPicker from "./MacroPicker.vue";

const SCOPE_OPTIONS: { value: ReplyScope; label: string }[] = [
  { value: "server", label: "仅服务端" },
  { value: "client", label: "仅客户端" },
  { value: "serial", label: "仅串口" },
  { value: "all", label: "全部连接" },
];
const MATCH_MODE_OPTIONS = [
  { value: "contains" as const, label: "包含" },
  { value: "exact" as const, label: "完全匹配" },
  { value: "any" as const, label: "任意内容" },
];
const FORMAT_OPTIONS = [
  { value: "text" as const, label: "文本" },
  { value: "hex" as const, label: "HEX" },
];
const ENCODING_OPTIONS = [
  { value: "utf-8" as const, label: "UTF-8" },
  { value: "gbk" as const, label: "GBK" },
  { value: "gb18030" as const, label: "GB18030" },
];

/** 展开多行回复编辑框的规则 ID */
const expandedIds = reactive(new Set<string>());
/** 记录每条规则回复框的 DOM 元素与最后光标选区，确保插入宏精准落在光标停留处 */
const replyInputs = new Map<string, HTMLInputElement | HTMLTextAreaElement>();
const replyCursors = new Map<string, { start: number; end: number }>();

function persist(): void {
  void saveAutoReplyRules([...state.autoReplyRules]);
}

function setReplyInputRef(ruleId: string, el: unknown): void {
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    replyInputs.set(ruleId, el);
  } else {
    replyInputs.delete(ruleId);
  }
}

function recordCursor(ruleId: string, event: Event): void {
  const target = event.target as HTMLInputElement | HTMLTextAreaElement | null;
  if (!target) return;
  const start = target.selectionStart ?? target.value.length;
  const end = target.selectionEnd ?? start;
  replyCursors.set(ruleId, { start, end });
}

function toggleExpand(ruleId: string): void {
  if (expandedIds.has(ruleId)) expandedIds.delete(ruleId);
  else expandedIds.add(ruleId);
}

function addRule(): void {
  const next: AutoReplyRule[] = [
    ...state.autoReplyRules,
    {
      id: crypto.randomUUID(),
      name: `规则 #${state.autoReplyRules.length + 1}`,
      enabled: true,
      scope: "server",
      matchMode: "contains",
      matchFormat: "text",
      matchPattern: "PING",
      replyFormat: "text",
      replyContent: "PONG {{TIME}}",
      replyEncoding: "utf-8",
      delayMs: 0,
    },
  ];
  void saveAutoReplyRules(next);
}

function removeRule(id: string): void {
  expandedIds.delete(id);
  replyInputs.delete(id);
  replyCursors.delete(id);
  const next = state.autoReplyRules.filter((r) => r.id !== id);
  void saveAutoReplyRules(next);
}

function onPatternInput(rule: AutoReplyRule, event: Event): void {
  if (rule.matchFormat === "hex") {
    const cleaned = sanitizeHexInput((event.target as HTMLInputElement).value);
    if (cleaned !== rule.matchPattern) rule.matchPattern = cleaned;
  }
  persist();
}

function onReplyInput(rule: AutoReplyRule, event: Event): void {
  recordCursor(rule.id, event);
  if (rule.replyFormat === "hex") {
    const cleaned = sanitizeHexInput((event.target as HTMLInputElement | HTMLTextAreaElement).value);
    if (cleaned !== rule.replyContent) rule.replyContent = cleaned;
  }
  persist();
}

function insertMacro(rule: AutoReplyRule, token: string): void {
  if (rule.replyFormat !== "text") return;
  const input = replyInputs.get(rule.id);
  const saved = replyCursors.get(rule.id);
  const current = rule.replyContent;
  const start = Math.min(saved?.start ?? input?.selectionStart ?? current.length, current.length);
  const end = Math.min(saved?.end ?? input?.selectionEnd ?? start, current.length);

  rule.replyContent = current.slice(0, start) + token + current.slice(end);
  const nextPos = start + token.length;
  replyCursors.set(rule.id, { start: nextPos, end: nextPos });
  persist();

  void nextTick(() => {
    const el = replyInputs.get(rule.id);
    if (el) {
      el.focus();
      el.setSelectionRange(nextPos, nextPos);
    }
  });
}
</script>

<template>
  <section class="manager-card" aria-label="智能自动回复">
    <div class="manager-head">
      <div>
        <h2>智能自动回复</h2>
        <p>默认仅作用于服务端（TCP 服务端 / UDP）</p>
      </div>
      <button type="button" class="primary" @click="addRule">＋ 新增规则</button>
    </div>

    <div class="rules-list">
      <div v-if="state.autoReplyRules.length === 0" class="empty-rules">
        <strong>尚未配置自动回复规则</strong>
        <span>模拟设备应答或心跳回复时，点击右上角「＋ 新增规则」即可生效。</span>
      </div>

      <article
        v-for="rule in state.autoReplyRules"
        :key="rule.id"
        class="rule-card"
        :class="{ disabled: !rule.enabled, expanded: expandedIds.has(rule.id) }"
      >
        <div class="rule-top">
          <label class="enable-toggle">
            <input v-model="rule.enabled" type="checkbox" @change="persist" />
            <span>{{ rule.enabled ? "启用" : "停用" }}</span>
          </label>
          <input v-model="rule.name" class="rule-name" placeholder="规则备注" @change="persist" />
          <AppSelect
            :model-value="rule.scope ?? 'server'"
            class="scope-select"
            title="规则生效的连接范围"
            :options="SCOPE_OPTIONS"
            @update:model-value="rule.scope = $event; persist()"
          />
          <label class="delay-field" title="模拟设备处理延迟">
            <span>延迟</span>
            <input v-model.number="rule.delayMs" class="delay-input" type="number" min="0" max="30000" step="50" @change="persist" />
            <span>ms</span>
          </label>
          <button type="button" class="del-btn" @click="removeRule(rule.id)">删除</button>
        </div>

        <div class="rule-row">
          <span class="row-tag">当收到</span>
          <AppSelect
            :model-value="rule.matchMode"
            class="sel-sm"
            title="匹配方式"
            :options="MATCH_MODE_OPTIONS"
            @update:model-value="rule.matchMode = $event; persist()"
          />
          <AppSelect
            v-if="rule.matchMode !== 'any'"
            :model-value="rule.matchFormat"
            class="sel-xs"
            title="匹配格式"
            :options="FORMAT_OPTIONS"
            @update:model-value="rule.matchFormat = $event; persist()"
          />
          <input
            v-if="rule.matchMode !== 'any'"
            v-model="rule.matchPattern"
            class="code-input"
            :placeholder="rule.matchFormat === 'hex' ? '如：01 03 00 00' : '如：PING 或 AT'"
            @input="onPatternInput(rule, $event)"
          />
          <span v-else class="dim">收到任意非空报文即触发</span>
        </div>

        <div class="rule-row">
          <span class="row-tag reply">自动回</span>
          <AppSelect
            :model-value="rule.replyFormat"
            class="sel-xs"
            title="回复格式"
            :options="FORMAT_OPTIONS"
            @update:model-value="rule.replyFormat = $event; persist()"
          />
          <AppSelect
            v-if="rule.replyFormat === 'text'"
            :model-value="rule.replyEncoding"
            class="sel-enc"
            title="回复编码"
            :options="ENCODING_OPTIONS"
            @update:model-value="rule.replyEncoding = $event; persist()"
          />
          <input
            v-if="!expandedIds.has(rule.id)"
            :ref="(el) => setReplyInputRef(rule.id, el)"
            v-model="rule.replyContent"
            class="code-input"
            :placeholder="rule.replyFormat === 'hex' ? '如：01 03 02 00 64 B9 AF' : '如：OK {{TIME}}'"
            @input="onReplyInput(rule, $event)"
            @click="recordCursor(rule.id, $event)"
            @keyup="recordCursor(rule.id, $event)"
            @select="recordCursor(rule.id, $event)"
            @blur="recordCursor(rule.id, $event)"
          />
          <span v-else class="dim expanded-hint">
            多行编辑模式（{{ rule.replyContent.length }} 字符）
          </span>
          <MacroPicker
            v-if="rule.replyFormat === 'text'"
            align="right"
            direction="auto"
            label="插入宏"
            @pick="insertMacro(rule, $event)"
          />
          <button
            type="button"
            class="expand-toggle"
            :class="{ open: expandedIds.has(rule.id) }"
            :title="expandedIds.has(rule.id) ? '收起为单行' : '展开多行查看与编辑大文本'"
            @click="toggleExpand(rule.id)"
          >
            <svg class="toggle-arrow" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M5.5 3.5L10.5 8L5.5 12.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            <span>{{ expandedIds.has(rule.id) ? "收起" : "展开" }}</span>
          </button>
        </div>

        <div v-if="expandedIds.has(rule.id)" class="reply-textarea-wrap">
          <textarea
            :ref="(el) => setReplyInputRef(rule.id, el)"
            v-model="rule.replyContent"
            class="reply-textarea"
            rows="5"
            :placeholder="rule.replyFormat === 'hex' ? '输入多行或长 HEX 字节' : '输入多行文本回复内容，点击上方「插入宏」可在光标处插入变量'"
            @input="onReplyInput(rule, $event)"
            @click="recordCursor(rule.id, $event)"
            @keyup="recordCursor(rule.id, $event)"
            @select="recordCursor(rule.id, $event)"
            @blur="recordCursor(rule.id, $event)"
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
  gap: 16px;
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
.rules-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.empty-rules {
  padding: 36px 20px;
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 6px;
  color: var(--text-dim);
}
.empty-rules strong {
  color: var(--text);
  font-size: 14px;
}
.rule-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg);
}
.rule-card.expanded {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.rule-card.disabled {
  opacity: 0.62;
}
.rule-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
.enable-toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  white-space: nowrap;
}
.rule-name {
  flex: 1 1 140px;
  min-width: 110px;
}
.scope-select {
  width: 106px;
  flex-shrink: 0;
}
.delay-field {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.delay-input {
  width: 60px;
}
.del-btn {
  color: var(--error);
}
.rule-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
.row-tag {
  font-size: 11px;
  font-weight: 600;
  padding: 2px 7px;
  border-radius: 5px;
  background: var(--panel-2);
  color: var(--in);
  white-space: nowrap;
}
.row-tag.reply {
  color: var(--accent);
  background: var(--accent-soft);
}
.sel-xs {
  width: 82px;
  flex-shrink: 0;
}
.sel-sm {
  width: 104px;
  flex-shrink: 0;
}
.sel-enc {
  width: 112px;
  flex-shrink: 0;
}
.code-input {
  flex: 1 1 180px;
  min-width: 0;
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
.expanded-hint {
  flex: 1;
}
.expand-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-height: 26px;
  padding: 2px 9px;
  border-radius: 6px;
  font-size: 12px;
  font-weight: 500;
  color: var(--text);
  background: var(--panel-2);
  border: 1px solid var(--border);
  box-shadow: none;
  flex-shrink: 0;
}
.expand-toggle:hover,
.expand-toggle.open {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.toggle-arrow {
  width: 13px;
  height: 13px;
  transition: transform 160ms ease;
}
.expand-toggle.open .toggle-arrow {
  transform: rotate(90deg);
}
.reply-textarea-wrap {
  padding-left: 52px;
}
.reply-textarea {
  width: 100%;
  min-height: 110px;
  max-height: 320px;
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
.dim {
  font-size: 12px;
  color: var(--text-dim);
}
</style>
