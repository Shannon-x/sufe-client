<script setup lang="ts">
import { useId } from "vue";
import { markTile } from "@/brand/mark";

withDefaults(defineProps<{ size?: number }>(), { size: 34 });
// The markup is a constant built in brand/mark.ts, never user input.
const markup = markTile("mark-" + useId().replace(/[^a-zA-Z0-9_-]/g, ""));
</script>

<template>
  <svg
    class="brand-mark-svg"
    viewBox="0 0 512 512"
    :width="size"
    :height="size"
    aria-hidden="true"
    focusable="false"
    v-html="markup"
  />
</template>

<style scoped>
.brand-mark-svg {
  display: block;
  flex: none;
  filter: drop-shadow(0 5px 8px rgba(214, 110, 70, .3));
}
</style>
