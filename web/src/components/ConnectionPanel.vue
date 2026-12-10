<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";

import {
  closeConnection,
  kickClient,
  openConnection,
  refreshSerialPorts,
  setPreference,
  state,
} from "../stores";
import AppSelect from "./AppSelect.vue";
import ConnectionCascader from "./ConnectionCascader.vue";
import ConnectionConfigDialog from "./ConnectionConfigDialog.vue";
import { defaultConnectionForm, type ConnectionForm } from "../shared/preferences";
import type {
  FrameStrategy,
  SerialParams,
  StoredProfile,
  TcpClientParams,
  TcpServerParams,
  TransportKind,
  TransportParams,
  UdpParams,
} from "../shared/protocol";

const KIND_LABELS: Record<TransportKind, string> = {
  "tcp-client": "TCP 客户端",
  "tcp-server": "TCP 服务端",
  udp: "UDP",
  serial: "串口",
};

const ACTION_LABELS: Record<TransportKind, string> = {
  "tcp-client": "连接",
  "tcp-server": "监听",
  udp: "启动",
  serial: "打开",
};

const ACTIVE_LABELS: Record<TransportKind, string> = {
  "tcp-client": "已连接",
  "tcp-server": "监听中",
  udp: "已启动",
  serial: "已打开",
};

const configDialog = ref<InstanceType<typeof ConnectionConfigDialog>>();
const form = reactive<ConnectionForm>({ ...defaultConnectionForm });
const selectedIds = reactive<Record<TransportKind, string>>({
  "tcp-client": "",
  "tcp-server": "",
  udp: "",
  serial: "",
});

/** 分帧策略配置 */
const frameMode = ref<"idle" | "delimiter" | "fixed-length">("idle");
const delimiterHex = ref("0D 0A");
const fixedLength = ref(64);
/** 展开查看客户端列表的 TCP 服务端连接 ID */
const expandedServerId = ref("");
/** 防止快速双击重复发起连接 */
const opening = ref(false);

let hydrated = false;

/** 从本地偏好中恢复上次表单与选中配置 */
watch(
  () => state.storageReady,
  (ready) => {
    if (!ready || hydrated) return;
    hydrated = true;
    const savedForm = state.preferences.connectionForm as Partial<ConnectionForm> | undefined;
    if (savedForm && typeof savedForm === "object") {
      Object.assign(form, savedForm);
    }
    const savedSelected = state.preferences.selectedProfileIds as Partial<Record<TransportKind, string>> | undefined;
    if (savedSelected && typeof savedSelected === "object") {
      Object.assign(selectedIds, savedSelected);
    }
    const savedFraming = state.preferences.framingPrefs as
      | { mode?: "idle" | "delimiter" | "fixed-length"; delimiterHex?: string; fixedLength?: number }
      | undefined;
    if (savedFraming) {
      if (savedFraming.mode) frameMode.value = savedFraming.mode;
      if (savedFraming.delimiterHex) delimiterHex.value = savedFraming.delimiterHex;
      if (typeof savedFraming.fixedLength === "number" && savedFraming.fixedLength > 0) {
        fixedLength.value = savedFraming.fixedLength;
      }
    }
    ensureValidSelection();
  },
  { immediate: true },
);

watch(
  () => state.profiles,
  () => ensureValidSelection(),
  { deep: true },
);

function ensureValidSelection(): void {
  for (const kind of ["tcp-client", "tcp-server", "udp", "serial"] as TransportKind[]) {
    const group = state.profiles.filter((p) => p.kind === kind);
    if (selectedIds[kind] && group.some((p) => p.id === selectedIds[kind])) continue;
    selectedIds[kind] = group[0]?.id ?? "";
  }
  const active = findProfile(form.kind, selectedIds[form.kind]);
  if (active) applyProfileToForm(active);
}

watch(
  form,
  () => {
    if (!hydrated) return;
    void setPreference("connectionForm", { ...form });
  },
  { deep: true },
);

