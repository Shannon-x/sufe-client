<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { NPopconfirm } from 'naive-ui';
import AppIcon from '@/components/AppIcon.vue';
import TrafficChart from '@/components/TrafficChart.vue';
import { api } from '@/api';
import { monitorMessages } from '@/i18n/monitor';
import { useConnectionStore } from '@/stores/connection';
import type { ConnectionItem } from '@/types';
import { formatError } from '@/utils/error';
import { bytes, duration } from '@/utils/format';

const { t } = useI18n({ messages: monitorMessages, useScope: 'local' });

const conn = useConnectionStore();
const items = ref<ConnectionItem[]>([]);
const search = ref('');
const refreshFailed = ref(false);
let revision = 0;

const filtered = computed(() => {
  const q = search.value.trim().toLowerCase();
  return items.value.filter(c => [c.host, c.destination_ip, c.process, c.rule, c.rule_payload, ...c.chains]
    .some(field => field?.toLowerCase().includes(q)))
    .sort((a, b) => b.download + b.upload - a.download - a.upload);
});

// Schedule the next poll only after the current request settles. In-flight
// results from a previous session or before a close action cannot restore rows.
watch(() => conn.isConnected, (connected, _, onCleanup) => {
  items.value = [];
  refreshFailed.value = false;
  if (!connected) return;
  let active = true;
  let timer: number;
  onCleanup(() => { active = false; window.clearTimeout(timer); });
  async function poll() {
    const sequence = revision;
    try {
      const rows = await api.connections();
      if (active && sequence === revision) {
        items.value = rows;
        refreshFailed.value = false;
      }
    } catch {
      if (active) refreshFailed.value = true;
    } finally {
      if (active) timer = window.setTimeout(poll, 1000);
    }
  }
  void poll();
}, { immediate: true });

async function closeConnection(id?: string) {
  try {
    if (id !== undefined) {
      await api.closeConnection(id);
      items.value = items.value.filter(c => c.id !== id);
    } else {
      await api.closeAllConnections();
      items.value = [];
      message.success(t('closed'));
    }
    revision++;
  } catch (e) { message.error(formatError(e, t)); }
}

function age(start: string) {
  const timestamp = Date.parse(start);
  return Number.isFinite(timestamp) ? duration((Date.now() - timestamp) / 1000) : '—';
}
</script>
<template>
  <section>
    <header class="page-heading"><h1>{{ t('connections') }}</h1></header>
    <div v-if="conn.isConnected" class="panel chart"><TrafficChart :history="conn.trafficHistory" /></div>
    <div class="panel">
      <div class="toolbar">
        <h2>{{ t('active') }} <small>{{ filtered.length }}</small></h2>
        <label class="search">
          <AppIcon name="search" :size="16" />
          <input type="search" v-model="search" :placeholder="t('search')" :aria-label="t('search')" />
        </label>
        <NPopconfirm @positive-click="closeConnection()">
          <template #trigger><button class="button" :disabled="!conn.isConnected || !items.length">{{ t('closeAll') }}</button></template>
          {{ t('confirm') }}
        </NPopconfirm>
      </div>
      <p v-if="refreshFailed" role="status" class="muted">{{ t('retrying') }}</p>
      <div v-if="!filtered.length" class="empty-state">
        <AppIcon name="activity" :size="32" />
        <h3>{{ t(!conn.isConnected ? 'offline' : search.trim() ? 'noMatch' : 'empty') }}</h3>
        <button v-if="search" class="text-button" @click="search = ''">{{ t('clearSearch') }}</button>
      </div>
      <div v-else class="rows" tabindex="0" :aria-label="t('active')" role="region">
        <table>
          <thead><tr><th v-for="key in ['host','route','process','traffic','age']" :key="key">{{ t(key) }}</th><th></th></tr></thead>
          <tbody><tr v-for="c in filtered" :key="c.id">
            <td><b>{{ c.host || c.destination_ip }}</b><small>{{ c.network }} · {{ c.destination_ip }}:{{ c.destination_port }}</small></td>
            <td>{{ c.chains.join(' › ') || '—' }}<small>{{ c.rule }} {{ c.rule_payload }}</small></td>
            <td>{{ c.process || '—' }}</td><td>{{ bytes(c.upload) }} / {{ bytes(c.download) }}</td><td>{{ age(c.start) }}</td>
            <td><button class="icon-button" :aria-label="t('close', {host: c.host || c.destination_ip})" @click="closeConnection(c.id)"><AppIcon name="close" :size="15" /></button></td>
          </tr></tbody>
        </table>
      </div>
    </div>
  </section>
</template>
<style scoped>
.chart { margin-bottom: 16px; }
.toolbar, .search { display: flex; align-items: center; gap: 10px; }
.toolbar { flex-wrap: wrap; }
.toolbar h2 { margin: 0 auto 0 0; }
.toolbar small { margin-inline-start: 6px; color: var(--muted); font: 500 12px var(--mono); }
.search { padding: 8px 12px; background: var(--surface-soft); border: 1px solid var(--control-border); border-radius: 6px; color: var(--muted); max-width: 100%; }
.search:focus-within { outline: 2px solid var(--primary); }
.search input { width: 15em; min-width: 0; border: 0; outline: none; color: var(--text); background: transparent; }
.rows { overflow: auto; margin-top: 18px; }
table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
th, td { padding: 11px 8px; border-bottom: 1px solid var(--border); text-align: start; font-size: 12px; }
th, td small { color: var(--muted); }
th { background: var(--surface-soft); }
td { max-width: 19em; overflow-wrap: anywhere; }
td small { display: block; }
td:nth-last-child(2), td:nth-last-child(3) { white-space: nowrap; font-family: var(--mono); }
@media (max-width: 620px) {
  .search { order: 1; width: 100%; }
  .search input { flex: 1; }
}
</style>
