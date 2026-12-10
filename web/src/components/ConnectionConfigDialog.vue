<script setup lang="ts">
import { computed, nextTick, onUnmounted, reactive, ref } from "vue";

import {
  deleteProfileById,
  exportConfigToFile,
  importConfigFromFile,
  refreshSerialPorts,
  state,
  upsertProfile,
} from "../stores";
import AppSelect from "./AppSelect.vue";
import { isValidTcpProfile, isValidTcpServerProfile } from "../shared/tcp-profiles";
import { isValidUdpProfile } from "../shared/udp-profiles";
import { isValidSerialProfile } from "../shared/serial-profiles";
import type { StoredProfile, TransportKind } from "../shared/protocol";

const KIND_LABELS: Record<TransportKind, string> = {
  "tcp-client": "TCP 客户端",
  "tcp-server": "TCP 服务端",
  udp: "UDP",
  serial: "串口",
};

const kindOptions = Object.entries(KIND_LABELS).map(([value, label]) => ({
  value: value as TransportKind,
  label,
}));

const BAUD_RATES = [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600];
const DATA_BITS_OPTIONS = [5, 6, 7, 8].map((n) => ({ value: n, label: String(n) }));
const PARITY_OPTIONS = [
  { value: "none", label: "无" },
  { value: "even", label: "偶" },
  { value: "odd", label: "奇" },
];
const STOP_BITS_OPTIONS = [
  { value: 1, label: "1" },
  { value: 2, label: "2" },
];

const emit = defineEmits<{
  selected: [kind: TransportKind, profileId: string];
}>();

const visible = ref(false);
const openerEl = ref<HTMLElement>();
const nameInput = ref<HTMLInputElement>();
const serialNameInput = ref<HTMLInputElement>();

const configKind = ref<TransportKind>("tcp-client");
const editingId = ref("");
const configError = ref("");
const transferNotice = ref("");

const netDraft = reactive({
  name: "",
  host: "",
  port: 9100,
  remotePort: 0,
});

const serialDraft = reactive({
  name: "",
  path: "",
  baudRate: 115200,
  dataBits: 8,
  stopBits: 1,
  parity: "none",
  flowControl: false,
});

const isServer = computed(() => configKind.value === "tcp-server");
const isUdp = computed(() => configKind.value === "udp");

const currentProfiles = computed(() =>
  state.profiles.filter((p) => p.kind === configKind.value),
);

const serialPortOptions = computed(() => {
  const list = state.serialPorts.map((port) => ({
    value: port.path,
    label: `${port.path}${port.manufacturer ? ` (${port.manufacturer})` : ""}`,
  }));
  if (serialDraft.path && !state.serialPorts.some((port) => port.path === serialDraft.path)) {
    list.unshift({ value: serialDraft.path, label: `${serialDraft.path}（未检测到）` });
  }
  return list;
});

const baudRateOptions = computed(() => {
  const rates = BAUD_RATES.includes(serialDraft.baudRate)
    ? BAUD_RATES
    : [serialDraft.baudRate, ...BAUD_RATES];
  return rates.map((rate) => ({ value: rate, label: String(rate) }));
});

function profileSubtitle(p: StoredProfile): string {
  const cfg = p.config;
  if (p.kind === "tcp-client") return `${String(cfg.host ?? "")}:${Number(cfg.port ?? 0)}`;
  if (p.kind === "tcp-server") return `监听 :${Number(cfg.port ?? 0)}`;
  if (p.kind === "udp") {
    const host = String(cfg.host ?? "");
    const remotePort = Number(cfg.remotePort ?? 0);
    return `本地 :${Number(cfg.port ?? 0)}${host ? ` → ${host}${remotePort ? `:${remotePort}` : ""}` : ""}`;
  }
  return `${String(cfg.path ?? "")} · ${Number(cfg.baudRate ?? 115200)}`;
}

function editProfile(profile?: StoredProfile): void {
  editingId.value = profile?.id ?? "";
  configError.value = "";
  transferNotice.value = "";
  if (configKind.value === "serial") {
    const cfg = profile?.config ?? {};
    Object.assign(
      serialDraft,
      profile
        ? {
            name: profile.name,
            path: String(cfg.path ?? ""),
            baudRate: Number(cfg.baudRate ?? 115200),
            dataBits: Number(cfg.dataBits ?? 8),
            stopBits: Number(cfg.stopBits ?? 1),
            parity: String(cfg.parity ?? "none"),
            flowControl: Boolean(cfg.flowControl),
          }
        : {
            name: "",
            path: "",
            baudRate: 115200,
            dataBits: 8,
            stopBits: 1,
            parity: "none",
            flowControl: false,
          },
    );
    void nextTick(() => serialNameInput.value?.focus());
  } else {
    const cfg = profile?.config ?? {};
    Object.assign(
      netDraft,
      profile
        ? {
            name: profile.name,
            host: String(cfg.host ?? ""),
            port: Number(cfg.port ?? 0),
            remotePort: Number(cfg.remotePort ?? 0),
          }
        : {
            name: "",
            host: "",
            port: isUdp.value ? 9001 : isServer.value ? 9000 : 9100,
            remotePort: 0,
          },
    );
    void nextTick(() => nameInput.value?.focus());
  }
}

