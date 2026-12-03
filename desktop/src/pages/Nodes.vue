<script setup lang="ts">
import { toast as message } from "vue-sonner";
import { computed, onMounted, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "@/components/AppIcon.vue";
import { useNodesStore } from "@/stores/nodes";
import { useConnectionStore } from "@/stores/connection";
import { useNodePreferences } from "@/stores/nodePreferences";
import { api } from "@/api";
import { formatError } from "@/utils/error";
import {
  automaticGroup as automatic,
  selectableGroup as canSelect,
} from "@/utils/groupSelection";
import type { ProxyGroup } from "@/types";

const nodes = useNodesStore(),
  conn = useConnectionStore(),
  prefs = useNodePreferences();

const { t, locale } = useI18n({ useScope: "global" });
const { t: column } = useI18n({
  useScope: "local",
  messages: {
    "zh-CN": {
      name: "线路名称",
      protocol: "协议",
      latency: "延迟",
      favorites: "收藏",
    },
    "en-US": {
      name: "Node name",
      protocol: "Protocol",
      latency: "Latency",
      favorites: "Favorite",
    },
  },
});
const label = (key: string, args: Record<string, string | number> = {}) =>
  t("nodeViews." + key, args);
const tab = ref<"all" | "favorites" | "groups">("all");
const search = ref(""),
  country = ref(""),
  sort = ref("default"),
  selecting = ref("");
const testing = ref(false),
  done = ref(0),
  total = ref(0);
let run = 0;
function invalidate() {
  ++run;
  testing.value = false;
}
watch(() => [conn.isConnected, prefs.accountKey], invalidate, {
  flush: "sync",
});
onBeforeUnmount(invalidate);

const previewGroups = ref<ProxyGroup[]>([]);
const groupError = ref("");
const groupLoading = ref(false);
const groups = computed(() =>
  conn.isConnected ? conn.proxies : previewGroups.value,
);
const groupNames: Record<string, string> = {
  Selector: "selector",
  URLTest: "urltest",
  Fallback: "fallback",
  LoadBalance: "loadbalance",
  Relay: "relay",
};
function groupType(type: string) {
  return groupNames[type] ? label(groupNames[type]) : type;
}
const selected = computed(() =>
  conn.isConnected ? conn.effectiveProxy : prefs.selected,
);
const favoritesCount = computed(
  () => nodes.raw.filter((n) => prefs.favorites.includes(n.name)).length,
);
const regionNames = computed(
  () => new Intl.DisplayNames([locale.value], { type: "region" }),
);
function region(flag?: string) {
  if (!flag || !/^\p{Regional_Indicator}{2}$/u.test(flag))
    return label("unknown");
  const code = [...flag]
    .map((c) => String.fromCharCode(c.codePointAt(0)! - 127397))
    .join("");
  return regionNames.value.of(code) ?? code;
}
const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  const list = nodes.sidebarNodes.filter(
    (n) =>
      (tab.value !== "favorites" || prefs.favorites.includes(n.name)) &&
      (!country.value || (n.geo?.country || "其他") === country.value) &&
      [n.name, n.kind, region(n.geo?.flag)].some((value) =>
        value.toLowerCase().includes(query),
      ),
  );
  if (sort.value === "latency")
    list.sort(
      (a, b) =>
        (prefs.latency[a.name] ?? Infinity) -
        (prefs.latency[b.name] ?? Infinity),
    );
  if (sort.value === "name")
    list.sort((a, b) => a.name.localeCompare(b.name, locale.value));
  return list;
});
function clearFilters() {
  search.value = country.value = "";
  tab.value = "all";
}
async function select(name: string) {
  if (selecting.value) return;
  selecting.value = name;
  try {
    if (conn.isConnected) await conn.selectNode(name);
    prefs.select(name, !conn.isConnected);
    message.success(label(conn.isConnected ? "switched" : "scheduled"));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    selecting.value = "";
  }
}
async function changeMember(group: ProxyGroup, event: Event) {
  const field = event.currentTarget as HTMLSelectElement;
  if (selecting.value) return;
  selecting.value = group.name;
  try {
    await conn.selectProxy(group.name, field.value);
    if (group.name === conn.primaryGroup?.name)
      prefs.select(conn.effectiveProxy ?? "");
  } catch (e) {
    field.value = (automatic(group) ? group.fixed : group.now) ?? "";
    message.error(formatError(e, t));
  } finally {
    selecting.value = "";
  }
}
async function testAll() {
  if (testing.value || !filtered.value.length) return;
  const version = ++run;
  const queue = filtered.value.map((n) => n.name);
  done.value = 0;
  total.value = queue.length;
  testing.value = true;
  try {
    if (conn.isConnected) {
      await Promise.all(
        Array.from({ length: Math.min(5, queue.length) }, async () => {
          while (queue.length && version === run) {
            const name = queue.shift()!;
            const delay = await api.latencyTest(name).catch(() => null);
            if (version !== run) return;
            prefs.latency[name] = delay === 0xffffffff ? null : delay;
            done.value++;
          }
        }),
      );
    } else {
      while (queue.length && version === run) {
        const batch = queue.splice(0, 64);
        const samples = await api.offlineLatencyTest(batch);
        if (version !== run) return;
        for (const name of batch) prefs.latency[name] = samples[name] ?? null;
        done.value += batch.length;
      }
    }
  } catch (e) {
    if (version === run) message.error(formatError(e, t));
  } finally {
    if (version === run) testing.value = false;
  }
}
const groupRetry = ref(0);
watch(
  () => [
    tab.value,
    conn.isConnected,
    prefs.accountKey,
    nodes.fetchedAt,
    groupRetry.value,
  ],
  (_, __, cleanup) => {
    if (tab.value !== "groups") return;
    if (conn.isConnected) {
      void conn.refreshProxies();
      const interval = window.setInterval(() => {
        if (!document.hidden) void conn.refreshProxies();
      }, 10000);
      cleanup(() => window.clearInterval(interval));
    } else {
      let active = true;
      cleanup(() => {
        active = false;
      });
      previewGroups.value = [];
      groupError.value = "";
      groupLoading.value = true;
      void api
        .previewSubscribeGroups()
        .then((snapshot) => {
          if (active) previewGroups.value = snapshot;
        })
        .catch((e) => {
          if (active) groupError.value = formatError(e, t);
        })
        .finally(() => {
          if (active) groupLoading.value = false;
        });
    }
  },
);
onMounted(() => {
  if (!nodes.raw.length) void nodes.refresh();
});
</script>

