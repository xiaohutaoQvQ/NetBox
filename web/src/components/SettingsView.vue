<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";

import appIcon from "../assets/netbox-icon.png";
import AutoReplyManager from "./AutoReplyManager.vue";
import FavoritesManager from "./FavoritesManager.vue";
import ToolboxPanel from "./ToolboxPanel.vue";
import {
  checkForUpdate,
  downloadAndInstallUpdate,
  fetchDataOverview,
  openDataDir,
  openExternalUrl,
  relaunchAfterUpdate,
  setPreference,
  state,
} from "../stores";
import type {
  DataOverview,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "../types";

type SettingsTab = "general" | "toolbox" | "favorites" | "auto-reply" | "data" | "about";

const props = withDefaults(
  defineProps<{
    tab?: SettingsTab;
  }>(),
  {
    tab: "general",
  },
);

const emit = defineEmits<{
  "update:tab": [value: SettingsTab];
}>();

const activeTab = ref<SettingsTab>(props.tab);

watch(
  () => props.tab,
  (next) => {
    if (next && next !== activeTab.value) activeTab.value = next;
  },
);

function selectTab(next: SettingsTab): void {
  activeTab.value = next;
  emit("update:tab", next);
  if (next === "data" && !overview.value) {
    void refreshDataOverview();
  }
}

/* ---- 通用设置：关闭窗口行为（最小化到托盘 / 直接退出） ---- */
const closeToTray = computed(() => Boolean(state.preferences.closeToTray));

function toggleCloseToTray(): void {
  const next = !closeToTray.value;
  void setPreference("closeToTray", next);
  state.lastNotice = next ? "已设为：关闭窗口时最小化到托盘" : "已设为：关闭窗口时退出应用";
}

/* ---- 数据管理 ---- */
const overview = ref<DataOverview | null>(null);
const loadingData = ref(false);

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

async function refreshDataOverview(): Promise<void> {
  loadingData.value = true;
  try {
    overview.value = await fetchDataOverview();
  } finally {
    loadingData.value = false;
  }
}

async function copyDirPath(): Promise<void> {
  if (!overview.value?.dataDir) return;
  try {
    await navigator.clipboard.writeText(overview.value.dataDir);
    state.lastNotice = "已复制数据目录路径";
  } catch {
    state.lastError = "复制失败";
  }
}

/* ---- 关于与官方签名在线更新 ---- */
const checkingUpdate = ref(false);
const updating = ref(false);
const restarting = ref(false);
const readyToRestart = ref(false);
const updateResult = ref<UpdateCheckResult | null>(null);
const updateProgress = ref<UpdateProgressEvent | null>(null);
const updateDoneMessage = ref("");
const updateError = ref("");

async function handleCheckUpdate(): Promise<void> {
  if (updating.value || restarting.value) return;
  checkingUpdate.value = true;
  readyToRestart.value = false;
  updateError.value = "";
  updateDoneMessage.value = "";
  updateProgress.value = null;
  try {
    updateResult.value = await checkForUpdate();
  } catch (err) {
    updateResult.value = null;
    updateError.value = String(err);
  } finally {
    checkingUpdate.value = false;
  }
}

async function handleInstallUpdate(): Promise<void> {
  const info = updateResult.value;
  if (!info?.hasUpdate || !info.latestVersion) return;
  if (updating.value || restarting.value) return;

  updating.value = true;
  readyToRestart.value = false;
  updateError.value = "";
  updateDoneMessage.value = "";
  updateProgress.value = {
    stage: "downloading",
    downloaded: 0,
    total: 0,
    percent: 0,
    message: `准备下载 v${info.latestVersion} 更新包…`,
  };

  try {
    const res = await downloadAndInstallUpdate((progress) => {
      updateProgress.value = progress;
    });
    updateDoneMessage.value = res.message;
    readyToRestart.value = res.installed && res.needsRestart;
  } catch (err) {
    updateError.value = String(err);
  } finally {
    updating.value = false;
  }
}

async function handleRelaunchApp(): Promise<void> {
  if (restarting.value) return;
  restarting.value = true;
  updateError.value = "";
  try {
    await relaunchAfterUpdate();
  } catch (err) {
    updateError.value = `重启失败，请手动重新打开应用：${String(err)}`;
    restarting.value = false;
  }
}

onMounted(() => {
  void refreshDataOverview();
});
</script>

<template>
  <section class="settings-page" aria-label="应用设置">
    <header class="settings-top">
      <div class="top-left">
        <h1>应用设置</h1>
      </div>

      <nav class="pill-tabs" role="tablist" aria-label="设置分类">
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'general'"
          :class="{ active: activeTab === 'general' }"
          @click="selectTab('general')"
        >
          通用
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'toolbox'"
          :class="{ active: activeTab === 'toolbox' }"
          @click="selectTab('toolbox')"
        >
          工具箱
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'favorites'"
          :class="{ active: activeTab === 'favorites' }"
          @click="selectTab('favorites')"
        >
          常用报文
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'auto-reply'"
          :class="{ active: activeTab === 'auto-reply' }"
          @click="selectTab('auto-reply')"
        >
          自动回复
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'data'"
          :class="{ active: activeTab === 'data' }"
          @click="selectTab('data')"
        >
          数据管理
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="activeTab === 'about'"
          :class="{ active: activeTab === 'about' }"
          @click="selectTab('about')"
        >
          关于
        </button>
      </nav>

      <div class="top-right" />
    </header>

    <div class="settings-content">
      <!-- 通用 Tab -->
      <div v-if="activeTab === 'general'" class="data-card">
        <div class="card-head">
          <div>
            <h2>窗口与托盘</h2>
            <p>配置点击窗口关闭按钮时的应用行为，修改后即时生效。</p>
          </div>
          <span class="mode-status-pill" :class="{ active: closeToTray }">
            {{ closeToTray ? "最小化到托盘" : "退出应用" }}
          </span>
        </div>

        <div class="setting-toggle-row">
          <div class="setting-toggle-info">
            <div class="setting-toggle-title">关闭窗口时最小化到系统托盘</div>
            <p class="setting-toggle-desc">
              {{
                closeToTray
                  ? "开启后，点击关闭按钮会隐藏窗口到系统托盘，后台连接与自动回复继续运行；可从托盘图标打开或退出。"
                  : "关闭后，点击关闭按钮将直接退出应用并断开全部连接。"
              }}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            class="switch-btn"
            :class="{ checked: closeToTray }"
            :aria-checked="closeToTray"
            aria-label="关闭窗口时最小化到系统托盘"
            @click="toggleCloseToTray"
          >
            <span class="switch-thumb" />
          </button>
        </div>
      </div>

      <!-- 工具箱 Tab -->
      <div v-else-if="activeTab === 'toolbox'" class="toolbox-card">
        <ToolboxPanel />
      </div>

      <!-- 常用报文 Tab -->
      <FavoritesManager v-else-if="activeTab === 'favorites'" />

      <!-- 自动回复 Tab -->
      <AutoReplyManager v-else-if="activeTab === 'auto-reply'" />

      <!-- 数据管理 Tab -->
      <div v-else-if="activeTab === 'data'" class="data-card">
        <div class="card-head">
          <div>
            <h2>本地数据存储</h2>
            <p>保存连接配置、常用报文、宏变量、自动回复规则与历史会话记录。</p>
          </div>
          <button type="button" :disabled="loadingData" @click="refreshDataOverview">
            {{ loadingData ? "刷新中…" : "刷新" }}
          </button>
        </div>

        <div class="info-row">
          <div class="info-label">数据目录</div>
          <div class="info-value path-row">
            <code>{{ overview?.dataDir || state.dbPath || "~/.netbox" }}</code>
            <div class="row-btns">
              <button type="button" @click="copyDirPath">复制路径</button>
              <button type="button" class="primary" @click="openDataDir">打开目录</button>
            </div>
          </div>
        </div>

        <div class="info-row">
          <div class="info-label">数据大小</div>
          <div class="info-value size-row">
            <strong class="size-num">{{ overview ? formatBytes(overview.totalBytes) : "—" }}</strong>
            <span v-if="overview" class="size-sub">
              数据文件占用 {{ formatBytes(overview.dbBytes) }}
            </span>
          </div>
        </div>
      </div>

      <!-- 关于 Tab（极简居中风格：仅保留版本与检查更新） -->
      <div v-else class="about-stage">
        <img class="about-logo-img" :src="appIcon" alt="NetBox" draggable="false" />

        <h2 class="about-name">NetBox</h2>

        <div class="about-pills">
          <span class="pill-item version-tag">v{{ state.serverVersion || "0.4.0" }}</span>
          <button
            type="button"
            class="pill-item pill-btn"
            :disabled="checkingUpdate || updating"
            @click="handleCheckUpdate"
          >
            <svg class="refresh-ico" :class="{ spinning: checkingUpdate }" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M13.5 8a5.5 5.5 0 1 1-1.4-3.65M13.5 2.5v2.7h-2.7"
                stroke="currentColor"
                stroke-width="1.6"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
            <span>{{ checkingUpdate ? "检查中…" : "检查更新" }}</span>
          </button>
        </div>

        <!-- 已是最新版时的轻量提示 -->
        <div v-if="updateResult && !updateResult.hasUpdate" class="update-feedback">
          <span>{{ updateResult.message }}</span>
        </div>

        <!-- 发现新版本时的官方签名更新面板 -->
        <div v-else-if="updateResult && updateResult.hasUpdate" class="update-panel">
          <div class="update-panel-head">
            <div>
              <strong>{{ updateResult.message }}</strong>
              <span v-if="updateResult.pubDate" class="asset-meta">
                发布日期：{{ updateResult.pubDate }}
              </span>
            </div>
            <div class="update-actions">
              <button
                v-if="readyToRestart"
                type="button"
                class="primary update-btn"
                :disabled="restarting"
                @click="handleRelaunchApp"
              >
                {{ restarting ? "正在重启…" : "立即重启生效" }}
              </button>
              <button
                v-else-if="updateResult.canAutoInstall"
                type="button"
                class="primary update-btn"
                :disabled="updating"
                @click="handleInstallUpdate"
              >
                {{ updating ? "更新中…" : "立即更新" }}
              </button>
              <button
                type="button"
                class="update-btn"
                :disabled="updating || restarting"
                @click="openExternalUrl(updateResult.releaseUrl)"
              >
                {{ updateResult.canAutoInstall ? "手动下载" : "前往下载" }}
              </button>
            </div>
          </div>

          <div v-if="updateProgress" class="progress-wrap">
            <div class="progress-bar" role="progressbar" :aria-valuenow="updateProgress.percent" aria-valuemin="0" aria-valuemax="100">
              <div class="progress-fill" :style="{ width: `${updateProgress.percent}%` }" />
            </div>
            <div class="progress-meta">
              <span>{{ updateProgress.message }}</span>
              <span v-if="updateProgress.total > 0" class="progress-bytes">
                {{ formatBytes(updateProgress.downloaded) }} / {{ formatBytes(updateProgress.total) }}
              </span>
            </div>
          </div>

          <p v-if="updateDoneMessage" class="update-ok">{{ updateDoneMessage }}</p>

          <pre v-if="updateResult.releaseNotes && !updating && !readyToRestart" class="release-notes">{{ updateResult.releaseNotes }}</pre>
        </div>

        <div v-if="updateError" class="update-err-row">
          <p class="update-err">{{ updateError }}</p>
          <button
            type="button"
            class="update-btn"
            @click="openExternalUrl('https://github.com/prank-xcw/NetBox/releases')"
          >
            前往 GitHub Releases
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.settings-page {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 4px 20px 24px;
  overflow-y: auto;
}
.settings-top {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 12px;
  padding: 8px 0 24px;
}
.top-left {
  display: flex;
  align-items: center;
}
.top-left h1 {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: var(--text);
}
.pill-tabs {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px;
  border-radius: 999px;
  background: var(--panel);
  border: 1px solid var(--border);
  box-shadow: var(--card-shadow);
  flex-wrap: nowrap;
}
.pill-tabs button {
  border: 0;
  background: transparent;
  box-shadow: none;
  min-height: 34px;
  padding: 4px 18px;
  border-radius: 999px;
  font-size: 13px;
  color: var(--text-dim);
  white-space: nowrap;
}
.pill-tabs button.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.settings-content {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding-top: 8px;
}

/* 工具箱大卡片 */
.toolbox-card {
  width: min(860px, 100%);
  padding: 20px 24px 24px;
  border-radius: 18px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--card-shadow);
}

