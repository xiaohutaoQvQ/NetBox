<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { ElButton } from "element-plus/es/components/button/index";

import ChecksumPanel from "./ChecksumPanel.vue";
import {
  listLocalAddresses,
  resetMacroCounter,
  saveCustomMacros,
  sendWolPacket,
  state,
} from "../stores";
import { calculateSubnet, isIpInSubnet } from "../shared/subnet";
import { BUILTIN_MACROS, type CustomMacroVar, type LocalAddressInfo } from "../shared/protocol";

const activeTab = ref<"checksum" | "macros" | "network" | "wol">("checksum");

/* ---- 自定义宏变量表（草稿编辑 + 显式保存持久化） ---- */
const draftMacros = ref<CustomMacroVar[]>([]);
const macroDirty = ref(false);
const macroStatus = ref("");
const macroError = ref("");

function syncDraftFromState(): void {
  draftMacros.value = state.customMacros.map((v) => ({ ...v }));
  macroDirty.value = false;
}

watch(
  () => state.customMacros,
  () => {
    if (!macroDirty.value) syncDraftFromState();
  },
  { immediate: true, deep: true },
);

function markDirty(): void {
  macroDirty.value = true;
  macroStatus.value = "";
  macroError.value = "";
}

function addMacroVar(): void {
  draftMacros.value.push({
    id: crypto.randomUUID(),
    key: `VAR_${draftMacros.value.length + 1}`,
    value: "",
    description: "",
  });
  markDirty();
}

function removeMacroVar(id: string): void {
  draftMacros.value = draftMacros.value.filter((v) => v.id !== id);
  markDirty();
}

function onMacroKeyInput(item: CustomMacroVar, event: Event): void {
  const cleaned = (event.target as HTMLInputElement).value.replace(/[\s{}]/g, "");
  if (cleaned !== item.key) item.key = cleaned;
  markDirty();
}

async function handleSaveMacros(): Promise<void> {
  macroError.value = "";
  macroStatus.value = "";
  const seen = new Set<string>();
  const normalized: CustomMacroVar[] = [];

  for (const item of draftMacros.value) {
    const key = item.key.trim();
    if (!key) {
      macroError.value = "存在空的变量名，请填写变量名或删除空行后再保存。";
      return;
    }
    if (seen.has(key)) {
      macroError.value = `变量名「${key}」重复，请修改后再保存。`;
      return;
    }
    seen.add(key);
    normalized.push({
      id: item.id,
      key,
      value: item.value,
      description: item.description ?? "",
    });
  }

  const ok = await saveCustomMacros(normalized);
  if (ok) {
    draftMacros.value = normalized.map((v) => ({ ...v }));
    macroDirty.value = false;
    macroStatus.value = `已保存 ${normalized.length} 个宏变量`;
    state.lastNotice = `已保存 ${normalized.length} 个自定义宏变量`;
  } else {
    macroError.value = "保存失败，请检查本地存储权限。";
  }
}

/* ---- 本机 IP 与 IPv4 子网计算器 ---- */
const localIps = ref<LocalAddressInfo[]>([]);
const subnetIp = ref("192.168.1.100/24");
const subnetMask = ref("");
const checkTargetIp = ref("");

const subnetResult = computed(() => calculateSubnet(subnetIp.value, subnetMask.value));
const targetMatch = computed(() => {
  if (!subnetResult.value || !checkTargetIp.value.trim()) return null;
  return isIpInSubnet(checkTargetIp.value, subnetResult.value);
});

async function refreshIps(): Promise<void> {
  localIps.value = await listLocalAddresses();
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    state.lastNotice = `已复制：${text}`;
  } catch {
    state.lastError = "复制失败";
  }
}

onMounted(() => {
  void refreshIps();
});

/* ---- Wake-on-LAN 局域网唤醒 ---- */
const wolMac = ref("");
const wolBroadcast = ref("255.255.255.255");
const wolPort = ref(9);
const wolResult = ref("");

async function handleSendWol(): Promise<void> {
  wolResult.value = "";
  const res = await sendWolPacket(wolMac.value, wolBroadcast.value, wolPort.value);
  if (res) {
    wolResult.value = res;
    state.lastNotice = res;
  }
}
</script>

