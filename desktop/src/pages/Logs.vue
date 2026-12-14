<script setup lang="ts">
// Live kernel log viewer. Subscribes to the `connection://log` event the
// Rust side forwards from `KernelManager::live_logs()`. Ring-buffered to 500
// lines, with level filter, pause, clear and near-bottom auto-follow.
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from 'vue-i18n';
import { listen } from '@/platform';
import type { UnlistenFn } from '@tauri-apps/api/event';
import AppIcon from '@/components/AppIcon.vue';
import { monitorMessages } from '@/i18n/monitor';
import type { LogLine } from "@/types";

const { t, locale } = useI18n({ messages: monitorMessages, useScope: 'local' });

const MAX_LINES = 500;
const lines = ref<LogLine[]>([]);
const level = ref<"all" | "info" | "warning" | "error" | "debug">("all");
const paused = ref(false);
const scroller = ref<HTMLElement | null>(null);

let unlisten: UnlistenFn | null = null;
let disposed = false;

const levels = ['all', 'debug', 'info', 'warning', 'error'] as const;

const filtered = computed(() => {
  if (level.value === "all") return lines.value;
  return lines.value.filter((l) => normLevel(l.level) === level.value);
});

function normLevel(raw: string): string {
  const s = raw.toLowerCase();
  if (s.startsWith("warn")) return "warning";
  if (s === "debug") return "debug";
  if (s.startsWith("err") || s === "fatal") return "error";
  return "info";
}

function fmtTime(at: string): string {
  const d = new Date(at);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString(locale.value);
}

function nearBottom(): boolean {
  const el = scroller.value;
  if (!el) return true;
  return el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}

async function autoFollow() {
  await nextTick();
  const el = scroller.value;
  if (el) el.scrollTop = el.scrollHeight;
}

onMounted(async () => {
  unlisten = await listen<LogLine>("connection://log", (e) => {
    if (paused.value) return;
    const follow = nearBottom();
    lines.value.push(e.payload);
    if (lines.value.length > MAX_LINES) {
      lines.value.splice(0, lines.value.length - MAX_LINES);
    }
    if (follow) void autoFollow();
  });
  if (disposed) unlisten();
});

onUnmounted(() => {
  disposed = true;
  if (unlisten) unlisten();
});
</script>

<template>
  <section>
    <header class="page-heading">
      <div>
        <RouterLink to="/settings" class="back-link"><AppIcon name="chevron" :size="14" />{{ $t('workspace.settings') }}</RouterLink>
        <h1>{{ t('logs') }}</h1>
      </div>
    </header>
    <div class="panel">
      <div class="toolbar">
        <label>{{ t('level') }}
          <select v-model="level" class="field">
            <option v-for="option in levels" :key="option" :value="option">{{ t(option) }}</option>
          </select>
        </label>
        <button class="button" :aria-pressed="paused" @click="paused = !paused">{{ t(paused ? 'resume' : 'pause') }}</button>
        <button class="button" :disabled="!lines.length" @click="lines = []">{{ t('clear') }}</button>
        <span class="count">{{ t('logCount', {n: filtered.length}) }}</span>
      </div>
      <p v-if="paused" role="status" class="muted">{{ t('paused') }}</p>
      <div v-if="!filtered.length" class="empty-state">
        <AppIcon name="terminal" :size="32" />
        <h3>{{ t(lines.length ? 'noLevel' : 'noLogs') }}</h3>
        <p v-if="!lines.length">{{ t('noLogsHint') }}</p>
      </div>
      <div v-else ref="scroller" class="log-scroll" tabindex="0" role="region" :aria-label="t('logs')">
        <div v-for="(line, index) in filtered" :key="index" class="log-line">
          <time :datetime="line.at">{{ fmtTime(line.at) }}</time>
          <strong :class="normLevel(line.level)">{{ line.level }}</strong>
          <span>{{ line.message }}</span>
        </div>
      </div>
    </div>
  </section>
</template>
<style scoped>
.back-link {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-bottom: 2px;
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 600;
}
.back-link svg {
  rotate: 180deg;
}
.back-link:hover {
  color: var(--primary);
}
.toolbar, label { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
label { font-size: 13px; }
select.field { width: auto; }
.count { margin-inline-start: auto; color: var(--muted); }
.log-scroll { margin-top: 16px; max-height: 60vh; overflow: auto; border-radius: 6px; background: var(--surface-soft); font: 12px/1.65 var(--mono); }
.log-line { padding: 8px 12px; display: grid; grid-template-columns: auto 7ch minmax(0, 1fr); gap: 12px; }
.log-line + .log-line { border-top: 1px solid var(--border); }
.log-line time { color: var(--muted); }
.log-line span { white-space: pre-wrap; overflow-wrap: anywhere; }
.log-line strong { text-transform: uppercase; color: var(--primary); }
.log-line .error { color: var(--red); }
.log-line .warning { color: var(--warning); }
@media (max-width: 500px) {
  .log-line { grid-template-columns: auto 1fr; gap: 2px 12px; }
  .log-line span { grid-column: 1 / -1; }
}
</style>
