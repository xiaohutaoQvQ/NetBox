<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref } from "vue";

import { state } from "../stores";
import { BUILTIN_MACROS } from "../shared/protocol";

const POP_WIDTH = 290;
const POP_ESTIMATED_HEIGHT = 316;
const VIEWPORT_GAP = 8;

const props = withDefaults(
  defineProps<{
    label?: string;
    align?: "left" | "right";
    direction?: "up" | "down" | "auto";
  }>(),
  {
    label: "插入宏",
    align: "left",
    direction: "auto",
  },
);

const emit = defineEmits<{
  pick: [token: string];
}>();

const open = ref(false);
const keyword = ref("");
const triggerEl = ref<HTMLButtonElement>();
const searchEl = ref<HTMLInputElement>();
const popStyle = ref<Record<string, string>>({});

const validCustomMacros = computed(() =>
  state.customMacros.filter((m) => m.key.trim().length > 0),
);

const filteredCustom = computed(() => {
  const kw = keyword.value.trim().toLowerCase();
  if (!kw) return validCustomMacros.value;
  return validCustomMacros.value.filter(
    (m) => m.key.toLowerCase().includes(kw) || m.value.toLowerCase().includes(kw),
  );
});

const filteredBuiltin = computed(() => {
  const kw = keyword.value.trim().toLowerCase();
  if (!kw) return BUILTIN_MACROS;
  return BUILTIN_MACROS.filter(
    (m) => m.token.toLowerCase().includes(kw) || m.desc.toLowerCase().includes(kw),
  );
});

function updatePosition(): void {
  const btn = triggerEl.value;
  if (!btn) return;
  const rect = btn.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  let left = props.align === "right" ? rect.right - POP_WIDTH : rect.left;
  left = Math.max(VIEWPORT_GAP, Math.min(left, vw - POP_WIDTH - VIEWPORT_GAP));

  const spaceBelow = vh - rect.bottom - VIEWPORT_GAP;
  const spaceAbove = rect.top - VIEWPORT_GAP;
  const preferUp =
    props.direction === "up" ||
    (props.direction === "auto" && spaceBelow < POP_ESTIMATED_HEIGHT && spaceAbove > spaceBelow);

  if (preferUp) {
    const bottom = vh - rect.top + 6;
    const maxHeight = Math.max(150, Math.min(270, spaceAbove - 58));
    popStyle.value = {
      left: `${Math.round(left)}px`,
      bottom: `${Math.round(bottom)}px`,
      width: `${POP_WIDTH}px`,
      "--picker-max-h": `${Math.round(maxHeight)}px`,
    };
  } else {
    const top = rect.bottom + 6;
    const maxHeight = Math.max(150, Math.min(270, spaceBelow - 58));
    popStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(top)}px`,
      width: `${POP_WIDTH}px`,
      "--picker-max-h": `${Math.round(maxHeight)}px`,
    };
  }
}

function onWindowReposition(): void {
  if (open.value) updatePosition();
}

function close(): void {
  if (!open.value) return;
  open.value = false;
  window.removeEventListener("resize", onWindowReposition);
  window.removeEventListener("scroll", onWindowReposition, true);
}

function toggle(): void {
  if (open.value) {
    close();
    return;
  }
  updatePosition();
  open.value = true;
  keyword.value = "";
  window.addEventListener("resize", onWindowReposition);
  window.addEventListener("scroll", onWindowReposition, true);
  void nextTick(() => {
    updatePosition();
    searchEl.value?.focus();
  });
}

function selectToken(token: string): void {
  emit("pick", token);
  close();
}

onUnmounted(() => {
  window.removeEventListener("resize", onWindowReposition);
  window.removeEventListener("scroll", onWindowReposition, true);
});
</script>

<template>
  <div class="picker-wrap">
    <button
      ref="triggerEl"
      type="button"
      class="picker-trigger"
      :class="{ active: open }"
      @mousedown.prevent
      @click="toggle"
    >
      {{ props.label }} ▾
    </button>

    <Teleport to="body">
      <div v-if="open" class="picker-overlay" @click="close" />
      <div
        v-if="open"
        class="picker-pop"
        :style="popStyle"
        @keydown.esc.stop="close"
      >
        <input
          ref="searchEl"
          v-model="keyword"
          type="search"
          class="picker-search"
          placeholder="搜索自定义或内置宏…"
          aria-label="搜索宏变量"
        />
        <div class="picker-scroll">
          <template v-if="filteredCustom.length > 0">
            <div class="group-title">自定义宏（{{ filteredCustom.length }}）</div>
            <button
              v-for="item in filteredCustom"
              :key="item.id"
              type="button"
              class="macro-opt custom"
              @click="selectToken(`{{${item.key.trim()}}}`)"
            >
              <code>{{ `\{\{${item.key.trim()}\}\}` }}</code>
              <span class="opt-desc">{{ item.value || "（空值）" }}</span>
            </button>
          </template>

          <template v-if="filteredBuiltin.length > 0">
            <div class="group-title">内置动态宏（{{ filteredBuiltin.length }}）</div>
            <button
              v-for="m in filteredBuiltin"
              :key="m.token"
              type="button"
              class="macro-opt"
              @click="selectToken(m.token)"
            >
              <code>{{ m.token }}</code>
              <span class="opt-desc">{{ m.desc }}</span>
            </button>
          </template>

          <p v-if="filteredCustom.length === 0 && filteredBuiltin.length === 0" class="empty">
            没有匹配的宏变量
          </p>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.picker-wrap {
  display: inline-flex;
  flex-shrink: 0;
}
.picker-trigger {
  min-height: 26px;
  padding: 2px 9px;
  font-size: 12px;
  border-radius: 6px;
  white-space: nowrap;
}
.picker-trigger.active {
  border-color: var(--accent);
  color: var(--accent);
}
.picker-overlay {
  position: fixed;
  inset: 0;
  z-index: 290;
}
.picker-pop {
  position: fixed;
  z-index: 300;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--panel);
  box-shadow: var(--shadow-pop);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.picker-search {
  width: 100%;
  height: 28px;
  font-size: 12px;
}
.picker-scroll {
  max-height: var(--picker-max-h, 250px);
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.group-title {
  padding: 4px 6px 2px;
  font-size: 11px;
  font-weight: 600;
  color: var(--text-dim);
}
.macro-opt {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  width: 100%;
  min-height: 28px;
  padding: 4px 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  box-shadow: none;
  text-align: left;
}
.macro-opt:hover {
  background: var(--panel-2);
}
.macro-opt code {
  font-family: "SF Mono", Menlo, Consolas, monospace;
  font-size: 12px;
  color: var(--text);
  flex-shrink: 0;
}
.macro-opt.custom code {
  color: var(--accent);
}
.opt-desc {
  font-size: 11px;
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.empty {
  margin: 12px 0;
  text-align: center;
  font-size: 12px;
  color: var(--text-dim);
}
</style>