<template>
  <div class="toolbox">
    <div class="tabs" role="tablist">
      <button type="button" role="tab" :class="{ active: activeTab === 'checksum' }" @click="activeTab = 'checksum'">
        校验计算
      </button>
      <button type="button" role="tab" :class="{ active: activeTab === 'macros' }" @click="activeTab = 'macros'">
        宏变量
      </button>
      <button type="button" role="tab" :class="{ active: activeTab === 'network' }" @click="activeTab = 'network'">
        IP/子网
      </button>
      <button type="button" role="tab" :class="{ active: activeTab === 'wol' }" @click="activeTab = 'wol'">
        唤醒
      </button>
    </div>

    <ChecksumPanel v-if="activeTab === 'checksum'" />

    <section v-else-if="activeTab === 'macros'" class="tool-sec">
      <div class="sec-head">
        <h2>自定义宏变量表</h2>
        <div class="head-btns">
          <button type="button" class="mini-btn" @click="addMacroVar">＋ 新增</button>
          <button
            type="button"
            class="mini-btn primary"
            :disabled="!macroDirty"
            @click="handleSaveMacros"
          >
            {{ macroDirty ? "保存 *" : "已保存" }}
          </button>
        </div>
      </div>
      <p class="dim">
        使用 <code>{{ "{" }}{{ "{" }}变量名{{ "}" }}{{ "}" }}</code> 在发送报文和自动回复中自动替换，编辑后点击「保存」生效。
      </p>

      <div class="macro-list">
        <p v-if="draftMacros.length === 0" class="empty-tip">暂无自定义变量，点击右上角「＋ 新增」。</p>
        <div v-for="item in draftMacros" :key="item.id" class="macro-row">
          <input
            v-model="item.key"
            class="macro-key"
            placeholder="变量名"
            aria-label="宏变量名"
            @input="onMacroKeyInput(item, $event)"
          />
          <input
            v-model="item.value"
            class="macro-val"
            placeholder="替换值（可嵌套内置宏）"
            aria-label="宏变量值"
            @input="markDirty"
          />
          <button
            type="button"
            class="mini-btn"
            :disabled="!item.key.trim()"
            :title="`复制 {{${item.key}}}`"
            @click="copyText(`{{${item.key.trim()}}}`)"
          >
            复制
          </button>
          <button type="button" class="mini-btn del-btn" title="删除变量" @click="removeMacroVar(item.id)">✕</button>
        </div>
      </div>

      <p v-if="macroError" class="err" role="alert">{{ macroError }}</p>
      <p v-else-if="macroStatus" class="ok">{{ macroStatus }}</p>

      <div class="sec-head sub-h2">
        <h2>内置动态宏（点击复制）</h2>
        <button type="button" class="mini-btn" title="将 COUNTER 计数器归零" @click="resetMacroCounter">归零计数</button>
      </div>
      <div class="builtin-grid">
        <button
          v-for="m in BUILTIN_MACROS"
          :key="m.token"
          type="button"
          class="builtin-chip"
          :title="m.desc"
          @click="copyText(m.token)"
        >
          <code>{{ m.token }}</code>
          <span>{{ m.desc }}</span>
        </button>
      </div>
    </section>

    <section v-else-if="activeTab === 'network'" class="tool-sec">
      <div class="sec-head">
        <h2>本机网络地址</h2>
        <button type="button" class="mini-btn" @click="refreshIps">刷新</button>
      </div>
      <div class="ip-list">
        <div v-for="item in localIps" :key="item.ip + item.label" class="ip-row">
          <div class="ip-info">
            <code>{{ item.ip }}</code>
            <span>{{ item.label }}</span>
          </div>
          <button type="button" class="mini-btn" @click="copyText(item.ip)">复制</button>
        </div>
      </div>

      <h2 class="sub-h2">IPv4 子网计算器</h2>
      <div class="field-grid">
        <label>
          <span>IP / CIDR</span>
          <input v-model="subnetIp" placeholder="192.168.1.100/24" />
        </label>
        <label>
          <span>掩码（可选）</span>
          <input v-model="subnetMask" placeholder="255.255.255.0" />
        </label>
      </div>

      <div v-if="subnetResult" class="subnet-box">
        <div class="kv"><span>子网掩码</span><code>{{ subnetResult.mask }} (/{{ subnetResult.cidr }})</code></div>
        <div class="kv"><span>网络地址</span><code>{{ subnetResult.network }}</code></div>
        <div class="kv"><span>广播地址</span><code>{{ subnetResult.broadcast }}</code></div>
        <div class="kv"><span>主机范围</span><code>{{ subnetResult.firstHost }} ~ {{ subnetResult.lastHost }}</code></div>
        <div class="kv"><span>可用主机</span><code>{{ subnetResult.usableHosts }}</code></div>
      </div>
      <p v-else class="err">请输入有效的 IPv4 地址与掩码/CIDR。</p>

      <label v-if="subnetResult" class="check-row">
        <span>检测目标 IP 是否同子网</span>
        <input v-model="checkTargetIp" placeholder="例如：192.168.1.50" />
        <span v-if="targetMatch === true" class="ok">✓ 属于该子网</span>
        <span v-else-if="targetMatch === false" class="err">✕ 不在该子网内</span>
      </label>
    </section>

    <section v-else class="tool-sec">
      <h2>Wake-on-LAN（局域网唤醒）</h2>
      <p class="dim">向局域网广播发送 102 字节 Magic Packet 唤醒支持 WOL 的主机或工控机。</p>
      <div class="wol-form">
        <label>
          <span>目标 MAC 地址</span>
          <input v-model="wolMac" placeholder="AA:BB:CC:DD:EE:FF" />
        </label>
        <div class="field-grid">
          <label>
            <span>广播地址</span>
            <input v-model="wolBroadcast" placeholder="255.255.255.255" />
          </label>
          <label>
            <span>UDP 端口</span>
            <input v-model.number="wolPort" type="number" min="1" max="65535" />
          </label>
        </div>
        <ElButton type="primary" :disabled="!wolMac.trim()" @click="handleSendWol">发送唤醒包</ElButton>
        <p v-if="wolResult" class="ok">{{ wolResult }}</p>
      </div>
    </section>
  </div>