watch([frameMode, delimiterHex, fixedLength], () => {
  if (!hydrated) return;
  void setPreference("framingPrefs", {
    mode: frameMode.value,
    delimiterHex: delimiterHex.value,
    fixedLength: fixedLength.value,
  });
});

function findProfile(kind: TransportKind, id: string): StoredProfile | undefined {
  return state.profiles.find((p) => p.kind === kind && p.id === id);
}

function applyProfileToForm(profile: StoredProfile): void {
  const cfg = profile.config;
  if (profile.kind === "tcp-client") {
    form.host = String(cfg.host ?? form.host);
    form.port = Number(cfg.port ?? form.port);
  } else if (profile.kind === "tcp-server") {
    form.listenPort = Number(cfg.port ?? form.listenPort);
  } else if (profile.kind === "udp") {
    form.localPort = Number(cfg.port ?? form.localPort);
    form.remoteHost = String(cfg.host ?? "");
    form.remotePort = Number(cfg.remotePort ?? 0);
  } else {
    form.serialPath = String(cfg.path ?? "");
    form.baudRate = Number(cfg.baudRate ?? 115200);
    form.dataBits = Number(cfg.dataBits ?? 8);
    form.stopBits = Number(cfg.stopBits ?? 1);
    form.parity = String(cfg.parity ?? "none");
    form.flowControl = Boolean(cfg.flowControl);
  }
}

function handleProfileSelected(kind: TransportKind, profileId: string): void {
  form.kind = kind;
  selectedIds[kind] = profileId;
  const profile = findProfile(kind, profileId);
  if (profile) applyProfileToForm(profile);
  if (hydrated) {
    void setPreference("selectedProfileIds", { ...selectedIds });
  }
}

const SHORT_KIND_TAGS: Record<TransportKind, string> = {
  "tcp-client": "TCP",
  "tcp-server": "监听",
  udp: "UDP",
  serial: "串口",
};

const allProfileGroups = computed(() =>
  (["tcp-client", "tcp-server", "udp", "serial"] as TransportKind[]).map((kind) => ({
    kind,
    label: KIND_LABELS[kind],
    items: state.profiles
      .filter((p) => p.kind === kind)
      .map((p) => formatProfileOption(p)),
  })),
);

function formatProfileOption(p: StoredProfile): {
  id: string;
  shortLabel: string;
  subLabel: string;
  fullLabel: string;
} {
  const cfg = p.config;
  const tag = SHORT_KIND_TAGS[p.kind];
  let subLabel = "";
  if (p.kind === "tcp-client") subLabel = `${String(cfg.host ?? "")}:${Number(cfg.port ?? 0)}`;
  else if (p.kind === "tcp-server") subLabel = `:${Number(cfg.port ?? 0)}`;
  else if (p.kind === "udp") subLabel = `:${Number(cfg.port ?? 0)}`;
  else subLabel = `${String(cfg.path ?? "").split("/").pop() || String(cfg.path ?? "")} @${Number(cfg.baudRate ?? 115200)}`;

  return {
    id: p.id,
    shortLabel: `[${tag}] ${p.name}`,
    subLabel,
    fullLabel: `${KIND_LABELS[p.kind]} · ${p.name} (${subLabel})`,
  };
}

const activeProfileKey = computed(() => {
  const id = selectedIds[form.kind];
  return id ? `${form.kind}:${id}` : "";
});

function selectConnection(key: string): void {
  const sep = key.indexOf(":");
  if (sep < 0) return;
  const kind = key.slice(0, sep) as TransportKind;
  const id = key.slice(sep + 1);
  if (!findProfile(kind, id)) return;
  handleProfileSelected(kind, id);
}

const connections = computed(() => [...state.connections.values()]);

function describe(): string {
  switch (form.kind) {
    case "tcp-client":
      return `${form.host}:${form.port}`;
    case "tcp-server":
      return `监听 :${form.listenPort}`;
    case "udp":
      return `:${form.localPort}`;
    case "serial":
      return `${form.serialPath} @${form.baudRate}`;
  }
}

const currentLabel = computed(() => `${KIND_LABELS[form.kind]} ${describe()}`);

