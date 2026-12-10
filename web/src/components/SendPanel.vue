<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ElButton } from "element-plus/es/components/button/index";

import {
  persistSendItems,
  sendPayload,
  setPreference,
  startLoopTask,
  state,
  stopTask,
} from "../stores";
import type { StoredSendItem, TextEncoding } from "../shared/protocol";
import { defaultSendDraft, type SendDraft } from "../shared/preferences";
import AppSelect from "./AppSelect.vue";
import ConnectionPanel from "./ConnectionPanel.vue";
import FavoritesModal from "./FavoritesModal.vue";
import MacroPicker from "./MacroPicker.vue";
import { analyzeHex, fixCrcTail, sanitizeHexInput, type HexAnalysis } from "../hex-status";

const props = defineProps<{ collapsed: boolean; dock: "bottom" | "left" | "right" }>();
const emit = defineEmits<{ expand: []; collapse: [] }>();
const isSideDock = computed(() => props.dock !== "bottom");

const connectionPanel = ref<InstanceType<typeof ConnectionPanel>>();
const favoritesModal = ref<InstanceType<typeof FavoritesModal>>();
defineExpose({ showConfig: (opener?: HTMLElement) => connectionPanel.value?.showConfig(opener) });

const QUICK_TASK_ID = "quick";
const MIN_LOOP_MS = 20;
const CHIP_LIMIT = 32;

const quickTarget = ref("");
/** TCP 服务端发送目标客户端 ID：空字符串表示广播给全部在线客户端 */
const quickClientId = ref("");
const quickMode = ref<"hex" | "text">(defaultSendDraft.mode);
const quickEncoding = ref<TextEncoding>(defaultSendDraft.encoding);
const quickContent = ref(defaultSendDraft.content);
const quickLoopMs = ref(defaultSendDraft.loopMs);
const gapMs = ref(defaultSendDraft.gapMs);
/** 是否开启 Modbus CRC16 校验提示（默认关闭，避免普通非 Modbus 报文误报需要修正 CRC） */
const modbusCrcCheck = ref(false);
/** 文本发送附加行尾符 */
type LineEnding = "none" | "crlf" | "lf" | "cr";
const lineEnding = ref<LineEnding>("none");
/** 是否开启文本动态宏变量展开（如 {{DATE}}、{{TIME}}、{{COUNTER}}） */
const expandMacros = ref(false);

function appendLineEnding(text: string): string {
  if (lineEnding.value === "crlf") return `${text}\r\n`;
  if (lineEnding.value === "lf") return `${text}\n`;
  if (lineEnding.value === "cr") return `${text}\r`;
  return text;
}

const favoritesOpen = ref(false);
const favoritesButton = ref<HTMLButtonElement>();
const quickEditor = ref<HTMLTextAreaElement>();
const editorWidth = ref(0);
const editorScrollTop = ref(0);
const editorLines = computed(() => quickContent.value.split("\n"));
let editorObserver: ResizeObserver | undefined;
let draftHydrated = false;

/** 从 SQLite 偏好中恢复发送草稿 */
watch(
  () => state.storageReady,
  (ready) => {
    if (!ready || draftHydrated) return;
    draftHydrated = true;
    const saved = state.preferences.sendDraft as Partial<SendDraft> | undefined;
    if (saved && typeof saved === "object") {
      if (saved.mode === "hex" || saved.mode === "text") quickMode.value = saved.mode;
      if (saved.encoding === "utf-8" || saved.encoding === "gbk" || saved.encoding === "gb18030") {
        quickEncoding.value = saved.encoding;
      }
      if (typeof saved.content === "string") quickContent.value = saved.content;
      if (typeof saved.loopMs === "number" && Number.isFinite(saved.loopMs)) quickLoopMs.value = saved.loopMs;
      if (typeof saved.gapMs === "number" && Number.isFinite(saved.gapMs)) gapMs.value = saved.gapMs;
    }
    if (typeof state.preferences.modbusCrcCheck === "boolean") {
      modbusCrcCheck.value = state.preferences.modbusCrcCheck;
    }
    const savedEnding = state.preferences.lineEnding;
    if (savedEnding === "none" || savedEnding === "crlf" || savedEnding === "lf" || savedEnding === "cr") {
      lineEnding.value = savedEnding;
    }
    if (typeof state.preferences.expandMacros === "boolean") {
      expandMacros.value = state.preferences.expandMacros;
    }
  },
  { immediate: true },
);