function onKindChange(nextKind: TransportKind): void {
  configKind.value = nextKind;
  if (nextKind === "serial" && state.wsReady) {
    void refreshSerialPorts();
  }
  editProfile(currentProfiles.value[0]);
}

function onGlobalKeydown(event: KeyboardEvent): void {
  if (visible.value && event.key === "Escape") {
    event.preventDefault();
    close();
  }
}

function show(kind: TransportKind, selectedId: string, opener?: HTMLElement): void {
  openerEl.value = opener;
  configKind.value = kind;
  if (kind === "serial" && state.wsReady) {
    void refreshSerialPorts();
  }
  const found =
    currentProfiles.value.find((p) => p.id === selectedId) ?? currentProfiles.value[0];
  visible.value = true;
  document.addEventListener("keydown", onGlobalKeydown);
  editProfile(found);
}

function close(): void {
  if (!visible.value) return;
  visible.value = false;
  document.removeEventListener("keydown", onGlobalKeydown);
  openerEl.value?.focus();
}

onUnmounted(() => {
  document.removeEventListener("keydown", onGlobalKeydown);
});

defineExpose({ show, close });

async function saveNetProfile(): Promise<void> {
  const name = netDraft.name.trim();
  const host = netDraft.host.trim();
  const port = Number(netDraft.port);
  const remotePort = Number(netDraft.remotePort);

  const valid = isUdp.value
    ? isValidUdpProfile({ name, port, remotePort })
    : isServer.value
      ? isValidTcpServerProfile({ name, port })
      : isValidTcpProfile({ name, host, port });

  if (!valid) {
    configError.value = isUdp.value
      ? "请填写配置名称和有效端口（0–65535）。"
      : isServer.value
        ? "请填写配置名称和 1–65535 之间的端口。"
        : "请填写配置名称、地址和 1–65535 之间的端口。";
    return;
  }

  const id = editingId.value || crypto.randomUUID();
  const config = isUdp.value
    ? { host, port, remotePort }
    : isServer.value
      ? { port }
      : { host, port };

  const ok = await upsertProfile({
    id,
    kind: configKind.value,
    name,
    config,
    sortOrder: currentProfiles.value.length,
  });
  if (!ok) {
    configError.value = "配置保存失败，请检查本地存储权限。";
    return;
  }
  emit("selected", configKind.value, id);
  close();
}

async function saveSerialProfile(): Promise<void> {
  const values = {
    name: serialDraft.name.trim(),
    path: serialDraft.path.trim(),
    baudRate: Number(serialDraft.baudRate),
    dataBits: Number(serialDraft.dataBits),
    stopBits: Number(serialDraft.stopBits),
    parity: serialDraft.parity,
    flowControl: Boolean(serialDraft.flowControl),
  };
  if (!isValidSerialProfile(values)) {
    configError.value = "请填写配置名称、选择串口并检查通信参数。";
    return;
  }
  const id = editingId.value || crypto.randomUUID();
  const ok = await upsertProfile({
    id,
    kind: "serial",
    name: values.name,
    config: {
      path: values.path,
      baudRate: values.baudRate,
      dataBits: values.dataBits,
      stopBits: values.stopBits,
      parity: values.parity,
      flowControl: values.flowControl,
    },
    sortOrder: currentProfiles.value.length,
  });
  if (!ok) {
    configError.value = "配置保存失败，请检查本地存储权限。";
    return;
  }
  emit("selected", "serial", id);
  close();
}

async function removeProfile(id: string): Promise<void> {
  const ok = await deleteProfileById(id);
  if (!ok) {
    configError.value = "配置删除失败，请检查本地存储权限。";
    return;
  }
  const next = currentProfiles.value[0];
  emit("selected", configKind.value, next?.id ?? "");
  editProfile(next);
}

async function handleExport(): Promise<void> {
  configError.value = "";
  const savedPath = await exportConfigToFile();
  if (!savedPath) return;
  transferNotice.value = `已导出至：${savedPath}`;
}