/** 当前选中的配置是否已经处于活动或连接中状态，防止重复点击产生重复连接 */
const currentAlreadyActive = computed(() =>
  connections.value.some(
    (c) =>
      c.kind === form.kind &&
      c.label === currentLabel.value &&
      (c.state === "connecting" || c.state === "open"),
  ),
);

const canOpen = computed(
  () => Boolean(activeProfileKey.value) && state.wsReady && !opening.value && !currentAlreadyActive.value,
);

function showConfig(opener?: HTMLElement): void {
  configDialog.value?.show(form.kind, selectedIds[form.kind], opener);
}
defineExpose({ showConfig });

function buildFraming(): FrameStrategy {
  if (frameMode.value === "delimiter") {
    return { mode: "delimiter", delimiterHex: delimiterHex.value.trim() || "0A" };
  }
  if (frameMode.value === "fixed-length") {
    return { mode: "fixed-length", length: Math.max(1, Number(fixedLength.value) || 64) };
  }
  return { mode: "idle", idleMs: Math.max(30, Number(form.idleMs) || 300) };
}

function buildParams(): TransportParams {
  const framing = buildFraming();
  switch (form.kind) {
    case "tcp-client":
      return { host: form.host, port: Number(form.port), idleMs: form.idleMs, framing } satisfies TcpClientParams;
    case "tcp-server":
      return { port: Number(form.listenPort), idleMs: form.idleMs, framing } satisfies TcpServerParams;
    case "udp":
      return {
        localPort: Number(form.localPort),
        remoteHost: form.remoteHost.trim() || undefined,
        remotePort: form.remotePort ? Number(form.remotePort) : undefined,
        idleMs: form.idleMs,
        framing,
      } satisfies UdpParams;
    case "serial":
      return {
        path: form.serialPath,
        baudRate: Number(form.baudRate),
        dataBits: form.dataBits as 5 | 6 | 7 | 8,
        stopBits: form.stopBits as 1 | 2,
        parity: form.parity as "none" | "even" | "odd",
        flowControl: form.flowControl,
        idleMs: form.idleMs,
        framing,
      } satisfies SerialParams;
  }
}

async function open(): Promise<void> {
  if (!state.wsReady) {
    state.lastError = "通信内核尚未就绪，请稍候重试";
    return;
  }
  if (opening.value || currentAlreadyActive.value) return;
  if (form.kind === "serial" && !form.serialPath) {
    state.lastError = "请先选择串口";
    return;
  }
  opening.value = true;
  const id = crypto.randomUUID();
  const label = currentLabel.value;
  state.connections.set(id, {
    id,
    kind: form.kind,
    label,
    state: "connecting",
    clients: [],
  });
  try {
    const ok = await openConnection({ id, kind: form.kind, params: buildParams() });
    if (!ok) {
      state.connections.delete(id);
    }
  } finally {
    opening.value = false;
  }
}

function close(id: string): void {
  if (expandedServerId.value === id) expandedServerId.value = "";
  void closeConnection(id);
}

function toggleClientList(id: string): void {
  expandedServerId.value = expandedServerId.value === id ? "" : id;
}

watch(
  [() => form.kind, () => state.wsReady],
  ([kind, ready]) => {
    if (kind === "serial" && ready) void refreshSerialPorts();
  },
  { immediate: true },
);
</script>

