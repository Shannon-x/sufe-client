<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import AppIcon from "@/components/AppIcon.vue";
import NetworkMap from "@/components/NetworkMap.vue";
import GlassRefraction from "@/components/GlassRefraction.vue";
import NetworkDiagnostics from "@/components/NetworkDiagnostics.vue";
import TrafficChart from "@/components/TrafficChart.vue";
import { useAuthStore } from "@/stores/auth";
import { useConnectionStore } from "@/stores/connection";
import { useNodesStore } from "@/stores/nodes";
import { useNodePreferences } from "@/stores/nodePreferences";
import { usePlanStore } from "@/stores/plan";
import { useFeaturesStore } from "@/stores/features";
import { api } from "@/api";
import { bytes, duration, plainText } from "@/utils/format";
import { formatError } from "@/utils/error";
import type { Notice, OutboundMode } from "@/types";
const auth = useAuthStore(),
  conn = useConnectionStore(),
  nodes = useNodesStore(),
  prefs = useNodePreferences(),
  plans = usePlanStore(),
  features = useFeaturesStore();
const router = useRouter(),
  { t, locale } = useI18n();
const loading = ref(false),
  actionBusy = ref(false),
  outboundBusy = ref(false),
  error = ref(""),
  notices = ref<Notice[]>([]),
  now = ref(Date.now()),
  noticesError = ref(false);