</template>

<style scoped>
.toolbox {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.tabs {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 4px;
  padding: 3px;
  border-radius: 8px;
  background: var(--panel-2);
}
.tabs button {
  border: 0;
  background: transparent;
  box-shadow: none;
  min-height: 28px;
  padding: 2px 4px;
  border-radius: 6px;
  font-size: 12px;
  color: var(--text-dim);
  white-space: nowrap;
}
.tabs button.active {
  background: var(--panel);
  color: var(--text);
  font-weight: 600;
  box-shadow: var(--control-shadow);
}
.tool-sec {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.sec-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.head-btns {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
h2 {
  margin: 0;
  font-size: 13px;
  font-weight: 650;
  color: var(--text);
}
.sub-h2 {
  margin-top: 4px;
}
.macro-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  max-height: 280px;
  overflow-y: auto;
  padding-right: 2px;
}
.empty-tip {
  margin: 4px 0;
  padding: 10px;
  border-radius: 7px;
  background: var(--panel-2);
  color: var(--text-dim);
  font-size: 12px;
  text-align: center;
}
.macro-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}
.macro-key {
  flex: 0 1 104px;
  min-width: 84px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 12px;
}
.macro-val {
  flex: 1 1 110px;
  min-width: 96px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 12px;
}
.del-btn {
  color: var(--text-dim);
}
.del-btn:hover {
  color: var(--error);
}
.builtin-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  grid-auto-rows: max-content;
  align-items: stretch;
  gap: 8px;
}
.builtin-chip {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  justify-content: center;
  gap: 3px;
  height: auto;
  min-height: 48px;
  padding: 8px 10px;
  line-height: 1.35;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--panel-2);
  text-align: left;
  box-shadow: none;
  overflow: hidden;
}
.builtin-chip:hover {
  border-color: var(--accent);
}
.builtin-chip code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 12px;
  color: var(--accent);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.builtin-chip span {
  font-size: 11px;
  color: var(--text-dim);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ip-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 120px;
  overflow-y: auto;
}
.ip-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px;
  border-radius: 7px;
  background: var(--panel-2);
}
.ip-info {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}
.ip-info code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 13px;
  color: var(--text);
}
.ip-info span {
  font-size: 11px;
  color: var(--text-dim);
}
.mini-btn {
  min-height: 24px;
  padding: 2px 8px;
  font-size: 11px;
  flex-shrink: 0;
}
.field-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}
label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12px;
  color: var(--text-dim);
}
.subnet-box {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 10px;
  border-radius: 8px;
  background: var(--panel-2);
  font-size: 12px;
}
.kv {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
.kv span {
  color: var(--text-dim);
}
.kv code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  color: var(--text);
}
.check-row {
  margin-top: 2px;
}
.wol-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.ok {
  margin: 0;
  color: var(--in);
  font-size: 12px;
}
.err {
  margin: 0;
  color: var(--error);
  font-size: 12px;
}
.dim {
  margin: 0;
  color: var(--text-dim);
  font-size: 12px;
}
.dim code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  color: var(--text);
}
</style>