<template>
  <div class="nodes-page">
    <header class="page-heading node-heading">
      <div>
        <h1>{{ label("title") }}</h1>
        <p class="directory-meta">
          <span>{{ nodes.raw.length }} {{ label("lines") }}</span>
          <span aria-hidden="true">·</span>
          <span>{{ label("summary", { count: nodes.countries.length }) }}</span>
        </p>
      </div>
      <div class="node-actions">
        <button
          class="button"
          :disabled="nodes.loading || testing"
          @click="nodes.refresh"
        >
          <AppIcon
            name="refresh"
            :size="15"
            :class="{ spin: nodes.loading }"
          />{{ label("refresh") }}
        </button>
        <button
          v-if="tab !== 'groups'"
          class="button primary"
          :disabled="testing || conn.isBusy || !filtered.length"
          @click="testAll"
        >
          <AppIcon
            :name="testing ? 'refresh' : 'activity'"
            :size="16"
            :class="{ spin: testing }"
          />
          <span aria-live="polite">{{
            testing ? label("measuring", { done, total }) : label("measure")
          }}</span>
        </button>
      </div>
    </header>
    <div class="directory-top">
      <div class="node-tabs">
        <button
          :class="{ active: tab === 'all' }"
          :aria-pressed="tab === 'all'"
          @click="tab = 'all'"
        >
          {{ label("all") }}
        </button>
        <button
          :class="{ active: tab === 'favorites' }"
          :aria-pressed="tab === 'favorites'"
          @click="tab = 'favorites'"
        >
          <AppIcon name="star" :size="15" />{{ label("favorites") }}
          <span v-if="favoritesCount">{{ favoritesCount }}</span>
        </button>
        <button
          :class="{ active: tab === 'groups' }"
          :aria-pressed="tab === 'groups'"
          @click="tab = 'groups'"
        >
          {{ label("groups") }}
        </button>
      </div>
      <div v-if="selected" class="selection-summary">
        <i aria-hidden="true"></i
        >{{ label(conn.isConnected ? "selected" : "next") }}
        <strong>{{ selected }}</strong>
      </div>
    </div>
    <template v-if="tab === 'groups'">
      <p v-if="!conn.isConnected" class="nodes-footnote">
        {{ label("groupOffline") }}
      </p>
      <div v-if="!groups.length" class="panel empty-state" role="status">
        <AppIcon name="globe" :size="36" />
        <p>
          {{
            (!conn.isConnected && groupError) ||
            label(!conn.isConnected && groupLoading ? "loading" : "groupEmpty")
          }}
        </p>
        <button
          v-if="conn.isConnected || !groupLoading"
          class="button"
          @click="groupRetry++"
        >
          {{ label("retry") }}
        </button>
      </div>
      <div v-else class="group-list">
        <section v-for="g in groups" :key="g.name" class="policy-group">
          <header>
            <h2>{{ g.name }}</h2>
            <small>{{ groupType(g.type) }}</small>
          </header>
          <p v-if="conn.isConnected" class="active-member">
            {{ label("selected") }} ·
            <strong>{{ g.now || label("noSelection") }}</strong>
          </p>
          <select
            v-if="conn.isConnected && canSelect(g) && g.all.length"
            class="field"
            :aria-label="label('selectMember', { name: g.name })"
            :value="(automatic(g) ? g.fixed : g.now) ?? ''"
            :disabled="!!selecting"
            @change="changeMember(g, $event)"
          >
            <option v-if="automatic(g)" value="">
              {{ label("automatic") }}
            </option>
            <option v-for="member in g.all" :key="member" :value="member">
              {{ member }}
            </option>
          </select>
          <details v-else-if="g.all.length">
            <summary>{{ label("members", { count: g.all.length }) }}</summary>
            <ul class="members">
              <li v-for="member in g.all" :key="member">{{ member }}</li>
            </ul>
          </details>
          <p v-else>{{ label("none") }}</p>
        </section>
      </div>
    </template>
    <template v-else>
      <div class="node-filters">
        <label class="search-field">
          <AppIcon name="search" :size="16" />
          <input
            v-model="search"
            type="search"
            :placeholder="label('search')"
            :aria-label="label('search')"
          />
        </label>
        <select v-model="country" class="field" :aria-label="label('region')">
          <option value="">{{ label("regions") }}</option>
          <option
            v-for="c in nodes.countries"
            :key="c.country"
            :value="c.country"
          >
            {{ region(c.flag) }}
          </option>
        </select>
        <select v-model="sort" class="field" :aria-label="label('sort')">
          <option value="default">{{ label("defaultSort") }}</option>
          <option value="latency">{{ label("latencySort") }}</option>
          <option value="name">{{ label("nameSort") }}</option>
        </select>
      </div>
      <div v-if="nodes.lastError" class="error-note" role="alert">
        {{ nodes.lastError }}
        <button class="text-button" @click="nodes.refresh">
          {{ label("retry") }}
        </button>
      </div>
      <div
        v-if="!filtered.length && !nodes.lastError"
        class="panel empty-state"
        role="status"
      >
        <AppIcon name="globe" :size="40" />
        <h3>
          {{
            label(
              nodes.loading
                ? "loading"
                : nodes.raw.length
                  ? "noMatch"
                  : "empty",
            )
          }}
        </h3>
        <button
          v-if="!nodes.loading && nodes.raw.length"
          class="button"
          @click="clearFilters"
        >
          {{ label("clear") }}
        </button>
        <RouterLink
          v-else-if="!nodes.loading"
          class="button primary"
          to="/plans"
          >{{ label("plans") }}</RouterLink
        >
      </div>

      <div v-if="filtered.length" class="table-shell">
        <table class="node-table" :aria-label="label('title')">
          <thead>
            <tr>
              <th scope="col">{{ column("name") }}</th>
              <th scope="col" class="region-col">{{ label("region") }}</th>
              <th scope="col" class="protocol-col">{{ column("protocol") }}</th>
              <th scope="col" class="latency-col">{{ column("latency") }}</th>
              <th scope="col" class="favorite-col">
                <span class="visually-hidden">{{ column("favorites") }}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="node in filtered"
              :key="node.name"
              class="node-card"
              :class="{ selected: node.name === selected }"
            >
              <td>
                <button
                  class="node-main"
                  :disabled="!!selecting || conn.isBusy"
                  :aria-pressed="node.name === selected"
                  :title="node.name"
                  @click="select(node.name)"
                >
                  <span class="select-ring" aria-hidden="true"
                    ><AppIcon
                      v-if="node.name === selected"
                      name="check"
                      :size="12"
                  /></span>
                  <span class="node-identity">
                    <strong>{{ node.name }}</strong>
                    <small class="mobile-detail"
                      >{{
                        node.geo ? region(node.geo.flag) : label("global")
                      }}
                      · {{ node.kind.toUpperCase() }}</small
                    >
                  </span>
                </button>
              </td>
              <td class="region-col">
                <span class="region-cell"
                  ><span aria-hidden="true">{{ node.geo?.flag }}</span
                  >{{
                    node.geo ? region(node.geo.flag) : label("global")
                  }}</span
                >
              </td>
              <td class="protocol-col">
                <span class="protocol">{{ node.kind.toUpperCase() }}</span>
              </td>
              <td class="latency-col">
                <span
                  v-if="prefs.latency[node.name] != null"
                  class="delay"
                  :class="{ slow: (prefs.latency[node.name] ?? 0) > 180 }"
                >
                  <AppIcon name="signal" :size="14" />{{
                    prefs.latency[node.name]
                  }}
                  ms
                </span>
                <span v-else class="untested">{{
                  label(node.name in prefs.latency ? "unreachable" : "untested")
                }}</span>
              </td>
              <td class="favorite-col">
                <button
                  class="favorite"
                  :class="{ saved: prefs.favorites.includes(node.name) }"
                  :aria-pressed="prefs.favorites.includes(node.name)"
                  :aria-label="
                    label(
                      prefs.favorites.includes(node.name) ? 'unsave' : 'save',
                      { name: node.name },
                    )
                  "
                  @click="prefs.toggleFavorite(node.name)"
                >
                  <AppIcon name="star" :size="16" />
                </button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-if="filtered.length" class="nodes-footnote">
        <AppIcon name="info" :size="14" />{{ label("offlineHint") }}
      </p>
    </template>
  </div>
