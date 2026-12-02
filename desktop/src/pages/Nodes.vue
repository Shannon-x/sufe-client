<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref, watch } from "vue";
import { useMessage } from "naive-ui";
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
const message = useMessage();
const { t, locale } = useI18n();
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
  <div>
    <div class="page-heading">
      <h1>{{ label("title") }}</h1>
      <button
        class="button"
        :disabled="nodes.loading || testing"
        @click="nodes.refresh"
      >
        <AppIcon name="refresh" :size="15" :class="{ spin: nodes.loading }" />{{
          label("refresh")
        }}
      </button>
    </div>
    <div class="nodes-summary">
      <div class="summary-emblem"><AppIcon name="globe" :size="28" /></div>
      <div class="summary-body">
        <strong
          >{{ nodes.raw.length }} <small>{{ label("lines") }}</small></strong
        >
        <p>
          {{ label("summary", { count: nodes.countries.length }) }}
          <template v-if="selected">
            · {{ label(conn.isConnected ? "selected" : "next") }}
            {{ selected }}</template
          >
        </p>
      </div>
      <button
        v-if="tab !== 'groups'"
        class="button soft"
        :disabled="testing || conn.isBusy || !filtered.length"
        @click="testAll"
      >
        <AppIcon
          :name="testing ? 'refresh' : 'signal'"
          :size="16"
          :class="{ spin: testing }"
        />
        <span aria-live="polite">{{
          testing ? label("measuring", { done, total }) : label("measure")
        }}</span>
      </button>
    </div>
    <div class="node-toolbar">
      <div class="node-tabs">
        <button
          :class="{ active: tab === 'all' }"
          :aria-pressed="tab === 'all'"
          @click="tab = 'all'"
        >
          {{ label("all") }} <span>{{ nodes.raw.length }}</span>
        </button>
        <button
          :class="{ active: tab === 'favorites' }"
          :aria-pressed="tab === 'favorites'"
          @click="tab = 'favorites'"
        >
          <AppIcon name="star" :size="14" />{{ label("favorites") }}
          <span>{{ favoritesCount }}</span>
        </button>
        <button
          :class="{ active: tab === 'groups' }"
          :aria-pressed="tab === 'groups'"
          @click="tab = 'groups'"
        >
          {{ label("groups") }}
        </button>
      </div>
      <div v-if="tab !== 'groups'" class="node-filters">
        <label class="search-field"
          ><AppIcon name="search" :size="16" /><input
            v-model="search"
            type="search"
            :placeholder="label('search')"
            :aria-label="label('search')"
        /></label>
        <select v-model="sort" class="field" :aria-label="label('sort')">
          <option value="default">{{ label("defaultSort") }}</option>
          <option value="latency">{{ label("latencySort") }}</option>
          <option value="name">{{ label("nameSort") }}</option>
        </select>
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
      <div v-else class="group-grid">
        <section
          v-for="g in groups"
          :key="g.name"
          class="node-card policy-group"
        >
          <header>
            <h2>{{ g.name }}</h2>
            <small>{{ groupType(g.type) }}</small>
          </header>
          <p v-if="conn.isConnected">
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
      <div class="country-filters">
        <button
          :class="{ active: !country }"
          :aria-pressed="!country"
          @click="country = ''"
        >
          {{ label("regions") }}
        </button>
        <button
          v-for="c in nodes.countries"
          :key="c.country"
          :class="{ active: country === c.country }"
          :aria-pressed="country === c.country"
          @click="country = c.country"
        >
          {{ region(c.flag) }}
        </button>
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
      <div class="node-grid">
        <article
          v-for="node in filtered"
          :key="node.name"
          class="node-card"
          :class="{ selected: node.name === selected }"
        >
          <button
            class="node-main"
            :disabled="!!selecting || conn.isBusy"
            :aria-pressed="node.name === selected"
            :title="node.name"
            @click="select(node.name)"
          >
            <span class="flag" aria-hidden="true">{{
              node.geo?.flag || "◎"
            }}</span>
            <span class="node-text"
              ><strong>{{ node.name }}</strong
              ><small
                >{{ node.geo ? region(node.geo.flag) : label("global") }}
                <i>·</i> {{ node.kind.toUpperCase() }}</small
              ></span
            >
            <span class="select-ring"
              ><AppIcon v-if="node.name === selected" name="check" :size="12"
            /></span>
          </button>
          <div class="node-card-bottom">
            <span
              v-if="prefs.latency[node.name] != null"
              class="delay"
              :class="{ slow: (prefs.latency[node.name] ?? 0) > 180 }"
              ><AppIcon name="signal" :size="13" />{{
                prefs.latency[node.name]
              }}
              ms</span
            >
            <span v-else class="untested">{{
              label(node.name in prefs.latency ? "unreachable" : "untested")
            }}</span>
            <span v-if="node.name === selected" class="selected-tag">{{
              label("selected")
            }}</span>
            <button
              class="favorite"
              :class="{ saved: prefs.favorites.includes(node.name) }"
              :aria-pressed="prefs.favorites.includes(node.name)"
              :aria-label="
                label(prefs.favorites.includes(node.name) ? 'unsave' : 'save', {
                  name: node.name,
                })
              "
              @click="prefs.toggleFavorite(node.name)"
            >
              <AppIcon name="star" :size="16" />
            </button>
          </div>
        </article>
      </div>
      <p v-if="filtered.length" class="nodes-footnote">
        <AppIcon name="info" :size="14" />{{ label("offlineHint") }}
      </p>
    </template>
  </div>