watch(modbusCrcCheck, (val) => {
  if (!draftHydrated) return;
  void setPreference("modbusCrcCheck", val);
});

watch(lineEnding, (val) => {
  if (!draftHydrated) return;
  void setPreference("lineEnding", val);
});

watch(expandMacros, (val) => {
  if (!draftHydrated) return;
  void setPreference("expandMacros", val);
});

let draftTimer: ReturnType<typeof setTimeout> | undefined;
watch([quickMode, quickEncoding, quickContent, quickLoopMs, gapMs], () => {
  if (!draftHydrated) return;
  if (draftTimer) clearTimeout(draftTimer);
  draftTimer = setTimeout(() => {
    void setPreference("sendDraft", {
      mode: quickMode.value,
      encoding: quickEncoding.value,
      content: quickContent.value,
      loopMs: quickLoopMs.value,
      gapMs: gapMs.value,
    });
  }, 200);
});

function syncEditorGutter(): void {
  if (!quickEditor.value) return;
  editorWidth.value = quickEditor.value.clientWidth;
  editorScrollTop.value = quickEditor.value.scrollTop;
}

onMounted(() => {
  syncEditorGutter();
  if (quickEditor.value && typeof ResizeObserver !== "undefined") {
    editorObserver = new ResizeObserver(syncEditorGutter);
    editorObserver.observe(quickEditor.value);
  }
});

watch(quickContent, () => {
  void nextTick(syncEditorGutter);
});

watch(
  () => props.dock,
  () => {
    favoritesOpen.value = false;
  },
);

const openConnections = computed(() =>
  [...state.connections.values()].filter((c) => c.state === "open"),
);

const selectedConnection = computed(() =>
  quickTarget.value ? state.connections.get(quickTarget.value) : undefined,
);

/** 目标联动：打开连接后自动选中，并同步到全局状态供日志一键重发使用 */
watch(openConnections, (list) => {
  if (list.length === 0) {
    quickTarget.value = "";
    quickClientId.value = "";
    return;
  }
  if (!list.some((c) => c.id === quickTarget.value)) {
    quickTarget.value = list[0].id;
    quickClientId.value = "";
  }
});

watch(
  [quickTarget, quickClientId],
  ([target, client]) => {
    state.activeTargetId = target;
    state.activeClientId = client;
  },
  { immediate: true },
);

/** 响应日志/历史会话的“填入”操作 */
watch(
  () => state.pendingFill,
  (fill) => {
    if (!fill) return;
    quickMode.value = "hex";
    quickContent.value = fill.hex;
    void nextTick(() => quickEditor.value?.focus());
  },
);

/** 若选中的 TCP 服务端客户端下线，自动切回广播 */
watch(
  () => selectedConnection.value?.clients,
  (clients) => {
    if (!quickClientId.value) return;
    if (!clients?.some((c) => c.clientId === quickClientId.value)) {
      quickClientId.value = "";
    }
  },
  { deep: true },
);

const serverClientOptions = computed(() => {
  const conn = selectedConnection.value;
  if (!conn || conn.kind !== "tcp-server") return [];
  return [
    { value: "", label: `全部广播 (${conn.clients.length})` },
    ...conn.clients.map((c) => ({ value: c.clientId, label: c.addr })),
  ];
});

const targetReady = computed(() => {
  const c = selectedConnection.value;
  if (!c || c.state !== "open") return false;
  if (c.kind === "tcp-server") return c.clients.length > 0;
  return true;
});

const quickLooping = computed(() => state.activeTasks.has(QUICK_TASK_ID));
const activeFavoritesLoops = computed(
  () => state.sendItems.filter((item) => state.activeTasks.has(`item:${item.id}`)).length,
);

const quickAnalysis = computed<HexAnalysis | null>(() =>
  quickMode.value === "hex" ? analyzeHex(quickContent.value) : null,
);

function fixQuickCrc(): void {
  quickContent.value = fixCrcTail(quickContent.value);
}

function onQuickInput(e: Event): void {
  if (quickMode.value !== "hex") return;
  const cleaned = sanitizeHexInput((e.target as HTMLInputElement).value);
  if (cleaned !== quickContent.value) quickContent.value = cleaned;
}

function onQuickEnter(e: KeyboardEvent): void {
  if (e.isComposing) return;
  if (!e.shiftKey) {
    e.preventDefault();
    void quickSend();
  }
}