<template>
  <section class="conn" aria-label="连接配置">
    <div class="conn-controls">
      <span class="section-label">连接</span>
      <ConnectionCascader :model-value="activeProfileKey" :groups="allProfileGroups" @update:model-value="selectConnection" />

      <div class="framing-group" title="数据接收切帧策略">
        <AppSelect
          v-model="frameMode"
          class="frame-select"
          title="切帧策略"
          :options="[
            { value: 'idle', label: '空闲切帧' },
            { value: 'delimiter', label: '分隔符' },
            { value: 'fixed-length', label: '定长切帧' },
          ]"
        />
        <template v-if="frameMode === 'idle'">
          <input v-model.number="form.idleMs" class="num" type="number" min="30" step="50" aria-label="空闲时长毫秒" />
          <span class="dim">ms</span>
        </template>
        <template v-else-if="frameMode === 'delimiter'">
          <input v-model="delimiterHex" class="delim" type="text" placeholder="0D 0A" aria-label="分隔符 HEX" />
        </template>
        <template v-else>
          <input v-model.number="fixedLength" class="num" type="number" min="1" max="65536" aria-label="固定字节长度" />
          <span class="dim">B</span>
        </template>
      </div>

      <button
        class="primary conn-action"
        :disabled="!canOpen"
        :title="!state.wsReady ? '通信内核初始化中' : currentAlreadyActive ? '该连接已建立' : ''"
        @click="open"
      >
        {{ currentAlreadyActive ? ACTIVE_LABELS[form.kind] : ACTION_LABELS[form.kind] }}
      </button>
    </div>

    <div v-if="connections.length > 0" class="conn-active">
      <div v-for="c in connections" :key="c.id" class="chip-wrap">
        <span class="chip" :title="c.detail || c.state">
          <span class="dot" :class="c.state" />
          <span class="chip-label">{{ c.label }}</span>
          <button
            v-if="c.kind === 'tcp-server'"
            type="button"
            class="clients-badge"
            title="查看或管理在线客户端"
            @click="toggleClientList(c.id)"
          >
            {{ c.clients.length }} 客户端
          </button>
          <button class="x" :aria-label="`断开 ${c.label}`" title="断开" @click="close(c.id)">✕</button>
        </span>
        <div v-if="c.kind === 'tcp-server' && expandedServerId === c.id" class="clients-pop">
          <div class="clients-pop-head">
            <strong>在线客户端（{{ c.clients.length }}）</strong>
            <button type="button" class="x" @click="expandedServerId = ''">✕</button>
          </div>
          <p v-if="c.clients.length === 0" class="dim">暂无客户端连入</p>
          <div v-for="peer in c.clients" :key="peer.clientId" class="client-row">
            <span class="peer-addr">{{ peer.addr }}</span>
            <button type="button" class="kick-btn" @click="kickClient(c.id, peer.clientId)">断开</button>
          </div>
        </div>
      </div>
    </div>

    <ConnectionConfigDialog ref="configDialog" @selected="handleProfileSelected" />
  </section>
</template>

<style scoped>
.conn {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--panel);
  box-shadow: var(--card-shadow);
}
.conn-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
.conn-action {
  margin-left: auto;
  min-width: 64px;
}
.conn-active {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  padding-top: 8px;
  border-top: 1px solid var(--separator);
}
.section-label {
  color: var(--text);
  font-size: 15px;
  font-weight: 700;
  margin-right: 2px;
  white-space: nowrap;
}
.framing-group {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  white-space: nowrap;
}
.frame-select {
  width: 102px;
}
.num {
  width: 64px;
}
.delim {
  width: 72px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
.chip-wrap {
  position: relative;
}
.chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  font-size: 12px;
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 3px 6px 3px 10px;
  background: var(--panel-2);
}
.chip-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.clients-badge {
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--panel);
  color: var(--accent);
  font-size: 11px;
  padding: 1px 6px;
  min-height: 20px;
  box-shadow: none;
}
.clients-pop {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  z-index: 40;
  min-width: 230px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--panel);
  box-shadow: var(--shadow-pop);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.clients-pop-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 12px;
}
.client-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  padding: 3px 0;
  border-top: 1px solid var(--separator);
}
.peer-addr {
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
.kick-btn {
  padding: 2px 8px;
  font-size: 11px;
  color: var(--error);
}
.x {
  border: none;
  background: none;
  min-height: 22px;
  min-width: 22px;
  padding: 2px;
  color: var(--text-dim);
  font-size: 11px;
  box-shadow: none;
}
.x:hover {
  color: var(--error);
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
  background: var(--text-dim);
}
.dot.open {
  background: var(--in);
}
.dot.error {
  background: var(--error);
}
.dim {
  color: var(--text-dim);
  font-size: 12px;
}
@media (max-width: 850px) {
  .conn {
    padding: 12px;
  }
}
</style>