</template>
<style scoped>
.nodes-summary {
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 25px 28px;
  border: 1px solid var(--border);
  background: var(--surface);
  border-radius: 18px;
  margin-bottom: 28px;
}
.summary-emblem {
  width: 58px;
  height: 58px;
  border-radius: 16px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--lavender);
  color: var(--primary);
}
.nodes-summary strong {
  font-size: 26px;
  font-weight: 600;
}
.nodes-summary small {
  font-size: 13px;
  font-weight: 400;
  margin-left: 5px;
}
.nodes-summary p {
  font-size: 11px;
  color: var(--muted);
  margin: 3px 0 0;
}
.nodes-summary > .button {
  margin-left: auto;
  font-size: 11px;
}
.node-toolbar {
  display: flex;
  justify-content: space-between;
  gap: 15px;
  align-items: center;
  border-bottom: 1px solid var(--border);
  margin-bottom: 20px;
}
.node-tabs {
  display: flex;
  gap: 24px;
  align-self: stretch;
}
.node-tabs > button {
  border: 0;
  background: none;
  font-size: 12px;
  display: flex;
  gap: 7px;
  align-items: center;
  padding: 17px 0;
  color: var(--muted);
  border-bottom: 2px solid transparent;
}
.node-tabs > button.active {
  color: var(--primary);
  border-bottom-color: var(--primary);
  font-weight: 550;
}
.node-tabs span {
  font-size: 11px;
  background: var(--border);
  padding: 0 5px;
  border-radius: 4px;
}
.node-filters {
  display: flex;
  gap: 10px;
  padding-bottom: 10px;
}
.search-field {
  display: flex;
  align-items: center;
  gap: 7px;
  background: var(--surface);
  padding: 8px 11px;
  border: 1px solid var(--border);
  border-radius: 8px;
  color: var(--muted);
}
.search-field input {
  border: 0;
  outline: none;
  background: none;
  color: var(--text);
  width: 130px;
  font-size: 11px;
}
.node-filters select {
  width: 95px;
  font-size: 11px;
  padding: 8px;
}
.country-filters {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  margin: 0 0 23px;
}
.country-filters button {
  font-size: 11px;
  padding: 6px 12px;
  border-radius: 7px;
  border: 1px solid transparent;
  background: none;
  color: var(--muted);
}
.country-filters button.active {
  border-color: #dcd6f6;
  background: var(--lavender);
  color: var(--primary);
}
.node-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
}
.node-card {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 14px;
  overflow: hidden;
  transition:
    border-color 0.2s,
    box-shadow 0.2s;
}
.node-card.selected {
  border-color: #b7a6ee;
  box-shadow: 0 0 0 2px #a593e60b;
}
.node-main {
  background: none;
  width: 100%;
  padding: 20px 17px 17px;
  display: flex;
  align-items: center;
  gap: 10px;
  border: 0;
  text-align: left;
}
.flag {
  font-size: 23px;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  background: var(--surface-soft);
  display: flex;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--border);
  flex-shrink: 0;
}
.node-text {
  min-width: 0;
  flex: 1;
}
.node-text strong {
  font-size: 12px;
  font-weight: 550;
  display: block;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.node-text small {
  font-size: 11px;
  color: var(--muted);
  display: block;
  margin-top: 5px;
}
.node-text i {
  font-style: normal;
  margin: 0 4px;
}
.select-ring {
  width: 17px;
  height: 17px;
  border: 1px solid var(--border);
  border-radius: 50%;
  color: white;
  display: flex;
  align-items: center;
  justify-content: center;
}
.selected .select-ring {
  background: var(--primary);
  border-color: var(--primary);
}
.node-card-bottom {
  display: flex;
  gap: 7px;
  align-items: center;
  border-top: 1px solid var(--border);
  padding: 10px 17px;
  font-size: 11px;
}
.delay {
  color: var(--green);
  display: flex;
  gap: 5px;
  align-items: center;
}
.delay.slow {
  color: #ca9a54;
}
.untested {
  color: var(--muted);
}
.favorite {
  padding: 0;
  border: 0;
  background: none;
  margin-left: auto;
  color: #c3c3cf;
  display: flex;
}
.favorite.saved {
  color: #d6a54d;
}
.favorite.saved :deep(svg) {
  fill: #d6a54d33;
}
.selected-tag {
  font-size: 11px;
  color: var(--primary);
  margin-left: auto;
}
.nodes-footnote {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 10px;
  color: var(--muted);
  margin-top: 23px;
}
.error-note {
  margin-bottom: 20px;
}
@media (max-width: 1120px) {
  .node-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .node-tabs {
    gap: 14px;
  }
  .node-filters input {
    width: 105px;
  }
  .node-toolbar {
    flex-wrap: wrap;
  }
}
@media (max-width: 560px) {
  .nodes-summary {
    padding: 20px;
    gap: 12px;
    flex-wrap: wrap;
  }
  .nodes-summary > .button {
    margin-left: 0;
  }
  .summary-emblem {
    width: 48px;
    height: 48px;
  }
  .nodes-summary p {
    max-width: 225px;
    font-size: 10px;
  }
  .nodes-summary strong {
    font-size: 24px;
  }
  .node-grid {
    grid-template-columns: 1fr;
    gap: 12px;
  }
  .node-toolbar {
    display: block;
  }
  .node-filters {
    margin-top: 12px;
  }
  .search-field {
    flex: 1;
  }
  .node-filters input {
    width: 100%;
  }
  .country-filters {
    gap: 4px;
  }
  .node-main {
    padding: 18px;
  }
  .nodes-footnote {
    align-items: flex-start;
    line-height: 1.8;
  }
  .nodes-footnote svg {
    flex-shrink: 0;
    margin-top: 3px;
  }
}
.summary-body {
  min-width: 0;
  overflow-wrap: anywhere;
}
.group-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 245px), 1fr));
  gap: 16px;
}
.policy-group {
  padding: 18px;
}
.policy-group header {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 12px;
  align-items: baseline;
}
.policy-group h2 {
  font-size: 17px;
  overflow-wrap: anywhere;
  margin: 0;
}
.policy-group small,
.policy-group p {
  font-size: 12px;
  color: var(--muted);
}
.policy-group strong {
  color: var(--text);
  overflow-wrap: anywhere;
}
.policy-group select {
  width: 100%;
}
.policy-group summary {
  margin-top: 10px;
  padding-block: 6px;
  color: var(--primary);
  font-size: 12px;
  cursor: pointer;
}
.members {
  font-size: 12px;
  padding-inline-start: 16px;
  overflow-wrap: anywhere;
}
.search-field:focus-within {
  border-color: var(--primary);
}
.node-main:focus-visible {
  outline-offset: -3px;
}
.favorite {
  min-width: 32px;
  min-height: 32px;
  align-items: center;
  justify-content: center;
}
@media (max-width: 560px) {
  .node-filters,
  .node-tabs {
    flex-wrap: wrap;
  }
  .node-tabs {
    gap: 12px;
  }
  .node-filters select {
    width: auto;
  }
  .search-field,
  .search-field input {
    min-width: 0;
  }
}
</style>
