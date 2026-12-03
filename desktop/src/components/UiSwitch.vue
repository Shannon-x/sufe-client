<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui';

defineProps<{ value: boolean; disabled?: boolean }>();
defineEmits<{ 'update:value': [value: boolean] }>();
</script>

<template>
  <SwitchRoot class="ui-switch" :model-value="value" :disabled="disabled" @update:model-value="$emit('update:value', $event)">
    <SwitchThumb class="ui-switch-thumb" />
  </SwitchRoot>
</template>

<style scoped>
.ui-switch {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  width: 35px;
  height: 21px;
  padding: 2px;
  border: 1px solid var(--control-border);
  border-radius: 20px;
  background: var(--switch-track);
  transition: background-color 120ms ease;
}
.ui-switch[data-state="checked"] {
  background: var(--primary);
  border-color: var(--primary);
}
.ui-switch-thumb {
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 2px #10201530;
  transition: transform 120ms ease;
}
.ui-switch-thumb[data-state="checked"] {
  transform: translateX(14px);
  background: var(--on-primary);
}
</style>