/* 数据管理卡片 */
.data-card {
  width: min(680px, 100%);
  padding: 22px 24px;
  border-radius: 18px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--card-shadow);
  display: flex;
  flex-direction: column;
  gap: 18px;
}
.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding-bottom: 14px;
  border-bottom: 1px solid var(--separator);
}
.card-head h2 {
  margin: 0;
  font-size: 15px;
}
.card-head p {
  margin: 4px 0 0;
  font-size: 12px;
  color: var(--text-dim);
}
.info-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.info-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-dim);
}
.path-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--panel-2);
}
.path-row code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 13px;
  color: var(--text);
  word-break: break-all;
}
.row-btns {
  display: inline-flex;
  gap: 8px;
  flex-shrink: 0;
}
.size-row {
  display: flex;
  align-items: baseline;
  gap: 12px;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--panel-2);
}
.size-num {
  font-size: 20px;
  font-weight: 700;
  color: var(--text);
  font-variant-numeric: tabular-nums;
}
.size-sub {
  font-size: 12px;
  color: var(--text-dim);
}

/* 通用设置开关行 */
.mode-status-pill {
  display: inline-flex;
  align-items: center;
  height: 26px;
  padding: 0 11px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-dim);
  background: var(--panel-2);
  border: 1px solid var(--border);
  white-space: nowrap;
  flex-shrink: 0;
}
.mode-status-pill.active {
  color: var(--accent);
  background: var(--accent-soft);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
}
.setting-toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 18px;
  padding: 14px 16px;
  border-radius: 12px;
  background: var(--panel-2);
}
.setting-toggle-info {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.setting-toggle-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}
.setting-toggle-desc {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-dim);
}
.switch-btn {
  position: relative;
  width: 46px;
  height: 26px;
  min-height: 26px;
  padding: 2px;
  border-radius: 999px;
  border: 1px solid var(--control-border);
  background: var(--control);
  box-shadow: inset 0 1px 2px rgb(0 0 0 / 12%);
  flex-shrink: 0;
  transition: background-color 180ms ease, border-color 180ms ease;
}
.switch-btn:hover {
  border-color: var(--accent);
}
.switch-btn.checked {
  background: var(--accent);
  border-color: var(--accent);
}
.switch-thumb {
  display: block;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: #ffffff;
  box-shadow: 0 1px 3px rgb(0 0 0 / 28%);
  transform: translateX(0);
  transition: transform 180ms ease;
}
.switch-btn.checked .switch-thumb {
  transform: translateX(20px);
}