async function quickSend(): Promise<void> {
  if (!targetReady.value) return;
  if (quickContent.value.trim() === "") {
    state.lastError = "发送内容为空";
    return;
  }
  if (quickLooping.value) {
    await stopTask(QUICK_TASK_ID);
    return;
  }
  if (quickMode.value === "hex" && quickAnalysis.value?.danglingNibble) {
    state.lastError = "帧不完整：多出半个字节，补一位或删一位";
    return;
  }
  await sendPayload({
    id: quickTarget.value,
    hex: quickMode.value === "hex" ? quickContent.value : undefined,
    text: quickMode.value === "text" ? appendLineEnding(quickContent.value) : undefined,
    encoding: quickMode.value === "text" ? quickEncoding.value : undefined,
    clientId: quickClientId.value || undefined,
    expandMacros: quickMode.value === "text" && expandMacros.value,
  });
}

async function toggleQuickLoop(): Promise<void> {
  if (quickLooping.value) {
    await stopTask(QUICK_TASK_ID);
    return;
  }
  if (quickContent.value.trim() === "") {
    state.lastError = "发送内容为空";
    return;
  }
  if (quickLoopMs.value < MIN_LOOP_MS) {
    state.lastError = `循环间隔需 ≥ ${MIN_LOOP_MS}ms`;
    return;
  }
  if (quickMode.value === "hex" && quickAnalysis.value?.danglingNibble) {
    state.lastError = "帧不完整：多出半个字节，补一位或删一位";
    return;
  }
  await startLoopTask({
    taskId: QUICK_TASK_ID,
    targetId: quickTarget.value,
    clientId: quickClientId.value || undefined,
    mode: quickMode.value,
    content: quickMode.value === "text" ? appendLineEnding(quickContent.value) : quickContent.value,
    encoding: quickEncoding.value,
    intervalMs: quickLoopMs.value,
    expandMacros: quickMode.value === "text" && expandMacros.value,
  });
}

function saveQuickAsItem(): void {
  if (quickContent.value.trim() === "") {
    state.lastError = "内容为空，无法保存";
    return;
  }
  const next: StoredSendItem[] = [
    ...state.sendItems,
    {
      id: crypto.randomUUID(),
      label: "",
      category: "",
      mode: quickMode.value,
      content: quickContent.value,
      encoding: quickEncoding.value,
      loopMs: 0,
      sortOrder: state.sendItems.length,
    },
  ];
  void persistSendItems(next);
  state.lastNotice = "已保存到常用报文";
}

/** 记录主编辑器最后的光标选区，避免点击宏选择器搜索框失焦后插入位置漂移 */
const lastSelection = ref<{ start: number; end: number } | null>(null);

function recordEditorCursor(): void {
  const el = quickEditor.value;
  if (!el) return;
  const start = el.selectionStart ?? quickContent.value.length;
  const end = el.selectionEnd ?? start;
  lastSelection.value = { start, end };
}

function insertMacroToken(token: string): void {
  const el = quickEditor.value;
  const cur = quickContent.value;
  const start = Math.min(lastSelection.value?.start ?? el?.selectionStart ?? cur.length, cur.length);
  const end = Math.min(lastSelection.value?.end ?? el?.selectionEnd ?? start, cur.length);
  quickContent.value = cur.slice(0, start) + token + cur.slice(end);
  const nextPos = start + token.length;
  lastSelection.value = { start: nextPos, end: nextPos };
  void nextTick(() => {
    if (el) {
      el.focus();
      el.setSelectionRange(nextPos, nextPos);
    }
  });
}

function loadItem(item: StoredSendItem): void {
  quickMode.value = item.mode;
  quickEncoding.value = item.encoding;
  quickContent.value = item.content;
  favoritesOpen.value = false;
  void nextTick(() => quickEditor.value?.focus());
}

function openFavorites(): void {
  favoritesOpen.value = true;
  favoritesModal.value?.focusClose();
}

function closeFavorites(): void {
  favoritesOpen.value = false;
  void nextTick(() => favoritesButton.value?.focus());
}

onUnmounted(() => {
  editorObserver?.disconnect();
  if (draftTimer) clearTimeout(draftTimer);
  if (quickLooping.value) void stopTask(QUICK_TASK_ID);
});
</script>

