<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import AppIcon from "@/components/AppIcon.vue";
import NodeMap from "@/components/NodeMap.vue";
import { useAuthStore } from "@/stores/auth";
import { useConnectionStore } from "@/stores/connection";
import { useNodesStore } from "@/stores/nodes";
import { useNodePreferences } from "@/stores/nodePreferences";
import { usePlanStore } from "@/stores/plan";
import { useFeaturesStore } from "@/stores/features";
import { api } from "@/api";
import { bytes, duration, plainText } from "@/utils/format";
import { formatError } from "@/utils/error";
import { placeName } from "@/utils/geo";
import type { Notice, OutboundMode } from "@/types";
const auth = useAuthStore(),
  conn = useConnectionStore(),
  nodes = useNodesStore(),
  prefs = useNodePreferences(),
  plans = usePlanStore(),
  features = useFeaturesStore();
const router = useRouter(),
  { t, locale } = useI18n();
const needsPlan = computed(() => !conn.isConnected && !conn.isBusy && !canConnect.value);
const loading = ref(false),
  actionBusy = ref(false),
  outboundBusy = ref(false),
  error = ref(""),
  notices = ref<Notice[]>([]),
  now = ref(Date.now());
let timer: number | undefined;
const used = computed(
  () => (auth.subscribe?.u || 0) + (auth.subscribe?.d || 0),
);
const total = computed(() => auth.subscribe?.transfer_enable || 0);
const remaining = computed(() => Math.max(0, total.value - used.value));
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
  if (conn.isConnected) return t("workspace.connectedDetail");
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
const outboundHint = computed(() => outboundOptions.value.find(option => option.value === conn.outboundMode)?.hint ?? "");
const selectedNode = computed(() => nodes.sidebarNodes.find(node => node.name === selected.value));
const selectedPlace = computed(() => {
  const geo = selectedNode.value?.geo;
  return geo ? placeName(geo, locale.value) : "";
});
const selectedDetail = computed(() => {
  const node = selectedNode.value;
  if (!node) return t("workspace.chooseNode");
  const delay = prefs.latency[node.name];
  return [delay ? t("workspace.delay", { ms: delay }) : selectedPlace.value || t("workspace.worldwide"), node.kind.toUpperCase()].join(" · ");
});
const greeting = computed(() => {
  const hour = new Date(now.value).getHours();
  const part = hour < 5 ? "evening" : hour < 11 ? "morning" : hour < 13 ? "noon" : hour < 18 ? "afternoon" : "evening";
  const name = auth.session?.email?.split("@")[0];
  return name ? t("workspace.greetName", { greeting: t("workspace." + part), name }) : t("workspace." + part);
});
const headline = computed(() =>
  conn.isConnected ? t("workspace.protectedLine") : conn.isBusy ? t("workspace.connectingTitle") : canConnect.value ? t("workspace.readyLine") : "",
);
// "3.2 MB" becomes a large figure and a small unit.
function figure(value: number, decimals = 1) {
  const [amount, unit] = bytes(value, decimals).split(" ");
  return { amount, unit };
}
const speedDown = computed(() => figure(conn.traffic.down)), speedUp = computed(() => figure(conn.traffic.up));
const left = computed(() => figure(remaining.value));
const notice = computed(() => notices.value[0]);
function noticeDate(seconds: number | null) {
  return seconds ? new Date(seconds * 1000).toLocaleDateString(locale.value, { month: "short", day: "numeric" }) : "";
}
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
      notices.value = (await api.fetchNotices()).slice(0, 1);
    } catch {
      notices.value = [];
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
// A dot on the map stands for every line in that place. Picking it selects
// the quickest one measured so far, or the first when none has been tested.
function selectStation(id: string) {
  const [best] = nodes.sidebarNodes
    .filter(node => node.geo?.label === id)
    .sort((a, b) => (prefs.latency[a.name] || Infinity) - (prefs.latency[b.name] || Infinity));
  if (best && best.name !== selected.value) void selectNode(best.name);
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
        <h1>{{ greeting }}</h1>
        <p v-if="headline">{{ headline }}</p>
      </div>
      <button class="icon-button" :disabled="loading" :title="t('workspace.refresh')" :aria-label="t('workspace.refresh')" @click="refresh">
        <AppIcon name="refresh" :size="18" :class="{ spin: loading }" />
      </button>
    </div>
    <div v-if="error" class="error-note dashboard-note" role="alert">
      {{ error }} <RouterLink to="/logs">{{ t('workspace.viewLogs') }}</RouterLink>
    </div>
    <div class="hero">
      <section class="panel connect" :class="{ on: conn.isConnected, busy: conn.isBusy }" aria-labelledby="connection-title">
        <div class="connect-top">
          <span class="tunnel-mode"><AppIcon name="shield" :size="15" />{{ conn.currentMode === "tun" ? t('workspace.tun') : t('workspace.proxy') }}</span>
          <span v-if="conn.isConnected" class="uptime">{{ uptime }}</span>
        </div>
        <div class="orb-stage">
        <button
          class="power-button"
          :class="{ muted: needsPlan }"
          :title="needsPlan ? undefined : actionLabel"
          :aria-label="needsPlan ? undefined : actionLabel"
          :aria-hidden="needsPlan || undefined"
          :tabindex="needsPlan ? -1 : undefined"
          :disabled="actionBusy || outboundBusy || conn.isBusy || (loading && !auth.subscribe && !conn.isConnected)"
          @click="toggleConnection"
        >
          <AppIcon :name="conn.isBusy ? 'refresh' : 'power'" :size="46" :class="{ spin: conn.isBusy }" />
        </button>
        </div>
        <h2 id="connection-title">{{ stateLabel }}</h2>
        <p class="connect-detail">{{ stateDescription }}</p>
        <button v-if="needsPlan" class="button primary plan-action" @click="toggleConnection">{{ actionLabel }}</button>
        <button class="selected-node" @click="router.push('/nodes')">
          <span class="flag" aria-hidden="true">{{ selectedNode?.geo?.flag ?? "🌐" }}</span>
          <span class="node-copy">
            <strong>{{ selected }}</strong>
            <small>{{ selectedDetail }}</small>
          </span>
          <AppIcon name="chevron" :size="18" />
        </button>
        <span id="mode-label" class="sr-only">{{ t('workspace.outboundMode') }}</span>
        <div class="outbound-switch" role="radiogroup" aria-labelledby="mode-label" aria-describedby="mode-description" @keydown="navigateModes">
          <button v-for="option in outboundOptions" :key="option.value" role="radio"
            :tabindex="conn.outboundMode === option.value ? 0 : -1"
            :aria-checked="conn.outboundMode === option.value"
            :aria-disabled="actionBusy || outboundBusy || conn.isBusy" :title="option.hint"
            @click="changeOutbound(option.value)">{{ option.label }}</button>
        </div>
        <p id="mode-description" class="sr-only">{{ outboundHint }}</p>
      </section>
      <section class="panel map-card" :aria-label="t('workspace.nodeMap')">
        <NodeMap :selected="selected" :connected="conn.isConnected" @select="selectStation">
          <div class="map-float map-count">
            <AppIcon name="pin" :size="16" />
            <span>{{ t('workspace.routeCount', { count: nodes.raw.length }) }} · {{ t('workspace.regionCount', { count: nodes.countries.length }) }}</span>
          </div>
          <div v-if="conn.isConnected && selectedPlace" class="map-float map-route">
            <span class="flag" aria-hidden="true">{{ selectedNode?.geo?.flag }}</span>
            <span>{{ t('workspace.currentRoute') }} <b>{{ selectedPlace }}</b></span>
          </div>
        </NodeMap>
      </section>
    </div>
    <div v-if="conn.wasDowngraded" class="info-note dashboard-note">
      {{ t('workspace.fallback') }}
    </div>
    <dl class="metrics" :aria-label="t('workspace.metrics')">
      <div class="panel">
        <span class="tint coral"><AppIcon name="down" :size="20" /></span>
        <div>
          <dt>{{ t('workspace.downSpeed') }}</dt>
          <dd>{{ speedDown.amount }}<small>{{ speedDown.unit }}/s</small></dd>
        </div>
      </div>
      <div class="panel">
        <span class="tint butter"><AppIcon name="up" :size="20" /></span>
        <div>
          <dt>{{ t('workspace.upSpeed') }}</dt>
          <dd>{{ speedUp.amount }}<small>{{ speedUp.unit }}/s</small></dd>
        </div>
      </div>
      <div class="panel">
        <span class="tint sage"><AppIcon name="data" :size="20" /></span>
        <div>
          <dt>{{ t('workspace.remainingData') }}</dt>
          <dd v-if="total">{{ left.amount }}<small>{{ left.unit }}</small></dd>
          <dd v-else>—</dd>
        </div>
      </div>
      <div class="panel">
        <span class="tint sky"><AppIcon name="clock" :size="20" /></span>
        <div>
          <dt>{{ t('workspace.timeLeft') }}</dt>
          <dd>{{ auth.subscribe?.plan_id ? (days ?? t('workspace.lifetime')) : "—" }}<small v-if="days !== null">{{ t('workspace.day') }}</small>
            <small v-if="days !== null && days > 0 && days <= 7" class="warning">{{ t('workspace.expiring') }}</small>
          </dd>
        </div>
      </div>
    </dl>
    <RouterLink v-if="features.enabled('notice') && notice" to="/notices" class="panel notice-strip">
      <span class="tint butter small"><AppIcon name="speaker" :size="17" /></span>
      <span class="notice-copy"><b>{{ notice.title }}</b>{{ plainText(notice.content) }}</span>
      <small>{{ noticeDate(notice.created_at) }}</small>
      <AppIcon name="chevron" :size="17" />
    </RouterLink>
  </div>
</template>
<style scoped>
.dashboard {
  --orb-off: radial-gradient(circle at 34% 28%, #fff, #fbf3e8 60%, #f3e7d6);
  --orb-off-shadow: 0 0 0 10px rgba(238, 130, 98, 0.07), 0 18px 30px -16px rgba(128, 82, 48, 0.5), 0 2px 0 #fff inset;
  --glow-on: rgba(249, 190, 143, 0.42);
  display: flex;
  flex-direction: column;
  gap: 16px;
}
html[data-theme="dark"] .dashboard {
  --orb-off: radial-gradient(circle at 34% 28%, #4b3e37, #3a302b 60%, #2f2723);
  --orb-off-shadow: 0 0 0 10px rgba(238, 130, 98, 0.06), 0 18px 30px -16px rgba(0, 0, 0, 0.8), 0 1px 0 rgba(255, 255, 255, 0.08) inset;
  --glow-on: rgba(238, 130, 98, 0.2);
}
.page-heading {
  margin-bottom: 0;
}
.dashboard-note {
  margin: 0;
}
.hero {
  display: grid;
  grid-template-columns: minmax(300px, 330px) minmax(0, 1fr);
  gap: 16px;
  flex: 1 1 auto;
  min-height: 410px;
  max-height: 640px;
}
.connect {
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 18px;
  overflow: hidden;
  text-align: center;
}
/* The button sits in the middle of whatever room the card has, with a soft
   glow behind it: warm when connected, barely there when not. */
.orb-stage {
  position: relative;
  display: grid;
  place-items: center;
  margin: auto 0 22px;
  padding-top: 26px;
}
.orb-stage::before {
  content: "";
  position: absolute;
  z-index: -1;
  left: 50%;
  bottom: 70px;
  width: 440px;
  height: 440px;
  translate: -50% 50%;
  border-radius: 50%;
  background: radial-gradient(closest-side, var(--sunken), transparent 70%);
  pointer-events: none;
}
.on .orb-stage::before {
  background: radial-gradient(closest-side, var(--glow-on), transparent 70%);
}
.connect-top {
  align-self: stretch;
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 28px;
}
.tunnel-mode {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 11px;
  border-radius: 999px;
  background: var(--sunken);
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 600;
}
.uptime {
  color: var(--muted);
  font-size: 13px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
.power-button {
  display: grid;
  place-items: center;
  flex: none;
  width: 140px;
  height: 140px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: var(--orb-off);
  color: var(--primary);
  box-shadow: var(--orb-off-shadow);
  transition: transform 160ms ease, box-shadow 300ms ease;
}
.power-button:hover:enabled {
  transform: scale(1.03);
}
.power-button:active:enabled {
  transform: scale(0.97);
}
.power-button:disabled {
  opacity: 0.7;
}
.busy .power-button:disabled {
  opacity: 1;
}
.power-button.muted {
  color: var(--faint);
}
.on .power-button {
  background:
    radial-gradient(circle at 30% 18%, rgba(255, 226, 200, 0.55), rgba(255, 226, 200, 0) 42%),
    linear-gradient(180deg, #ec7c5a, #d85835);
  color: #fff;
  box-shadow:
    0 0 0 10px rgba(238, 130, 98, 0.13),
    0 0 0 22px rgba(238, 130, 98, 0.07),
    0 22px 34px -14px rgba(214, 100, 62, 0.75),
    0 2px 0 rgba(255, 255, 255, 0.5) inset;
}
.power-button:focus-visible {
  outline-offset: 6px;
}
.connect h2 {
  margin: 0;
  font-size: 19px;
  font-weight: 750;
}
.connect-detail {
  max-width: 100%;
  margin: 2px 0 16px;
  color: var(--muted);
  font-size: 12.5px;
  overflow-wrap: anywhere;
}
.plan-action {
  margin: -4px 0 16px;
}
.selected-node {
  align-self: stretch;
  display: flex;
  align-items: center;
  gap: 11px;
  margin-top: auto;
  padding: 10px 12px;
  border: 0;
  border-radius: var(--r-md);
  background: var(--sunken);
  text-align: left;
  transition: background-color 140ms ease;
}
.selected-node:hover {
  background: var(--accent-soft);
}
.selected-node > svg {
  flex: none;
  color: var(--faint);
}
.flag {
  display: grid;
  place-items: center;
  flex: none;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  background: var(--surface);
  box-shadow: 0 4px 10px -6px rgba(128, 82, 48, 0.5);
  font-size: 18px;
  line-height: 1;
}
.node-copy {
  flex: 1;
  min-width: 0;
  line-height: 1.3;
}
.node-copy strong,
.node-copy small {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.node-copy strong {
  font-weight: 650;
}
.node-copy small {
  color: var(--muted);
  font-size: 12px;
}
.outbound-switch {
  align-self: stretch;
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  margin-top: 10px;
  padding: 4px;
  border-radius: 14px;
  background: var(--sunken);
}
.outbound-switch button {
  min-height: 32px;
  padding: 0 6px;
  border: 0;
  border-radius: 10px;
  background: none;
  color: var(--muted);
  font-size: 13px;
  font-weight: 600;
  transition: background-color 140ms ease, color 140ms ease;
}
.outbound-switch button[aria-checked="true"] {
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow-raised);
}
.outbound-switch button[aria-disabled="true"] {
  cursor: progress;
}
.map-card {
  display: grid;
  padding: 0;
  overflow: hidden;
  min-height: 280px;
}
.map-float {
  position: absolute;
  left: 14px;
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: calc(100% - 28px);
  border-radius: 999px;
  background: var(--float);
  color: var(--muted);
  box-shadow: var(--shadow-float);
  backdrop-filter: blur(10px);
  font-size: 12.5px;
  font-weight: 600;
}
.map-count {
  top: 14px;
  height: 34px;
  padding: 0 13px;
}
.map-count svg {
  flex: none;
  color: var(--primary);
}
.map-route {
  bottom: 14px;
  height: 40px;
  padding: 0 14px 0 6px;
}
.map-route b {
  color: var(--text);
  font-weight: 650;
}
.map-route .flag {
  width: 28px;
  height: 28px;
  background: var(--sunken);
  box-shadow: none;
  font-size: 15px;
}
.metrics {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 16px;
  margin: 0;
}
.metrics > .panel {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
  padding: 14px 16px;
  border-radius: 20px;
}
.metrics > .panel > div {
  min-width: 0;
  line-height: 1.25;
}
.tint {
  display: grid;
  place-items: center;
  flex: none;
  width: 40px;
  height: 40px;
  border-radius: 14px;
}
.tint.small {
  width: 32px;
  height: 32px;
  border-radius: 11px;
}
.tint.coral {
  background: var(--accent-soft);
  color: var(--primary);
}
.tint.butter {
  background: var(--warning-soft);
  color: var(--warning);
}
.tint.sage {
  background: var(--green-soft);
  color: var(--green);
}
.tint.sky {
  background: var(--sky-soft);
  color: var(--sky);
}
.metrics dt {
  color: var(--muted);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.metrics dd {
  margin: 0;
  font-size: 19px;
  font-weight: 750;
  letter-spacing: -0.01em;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.metrics dd small {
  margin-left: 3px;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0;
}
.metrics dd small.warning {
  margin-left: 6px;
  color: var(--warning);
}
.notice-strip {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 50px;
  padding: 9px 16px;
  border-radius: 18px;
  color: var(--text);
  transition: transform 140ms ease;
}
.notice-strip:hover {
  transform: translateY(-1px);
}
.notice-copy {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.notice-copy b {
  margin-right: 12px;
  font-weight: 650;
}
.notice-strip small {
  flex: none;
  color: var(--muted);
  font-size: 12px;
}
.notice-strip > svg {
  flex: none;
  color: var(--faint);
}
@media (max-width: 980px) {
  .metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 760px) {
  .hero {
    grid-template-columns: minmax(0, 1fr);
    flex: none;
    min-height: 0;
    max-height: none;
  }
  .selected-node {
    margin-top: 22px;
  }
  .map-card {
    height: 300px;
  }
  .metrics {
    gap: 12px;
  }
  .metrics > .panel {
    padding: 12px;
  }
  .notice-strip small {
    display: none;
  }
}
@media (max-width: 380px) {
  .metrics dd {
    font-size: 17px;
  }
  .tint {
    width: 34px;
    height: 34px;
    border-radius: 12px;
  }
}
@media (forced-colors: active) {
  .power-button,
  .selected-node,
  .outbound-switch,
  .map-float {
    border: 1px solid CanvasText;
  }
  .outbound-switch button[aria-checked="true"] {
    outline: 2px solid Highlight;
    outline-offset: -2px;
  }
}
</style>