/* 关于页：极简居中视觉 */
.about-stage {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding-top: 48px;
  gap: 16px;
}
.about-logo-img {
  width: 78px;
  height: 78px;
  object-fit: contain;
  user-select: none;
  filter: drop-shadow(0 12px 24px rgb(46 66 196 / 28%));
}
.about-name {
  margin: 4px 0 0;
  font-size: 24px;
  font-weight: 750;
  letter-spacing: 0.01em;
  color: var(--text);
}
.about-pills {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 2px;
}
.pill-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 16px;
  border-radius: 999px;
  border: 1px solid var(--border);
  background: var(--panel);
  color: var(--text);
  font-size: 13px;
  box-shadow: var(--control-shadow);
}
.version-tag {
  font-variant-numeric: tabular-nums;
  color: var(--text-dim);
}
.pill-btn {
  cursor: pointer;
}
.pill-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}
.refresh-ico {
  width: 14px;
  height: 14px;
}
.refresh-ico.spinning {
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.update-feedback {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  margin-top: 4px;
  padding: 6px 14px;
  border-radius: 999px;
  background: var(--panel);
  border: 1px solid var(--border);
  font-size: 13px;
  color: var(--in);
}
.update-panel {
  width: min(520px, 100%);
  margin-top: 6px;
  padding: 16px 18px;
  border-radius: 16px;
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
  background: var(--panel);
  box-shadow: var(--card-shadow);
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.update-panel-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px;
}
.update-panel-head strong {
  display: block;
  font-size: 14px;
  color: var(--text);
}
.asset-meta {
  display: block;
  margin-top: 2px;
  font-size: 12px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.update-actions {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.update-btn {
  min-height: 30px;
  padding: 4px 14px;
  border-radius: 999px;
  font-size: 12px;
}
.progress-wrap {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.progress-bar {
  width: 100%;
  height: 8px;
  border-radius: 999px;
  background: var(--panel-2);
  overflow: hidden;
}
.progress-fill {
  height: 100%;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--accent) 0%, #0ea5a4 100%);
  transition: width 160ms ease;
}
.progress-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: var(--text-dim);
}
.progress-bytes {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.update-ok {
  margin: 0;
  font-size: 12px;
  color: var(--in);
}
.release-notes {
  margin: 0;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--panel-2);
  color: var(--text-dim);
  font-family: inherit;
  font-size: 12px;
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 160px;
  overflow-y: auto;
}
.update-err-row {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  max-width: min(520px, 100%);
  text-align: center;
}
.update-err {
  margin: 4px 0 0;
  font-size: 12px;
  color: var(--error);
}
@media (max-width: 820px) {
  .settings-top {
    grid-template-columns: 1fr;
    justify-items: center;
    gap: 12px;
  }
  .top-left {
    justify-self: start;
  }
  .top-right {
    display: none;
  }
  .pill-tabs {
    max-width: 100%;
    overflow-x: auto;
  }
  .pill-tabs button {
    padding: 4px 14px;
  }
}
</style>
