<script setup lang="ts">
import { computed, ref } from "vue";
import { ElButton } from "element-plus/es/components/button/index";

import {
  CHECKSUM_ALGORITHMS,
  checksumHex,
  type ChecksumAlgorithm,
} from "../shared/checksum";
import { encodeUtf8, parseHex } from "../shared/hex";
import AppSelect from "./AppSelect.vue";

const algoOptions = Object.entries(CHECKSUM_ALGORITHMS).map(([value, spec]) => ({
  value: value as ChecksumAlgorithm,
  label: spec.label,
}));

const inputModeOptions = [
  { value: "hex" as const, label: "HEX" },
  { value: "text" as const, label: "文本 (UTF-8)" },
];

const algo = ref<ChecksumAlgorithm>("crc16-modbus");
const inputMode = ref<"hex" | "text">("hex");
const input = ref("");

const result = computed(() => {
  if (input.value.trim() === "") return "";
  try {
    const bytes = inputMode.value === "hex" ? parseHex(input.value) : encodeUtf8(input.value);
    return checksumHex(algo.value, bytes);
  } catch (err) {
    return `⚠ ${(err as Error).message}`;
  }
});

/** Modbus 线上序：CRC 低字节在前。数值序 0BC4 对应线上 C4 0B */
const wireOrder = computed(() => {
  if (algo.value !== "crc16-modbus") return "";
  const v = result.value;
  if (v.length !== 4) return "";
  return `${v.slice(2)} ${v.slice(0, 2)}`;
});

async function copy(): Promise<void> {
  if (result.value && !result.value.startsWith("⚠")) {
    await navigator.clipboard.writeText(result.value);
  }
}
</script>

<template>
  <section class="checksum-panel">
    <h2>校验计算器</h2>

    <div class="select-grid">
      <div class="field">
        <label class="field-label">校验算法</label>
        <AppSelect v-model="algo" class="full-select" :options="algoOptions" :fit-input-width="true" title="校验算法" />
      </div>
      <div class="field">
        <label class="field-label">输入格式</label>
        <AppSelect v-model="inputMode" class="full-select" :options="inputModeOptions" :fit-input-width="true" title="输入格式" />
      </div>
    </div>

    <div class="field">
      <label class="field-label" for="checksum-input">待校验内容</label>
      <textarea
        id="checksum-input"
        v-model="input"
        aria-label="待校验内容"
        rows="4"
        :placeholder="inputMode === 'hex' ? '输入 HEX 字节，例如：01 03 00 00 00 02' : '输入待校验文本'"
      />
    </div>

    <div class="result-row">
      <div class="result-content">
        <span class="result-label">计算结果</span>
        <code class="result">{{ result || "—" }}</code>
      </div>
      <ElButton :disabled="!result || result.startsWith('⚠')" @click="copy">复制</ElButton>
    </div>

    <p v-if="wireOrder" class="dim">Modbus 线上序（低字节在前）：<code>{{ wireOrder }}</code></p>
    <p class="dim">{{ CHECKSUM_ALGORITHMS[algo].detail }}</p>
  </section>
</template>

<style scoped>
.checksum-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
h2 {
  margin: 0;
  color: var(--text);
  font-size: 14px;
  font-weight: 650;
}
.select-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 180px;
  gap: 12px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}
.field-label {
  font-size: 12px;
  color: var(--text-dim);
}
.full-select {
  width: 100%;
}
textarea {
  width: 100%;
  resize: vertical;
  background: var(--bg);
  padding: 8px 10px;
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
.result-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  background: var(--panel-2);
  border-radius: var(--radius-m);
}
.result-content {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.result-label {
  color: var(--text-dim);
  font-size: 11px;
}
.result {
  font-size: 16px;
  font-weight: 700;
  color: var(--in);
  font-variant-numeric: tabular-nums;
  word-break: break-all;
}
.dim {
  color: var(--text-dim);
  font-size: 12px;
  margin: 0;
}
.dim code {
  color: var(--text);
  font-family: "SF Mono", Menlo, Consolas, monospace;
}
@media (max-width: 560px) {
  .select-grid {
    grid-template-columns: 1fr;
  }
}
</style>