let timer: number | undefined;
const used = computed(
  () => (auth.subscribe?.u || 0) + (auth.subscribe?.d || 0),
);
const total = computed(() => auth.subscribe?.transfer_enable || 0);
const remaining = computed(() => Math.max(0, total.value - used.value));
const percent = computed(() =>
  total.value ? Math.min(100, (used.value / total.value) * 100) : 0,
);
const expired = computed(
  () =>
    auth.subscribe?.expired_at != null &&
    auth.subscribe.expired_at * 1000 < now.value,
);
const exhausted = computed(() => total.value > 0 && used.value >= total.value);
const canConnect = computed(
  () =>
    !!auth.subscribe?.plan_id &&
    !auth.userInfo?.banned &&
    !expired.value &&
    !exhausted.value,
);
const selected = computed(
  () =>
    conn.effectiveProxy ||
    prefs.selected ||
    nodes.sidebarNodes[0]?.name ||
    t('workspace.autoNode'),
);
const days = computed(() =>
  auth.subscribe?.expired_at
    ? Math.max(
        0,
        Math.ceil((auth.subscribe.expired_at * 1000 - now.value) / 86400000),
      )
    : null,
);
const uptime = computed(() =>
  conn.state.kind === "connected"
    ? duration((now.value - new Date(conn.state.since).getTime()) / 1000)
    : "00:00:00",
);
const stateLabel = computed(() =>
  conn.isConnected
    ? t('workspace.connected')
    : conn.isBusy
      ? t('workspace.connectingTitle')
      : conn.state.kind === "error"
        ? t('workspace.connectionError')
        : t("workspace.offlineTitle"),
);
const stateDescription = computed(() => {
  if (conn.isConnected) return t("workspace.connectedTime", { uptime: uptime.value });
  if (conn.state.kind === "connecting") return t(`connect.status.connecting.${conn.state.stage}`);
  if (conn.state.kind === "error") return conn.state.message;
  if (auth.userInfo?.banned) return t("workspace.accountBlocked");
  if (expired.value) return t("workspace.expiredDetail");
  if (exhausted.value) return t("workspace.exhaustedDetail");
  if (!auth.subscribe?.plan_id) return t("workspace.subscribeDetail");
  return t("workspace.offlineDetail");
});
const actionLabel = computed(() => {
  if (conn.isConnected) return t("workspace.disconnect");
  if (conn.isBusy) return t("workspace.connecting");
  if (canConnect.value) return t("workspace.connect");
  if (features.enabled('purchase') && !auth.userInfo?.banned) return t("workspace.choosePlan");
  return t("workspace.viewAccount");
});
const outboundOptions = computed<{ value: OutboundMode; label: string; hint: string }[]>(() => [
  { value: "rule", label: t('workspace.ruleMode'), hint: t('workspace.ruleHint') },
  { value: "global", label: t('workspace.globalMode'), hint: t('workspace.globalHint') },
  { value: "direct", label: t('workspace.directMode'), hint: t('workspace.directHint') },
]);
const outboundIndex = computed(() => outboundOptions.value.findIndex(option => option.value === conn.outboundMode));
const outboundHint = computed(() => outboundOptions.value[outboundIndex.value]?.hint ?? "");
const recommendations = computed(() =>
  [...nodes.sidebarNodes]
    .sort(
      (a, b) =>
        Number(prefs.favorites.includes(b.name)) -
        Number(prefs.favorites.includes(a.name)),
    )
    .slice(0, 3),
);
async function refresh() {
  if (loading.value) return;
  loading.value = true;
  error.value = "";
  const r = await Promise.allSettled([
    auth.refreshUser(),
    auth.refreshSubscribe(),
    nodes.refresh(),
    plans.ensure(),
  ]);
  if (r[1].status === "rejected")
    error.value = t('workspace.syncError');
  if (features.enabled("notice"))
    try {
      notices.value = (await api.fetchNotices()).slice(0, 2);
      noticesError.value = false;
    } catch {
      noticesError.value = true;
    }
  now.value = Date.now();
  loading.value = false;
}
async function toggleConnection() {
  if (actionBusy.value || conn.isBusy || outboundBusy.value) return;
  if (!conn.isConnected && !canConnect.value) {
    await router.push(features.enabled("purchase") && !auth.userInfo?.banned ? "/plans" : "/account");
    return;
  }
  actionBusy.value = true;
  error.value = "";
  try {
    if (conn.isConnected) {
      await conn.disconnect();
      localStorage.setItem("xboard.manualDisconnect", "1");
    } else {
      await conn.connect();
      localStorage.removeItem("xboard.manualDisconnect");

    }
  } catch (e) {
    error.value = formatError(e, t);
  } finally {
    actionBusy.value = false;
  }
}
async function changeOutbound(next: OutboundMode) {
  if (actionBusy.value || outboundBusy.value || conn.isBusy || next === conn.outboundMode) return;
  outboundBusy.value = true;
  try {
    const applied = await conn.setOutboundMode(next);
    const label = outboundOptions.value.find((o) => o.value === next)?.label ?? "";
    message.success(
      applied === "needs_reconnect"
        ? t("workspace.modeReconnected", { label })
        : applied === "live"
          ? t("workspace.modeLive", { label })
          : t("workspace.modeSaved", { label }),
    );
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    outboundBusy.value = false;
  }
}
function navigateModes(event: KeyboardEvent) {
  if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
  event.preventDefault();
  const group = event.currentTarget as HTMLElement;
  const buttons = [...group.querySelectorAll<HTMLButtonElement>('button')];
  const index = buttons.indexOf(event.target as HTMLButtonElement);
  if (index < 0 || actionBusy.value || outboundBusy.value || conn.isBusy) return;
  let next = event.key === "Home" ? 0 : buttons.length - 1;
  if (event.key.startsWith("Arrow")) {
    const backwardKey = getComputedStyle(group).direction === "rtl" ? "ArrowRight" : "ArrowLeft";
    const backward = event.key === backwardKey || event.key === "ArrowUp";
    next = (index + (backward ? -1 : 1) + buttons.length) % buttons.length;
  }
  buttons[next].focus();
  void changeOutbound(outboundOptions.value[next].value);
}
const selectingNode = ref(false);
async function selectNode(name: string) {
  if (selectingNode.value || actionBusy.value || conn.isBusy) return;
  selectingNode.value = true;
  try {
    if (conn.isConnected) await conn.selectNode(name);
    prefs.select(name, !conn.isConnected);
    message.success(conn.isConnected ? t('workspace.switchedNode') : t('workspace.savedNode'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    selectingNode.value = false;
  }
}
onMounted(async () => {
  timer = window.setInterval(() => (now.value = Date.now()), 1000);
  await refresh();
  const autoLogin =
    sessionStorage.getItem("xboard.autoConnectAfterLogin") === "1";
  sessionStorage.removeItem("xboard.autoConnectAfterLogin");
  const autoStart =
    localStorage.getItem("xboard.autoConnectOnStart") === "1" &&
    localStorage.getItem("xboard.manualDisconnect") !== "1";
  if (
    (autoLogin || autoStart) &&
    canConnect.value &&
    !conn.isConnected &&
    !conn.isBusy
  )
    await toggleConnection();
});
onUnmounted(() => clearInterval(timer));
</script>
<template>
  <div class="dashboard">
    <div class="page-heading">
      <div>
        <h1>{{ t('workspace.overview') }}</h1>
      </div>
      <button class="button" :disabled="loading" @click="refresh">
        <AppIcon name="refresh" :size="15" :class="{ spin: loading }" />{{ t('workspace.refresh') }}
      </button>
    </div>
    <div v-if="error" class="error-note dashboard-error" role="alert">
      {{ error }} <RouterLink to="/logs">{{ t('workspace.viewLogs') }}</RouterLink>
    </div>
    <section class="atlas" :class="{ connected: conn.isConnected }" aria-labelledby="connection-title">
      <div class="map-heading">
        <h3><AppIcon name="globe" :size="15" />{{ t('workspace.nodeMap') }}</h3>
        <div>
          <span>{{ t('workspace.routeCount', { count: nodes.raw.length }) }}</span>
          <span>{{ t('workspace.regionCount', { count: nodes.countries.length }) }}</span>
        </div>
      </div>
      <NetworkMap :selected="selected" :connected="conn.isConnected">
        <template #status="{ terrain, clearance }">
          <header class="connection-bar glass-material">
            <GlassRefraction class="map-lens-rim" :source="terrain" :clearance="clearance" />
            <div class="connection-summary">
              <span class="connection-mark" aria-hidden="true"><AppIcon name="activity" :size="24" /></span>
              <div>
                <h2 id="connection-title" aria-live="polite">{{ stateLabel }}</h2>
                <p>{{ stateDescription }}</p>
              </div>
            </div>
            <button class="power-button" :disabled="actionBusy || outboundBusy || conn.isBusy || (loading && !auth.subscribe && !conn.isConnected)"
              @click="toggleConnection">
              <AppIcon :name="conn.isBusy ? 'refresh' : 'power'" :size="17" :class="{ spin: conn.isBusy }" />
              {{ actionLabel }}
            </button>
          </header>
        </template>
        <template #controls="{ terrain, clearance }">
          <div class="map-controls glass-material">
            <GlassRefraction class="map-lens-rim" :source="terrain" :clearance="clearance" />
            <button class="selected-node" @click="router.push('/nodes')">
              <AppIcon name="signal" :size="16" />
              <span>{{ selected }}</span>
              <AppIcon name="chevron" :size="13" />
            </button>
            <span class="tunnel-mode"><AppIcon name="shield" :size="15" />
              {{ conn.currentMode === "tun" ? t('workspace.tun') : t('workspace.proxy') }}
            </span>
            <div class="mode-control">
              <span id="mode-label">{{ t('workspace.outboundMode') }}</span>
              <div class="outbound-switch" role="radiogroup" aria-labelledby="mode-label" aria-describedby="mode-description"
                :style="{ '--mode-index': outboundIndex, '--mode-count': outboundOptions.length }"
                :title="outboundHint" @keydown="navigateModes">
                <span v-if="outboundIndex >= 0" class="outbound-lens-track" aria-hidden="true"></span>
                <button v-for="option in outboundOptions" :key="option.value" role="radio"
                  :tabindex="conn.outboundMode === option.value ? 0 : -1"
                  :aria-checked="conn.outboundMode === option.value"
                  :aria-disabled="actionBusy || outboundBusy || conn.isBusy" :title="option.hint"
                  @click="changeOutbound(option.value)">{{ option.label }}</button>
              </div>
            </div>
            <p id="mode-description" class="mode-description">{{ outboundHint }}</p>
          </div>
        </template>
      </NetworkMap>
    </section>
    <div v-if="conn.wasDowngraded" class="info-note dashboard-error">
      {{ t('workspace.fallback') }}
    </div>
    <dl class="metrics" :aria-label="t('workspace.metrics')">
      <div>
        <dt><AppIcon name="down" :size="15" />{{ t('workspace.downSpeed') }}</dt>
        <dd>{{ bytes(conn.traffic.down) }}<small>/s</small></dd>
      </div>
      <div>
        <dt><AppIcon name="up" :size="15" />{{ t('workspace.upSpeed') }}</dt>
        <dd>{{ bytes(conn.traffic.up) }}<small>/s</small></dd>
      </div>
      <div>
        <dt><AppIcon name="activity" :size="15" />{{ t('workspace.remainingData') }}</dt>
        <dd>{{ bytes(remaining) }} <small>/ {{ bytes(total, 0) }}</small></dd>
      </div>
      <div>
        <dt><AppIcon name="clock" :size="15" />{{ t('workspace.timeLeft') }}</dt>
        <dd>{{ auth.subscribe?.plan_id ? (days ?? t('workspace.lifetime')) : "—" }}
          <small v-if="days !== null">{{ t('workspace.day') }}</small>
          <small v-if="days !== null && days > 0 && days <= 7" class="warning">{{ t('workspace.expiring') }}</small>
        </dd>
      </div>
    </dl>
    <div class="dashboard-middle">
      <section class="panel traffic-panel">
        <div class="section-title">
          <h2>{{ t('workspace.traffic') }}</h2>
          <span class="chart-period"><i class="status-dot" />{{ t('workspace.lastMinutes') }}</span>
        </div>
        <div class="chart-summary">
          <strong>{{
            bytes(conn.traffic.down_total + conn.traffic.up_total)
          }}</strong
          ><span>{{ t('workspace.sessionTotal') }}</span>
        </div>
        <div class="chart-grid">
          <TrafficChart :history="conn.trafficHistory" :height="95" />
          <div v-if="!conn.isConnected && !conn.trafficHistory.length" class="chart-placeholder">
            {{ t('workspace.emptyChart') }}
          </div>
        </div>
        <div class="chart-axis">
          <span>{{ t('workspace.ago120') }}</span><span>{{ t('workspace.ago90') }}</span><span>{{ t('workspace.ago60') }}</span
          ><span>{{ t('workspace.ago30') }}</span><span>{{ t('workspace.now') }}</span>
        </div>
      </section>
      <section class="panel plan-panel">
        <div class="section-title">
          <h2>{{ t('workspace.subscription') }}</h2>
          <span class="badge">{{
            expired ? t('workspace.expired') : auth.subscribe?.plan_id ? t('workspace.active') : t('workspace.pending')
          }}</span>
        </div>
        <div class="plan-name">
          <div>
            <h3>
              {{ plans.nameFor(auth.subscribe?.plan_id) || (auth.subscribe?.plan_id ? t("workspace.subscription") : t("workspace.noSubscription")) }}
            </h3>
            <p>
              {{
                days === null
                  ? (auth.subscribe?.plan_id ? t("workspace.noExpiry") : t("workspace.subscribeDetail"))
                  : days > 0
                    ? t("workspace.expiryDate", { date: new Date((auth.subscribe?.expired_at || 0) * 1000).toLocaleDateString(locale) })
                    : t('workspace.renewInfo')
              }}
            </p>
          </div>
        </div>
        <div class="quota-label">
          <span>{{ t('workspace.quota') }}</span
          ><strong
            >{{ bytes(used) }} <small>/ {{ bytes(total, 0) }}</small></strong
          >
        </div>
        <div class="quota-track"><i :style="{ width: percent + '%' }" /></div>
        <div class="quota-hint">
          {{
            auth.subscribe?.reset_day
              ? t("workspace.resetDays", { days: auth.subscribe.reset_day })
              : t('workspace.quotaHint')
          }}
        </div>
        <RouterLink
          v-if="features.enabled('purchase')"
          to="/plans"
          class="text-button plan-cta"
          >{{ auth.subscribe?.plan_id ? t('workspace.renew') : t('workspace.browsePlans')
          }}<AppIcon name="arrow" :size="16"
        /></RouterLink>
      </section>
    </div>
    <NetworkDiagnostics />
    <div class="dashboard-bottom">
      <section class="panel recommended-panel">
        <div class="section-title">
          <h2>
            {{ t('workspace.recommended') }} <span>{{ nodes.raw.length }}</span>
          </h2>
          <RouterLink to="/nodes" class="text-button"
            >{{ t('workspace.viewAll') }}<AppIcon name="chevron" :size="13"
          /></RouterLink>
        </div>
        <div v-if="!recommendations.length" class="empty-state compact">
          <AppIcon name="globe" :size="27" />
          <p>
            {{
              nodes.lastError
                ? t('workspace.nodeError')
                : t('workspace.noNodes')
            }}
          </p>
        </div>
        <button
          v-for="node in recommendations"
          :key="node.name"
          class="recommended-node"
          :disabled="selectingNode || actionBusy || conn.isBusy"
          :class="{ selected: node.name === selected }"
          :aria-pressed="node.name === selected"
          @click="selectNode(node.name)"
        >
          <span class="route-icon"><AppIcon name="signal" :size="17" /></span>
          <div>
            <strong>{{ node.name }}</strong
            ><small
              >{{ node.kind.toUpperCase() }} ·
              {{ (locale === "en-US" ? node.geo?.label : node.geo?.country) || t('workspace.worldwide') }}</small
            >
          </div>
          <span v-if="prefs.latency[node.name]" class="node-delay"
            ><AppIcon name="signal" :size="12" />{{
              prefs.latency[node.name]
            }}
            ms</span
          ><span v-else-if="node.name === selected" class="node-selected"
            >{{ t('workspace.selected') }}</span
          ><AppIcon v-else name="chevron" :size="14" />
        </button>
      </section>
      <section v-if="features.enabled('notice')" class="panel notice-panel">
        <div class="section-title">
          <h2>{{ t('workspace.latestNotices') }}</h2>
          <RouterLink to="/notices" class="text-button"
            >{{ t('workspace.allNotices') }}<AppIcon name="chevron" :size="13"
          /></RouterLink>
        </div>
        <div v-if="!notices.length" class="empty-state compact">
          <AppIcon name="bell" :size="27" />
          <p>{{ noticesError ? t('workspace.noticesError') : t('workspace.noNotices') }}</p>
        </div>
        <RouterLink
          v-for="notice in notices"
          :key="notice.id"
          to="/notices"
          class="notice-preview"
          ><span class="notice-icon"><AppIcon name="bell" :size="16" /></span>
          <div>
            <h3>{{ notice.title }}</h3>
            <p>{{ plainText(notice.content) }}</p>
            <small
              >{{
                notice.created_at
                  ? new Date(notice.created_at * 1000).toLocaleDateString(
                      locale,
                    )
                  : t('workspace.latest')
              }}<span v-if="notice.tags?.length">{{
                notice.tags[0]
              }}</span></small
            >
          </div></RouterLink
        >
      </section>
    </div>
  </div>
</template>
<style scoped>
.dashboard {
  --rule: var(--border);
  --atlas-edge: #bfd1c8;
  --atlas-sea: #dfedee;
  --atlas-ink: #3c5548;
  min-width: 0;
}
[data-theme="dark"] .dashboard { --atlas-edge: #405852; --atlas-sea: #142d32; --atlas-ink: #c6d8ca; }
.dashboard .page-heading { margin-bottom: 20px; }
.page-heading h1 { margin: 0; }
.dashboard-error { margin: 12px 0; }
.dashboard-error a { margin-inline-start: 8px; }
.atlas { background: var(--atlas-sea); border: 1px solid var(--atlas-edge); border-radius: 20px; overflow: hidden; }
.connection-bar, .map-controls {
  position: relative;
  isolation: isolate;
  --glass-fill: rgba(248, 252, 247, .43);
  --glass-blur: 4px;
}
[data-theme="dark"] .connection-bar, [data-theme="dark"] .map-controls {
  --glass-fill: rgba(24, 40, 34, .54);
}
.connection-bar {
  display: inline-flex; align-items: center; gap: 18px; max-width: 100%;
  padding: 11px 12px 11px 15px; border: 1px solid var(--glass-edge); border-radius: 22px;
}
.connection-summary > div { min-width: 0; }
.connection-summary p { max-width: 37ch; }
.connection-summary { display: flex; gap: 13px; align-items: center; min-width: 0; }
.connection-mark { width: 39px; height: 39px; border: 1px solid var(--glass-edge); border-radius: 50%; background: var(--glass-fill); color: var(--atlas-ink); display: grid; place-items: center; flex: none; }
.connected .connection-mark { background: var(--green-soft); border-color: var(--green); color: var(--green); }
.connection-summary h2 { font-size: clamp(18px, 1.5vw, 22px); letter-spacing: -.03em; margin: 0; }
.connection-summary p { margin: 2px 0 0; font-size: 12px; line-height: 1.5; color: var(--muted); overflow-wrap: anywhere; }
.power-button { display: inline-flex; align-items: center; justify-content: center; flex: none; gap: 9px; min-height: 40px; padding: 8px 17px; border: 1px solid var(--primary); border-radius: 99px; background: var(--primary); color: var(--on-primary, white); font-weight: 600; }
.power-button:hover { background: var(--primary-hover); }
.map-heading { color: var(--atlas-ink); padding: 13px 20px 0; }
.map-heading, .map-heading h3, .map-heading > div { display: flex; align-items: center; gap: 8px; }
.map-heading { justify-content: space-between; gap: 12px; }
.map-heading h3 { margin: 0; font-size: 13px; font-weight: 650; }
.map-heading > div { gap: 9px; font-size: 11px; font-variant-numeric: tabular-nums; }
.map-heading > div span + span { border-inline-start: 1px solid var(--atlas-edge); padding-inline-start: 9px; }
.map-controls, .selected-node, .tunnel-mode, .mode-control, .outbound-switch { display: flex; align-items: center; }
.map-controls {
  width: fit-content; max-width: 100%; justify-content: center; flex-wrap: wrap; gap: 6px 14px;
  padding: 6px 8px 6px 15px; border: 1px solid var(--glass-edge); border-radius: 99px;
}
.selected-node { gap: 8px; min-width: 0; max-width: min(100%, 36ch); background: transparent; border: 0; padding: 6px 0; color: var(--text); font-weight: 600; }
.selected-node span { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.selected-node svg { flex: none; color: var(--green); }
.selected-node:hover { color: var(--primary); }
.tunnel-mode { gap: 5px; color: var(--muted); font-size: 12px; }
.mode-control { gap: 8px; border-inline-start: 1px solid var(--glass-edge); padding-inline-start: 12px; }
.mode-description { display: none; }
.mode-control > span { font-size: 11px; color: var(--muted); }
.outbound-switch {
  position: relative;
  display: grid;
  grid-template-columns: repeat(var(--mode-count), 1fr);
  max-inline-size: 100%;
  padding: 2px;
  border: 1px solid var(--glass-edge);
  border-radius: 99px;
  background: var(--glass-fill);
}
.outbound-lens-track { position: absolute; inset: 2px; pointer-events: none; }
.outbound-lens-track::before {
  content: "";
  position: absolute;
  box-sizing: border-box;
  inset-block: 0;
  inset-inline-start: calc(100% * var(--mode-index) / var(--mode-count));
  inline-size: calc(100% / var(--mode-count));
  border: 1px solid var(--glass-edge);
  border-radius: 99px;
  background: linear-gradient(150deg, var(--glass-sheen), transparent 64%), var(--green-soft);
  background-color: color-mix(in srgb, var(--green-soft) 78%, transparent);
  box-shadow: inset 0 1px 1px var(--glass-glint), 0 1px 3px #12271c25;
  transition: inset-inline-start 340ms cubic-bezier(.24, .86, .29, 1.08), transform 220ms cubic-bezier(.2, .85, .3, 1.22);
}
.outbound-switch button {
  position: relative;
  min-height: 32px;
  padding: 4px 12px;
  border: 0;
  border-radius: 99px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  touch-action: manipulation;
}
.outbound-switch button[aria-checked="true"] { color: var(--green); }
.outbound-switch button:focus-visible { outline: 2px solid var(--primary); outline-offset: -2px; }
.outbound-switch button[aria-disabled="true"] { cursor: progress; }
@media (prefers-reduced-motion: no-preference) {
  .outbound-switch:has(button:active[aria-disabled="false"]) .outbound-lens-track::before {
    transform: var(--outbound-press, scale(1.055, .91));
    transition-duration: 340ms, 85ms;
  }
}
@media (pointer: coarse) {
  .outbound-switch button { min-inline-size: 44px; min-block-size: 44px; }
}
@media (prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active) {
  .outbound-switch { --outbound-press: none; background: var(--glass-base); }
  .outbound-lens-track::before { background: var(--green-soft); border-color: var(--primary); box-shadow: none; transition: none; }
}
@media (forced-colors: active) {
  .outbound-lens-track::before { border-color: Highlight; }
  .outbound-switch button:focus-visible { outline-color: Highlight; }
}

.metrics { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); margin: 0; padding: 21px 0; border-bottom: 1px solid var(--rule); }
.metrics > div { padding: 0 clamp(10px, 2vw, 26px); border-inline-start: 1px solid var(--rule); min-width: 0; }
.metrics > div:first-child { border: 0; padding-inline-start: 0; }
.metrics dt { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: 12px; }
.metrics dt svg { color: var(--green); flex: none; }
.metrics dd, .chart-summary strong { color: var(--text); font: 600 clamp(22px, 1.9vw, 30px)/1.3 ui-monospace, "SFMono-Regular", Consolas, monospace; letter-spacing: -.055em; }
.metrics dd { margin: 5px 0 0; }
.metrics dd small { font: 11px/1.5 ui-monospace, monospace; letter-spacing: 0; color: var(--muted); white-space: nowrap; }
.metrics .warning { color: var(--warning); }
.dashboard-middle, .dashboard-bottom { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr); }
.dashboard-middle { border-bottom: 1px solid var(--rule); }
.dashboard .dashboard-middle > .panel, .dashboard .dashboard-bottom > .panel { padding: 22px 0; background: transparent; border: 0; border-radius: 0; box-shadow: none; }
.dashboard-middle > :first-child, .dashboard-bottom > :first-child { margin-inline-end: 22px; }
.dashboard .dashboard-middle > :nth-child(2), .dashboard .dashboard-bottom > :nth-child(2) { border-inline-start: 1px solid var(--rule); padding-inline-start: 22px; }
.dashboard .section-title { margin: 0 0 15px; }
.section-title h2 { font-size: 17px; }
.section-title h2 > span { font: 12px ui-monospace, monospace; color: var(--muted); margin-inline-start: 5px; }
.chart-period, .chart-summary, .plan-name p, .quota-hint, .quota-label, .chart-axis { font-size: 12px; color: var(--muted); }
.chart-period { display: flex; align-items: center; gap: 6px; }
.chart-summary { display: flex; align-items: baseline; gap: 10px; flex-wrap: wrap; margin-bottom: 10px; }
.chart-grid { position: relative; }
.chart-placeholder { position: absolute; top: 55%; width: 100%; text-align: center; font-size: 12px; color: var(--muted); pointer-events: none; }
.chart-axis { display: flex; justify-content: space-between; font: 10px/1.5 ui-monospace, monospace; margin-top: 3px; }
.plan-panel .badge { background: var(--green-soft); color: var(--green); border-radius: 3px; }
.plan-name h3 { font-size: 20px; margin: 0 0 2px; }
.plan-name p { margin-bottom: 17px; }
.quota-label { display: flex; gap: 8px; justify-content: space-between; margin-bottom: 6px; }
.quota-label strong { font-weight: 600; color: var(--text); }
.quota-label small { color: var(--muted); font-weight: 400; }
.quota-track { background: var(--border); height: 5px; }
.quota-track i { display: block; height: 100%; background: var(--green); }
.quota-hint { margin: 6px 0 12px; }
.plan-cta { font-weight: 600; }
.dashboard > .network-diagnostics { margin-top: 18px; }
.recommended-node, .notice-preview { min-width: 0; width: 100%; border: 0; border-top: 1px solid var(--rule); display: flex; align-items: center; gap: 12px; padding: 12px 0; background: transparent; text-align: start; color: var(--text); }
.recommended-node:hover, .notice-preview:hover { color: var(--primary); }
.route-icon, .notice-icon { display: grid; place-items: center; flex: none; color: var(--muted); }
.recommended-node.selected .route-icon { color: var(--green); }
.recommended-node > div, .notice-preview > div { min-width: 0; flex: 1; }
.recommended-node strong, .notice-preview h3 { display: block; margin: 0; font-size: 13px; font-weight: 600; overflow-wrap: anywhere; }
.recommended-node small, .notice-preview p, .notice-preview small, .node-delay, .node-selected { font-size: 11px; color: var(--muted); }
.notice-preview p { margin: 2px 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.notice-preview small > span { margin-inline-start: 8px; }
.node-delay, .node-selected { color: var(--green); display: inline-flex; align-items: center; gap: 4px; }
.empty-state.compact { padding: 18px 8px; }
.empty-state.compact p { margin: 6px auto; }
@media (max-width: 960px) {
  .metrics dd { font-size: 22px; }
  .map-controls { gap: 8px 12px; }
  .mode-control { gap: 6px; }
  .outbound-switch button { padding-inline: 8px; }
}
@media (max-width: 640px) {
  .connection-bar { width: 100%; justify-content: space-between; gap: 8px; padding: 8px 10px 8px 12px; border-radius: 18px; }
  .connection-mark { display: none; }
  .power-button { padding: 7px 11px; }
  .map-controls { width: 100%; justify-content: space-between; padding: 8px 11px; border-radius: 18px; }
  .mode-control { width: 100%; justify-content: space-between; border: 0; padding: 0; }
  .mode-description { display: block; width: 100%; margin: 0; font-size: 11px; color: var(--muted); }
  .tunnel-mode { margin-inline-start: auto; }
  .map-heading { padding: 8px 10px 0; }
  .metrics { grid-template-columns: repeat(2, minmax(0, 1fr)); padding: 6px 0; }
  .metrics > div { padding: 10px 12px; }
  .metrics > div:nth-child(odd) { border: 0; padding-inline-start: 0; }
  .dashboard-middle, .dashboard-bottom { grid-template-columns: minmax(0, 1fr); }
  .dashboard-middle > :first-child, .dashboard-bottom > :first-child { margin: 0; }
  .dashboard .dashboard-middle > :nth-child(2), .dashboard .dashboard-bottom > :nth-child(2) { border-inline-start: 0; border-top: 1px solid var(--rule); padding-inline-start: 0; }
}
</style>