<template>
  <section class="send" :class="{ 'send-side': isSideDock }">
    <button v-show="collapsed" type="button" class="collapsed-bar" title="展开操作台" @click="emit('expand')">
      ⌃ 操作台（点击展开）
    </button>

    <div v-show="!collapsed" class="send-content">
      <ConnectionPanel ref="connectionPanel" />

      <div class="quick">
        <div class="quick-heading">
          <strong>发送报文</strong>
          <span>Enter 发送 · Shift + Enter 换行</span>
        </div>

        <div class="quick-controls">
          <!-- 第一行：发送目标 + 循环发送，切换 HEX/文本 时位置纹丝不动 -->
          <div class="controls-row">
            <AppSelect
              v-if="openConnections.length !== 1"
              v-model="quickTarget"
              class="target"
              :options="openConnections.map((c) => ({ value: c.id, label: c.label }))"
              :placeholder="openConnections.length ? '目标连接…' : '无连接'"
              :disabled="!openConnections.length"
              :title="openConnections.length ? '发送目标' : '上方开启一条连接后自动选中'"
            />
            <span
              v-else
              class="target-chip"
              :title="`发送目标（唯一连接，已自动选中）：${openConnections[0].label}`"
            >
              → {{ openConnections[0].label }}
            </span>

            <AppSelect
              v-if="selectedConnection?.kind === 'tcp-server' && selectedConnection.clients.length > 0"
              v-model="quickClientId"
              class="client-target"
              title="选择发送给全部客户端还是定向单发"
              :options="serverClientOptions"
            />

            <div class="loop-controls">
              <label class="loop-label" title="后端高精度循环间隔（毫秒）">
                <input v-model.number="quickLoopMs" class="loop-ms" type="number" min="20" step="50" aria-label="循环间隔（毫秒）" />
                <span>ms</span>
              </label>
              <button :class="{ looping: quickLooping }" :disabled="!targetReady && !quickLooping" @click="toggleQuickLoop">
                {{ quickLooping ? "停循环" : "循环" }}
              </button>
            </div>
          </div>

          <!-- 第二行：格式与编码固定区，切换 HEX/文本 不引起任何换行或跳动 -->
          <div class="controls-row format-row">
            <span class="control-group">
              <span class="control-label">格式</span>
              <AppSelect
                v-model="quickMode"
                title="发送格式"
                class="mode"
                :options="[
                  { value: 'hex', label: 'HEX' },
                  { value: 'text', label: '文本' },
                ]"
              />
            </span>
            <span class="control-group" :class="{ muted: quickMode !== 'text' }">
              <span class="control-label">编码</span>
              <AppSelect
                v-model="quickEncoding"
                title="发送文本编码"
                class="encoding"
                :disabled="quickMode !== 'text'"
                :options="[
                  { value: 'utf-8', label: 'UTF-8' },
                  { value: 'gbk', label: 'GBK' },
                  { value: 'gb18030', label: 'GB18030' },
                ]"
              />
            </span>
            <label
              v-if="quickMode === 'hex'"
              class="crc-toggle"
              title="仅在调试 Modbus RTU 协议时开启，自动校验末 2 字节 CRC16"
            >
              <input v-model="modbusCrcCheck" type="checkbox" />
              <span>Modbus CRC</span>
            </label>
            <div v-else class="text-extras">
              <AppSelect
                v-model="lineEnding"
                class="ending"
                title="发送文本时自动追加的行尾符"
                :options="[
                  { value: 'none', label: '无换行' },
                  { value: 'crlf', label: '\\r\\n' },
                  { value: 'lf', label: '\\n' },
                  { value: 'cr', label: '\\r' },
                ]"
              />
              <label
                class="macro-toggle"
                title="开启后自动替换 {{DATE}}、{{TIME}}、{{UNIXTIME}}、{{COUNTER}}、{{RANDOM}}、{{UUID}}"
              >
                <input v-model="expandMacros" type="checkbox" />
                <span>动态宏</span>
              </label>
            </div>
          </div>
        </div>

        <div class="quick-row">
          <div class="editor-frame">
            <div class="line-gutter" aria-hidden="true">
              <div
                class="line-mirror"
                :style="{ width: editorWidth + 'px', transform: `translateY(-${editorScrollTop}px)` }"
              >
                <div v-for="(line, index) in editorLines" :key="index" class="mirror-line" :data-number="index + 1">
                  {{ line || "\u200b" }}
                </div>
              </div>
            </div>
            <textarea
              ref="quickEditor"
              v-model="quickContent"
              class="quick-editor"
              aria-label="发送内容"
              :placeholder="quickMode === 'hex' ? '01 03 00 00 00 02 C4 0B' : '要发送的文本'"
              title="Enter 发送 · Shift+Enter 换行"
              @input="onQuickInput($event); recordEditorCursor()"
              @click="recordEditorCursor"
              @keyup="recordEditorCursor"
              @select="recordEditorCursor"
              @blur="recordEditorCursor"
              @keydown.enter="onQuickEnter"
              @scroll.passive="syncEditorGutter"
            />
          </div>

          <div class="quick-actions">
            <button class="save-btn" title="把当前内容存为常用条目" @click="saveQuickAsItem">保存报文</button>
            <button
              v-if="isSideDock"
              ref="favoritesButton"
              class="favorites-btn"
              :class="{ looping: activeFavoritesLoops > 0 }"
              :title="activeFavoritesLoops ? `有 ${activeFavoritesLoops} 条常用报文正在循环发送` : '管理常用报文'"
              type="button"
              aria-haspopup="dialog"
              :aria-expanded="favoritesOpen"
              @click="openFavorites"
            >
              常用（{{ state.sendItems.length }}）<span v-if="activeFavoritesLoops"> · 循环中 {{ activeFavoritesLoops }}</span>
            </button>
            <ElButton
              type="primary"
              class="send-btn"
              :disabled="!targetReady"
              title="Enter 也可以发送"
              @click="quickSend"
            >
              发送
            </ElButton>
          </div>
        </div>

        <div class="feedback status-bar">
          <template v-if="quickMode === 'hex' && quickAnalysis">
            <span v-for="(b, i) in quickAnalysis.bytes.slice(0, CHIP_LIMIT)" :key="i" class="chip">{{ b }}</span>
            <span v-if="quickAnalysis.bytes.length > CHIP_LIMIT" class="dim">
              +{{ quickAnalysis.bytes.length - CHIP_LIMIT }} 字节
            </span>
            <span v-if="quickAnalysis.danglingNibble" class="chip bad">{{ quickAnalysis.danglingNibble }}_</span>
            <span class="spacer" />
            <span v-if="quickAnalysis.danglingNibble" class="err">缺半个字节</span>
            <template v-else-if="quickAnalysis.crcTail">
              <span v-if="quickAnalysis.crcTail.match" class="ok">Modbus CRC ✓</span>
              <button
                v-else-if="modbusCrcCheck"
                class="link"
                title="用正确的 Modbus CRC16 尾缀替换末 2 字节"
                @click="fixQuickCrc"
              >
                CRC 应为 {{ quickAnalysis.crcTail.expected }}，点此修正
              </button>
            </template>
            <span class="dim">{{ quickAnalysis.bytes.length }} 字节</span>
          </template>
          <template v-else-if="quickMode === 'text'">
            <MacroPicker
              v-if="expandMacros"
              direction="up"
              align="left"
              label="插入宏"
              @pick="insertMacroToken"
            />
            <span v-else class="dim">文本模式（{{ quickEncoding.toUpperCase() }}）</span>
            <span class="spacer" />
            <span class="dim">{{ editorLines.length }} 行 · {{ quickContent.length }} 字符</span>
          </template>
          <template v-else>
            <span class="dim">HEX 模式：输入字节自动校验长度</span>
            <span class="spacer" />
            <span class="dim">0 字节</span>
          </template>
        </div>
      </div>

      <FavoritesModal
        ref="favoritesModal"
        :open="favoritesOpen"
        :is-side-dock="isSideDock"
        :target-id="quickTarget"
        :client-id="quickClientId"
        :target-ready="targetReady"
        :gap-ms="gapMs"
        :expand-macros="expandMacros"
        @update:gap-ms="gapMs = $event"
        @load="loadItem"
        @close="closeFavorites"
      />
    </div>

    <button
      v-if="!collapsed && dock === 'bottom'"
      class="collapse-btn"
      title="收起操作台"
      aria-label="收起操作台"
      @click="emit('collapse')"
    >
      ⌄
    </button>
  </section>
