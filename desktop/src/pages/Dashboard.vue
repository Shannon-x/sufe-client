<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import AppIcon from "@/components/AppIcon.vue";
import NetworkMap from "@/components/NetworkMap.vue";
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
  message = useMessage(),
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
const outboundHint = computed(
  () => outboundOptions.value.find((o) => o.value === conn.outboundMode)?.hint ?? "",
);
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
  const buttons = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('button')];
  const index = buttons.indexOf(event.target as HTMLButtonElement);
  if (index < 0 || outboundBusy.value || conn.isBusy) return;
  let next = event.key === "Home" ? 0 : buttons.length - 1;
  if (event.key.startsWith("Arrow")) {
    const backward = event.key === "ArrowLeft" || event.key === "ArrowUp";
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
    <section class="connection-hero" :class="{ connected: conn.isConnected }">
      <div class="hero-info">
        <span class="hero-kicker"><i class="status-dot" />{{ t("workspace.connectionStatus") }}</span>
        <h2 aria-live="polite">{{ stateLabel }}</h2>
        <p>{{ stateDescription }}</p>
        <button class="power-button" :disabled="actionBusy || outboundBusy || conn.isBusy || (loading && !auth.subscribe && !conn.isConnected)"
          @click="toggleConnection">
          <AppIcon :name="conn.isBusy ? 'refresh' : 'power'" :size="19" :class="{ spin: conn.isBusy }" />
          {{ actionLabel }}
        </button>
        <div class="hero-controls">
          <button class="selected-node" @click="router.push('/nodes')">
            <AppIcon name="globe" :size="15" /><span>{{ selected }}</span
            ><AppIcon name="chevron" :size="13" />
          </button>
          <div class="outbound-switch" role="radiogroup" :aria-label="t('workspace.outboundMode')" @keydown="navigateModes">
            <button
              v-for="option in outboundOptions"
              :key="option.value"
              role="radio"
              :tabindex="conn.outboundMode === option.value ? 0 : -1"
              :aria-checked="conn.outboundMode === option.value"
              :class="{ active: conn.outboundMode === option.value }"
              :aria-disabled="actionBusy || outboundBusy || conn.isBusy"
              :title="option.hint"
              @click="changeOutbound(option.value)"
            >
              {{ option.label }}
            </button>
          </div>
        </div>
        <p class="outbound-hint">{{ outboundHint }}</p>
      </div>
      <div class="hero-map">
        <div class="hero-map-heading">
          <span>{{ t("workspace.nodeMap") }}</span
          ><span class="hero-chip"
            ><AppIcon name="shield" :size="12" />{{
              conn.currentMode === "tun" ? t('workspace.tun') : t('workspace.proxy')
            }}</span
          >
        </div>
        <NetworkMap :selected="selected" :connected="conn.isConnected" />
        <div class="map-footer">
          <span><i class="status-dot" />{{ t("workspace.routeCount", { count: nodes.raw.length }) }}</span
          ><span>{{ t("workspace.regionCount", { count: nodes.countries.length }) }}</span>
        </div>
      </div>
    </section>
    <div v-if="conn.wasDowngraded" class="info-note dashboard-error">
      {{ t('workspace.fallback') }}
    </div>
    <section class="stat-grid" :aria-label="t('workspace.metrics')">
      <div class="stat-card">
        <span class="stat-icon purple"><AppIcon name="down" :size="19" /></span>
        <div>
          <span class="stat-label">{{ t('workspace.downSpeed') }}</span
          ><strong>{{ bytes(conn.traffic.down) }}<small>/s</small></strong>
        </div>

      </div>
      <div class="stat-card">
        <span class="stat-icon blue"><AppIcon name="up" :size="19" /></span>
        <div>
          <span class="stat-label">{{ t('workspace.upSpeed') }}</span
          ><strong>{{ bytes(conn.traffic.up) }}<small>/s</small></strong>
        </div>

      </div>
      <div class="stat-card">
        <span class="stat-icon orange"
          ><AppIcon name="activity" :size="19"
        /></span>
        <div>
          <span class="stat-label">{{ t('workspace.remainingData') }}</span
          ><strong
            >{{ bytes(remaining)
            }}<small>/ {{ bytes(total, 0) }}</small></strong
          >
        </div>
      </div>
      <div class="stat-card">
        <span class="stat-icon green"><AppIcon name="clock" :size="19" /></span>
        <div>
          <span class="stat-label">{{ t('workspace.timeLeft') }}</span
          ><strong
            >{{ auth.subscribe?.plan_id ? (days ?? t('workspace.lifetime')) : "—"
            }}<small v-if="days !== null">{{ t('workspace.day') }}</small></strong
          >
        </div>
        <span v-if="days !== null && days > 0 && days <= 7" class="stat-trend warning"
          >{{ t('workspace.expiring') }}</span
        >
      </div>
    </section>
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
          <span class="plan-gem"><AppIcon name="lightning" :size="26" /></span>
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
          class="button soft plan-cta"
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
          @click="selectNode(node.name)"
        >
          <span class="country-flag">{{ node.geo?.flag || "◎" }}</span>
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
.dashboard-middle > *,
.dashboard-bottom > * {
  min-width: 0;
}
.dashboard > .network-diagnostics { margin-top: 20px; }
.dashboard-error { margin-bottom: 18px; }
.dashboard-error a { margin-inline-start: 12px; }
.connection-hero {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: clamp(22px, 3vw, 48px);
  padding: clamp(24px, 3vw, 42px);
  border-radius: 20px;
  background: linear-gradient(115deg, #26283f, #343453 60%, #49416c);
  color: #fff;
  box-shadow: var(--shadow);
}
.hero-info { min-width: 0; }
.hero-info h2 { margin: 10px 0 4px; font-size: clamp(26px, 2.5vw, 38px); letter-spacing: -.035em; }
.hero-info > p { color: #d2d0e6; margin: 0 0 18px; font-size: 13px; font-variant-numeric: tabular-nums; }
.hero-kicker, .hero-map-heading, .map-footer, .hero-chip, .map-footer span { display: flex; align-items: center; gap: 7px; }
.hero-kicker, .hero-map-heading { font-size: 12px; font-weight: 550; color: #e5e2f1; }
.hero-kicker .status-dot { background: #b4accb; }
.connected .hero-kicker .status-dot { background: #7eeac6; }
.power-button, .selected-node, .outbound-switch button { display: inline-flex; align-items: center; justify-content: center; gap: 8px; border-radius: 8px; }
.power-button { border: 0; background: #f1eeff; color: #31294c; font-weight: 650; min-height: 42px; padding: 8px 18px; }
.power-button:hover { background: white; }
.connected .power-button { background: #cef6e8; color: #185e49; }
.hero-controls { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 20px; }
.selected-node, .outbound-switch { background: #ffffff0b; border: 1px solid #ffffff40; color: #eeedfb; }
.selected-node { padding: 7px 10px; max-width: 100%; font-size: 12px; }
.selected-node span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.selected-node svg { flex-shrink: 0; }
.selected-node:hover { background: #ffffff1f; }
.outbound-switch { display: inline-flex; padding: 3px; border-radius: 8px; }
.outbound-switch button { background: none; border: 0; font-size: 12px; padding: 5px 11px; border-radius: 5px; color: #e0ddee; }
.outbound-switch button[aria-disabled="true"] { opacity: .6; cursor: progress; }
.outbound-switch button.active { background: #ddd8fa; color: #352e54; font-weight: 650; }
.hero-info > .outbound-hint { color: #c9c5dd; font-size: 12px; margin: 10px 0 0; }
.connection-hero button:focus-visible { outline-color: white; }
.hero-map { border-left: 1px solid #ffffff24; padding-left: clamp(20px, 2vw, 36px); min-width: 0; display: flex; flex-direction: column; justify-content: space-between; }
.hero-map-heading, .map-footer { justify-content: space-between; flex-wrap: wrap; }
.hero-chip { color: #e3def7; font-size: 11px; border-radius: 12px; border: 1px solid #ffffff38; padding: 2px 8px; }
.hero-map :deep(.network-map) { flex: 1; min-height: 130px; }
.map-footer { color: #d3d0e0; font-size: 11px; }
.stat-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 15px;
  margin: 20px 0;
}
.stat-card {
  display: flex;
  align-items: center;
  padding: 19px 16px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface);
  gap: 12px;
  position: relative;
  min-width: 0;
}
.stat-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 37px;
  height: 37px;
  border-radius: 11px;
  flex-shrink: 0;
}
.purple {
  color: #a08ce0;
  background: #f1edfc;
}
.blue {
  color: #7b9bdb;
  background: #edf3ff;
}
.orange {
  color: #d5a674;
  background: #fcf2e8;
}
.green {
  color: #64b59e;
  background: #eaf7f0;
}
.stat-label {
  display: block;
  font-size: 10px;
  color: var(--muted);
  margin-bottom: 5px;
}
.stat-card strong {
  font-size: 19px;
  font-weight: 650;
  letter-spacing: -0.6px;
  white-space: nowrap;
}
.stat-card small {
  font-size: 9px;
  color: var(--muted);
  font-weight: 400;
  margin-left: 5px;
  letter-spacing: 0;
}
.stat-trend {
  position: absolute;
  right: 11px;
  top: 12px;
  color: #b4b3c1;
  font-size: 8px;
}
.stat-trend.warning {
  color: #d39855;
}
.dashboard-middle {
  display: grid;
  grid-template-columns: 1.45fr 1fr;
  gap: 20px;
}
.chart-period {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 10px;
  color: var(--muted);
}
.chart-period i {
  width: 4px;
  height: 4px;
  background: #9c89d9;
}
.chart-summary {
  display: flex;
  gap: 12px;
  align-items: baseline;
  margin-bottom: 8px;
}
.chart-summary strong {
  font-size: 24px;
  font-weight: 600;
  letter-spacing: -0.8px;
}
.chart-summary > span {
  font-size: 10px;
  color: var(--muted);
}
.chart-grid {
  position: relative;
  background: repeating-linear-gradient(
    to top,
    transparent,
    transparent 32px,
    var(--border) 33px,
    var(--border) 34px
  );
  height: 135px;
}
.chart-grid :deep(.traffic-chart) {
  padding-top: 3px;
  gap: 8px;
}
.chart-grid :deep(.legend) {
  font-size: 9px;
  justify-content: flex-end;
  color: var(--muted);
}
.chart-grid :deep(.canvas) {
  height: 95px;
}
.chart-placeholder {
  position: absolute;
  inset: 45px 0 0;
  display: flex;
  justify-content: center;
  align-items: center;
  font-size: 10px;
  color: var(--muted);
}
.chart-axis {
  display: flex;
  justify-content: space-between;
  font-size: 8px;
  color: #b3b4c2;
  margin-top: 11px;
}
.plan-name {
  display: flex;
  gap: 12px;
  align-items: center;
  margin-bottom: 24px;
}
.plan-gem {
  width: 47px;
  height: 47px;
  background: var(--lavender);
  color: var(--primary);
  border-radius: 13px;
  display: flex;
  align-items: center;
  justify-content: center;
}
.plan-name h3 {
  font-size: 17px;
  letter-spacing: -0.4px;
  margin: 0 0 3px;
}
.plan-name p {
  font-size: 10px;
  color: var(--muted);
  margin: 0;
}
.quota-label {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 10px;
  color: var(--muted);
  margin-bottom: 8px;
}
.quota-label strong {
  font-size: 11px;
  color: var(--text);
  font-weight: 550;
}
.quota-label small {
  font-size: 10px;
  color: var(--muted);
  font-weight: 400;
}
.quota-track {
  height: 6px;
  background: var(--lavender);
  border-radius: 6px;
  overflow: hidden;
}
.quota-track > i {
  display: block;
  height: 100%;
  border-radius: 6px;
  background: #a491ea;
}
.quota-hint {
  font-size: 9px;
  color: var(--muted);
  margin-top: 9px;
}
.plan-cta {
  display: flex;
  margin-top: 20px;
  padding: 10px;
  font-size: 11px;
  justify-content: space-between;
}
.dashboard-bottom {
  display: grid;
  grid-template-columns: 1.1fr 1fr;
  gap: 20px;
  margin-top: 20px;
}
.recommended-panel .section-title,
.notice-panel .section-title {
  margin-bottom: 14px;
}
.section-title h2 > span {
  font-size: 10px;
  display: inline-flex;
  vertical-align: middle;
  background: var(--surface-soft);
  color: var(--muted);
  border: 1px solid var(--border);
  padding: 0 6px;
  border-radius: 4px;
  margin-left: 6px;
  font-weight: 400;
}
.recommended-node {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 13px 4px;
  background: none;
  border: 0;
  border-bottom: 1px solid var(--border);
  text-align: left;
}
.recommended-node:last-child {
  border-bottom: 0;
  padding-bottom: 2px;
}
.recommended-node:hover {
  background: var(--surface-soft);
}
.country-flag {
  width: 32px;
  height: 32px;
  background: var(--surface-soft);
  border: 1px solid var(--border);
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 20px;
  overflow: hidden;
  flex-shrink: 0;
}
.recommended-node > div {
  min-width: 0;
  flex: 1;
}
.recommended-node strong {
  font-size: 11px;
  font-weight: 550;
  display: block;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.recommended-node small {
  font-size: 8px;
  color: var(--muted);
  display: block;
  margin-top: 3px;
}
.recommended-node > svg {
  color: var(--muted);
}
.node-delay {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 9px;
  color: var(--green);
}
.node-selected {
  font-size: 9px;
  color: var(--primary);
  background: var(--lavender);
  border-radius: 4px;
  padding: 3px 6px;
}
.notice-preview {
  display: flex;
  gap: 12px;
  padding: 12px 0;
  border-bottom: 1px solid var(--border);
  color: var(--text);
}
.notice-preview:last-child {
  border: 0;
}
.notice-icon {
  height: 31px;
  width: 31px;
  border-radius: 9px;
  background: var(--surface-soft);
  color: #aaa2c3;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.notice-preview > div {
  min-width: 0;
}
.notice-preview h3 {
  font-size: 11px;
  font-weight: 550;
  margin: 0 0 4px;
}
.notice-preview p {
  font-size: 10px;
  color: var(--muted);
  margin: 0 0 7px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.notice-preview small {
  font-size: 8px;
  color: #adafbe;
  display: flex;
  gap: 10px;
  align-items: center;
}
.notice-preview small > span {
  background: var(--surface-soft);
  padding: 1px 4px;
  border-radius: 3px;
}
.empty-state.compact {
  padding: 25px 8px;
}
.empty-state.compact p {
  font-size: 11px;
  margin: 10px 0 0;
}
@media (max-width: 1200px) {
  .stat-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .dashboard-middle, .dashboard-bottom { gap: 14px; }
}
@media (max-width: 980px) {
  .connection-hero { grid-template-columns: minmax(0, 1fr) minmax(0, .8fr); }
  .dashboard-middle { grid-template-columns: minmax(0, 1fr); }
}
@media (max-width: 620px) {
  .connection-hero { grid-template-columns: minmax(0, 1fr); gap: 18px; padding: 22px; }
  .hero-map { padding: 12px 0 0; border: 0; border-top: 1px solid #ffffff28; }
  .hero-map-heading { align-items: center; }
  .hero-map :deep(.network-map) { display: none; }
  .map-footer { margin-top: 6px; }
  .dashboard-bottom { grid-template-columns: minmax(0, 1fr); }
  .stat-grid { gap: 10px; margin: 14px 0; }
  .stat-card { padding: 14px 12px; gap: 8px; align-items: flex-start; flex-wrap: wrap; }
}
.stat-card strong { white-space: normal; font-variant-numeric: tabular-nums; }
.stat-card > div { min-width: 0; }
.stat-card small { display: inline-block; }
.stat-label, .chart-period, .recommended-node small, .notice-preview p { font-size: 12px; }
.recommended-node strong, .notice-preview h3 { font-size: 13px; }
.chart-axis, .notice-preview small { font-size: 10px; color: var(--muted); }
@media (max-width: 400px) {
  .stat-card { flex-direction: column; }
  .stat-trend.warning { position: static; }
}
</style>
