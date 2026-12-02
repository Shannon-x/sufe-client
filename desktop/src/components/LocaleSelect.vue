<script setup lang="ts">
import { useI18n } from "vue-i18n";
const { locale, t } = useI18n({ useScope: "global" });
</script>

<template>
  <select v-model="locale" class="locale-select" :aria-label="t('ui.preferences.language')">
    <option value="zh-CN" lang="zh-CN">简体中文</option>
    <option value="en-US" lang="en-US">English</option>
  </select>
</template>

<style scoped>
.locale-select {
  max-width: 100%;
  min-height: 36px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  cursor: pointer;
}
</style>
