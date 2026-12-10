<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { ElButton } from "element-plus/es/components/button/index";

import appIcon from "./assets/netbox-icon.png";
import LogPanel from "./components/LogPanel.vue";
import SendPanel from "./components/SendPanel.vue";
import SettingsView from "./components/SettingsView.vue";
import { setPreference, state } from "./stores";

type SettingsTab = "general" | "toolbox" | "favorites" | "auto-reply" | "data" | "about";

// 错误与提示横幅自动消退
watch(
  () => state.lastError,
  (msg) => {
    if (!msg) return;
    setTimeout(() => {
      if (state.lastError === msg) state.lastError = "";
    }, 5000);
  },
);

watch(
  () => state.lastNotice,
  (msg) => {
    if (!msg) return;
    setTimeout(() => {
      if (state.lastNotice === msg) state.lastNotice = "";
    }, 3500);
  },
);

/* ---- 主题：亮 / 暗一键图标切换（首次默认跟随系统） ---- */
type ThemeChoice = "auto" | "light" | "dark";
const THEME_KEY = "netbox.theme";
const theme = ref<ThemeChoice>((localStorage.getItem(THEME_KEY) as ThemeChoice) || "auto");
const darkMedia = window.matchMedia("(prefers-color-scheme: dark)");
const systemDark = ref(darkMedia.matches);

const isDark = computed(() => (theme.value === "auto" ? systemDark.value : theme.value === "dark"));

function applyTheme(): void {
  const resolved = isDark.value ? "dark" : "light";
  document.documentElement.dataset.theme = resolved;
  document.documentElement.classList.toggle("dark", resolved === "dark");
}

function toggleTheme(): void {
  theme.value = isDark.value ? "light" : "dark";
}

let layoutHydrated = false;

watch(
  () => state.storageReady,
  (ready) => {
    if (!ready || layoutHydrated) return;
    layoutHydrated = true;
    const savedTheme = state.preferences.theme;
    if (savedTheme === "auto" || savedTheme === "light" || savedTheme === "dark") {
      theme.value = savedTheme;
    }
    const savedRatio = Number(state.preferences.sendRatio);
    if (Number.isFinite(savedRatio) && savedRatio >= 0.22 && savedRatio <= 0.6) {
      sendRatio.value = savedRatio;
      sendWidth.value = widthFromRatio(savedRatio);
    } else {
      const savedWidth = Number(state.preferences.sendWidth);
      if (Number.isFinite(savedWidth) && savedWidth > 0) {
        sendWidth.value = clampWidth(savedWidth);
        sendRatio.value = ratioFromWidth(sendWidth.value);
      }
    }
  },
  { immediate: true },
);

watch(theme, () => {
  localStorage.setItem(THEME_KEY, theme.value);
  applyTheme();
  if (layoutHydrated) void setPreference("theme", theme.value);
});
darkMedia.addEventListener("change", (event) => {
  systemDark.value = event.matches;
  if (theme.value === "auto") applyTheme();
});
applyTheme();

const isMacOS = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);
const settingsOpen = ref(false);
const settingsTab = ref<SettingsTab>("general");
const sendPanel = ref<InstanceType<typeof SendPanel>>();
const configButton = ref<InstanceType<typeof ElButton>>();
const enabledAutoReplyCount = computed(
  () => state.autoReplyRules.filter((r) => r.enabled).length,
);

function openSettings(tab: SettingsTab = "general"): void {
  settingsTab.value = tab;
  settingsOpen.value = true;
}

// 右侧工作台宽度按窗口比例跨屏自适应，同时持久化用户偏好
const SIDE_KEY = "netbox.layout.sendWidth";
const SIDE_RATIO_KEY = "netbox.layout.sendRatio";
const SIDE_DEFAULT_RATIO = 0.4;
const storedRatio = Number(localStorage.getItem(SIDE_RATIO_KEY));
const storedWidth = Number(localStorage.getItem(SIDE_KEY));
const clampWidth = (width: number, viewportWidth = window.innerWidth) => {
  const minW = Math.min(340, Math.round(viewportWidth * 0.44));
  const maxW = Math.max(minW, Math.min(720, Math.round(viewportWidth * 0.56)));
  return Math.min(Math.max(Math.round(width), minW), maxW);
};
const ratioFromWidth = (width: number, viewportWidth = window.innerWidth) =>
  viewportWidth > 0 ? Math.min(Math.max(width / viewportWidth, 0.22), 0.56) : SIDE_DEFAULT_RATIO;