</template>
<style scoped>
.nodes-page {
  min-width: 0;
}
.node-heading {
  align-items: center;
  margin-bottom: 24px;
}
.node-heading h1 {
  margin: 0;
}
.node-heading .directory-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  align-items: center;
  font-size: 13px;
  line-height: 1.5;
  margin: 5px 0 0;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.node-actions,
.node-tabs,
.directory-top,
.selection-summary,
.node-filters,
.region-cell,
.delay,
.nodes-footnote {
  display: flex;
  align-items: center;
}
.node-actions {
  gap: 8px;
}
.node-actions .button {
  min-height: 36px;
}
.directory-top {
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 16px;
  border-bottom: 1px solid var(--border);
}
.node-tabs {
  gap: 20px;
  min-width: 0;
  flex-wrap: wrap;
}
.node-tabs button {
  position: relative;
  border: 0;
  background: transparent;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 43px;
  padding: 2px 0;
  font-size: 13px;
  font-weight: 550;
}
.node-tabs button.active {
  color: var(--text);
}
.node-tabs button.active::after {
  content: "";
  position: absolute;
  inset: auto 0 -1px;
  height: 2px;
  background: var(--primary);
}
.node-tabs button span {
  font:
    11px ui-monospace,
    monospace;
  color: var(--muted);
}
.selection-summary {
  gap: 7px;
  font-size: 12px;
  color: var(--muted);
  flex-wrap: wrap;
  overflow-wrap: anywhere;
}
.selection-summary i {
  height: 6px;
  width: 6px;
  background: var(--primary);
  border-radius: 50%;
}
.selection-summary strong {
  color: var(--text);
  font-weight: 550;
}
.node-filters {
  gap: 8px;
  padding: 16px 0;
}
.search-field {
  display: flex;
  align-items: center;
  gap: 8px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--surface);
  color: var(--muted);
  min-width: 130px;
  flex: 1;
  max-width: 420px;
  height: 36px;
  padding: 0 10px;
}
.search-field:focus-within {
  outline: 2px solid var(--primary);
  outline-offset: 1px;
}
.search-field input {
  width: 100%;
  min-width: 0;
  font: inherit;
  font-size: 13px;
  background: transparent;
  color: var(--text);
  border: 0;
  outline: none;
}
.node-filters .field,
.policy-group .field {
  width: auto;
  max-width: 100%;
  min-height: 36px;
  padding: 5px 10px;
  font-size: 13px;
  border-radius: 6px;
}
.node-filters .field:last-child {
  margin-inline-start: auto;
}
.table-shell {
  border: 1px solid var(--border);
  background: var(--surface);
  border-radius: 8px;
  overflow: hidden;
}
.node-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}
.node-table th,
.node-table td {
  text-align: start;
  vertical-align: middle;
  padding: 0 12px;
  border-bottom: 1px solid var(--border);
}
.node-table th {
  height: 36px;
  background: var(--surface-soft);
  color: var(--muted);
  font-size: 12px;
  font-weight: 550;
}
.node-table td {
  height: 53px;
  font-size: 13px;
}
.node-table tr:last-child td {
  border-bottom: 0;
}
.node-table tbody tr:hover {
  background: var(--surface-soft);
}
.node-table .region-col {
  width: 18%;
}
.node-table .protocol-col {
  width: 17%;
}
.node-table .latency-col {
  width: 16%;
}
.node-table .favorite-col {
  width: 44px;
  padding-inline: 4px;
  text-align: center;
}
.node-card.selected {
  background: color-mix(in srgb, var(--primary) 6%, var(--surface));
}
.node-card.selected td:first-child {
  box-shadow: inset 3px 0 var(--primary);
}
.node-main {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 43px;
  width: 100%;
  border: 0;
  border-radius: 4px;
  color: var(--text);
  background: transparent;
  text-align: start;
  padding: 3px 0;
}
.select-ring {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  flex: 0 0 auto;
  border-radius: 50%;
  border: 1px solid var(--border);
}
.selected .select-ring {
  background: var(--primary);
  border-color: var(--primary);
  color: var(--on-primary, white);
}
.node-identity {
  min-width: 0;
}
.node-identity strong {
  display: block;
  font-weight: 550;
  font-size: 13px;
  line-height: 1.4;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.mobile-detail {
  display: none;
}
.region-cell {
  gap: 8px;
  font-size: 13px;
  overflow-wrap: anywhere;
}
.region-cell > span {
  font-size: 16px;
  line-height: 1;
}
.protocol,
.delay {
  font:
    12px ui-monospace,
    "SFMono-Regular",
    monospace;
  font-variant-numeric: tabular-nums;
}
.protocol {
  color: var(--muted);
  overflow-wrap: anywhere;
}
.delay {
  color: var(--green);
  gap: 6px;
  white-space: nowrap;
}
.delay.slow {
  color: var(--warning);
}
.untested {
  color: var(--muted);
  font-size: 12px;
}
.favorite {
  color: var(--muted);
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: transparent;
  width: 32px;
  height: 32px;
  display: inline-grid;
  place-items: center;
}
.favorite:hover {
  background: var(--surface-soft);
  color: var(--text);
}
.favorite.saved {
  color: var(--primary);
}
.favorite.saved :deep(svg) {
  fill: color-mix(in srgb, var(--primary) 20%, transparent);
}
.nodes-footnote {
  gap: 7px;
  margin: 14px 0;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.6;
}
.nodes-footnote svg {
  flex: 0 0 auto;
}
.group-list {
  border-top: 1px solid var(--border);
}
.policy-group {
  display: grid;
  grid-template-columns: minmax(150px, 1fr) minmax(140px, 1fr) minmax(
      130px,
      220px
    );
  gap: 8px 16px;
  align-items: center;
  padding: 14px 0;
  border-bottom: 1px solid var(--border);
}
.policy-group header {
  min-width: 0;
}
.policy-group h2 {
  margin: 0 0 2px;
  font-size: 15px;
  overflow-wrap: anywhere;
}
.policy-group small,
.policy-group p,
.policy-group summary {
  color: var(--muted);
  font-size: 12px;
}
.policy-group p {
  margin: 0;
  overflow-wrap: anywhere;
}
.policy-group p strong {
  color: var(--text);
  font-weight: 550;
}
.policy-group .field {
  width: 100%;
}
.policy-group details {
  grid-column: 2 / -1;
  min-width: 0;
}
.policy-group details[open] {
  align-self: start;
}
.policy-group summary {
  color: var(--primary);
  cursor: pointer;
  width: fit-content;
  padding: 6px 0;
}
.members {
  padding-inline-start: 20px;
  margin: 6px 0;
  color: var(--text);
  font-size: 13px;
  line-height: 1.7;
  overflow-wrap: anywhere;
}
.visually-hidden {
  position: absolute;
  overflow: hidden;
  width: 1px;
  height: 1px;
  clip-path: inset(50%);
  white-space: nowrap;
}

@media (max-width: 860px) {
  .selection-summary {
    padding-bottom: 7px;
  }
  .node-table .region-col {
    width: 20%;
  }
  .node-table .protocol-col {
    width: 18%;
  }
}
@media (max-width: 650px) {
  .node-heading {
    flex-wrap: wrap;
    gap: 12px;
    margin-bottom: 15px;
  }
  .node-tabs {
    gap: 15px;
  }
  .directory-top {
    display: block;
  }
  .node-tabs button.active::after {
    bottom: 0;
  }
  .selection-summary {
    padding: 5px 0 10px;
  }
  .node-filters {
    flex-wrap: wrap;
    padding: 12px 0;
  }
  .search-field {
    flex-basis: 100%;
    max-width: none;
  }
  .node-filters .field {
    min-width: 0;
    flex: 1;
  }
  .node-filters .field:last-child {
    margin-inline-start: 0;
  }
  .node-table td,
  .node-table th {
    padding-inline: 8px;
  }
  .node-table .region-col,
  .node-table .protocol-col {
    display: none;
  }
  .node-table .latency-col {
    width: 22%;
  }
  .node-table .favorite-col {
    width: 40px;
  }
  .node-main {
    gap: 7px;
  }
  .mobile-detail {
    display: block;
    margin-top: 3px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .policy-group {
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .policy-group details {
    grid-column: auto;
  }
  .policy-group select,
  .policy-group details[open] {
    grid-column: 1 / -1;
  }
  .nodes-footnote {
    align-items: baseline;
  }
}
</style>
