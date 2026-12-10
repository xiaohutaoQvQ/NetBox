<script setup lang="ts">
import { computed } from "vue";
import { ElCascader } from "element-plus/es/components/cascader/index";
import type { TransportKind } from "../shared/protocol";

export interface ProfileOptionItem {
  id: string;
  /** 选中后在输入框展示的简短名称 */
  shortLabel: string;
  /** 下拉菜单中展示的副标题（地址/端口/设备） */
  subLabel: string;
  /** 鼠标悬停时的完整说明 */
  fullLabel: string;
}

interface ProfileGroup {
  kind: TransportKind;
  label: string;
  items: ProfileOptionItem[];
}

const props = defineProps<{ groups: ProfileGroup[]; modelValue: string }>();
const emit = defineEmits<{ "update:modelValue": [value: string] }>();

const options = computed(() =>
  props.groups.map((group) => ({
    value: group.kind,
    label: group.label,
    subLabel: `${group.items.length}`,
    disabled: group.items.length === 0,
    children: group.items.map((item) => ({
      value: `${group.kind}:${item.id}`,
      label: item.shortLabel,
      subLabel: item.subLabel,
      fullLabel: item.fullLabel,
    })),
  })),
);

const selectedTooltip = computed(() => {
  if (!props.modelValue) return "选择连接配置";
  const sep = props.modelValue.indexOf(":");
  if (sep < 0) return "选择连接配置";
  const kind = props.modelValue.slice(0, sep);
  const id = props.modelValue.slice(sep + 1);
  const found = props.groups
    .find((g) => g.kind === kind)
    ?.items.find((item) => item.id === id);
  return found?.fullLabel ?? "选择连接配置";
});

const cascaderProps = { emitPath: false, expandTrigger: "click" as const };

function onChange(value: unknown): void {
  if (typeof value === "string") emit("update:modelValue", value);
}
</script>

<template>
  <ElCascader
    class="connection-cascader"
    :model-value="modelValue || undefined"
    :options="options"
    :props="cascaderProps"
    :show-all-levels="false"
    :title="selectedTooltip"
    placeholder="选择连接配置"
    aria-label="选择连接配置"
    popper-class="connection-cascader-popper"
    :show-arrow="false"
    :teleported="true"
    @change="onChange"
  >
    <template #default="{ node, data }">
      <div class="opt-node">
        <span class="opt-name">{{ data.label }}</span>
        <span v-if="node.isLeaf && data.subLabel" class="opt-sub">{{ data.subLabel }}</span>
      </div>
    </template>
    <template #footer><span class="cascader-hint">在顶部“连接配置”中管理连接</span></template>
  </ElCascader>
</template>

<style scoped>
.connection-cascader {
  flex: 1 1 170px;
  min-width: 150px;
  max-width: 300px;
}
.connection-cascader :deep(.el-input__wrapper) {
  min-height: 30px;
  padding: 2px 9px 2px 11px;
  border-radius: var(--radius-s);
  background: var(--control);
  box-shadow: 0 0 0 1px var(--control-border) inset, var(--control-shadow);
  transition: box-shadow 150ms ease, background-color 150ms ease;
}
.connection-cascader :deep(.el-input__wrapper:hover) {
  box-shadow: 0 0 0 1px var(--accent) inset, var(--control-shadow);
}
.connection-cascader :deep(.el-input__inner) {
  min-height: 0;
  padding: 0;
  border: 0;
  outline: 0;
  font-size: 13px;
  font-weight: 500;
  background: transparent;
  color: var(--text);
  box-shadow: none;
}
.connection-cascader :deep(.el-input.is-focus .el-input__wrapper) {
  box-shadow:
    0 0 0 1.5px var(--accent) inset,
    0 0 0 3px var(--accent-soft);
}
.opt-node {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-width: 0;
}
.opt-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.opt-sub {
  font-size: 11px;
  color: var(--text-dim);
  font-family: "SF Mono", Menlo, Consolas, monospace;
  flex-shrink: 0;
}
.cascader-hint {
  color: var(--text-dim);
  font-size: 12px;
}
</style>