const widthFromRatio = (ratio: number, viewportWidth = window.innerWidth) =>
  clampWidth(viewportWidth * ratio, viewportWidth);

const sendRatio = ref(
  Number.isFinite(storedRatio) && storedRatio >= 0.22 && storedRatio <= 0.6
    ? storedRatio
    : Number.isFinite(storedWidth) && storedWidth > 0
      ? ratioFromWidth(storedWidth)
      : SIDE_DEFAULT_RATIO,
);
const sendWidth = ref(widthFromRatio(sendRatio.value));

function persistSideLayout(): void {
  sendRatio.value = ratioFromWidth(sendWidth.value);
  localStorage.setItem(SIDE_KEY, String(sendWidth.value));
  localStorage.setItem(SIDE_RATIO_KEY, sendRatio.value.toFixed(4));
  if (layoutHydrated) {
    void setPreference("sendWidth", sendWidth.value);
    void setPreference("sendRatio", Number(sendRatio.value.toFixed(4)));
  }
}

function resetSide(): void {
  sendRatio.value = SIDE_DEFAULT_RATIO;
  sendWidth.value = widthFromRatio(SIDE_DEFAULT_RATIO);
  persistSideLayout();
}

function dragSideRight(event: MouseEvent): void {
  event.preventDefault();
  const startX = event.clientX;
  const startWidth = sendWidth.value;
  const onMove = (move: MouseEvent) => {
    sendWidth.value = clampWidth(startWidth + startX - move.clientX);
  };
  const onUp = () => {
    document.removeEventListener("mousemove", onMove);
    document.removeEventListener("mouseup", onUp);
    document.body.style.cursor = "";
    document.body.style.userSelect = "";
    persistSideLayout();
  };
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
  document.addEventListener("mousemove", onMove);
  document.addEventListener("mouseup", onUp);
}

function resizeWithKeyboard(event: KeyboardEvent): void {
  if (event.key === "Home") {
    event.preventDefault();
    resetSide();
    return;
  }
  const direction = event.key === "ArrowLeft" ? 1 : event.key === "ArrowRight" ? -1 : 0;
  if (!direction) return;
  event.preventDefault();
  sendWidth.value = clampWidth(sendWidth.value + direction * 20);
  persistSideLayout();
}

function syncLayoutToViewport(viewportWidth = window.innerWidth): void {
  sendWidth.value = widthFromRatio(sendRatio.value, viewportWidth);
}

const handleWindowResize = () => syncLayoutToViewport();

onMounted(() => {
  syncLayoutToViewport();
  window.addEventListener("resize", handleWindowResize);
});

onUnmounted(() => {
  window.removeEventListener("resize", handleWindowResize);
});
</script>

