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
      hint: "检测出口 IP、地区，以及常用服务首页的 HTTP 响应。",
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
      hint: "Check your exit IP, region and HTTP responses from common services.",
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
  <section
    class="panel network-diagnostics"
    aria-labelledby="network-diag-title"
  >
    <div class="diagnostic-header">
      <div>
        <h2 id="network-diag-title">
          <AppIcon name="activity" :size="18" />{{ t("title") }}
        </h2>
        <p>{{ t("hint") }}</p>
      </div>
      <button
        class="button small"
        :disabled="conn.isBusy || serviceBusy"
        @click="run"
      >
        <AppIcon name="refresh" :size="15" />{{
          t(serviceBusy ? "working" : checked ? "refresh" : "action")
        }}
      </button>
    </div>
    <div class="results" aria-live="polite">
      <div class="exit">
        <span
          >{{ t("exit") }} · {{ t(conn.isConnected ? "via" : "local") }}</span
        >
        <strong>{{
          location?.ip ||
          t(locationBusy || conn.isBusy ? "pending" : "unavailable")
        }}</strong>
        <span v-if="location">{{
          [location.country, location.city].filter(Boolean).join(" · ")
        }}</span>
      </div>
      <ul v-if="services.length">
        <li v-for="service in services" :key="service.name">
          <strong>{{ service.name }}</strong>
          <span
            >{{ t(serviceStatus(service.status))
            }}<template v-if="service.status">
              · {{ service.status }}</template
            ></span
          >
        </li>
      </ul>
      <p v-else-if="checked">{{ t(serviceFailed ? "failed" : "pending") }}</p>
      <p v-if="checked" class="caveat">{{ t("caveat") }}</p>
    </div>
  </section>
</template>
<style scoped>
.network-diagnostics {
  padding: 20px;
  min-width: 0;
}
.diagnostic-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px;
}
h2 {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 16px;
  margin: 0;
}
p,
.exit span,
li span {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.6;
  margin: 5px 0 0;
}
.results {
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
}
.exit {
  display: flex;
  align-items: baseline;
  gap: 10px;
  flex-wrap: wrap;
}
.exit strong {
  font:
    600 16px ui-monospace,
    monospace;
  overflow-wrap: anywhere;
}
ul {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(135px, 1fr));
  gap: 10px;
  padding: 0;
  list-style: none;
  margin: 14px 0 0;
}
li {
  display: grid;
  gap: 2px;
  border-left: 2px solid var(--border);
  padding-left: 10px;
}
li strong {
  font-size: 13px;
}
.caveat {
  margin-top: 14px;
}
</style>
