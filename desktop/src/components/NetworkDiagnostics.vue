<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { api } from "@/api";
import { useConnectionStore } from "@/stores/connection";
import type { NodeGeo, ServiceProbe } from "@/types";
import AppIcon from "./AppIcon.vue";

const { t } = useI18n({
  useScope: "local",
  messages: {
    "zh-CN": {
      title: "网络检测",
      action: "检测当前网络",
      working: "检测中…",
      refresh: "重新检测",
      region: "出口地区",
      services: "服务可用性",
      empty: "未返回服务检测结果。",
      exit: "出口 IP",
      pending: "正在查询…",
      unavailable: "未收到响应",
      failed: "检测失败，可重新检测。",
      allowed: "可访问",
      denied: "访问受限",
      fault: "服务异常",
      local: "本机网络",
      via: "当前线路",
      caveat:
        "HTTP 状态反映首页的访问情况。登录、地区资格和账户功能需在浏览器中确认。",
    },
    "en-US": {
      title: "Network diagnostics",
      action: "Check current network",
      working: "Checking…",
      refresh: "Check again",
      region: "Exit region",
      services: "Service availability",
      empty: "No service results returned.",
      exit: "Exit IP",
      pending: "Checking…",
      unavailable: "No response",
      failed: "Check failed. Try again.",
      allowed: "Accessible",
      denied: "Restricted",
      fault: "Service error",
      local: "Local network",
      via: "Current route",
      caveat:
        "HTTP status describes access to the home page. Check login, regional eligibility and account features in your browser.",
    },
  },
});
const conn = useConnectionStore();
const location = ref<NodeGeo | null>(null);
const services = ref<ServiceProbe[]>([]);
const locationBusy = ref(false);
const serviceBusy = ref(false);
const serviceFailed = ref(false);
const checked = ref(false);
let generation = 0;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
function invalidate() {
  generation++;
  clearTimeout(refreshTimer);
  location.value = null;
  services.value = [];
  checked.value = serviceBusy.value = serviceFailed.value = false;
  locationBusy.value = false;
}
async function updateLocation(current: number) {
  locationBusy.value = true;
  try {
    const result = await api.exitLocation();
    if (current === generation) location.value = result;
  } catch {
    if (current === generation) location.value = null;
  } finally {
    if (current === generation) locationBusy.value = false;
  }
}
watch(
  [() => conn.state.kind, () => conn.outboundMode, () => conn.effectiveProxy],
  () => {
    invalidate();
    if (!conn.isBusy) {
      const current = generation;
      locationBusy.value = true;
      // One lookup after a route settles, even if multiple stores change.
      refreshTimer = setTimeout(() => {
        void updateLocation(current);
      }, 350);
    }
  },
  { immediate: true },
);
onBeforeUnmount(invalidate);
async function run() {
  if (serviceBusy.value || conn.isBusy) return;
  clearTimeout(refreshTimer);
  const current = ++generation;
  checked.value = serviceBusy.value = true;
  services.value = [];
  serviceFailed.value = false;
  void updateLocation(current);
  try {
    const result = await api.checkServices();
    if (current === generation) services.value = result;
  } catch {
    if (current === generation) serviceFailed.value = true;
  } finally {
    if (current === generation) serviceBusy.value = false;
  }
}
function serviceStatus(status: number | null) {
  if (status === null) return "unavailable";
  if (status < 400) return "allowed";
  if ([401, 403, 429, 451].includes(status)) return "denied";
  return "fault";
}
</script>
<template>
  <section class="network-diagnostics panel" aria-labelledby="network-diag-title">
    <header class="diagnostic-header">
      <div class="diagnostic-heading">
        <h2 id="network-diag-title">{{ t("title") }}</h2>
        <span class="route-status">
          <i :class="{ active: conn.isConnected }" aria-hidden="true"></i>
          {{ t(conn.isConnected ? "via" : "local") }}
        </span>
      </div>
      <button class="button diagnostic-action" :disabled="conn.isBusy || serviceBusy" @click="run">
        <AppIcon name="activity" :size="16" />
        {{ t(serviceBusy ? "working" : checked ? "refresh" : "action") }}
      </button>
    </header>

    <dl class="exit-data" aria-live="polite" :aria-busy="locationBusy || conn.isBusy">
      <div>
        <dt>{{ t("exit") }}</dt>
        <dd :class="{ address: location?.ip }">
          {{ location?.ip || t(locationBusy || conn.isBusy ? "pending" : "unavailable") }}
        </dd>
      </div>
      <div>
        <dt>{{ t("region") }}</dt>
        <dd>{{ [location?.country, location?.city].filter(Boolean).join(" · ") || "—" }}</dd>
      </div>
    </dl>

    <div v-if="checked" class="service-results" aria-live="polite" :aria-busy="serviceBusy">
      <h3>{{ t("services") }}</h3>
      <dl v-if="services.length" class="service-list">
        <div v-for="service in services" :key="service.name">
          <dt>{{ service.name }}</dt>
          <dd :class="serviceStatus(service.status)">
            <i aria-hidden="true"></i>
            <span>{{ t(serviceStatus(service.status)) }}<template v-if="service.status"> · <span class="http-code">{{ service.status }}</span></template></span>
          </dd>
        </div>
      </dl>
      <p v-else>{{ t(serviceBusy ? "pending" : serviceFailed ? "failed" : "empty") }}</p>
      <p v-if="services.length" class="result-note">{{ t("caveat") }}</p>
    </div>
  </section>