async function handleImport(): Promise<void> {
  configError.value = "";
  const res = await importConfigFromFile();
  if (!res) return;
  transferNotice.value = `已导入 ${res.profilesCount} 条连接配置与 ${res.sendItemsCount} 条常用报文`;
  editProfile(currentProfiles.value[0]);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="config-backdrop" @click.self="close">
      <div class="config-dialog" role="dialog" aria-modal="true" aria-labelledby="config-title">
        <div class="config-heading">
          <div>
            <h2 id="config-title">连接配置</h2>
            <p>管理常用连接配置，支持 JSON 格式文件导入与导出。</p>
          </div>
          <div class="heading-tools">
            <button type="button" title="导出全部连接配置与常用报文为 JSON 文件" @click="handleExport">导出 JSON</button>
            <button type="button" title="从 JSON 文件导入连接配置与常用报文" @click="handleImport">导入 JSON</button>
            <button type="button" aria-label="关闭连接配置" @click="close">✕</button>
          </div>
        </div>

        <div class="config-type-bar">
          <div class="config-type">
            <span>连接类型</span>
            <AppSelect
              class="kind-select"
              :model-value="configKind"
              :options="kindOptions"
              title="连接类型"
              @update:model-value="onKindChange"
            />
          </div>
          <span v-if="transferNotice" class="transfer-ok">{{ transferNotice }}</span>
        </div>

        <div v-if="configKind !== 'serial'" class="config-body">
          <div class="config-list">
            <div class="list-heading">
              <strong>已保存（{{ currentProfiles.length }}）</strong>
              <button type="button" @click="editProfile()">＋ 新增</button>
            </div>
            <p v-if="currentProfiles.length === 0" class="empty-list">还没有配置，点击新增。</p>
            <div
              v-for="profile in currentProfiles"
              :key="profile.id"
              class="profile-row"
              :class="{ selected: editingId === profile.id }"
            >
              <button type="button" class="profile-item" @click="editProfile(profile)">
                <strong>{{ profile.name }}</strong>
                <span>{{ profileSubtitle(profile) }}</span>
              </button>
              <button
                type="button"
                class="delete-profile"
                :aria-label="`删除配置 ${profile.name}`"
                title="删除配置"
                @click="removeProfile(profile.id)"
              >
                ✕
              </button>
            </div>
          </div>

          <form class="config-form" @submit.prevent="saveNetProfile">
            <h3>{{ editingId ? "编辑配置" : "新增配置" }}</h3>
            <label>
              配置名称
              <input ref="nameInput" v-model="netDraft.name" maxlength="80" placeholder="例如：标签打印机" />
            </label>
            <label v-if="!isServer">
              {{ isUdp ? "远端地址（可空）" : "地址" }}
              <input v-model="netDraft.host" maxlength="255" placeholder="例如：192.168.1.100" />
            </label>
            <label>
              {{ isUdp ? "本地端口" : isServer ? "监听端口" : "端口" }}
              <input v-model.number="netDraft.port" type="number" :min="isUdp ? 0 : 1" max="65535" />
            </label>
            <label v-if="isUdp">
              远端端口（可空）
              <input v-model.number="netDraft.remotePort" type="number" min="0" max="65535" placeholder="未指定" />
            </label>
            <p v-if="isUdp" class="config-help">未同时填写远端地址和端口时，自动回复最近收到数据的对端。</p>
            <p v-if="configError" class="config-error" role="alert">{{ configError }}</p>
            <div class="config-actions">
              <button type="button" @click="close">取消</button>
              <button type="submit" class="primary">保存并选择</button>
            </div>
          </form>
        </div>

        <div v-else class="config-body">
          <div class="config-list">
            <div class="list-heading">
              <strong>已保存（{{ currentProfiles.length }}）</strong>
              <button type="button" @click="editProfile()">＋ 新增</button>
            </div>
            <p v-if="currentProfiles.length === 0" class="empty-list">还没有配置，点击新增。</p>
            <div
              v-for="profile in currentProfiles"
              :key="profile.id"
              class="profile-row"
              :class="{ selected: editingId === profile.id }"
            >
              <button type="button" class="profile-item" @click="editProfile(profile)">
                <strong>{{ profile.name }}</strong>
                <span>{{ profileSubtitle(profile) }}</span>
              </button>
              <button
                type="button"
                class="delete-profile"
                :aria-label="`删除配置 ${profile.name}`"
                title="删除配置"
                @click="removeProfile(profile.id)"
              >
                ✕
              </button>
            </div>
          </div>

          <form class="config-form" @submit.prevent="saveSerialProfile">
            <h3>{{ editingId ? "编辑配置" : "新增配置" }}</h3>
            <label>
              配置名称
              <input ref="serialNameInput" v-model="serialDraft.name" maxlength="80" placeholder="例如：串口设备" />
            </label>
            <div class="field-block">
              <span class="field-label">串口设备</span>
              <div class="serial-device">
                <AppSelect
                  v-model="serialDraft.path"
                  class="full-select"
                  title="串口设备"
                  :placeholder="state.serialPorts.length ? '选择串口…' : '未检测到串口设备'"
                  :options="serialPortOptions"
                />
                <button type="button" @click="refreshSerialPorts">刷新</button>
              </div>
            </div>
            <div class="field-block">
              <span class="field-label">波特率</span>
              <AppSelect
                v-model="serialDraft.baudRate"
                class="full-select"
                title="波特率"
                :options="baudRateOptions"
              />
            </div>
            <div class="serial-params">
              <div class="field-block">
                <span class="field-label">数据位</span>
                <AppSelect v-model="serialDraft.dataBits" class="full-select" title="数据位" :options="DATA_BITS_OPTIONS" />
              </div>
              <div class="field-block">
                <span class="field-label">校验</span>
                <AppSelect v-model="serialDraft.parity" class="full-select" title="校验位" :options="PARITY_OPTIONS" />
              </div>
              <div class="field-block">
                <span class="field-label">停止位</span>
                <AppSelect v-model="serialDraft.stopBits" class="full-select" title="停止位" :options="STOP_BITS_OPTIONS" />
              </div>
            </div>
            <label class="serial-flow"><input v-model="serialDraft.flowControl" type="checkbox" /> 硬件流控（RTS/CTS）</label>
            <p v-if="configError" class="config-error" role="alert">{{ configError }}</p>
            <div class="config-actions">
              <button type="button" @click="close">取消</button>
              <button type="submit" class="primary">保存并选择</button>
            </div>
          </form>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.config-backdrop {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgb(0 0 0 / 45%);
}
.config-dialog {
  display: flex;
  flex-direction: column;
  width: min(700px, calc(100vw - 32px));
  max-height: min(620px, calc(100vh - 32px));
  overflow: hidden;
  border: 1px solid var(--control-border);
  border-radius: 12px;
  color: var(--text);
  background: var(--panel);
  box-shadow: var(--shadow-pop);
}
.config-heading {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  align-items: flex-start;
  padding: 18px 20px;
  border-bottom: 1px solid var(--separator);
}
.config-heading h2 {
  margin: 0;
  font-size: 16px;
}
.config-heading p {
  margin: 5px 0 0;
  color: var(--text-dim);
  font-size: 12px;
}
.heading-tools {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.config-type-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 20px;
  border-bottom: 1px solid var(--separator);
}
.config-type {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--text-dim);
  font-size: 12px;
}
.kind-select {
  width: 160px;
}
.transfer-ok {
  color: var(--in);
  font-size: 12px;
}
.config-body {
  display: grid;
  grid-template-columns: minmax(190px, 0.9fr) minmax(240px, 1.1fr);
  min-height: 320px;
  overflow: hidden;
}
.config-list {
  padding: 16px;
  border-right: 1px solid var(--separator);
  overflow-y: auto;
  max-height: 430px;
}
.list-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 12px;
}
.list-heading strong {
  font-size: 12px;
}
.empty-list {
  color: var(--text-dim);
  font-size: 12px;
}
.profile-row {
  display: flex;
  align-items: center;
  border-radius: 7px;
  margin-bottom: 4px;
}
.profile-row.selected {
  background: var(--panel-2);
}
.profile-item {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  flex: 1;
  min-width: 0;
  gap: 2px;
  padding: 8px;
  background: transparent;
  border: 0;
  box-shadow: none;
  text-align: left;
}
.profile-item strong,
.profile-item span {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.profile-item span {
  font-size: 11px;
  color: var(--text-dim);
}
.delete-profile {
  flex-shrink: 0;
  border: 0;
  box-shadow: none;
  background: transparent;
  color: var(--text-dim);
}
.config-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 18px 20px;
  overflow-y: auto;
}
.config-form h3 {
  font-size: 13px;
  margin: 0 0 2px;
}
.config-form label,
.field-block {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
}
.field-label {
  color: var(--text);
}
.full-select {
  width: 100%;
}
.config-help {
  margin: 0;
  color: var(--text-dim);
  font-size: 12px;
}
.config-error {
  color: var(--error);
  margin: 0;
  font-size: 12px;
}
.config-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: auto;
  padding-top: 6px;
}
.serial-device {
  display: flex;
  gap: 8px;
  align-items: center;
}
.serial-device .full-select {
  flex: 1;
  min-width: 0;
}
.serial-params {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}
.config-form label.serial-flow {
  flex-direction: row;
  align-items: center;
}
@media (max-width: 560px) {
  .config-body {
    display: block;
  }
  .config-list {
    border-right: 0;
    border-bottom: 1px solid var(--separator);
    max-height: 150px;
  }
}
</style>