</template>

<style scoped>
.send {
  background: transparent;
  height: 100%;
  display: flex;
  flex-direction: column;
  position: relative;
}
.send-content {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
  overflow-y: auto;
}
.send-content > :deep(.conn),
.send-content > .quick {
  flex-shrink: 0;
}
.collapsed-bar {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  border: 0;
  border-radius: 0;
  background: var(--panel);
  color: var(--text-dim);
  cursor: pointer;
  font-size: 12px;
}
.collapse-btn {
  position: absolute;
  top: 5px;
  right: 10px;
  z-index: 5;
  min-height: 28px;
  padding: 1px 8px;
  font-size: 12px;
  color: var(--text-dim);
  background: transparent;
  border: none;
  box-shadow: none;
}
.quick {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 18px;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--panel);
  box-shadow: var(--card-shadow);
}
.send-side .quick {
  flex: 1;
  min-height: 250px;
}
.quick-heading {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
}
.quick-heading strong {
  color: var(--text);
  font-size: 17px;
  font-weight: 700;
}
.quick-heading span {
  color: var(--text-dim);
  font-size: 11px;
}
.quick-controls {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.controls-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.format-row {
  min-height: 30px;
}
.control-group {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
  flex-shrink: 0;
}
.control-group.muted {
  opacity: 0.45;
}
.control-label {
  font-size: 12px;
  color: var(--text-dim);
}
.loop-controls {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
  flex-shrink: 0;
}
.quick .target {
  width: 132px;
  flex-shrink: 0;
}
.quick .client-target {
  width: 140px;
  flex-shrink: 0;
}
.quick .mode {
  width: 86px;
  flex-shrink: 0;
}
.quick .encoding {
  width: 116px;
  flex-shrink: 0;
}
.status-bar {
  min-height: 22px;
}
.target-chip {
  color: var(--in);
  font-size: 12px;
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 2px 8px;
  max-width: 240px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.loop-label {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--text-dim);
  font-size: 12px;
}
.loop-ms {
  width: 64px;
}
.quick-row {
  display: flex;
  align-items: stretch;
  gap: 8px;
}
.send-side .quick-row {
  flex: 1;
  min-height: 0;
  flex-direction: column;
}
.editor-frame {
  display: flex;
  flex: 1;
  min-width: 0;
  height: 88px;
  overflow: hidden;
  border: 1px solid var(--control-border);
  border-radius: 8px;
  background: var(--control);
}
.editor-frame:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--accent-soft);
}
.send-side .editor-frame {
  width: 100%;
  min-height: 0;
  height: auto;
}
.line-gutter {
  position: relative;
  flex: 0 0 42px;
  overflow: hidden;
  border-right: 1px solid var(--separator);
  background: var(--panel-2);
}
.line-mirror,
.quick-editor {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 13px;
  line-height: 1.6;
  letter-spacing: normal;
}
.line-mirror {
  position: absolute;
  top: 0;
  left: 100%;
  padding: 12px;
  color: transparent;
  pointer-events: none;
}
.mirror-line {
  position: relative;
  min-height: 1.6em;
  white-space: pre-wrap;
  overflow-wrap: break-word;
}
.mirror-line::before {
  content: attr(data-number);
  position: absolute;
  right: calc(100% + 12px);
  width: 42px;
  padding-right: 9px;
  text-align: right;
  color: var(--text-dim);
}
.editor-frame .quick-editor {
  display: block;
  flex: 1;
  width: 0;
  min-width: 0;
  height: 100%;
  resize: none;
  padding: 12px;
  border: 0;
  border-radius: 0;
  outline: 0;
  background: var(--control);
  box-shadow: none;
}
.quick-actions {
  display: flex;
  flex-shrink: 0;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding-top: 2px;
}
.send-side .quick-actions {
  width: 100%;
  justify-content: flex-end;
}
.save-btn,
.favorites-btn {
  height: 32px;
}
.favorites-btn {
  min-width: 100px;
}
.send-btn {
  width: 96px;
  height: 32px;
  font-size: 13px;
  border-radius: 7px;
}
.feedback {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
}
.enable-hint {
  font-size: 12px;
}
.chip {
  font-size: 12px;
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: 3px;
  background: var(--panel-2);
}
.chip.bad {
  color: var(--error);
  border-color: var(--error);
}
.spacer {
  flex: 1;
}
.ok {
  color: var(--in);
}
.err {
  color: var(--error);
}
.link {
  color: var(--accent);
  background: none;
  border: none;
  padding: 0;
  font-size: 12px;
  box-shadow: none;
}
.crc-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
  margin-left: auto;
}
.text-extras {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin-left: auto;
  flex-shrink: 0;
}
.quick .ending {
  width: 88px;
  flex-shrink: 0;
}
.macro-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.macro-pill {
  min-height: 20px;
  padding: 0 6px;
  font-size: 11px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
  border-radius: 4px;
  border: 1px solid var(--border);
  background: var(--panel-2);
  color: var(--text-dim);
  box-shadow: none;
}
.macro-pill:hover {
  border-color: var(--accent);
  color: var(--accent);
}
.macro-pill.custom {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: var(--accent-soft);
}
.dim {
  color: var(--text-dim);
}
@media (max-width: 850px) {
  .quick {
    padding: 12px;
  }
}
</style>