<template>
  <div class="app">
    <header class="topbar" :class="{ 'is-macos': isMacOS }" data-tauri-drag-region>
      <div class="brand-block" data-tauri-drag-region>
        <img class="logo" :src="appIcon" alt="" aria-hidden="true" draggable="false" />
        <span class="brand" data-tauri-drag-region>NetBox</span>
      </div>
      <span v-if="state.lastError" class="error-banner" role="alert">{{ state.lastError }}</span>
      <span v-else-if="state.lastNotice" class="notice-banner" role="status">{{ state.lastNotice }}</span>
      <span class="spacer" data-tauri-drag-region />
      <ElButton v-if="!settingsOpen" ref="configButton" @click="sendPanel?.showConfig(configButton?.$el)">连接配置</ElButton>
      <ElButton
        v-if="!settingsOpen"
        :class="{ 'auto-on': enabledAutoReplyCount > 0 }"
        @click="openSettings('auto-reply')"
      >
        自动回复<span v-if="enabledAutoReplyCount > 0" class="auto-badge">{{ enabledAutoReplyCount }}</span>
      </ElButton>
      <button
        type="button"
        class="theme-toggle"
        :title="isDark ? '切换到亮色主题' : '切换到暗色主题'"
        :aria-label="isDark ? '切换到亮色主题' : '切换到暗色主题'"
        @click="toggleTheme"
      >
        <!-- 暗色模式下显示太阳图标，亮色模式下显示月亮图标 -->
        <svg v-if="isDark" viewBox="0 0 20 20" fill="none" aria-hidden="true">
          <circle cx="10" cy="10" r="3.6" stroke="currentColor" stroke-width="1.6" />
          <path
            d="M10 2.2v1.9M10 15.9v1.9M2.2 10h1.9M15.9 10h1.9M4.5 4.5l1.35 1.35M14.15 14.15l1.35 1.35M15.5 4.5l-1.35 1.35M5.85 14.15L4.5 15.5"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
        <svg v-else viewBox="0 0 20 20" fill="none" aria-hidden="true">
          <path
            d="M15.8 12.1A6.3 6.3 0 0 1 7.9 4.2a6.5 6.5 0 1 0 7.9 7.9Z"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
      <ElButton
        :class="{ 'auto-on': settingsOpen }"
        @click="settingsOpen ? (settingsOpen = false) : openSettings('general')"
      >
        {{ settingsOpen ? "返回工作台" : "设置" }}
      </ElButton>
    </header>
    <div v-if="settingsOpen" class="body">
      <SettingsView v-model:tab="settingsTab" />
    </div>
    <div v-show="!settingsOpen" class="body">
      <main class="main">
        <LogPanel class="log-panel" />
        <div
          class="divider-v"
          title="拖动或使用方向键调整宽度，Home 复位"
          role="separator"
          tabindex="0"
          aria-orientation="vertical"
          aria-label="调整操作台大小"
          @keydown="resizeWithKeyboard"
          @mousedown="dragSideRight"
          @dblclick="resetSide"
        />
        <div class="send-wrap" :style="{ width: sendWidth + 'px' }">
          <SendPanel ref="sendPanel" :collapsed="false" dock="right" />
        </div>
      </main>
    </div>
  </div>
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--canvas);
}
.topbar {
  display: flex;
  align-items: center;
  min-height: 60px;
  gap: 10px;
  padding: 10px 18px;
  background: transparent;
  user-select: none;
}
.topbar.is-macos {
  /* 为 macOS Overlay 透明标题栏左上角红黄绿窗口按钮预留水平空间 */
  min-height: 54px;
  padding: 10px 18px 10px 86px;
}
.logo {
  width: 32px;
  height: 32px;
  object-fit: contain;
  flex-shrink: 0;
  pointer-events: none;
}
.brand-block {
  display: flex;
  flex-direction: row;
  align-items: center;
  gap: 10px;
  margin-right: 10px;
}
.brand {
  color: var(--text);
  font-size: 16px;
  font-weight: 700;
}
.error-banner {
  color: var(--error);
  background: var(--error-soft);
  border: 1px solid var(--error);
  border-radius: var(--radius-s);
  padding: 2px 8px;
  max-width: 32vw;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.notice-banner {
  color: var(--in);
  background: color-mix(in srgb, var(--in) 12%, var(--panel));
  border: 1px solid color-mix(in srgb, var(--in) 45%, transparent);
  border-radius: var(--radius-s);
  padding: 2px 8px;
  max-width: 36vw;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}
.spacer {
  flex: 1;
}
.theme-toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  padding: 0;
  border-radius: var(--radius-s);
  border: 1px solid var(--control-border);
  background: var(--control);
  color: var(--text);
  box-shadow: var(--control-shadow);
  flex-shrink: 0;
  transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;
}
.theme-toggle:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.theme-toggle svg {
  width: 17px;
  height: 17px;
}
.auto-on {
  border-color: var(--accent);
  color: var(--accent);
}
.auto-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 16px;
  height: 16px;
  margin-left: 5px;
  padding: 0 4px;
  border-radius: 8px;
  background: var(--in);
  color: var(--on-accent);
  font-size: 10px;
  font-weight: 700;
}
.body {
  flex: 1;
  display: flex;
  min-height: 0;
  padding: 0 14px 14px;
}
.main {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
}
.log-panel {
  order: 0;
  min-width: 0;
}
.divider-v {
  order: 1;
  width: 12px;
  flex-shrink: 0;
  cursor: col-resize;
  background: transparent;
  border-radius: 6px;
  transition: background 0.15s;
}
.divider-v:hover,
.divider-v:focus-visible {
  background: var(--accent-soft);
}
.send-wrap {
  order: 2;
  flex-shrink: 0;
  min-width: 0;
  min-height: 0;
}
@media (max-width: 850px) {
  .topbar {
    min-height: 54px;
    padding-inline: 10px;
    gap: 7px;
  }
  .topbar.is-macos {
    padding-left: 82px;
  }
  .body {
    padding: 0 8px 8px;
  }
  .divider-v {
    width: 8px;
  }
}
</style>
