<script setup lang="ts" generic="T extends string | number">
import { ElOption, ElSelect } from "element-plus/es/components/select/index";

const props = defineProps<{
  modelValue: T | "";
  options: { value: T; label: string }[];
  placeholder?: string;
  title?: string;
  disabled?: boolean;
  fitInputWidth?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [T] }>();

function select(value: unknown): void {
  if (typeof value === "string" || typeof value === "number") emit("update:modelValue", value as T);
}
</script>

<template>
  <ElSelect
    class="app-select"
    :model-value="props.modelValue"
    :placeholder="placeholder ?? '请选择'"
    :aria-label="title ?? placeholder ?? '选择选项'"
    :title="title"
    :disabled="disabled"
    :teleported="true"
    :fit-input-width="fitInputWidth ?? false"
    :show-arrow="false"
    :offset="5"
    popper-class="app-select-popper"
    @update:model-value="select"
  >
    <ElOption v-for="option in options" :key="String(option.value)" :value="option.value" :label="option.label" />
  </ElSelect>
</template>

<style scoped>
.app-select {
  display: inline-block;
  width: 118px;
  min-width: 0;
  vertical-align: middle;
}
.app-select :deep(.el-select__wrapper) {
  min-height: 30px;
  padding: 2px 9px 2px 11px;
  gap: 6px;
  font-size: 13px;
  line-height: 1.4;
  border-radius: var(--radius-s);
  background: var(--control);
  box-shadow: 0 0 0 1px var(--control-border) inset, var(--control-shadow);
  transition: box-shadow 150ms ease, background-color 150ms ease;
}
.app-select :deep(.el-select__wrapper:hover:not(.is-disabled)) {
  box-shadow: 0 0 0 1px var(--accent) inset, var(--control-shadow);
}
.app-select :deep(.el-select__wrapper.is-focused) {
  box-shadow:
    0 0 0 1.5px var(--accent) inset,
    0 0 0 3px var(--accent-soft);
}
.app-select :deep(.el-select__wrapper.is-disabled) {
  opacity: 0.52;
  background: var(--panel-2);
}
.app-select :deep(.el-select__selected-item) {
  color: var(--text);
  font-weight: 500;
}
.app-select :deep(.el-select__placeholder.is-transparent) {
  color: var(--text-dim);
  font-weight: 400;
}
.app-select :deep(.el-select__caret) {
  color: var(--text-dim);
  font-size: 12px;
}
</style>