</template>
<style scoped>
.network-diagnostics {
  min-width: 0;
  padding: 0;
}
.diagnostic-header,
.diagnostic-heading,
.route-status,
.service-list dd {
  display: flex;
  align-items: center;
}
.diagnostic-header {
  padding: 15px 20px;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 16px;
  border-bottom: 1px solid var(--border);
}
.diagnostic-heading {
  flex-wrap: wrap;
  gap: 6px 14px;
}
h2,
h3,
p,
dl,
dd {
  margin: 0;
}
h2 {
  font-size: 16px;
  line-height: 1.3;
}
.route-status,
dt,
.result-note {
  color: var(--muted);
  font-size: 12px;
}
.route-status,
.service-list dd {
  gap: 6px;
}
.route-status i,
.service-list i {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: currentColor;
  flex: none;
}
.route-status i { background: transparent; border: 1px solid currentColor; }
.route-status i.active { background: var(--green); border-color: var(--green); }
.diagnostic-action {
  font-size: 12px;
  min-height: 32px;
  padding: 5px 10px;
}
.exit-data,
.service-results {
  padding: 16px 20px;
}
.exit-data {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 170px), 1fr));
  gap: 12px 24px;
}
.exit-data dd {
  margin-top: 3px;
  font-weight: 600;
  overflow-wrap: anywhere;
  line-height: 1.4;
}
.address,
.http-code {
  font-family: var(--font-mono, ui-monospace, monospace);
  font-variant-numeric: tabular-nums;
}
.exit-data .address { font-size: 18px; }
.service-results {
  border-top: 1px solid var(--border);
}
h3 {
  font-size: 13px;
}
.service-list {
  margin: 5px 0;
}
.service-list > div {
  padding: 6px 0;
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px 14px;
  border-bottom: 1px solid var(--border);
}
.service-list > div:last-child { border: 0; }
.service-list dt { color: var(--text); font-weight: 550; }
.service-list dd { font-size: 12px; color: var(--muted); }
.service-list .allowed { color: var(--green); }
.service-list .denied { color: var(--warning); }
.service-list .fault { color: var(--red); }
.result-note { line-height: 1.55; }
@media (max-width: 600px) {
  .diagnostic-header,
  .exit-data,
  .service-results { padding: 12px 14px; }
  .exit-data { grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr); }
}
</style>
