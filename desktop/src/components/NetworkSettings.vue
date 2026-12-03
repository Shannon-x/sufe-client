<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import UiSwitch from "./UiSwitch.vue";
import { api } from "@/api";
import { useConnectionStore } from "@/stores/connection";
import type { NetworkSettings } from "@/types";

const { t } = useI18n({
  useScope: "local",
  messages: {
    "zh-CN": {
      title: "代理与网络设置",
      port: "本地代理端口",
      auto: "自动分配",
      activePort: "当前连接的端口：{port}",
      lan: "局域网共享",
      lanHelp: "在可信网络启用后，其他设备可使用此电脑的局域网 IP 和代理端口。",
      modeHelp:
        "局域网共享、IPv6 开关和排除域名适用于系统代理模式。TUN 始终接管 IPv6。",
      bypass: "系统代理排除域名",
      examples: "例如 *.example.com，每行一个",
      log: "日志等级",
      silent: "关闭",
      error: "错误",
      warning: "警告",
      info: "信息",
      debug: "调试",
      save: "保存网络设置",
      saved: "已保存，下次连接时生效。",
      saving: "保存中…",
      effective: "保存后，在下次连接时生效。",
      failed: "无法保存网络设置。",
      readError: "无法读取网络设置。",
      retry: "重试",
      loading: "正在读取网络设置…",
      invalid: "请输入 1024–65535 的整数，或留空自动分配。",
      invalidDomain: "请输入有效域名，每行一个，最多 64 个。",
    },
    "en-US": {
      title: "Proxy and network settings",
      port: "Local proxy port",
      auto: "Automatic",
      activePort: "Current connection uses port {port}",
      lan: "Share on LAN",
      lanHelp:
        "On trusted networks, connect other devices using this computer’s LAN address and proxy port.",
      modeHelp:
        "LAN sharing, the IPv6 switch and bypass domains apply in system proxy mode. TUN always captures IPv6.",
      bypass: "System proxy bypass domains",
      examples: "e.g. *.example.com, one per line",
      log: "Log level",
      silent: "Off",
      error: "Error",
      warning: "Warning",
      info: "Info",
      debug: "Debug",
      save: "Save network settings",
      saved: "Saved. Changes apply on the next connection.",
      saving: "Saving…",
      effective: "Changes apply on the next connection.",
      failed: "Could not save network settings.",
      readError: "Could not read network settings.",
      retry: "Retry",
      loading: "Loading network settings…",
      invalid:
        "Enter a whole number from 1024 to 65535, or leave blank for automatic allocation.",
      invalidDomain: "Enter up to 64 valid domains, one per line.",
    },
  },
});
const conn = useConnectionStore();
const levels = ["silent", "error", "warning", "info", "debug"] as const;
const draft = ref<NetworkSettings | null>(null);
const port = ref("");
const domains = ref("");
const portInput = ref<HTMLInputElement | null>(null);
const domainsInput = ref<HTMLTextAreaElement | null>(null);
const pending = ref(false);
const status = ref("");
const error = ref("");
async function load() {
  pending.value = true;
  error.value = "";
  try {
    const saved = await api.networkSettings();
    draft.value = saved;
    port.value = saved.mixed_port?.toString() ?? "";
    domains.value = saved.bypass_domains.join("\n");
  } catch {
    error.value = "readError";
  } finally {
    pending.value = false;
  }
}
function clearFeedback() {
  status.value = "";
  error.value = "";
}

async function save() {
  if (!draft.value || pending.value) return;
  clearFeedback();
  const mixed_port = port.value.trim() ? Number(port.value) : null;
  if (
    mixed_port !== null &&
    (!/^\d+$/.test(port.value.trim()) || mixed_port < 1024 || mixed_port > 65535)
  ) {
    error.value = "invalid";
    portInput.value?.focus();
    return;
  }
  const bypass_domains = [
    ...new Set(domains.value.split(/[\s,]+/).filter(Boolean)),
  ];
  if (
    bypass_domains.length > 64 ||
    bypass_domains.some((domain) => {
      const host = domain.replace(/^\*\./, "");
      return (
        host.length > 253 ||
        !host
          .split(".")
          .every((label) =>
            /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/i.test(label),
          )
      );
    })
  ) {
    error.value = "invalidDomain";
    domainsInput.value?.focus();
    return;
  }
  pending.value = true;
  try {
    await api.saveNetworkSettings({
      ...draft.value,
      mixed_port,
      bypass_domains,
    });
    status.value = "saved";
  } catch {
    error.value = "failed";
  } finally {
    pending.value = false;
  }
}
onMounted(load);
</script>
<template>
  <section class="network-settings" aria-labelledby="network-settings-title">
    <h3 id="network-settings-title">{{ t("title") }}</h3>
    <form v-if="draft" :aria-busy="pending" @submit.prevent="save" @input="clearFeedback">
      <div class="input-pair">
        <div>
          <label for="net-proxy-port">{{ t("port") }}</label>
          <input
            id="net-proxy-port"
            ref="portInput"
            v-model="port"
            type="text"
            inputmode="numeric"
            class="field data-field"
            maxlength="5"
            :disabled="pending"
            :aria-invalid="error === 'invalid'"
            :aria-describedby="error === 'invalid' ? 'net-port-error' : conn.state.kind === 'connected' ? 'net-active-port' : undefined"
            :placeholder="t('auto')"
          />
          <p v-if="error === 'invalid'" id="net-port-error" class="field-error" role="alert">
            {{ t("invalid") }}
          </p>
          <p v-else-if="conn.state.kind === 'connected'" id="net-active-port" class="hint">
            {{ t("activePort", { port: conn.state.mixed_port }) }}
          </p>
        </div>
        <div>
          <label for="net-log-level">{{ t("log") }}</label>
          <select id="net-log-level" v-model="draft.log_level" class="field" :disabled="pending" @change="clearFeedback">
            <option v-for="level in levels" :key="level" :value="level">{{ t(level) }}</option>
          </select>
        </div>
      </div>

      <div class="network-row">
        <div>
          <span class="field-name">{{ t("lan") }}</span>
          <p id="net-lan-help" class="hint">{{ t("lanHelp") }}</p>
        </div>
        <UiSwitch
          :value="conn.mode === 'system_proxy' && draft.allow_lan"
          :aria-label="t('lan')"
          aria-describedby="net-lan-help net-mode-help"
          :disabled="pending || conn.mode !== 'system_proxy'"
          @update:value="(v) => { if (draft) draft.allow_lan = v; clearFeedback(); }"
        />
      </div>
      <div class="network-row">
        <span class="field-name">IPv6</span>
        <UiSwitch
          :value="conn.mode === 'tun' || draft.ipv6"
          aria-label="IPv6"
          aria-describedby="net-mode-help"
          :disabled="pending || conn.mode !== 'system_proxy'"
          @update:value="(v) => { if (draft) draft.ipv6 = v; clearFeedback(); }"
        />
      </div>
      <div class="bypass">
        <label for="net-bypass-domains">{{ t("bypass") }}</label>
        <textarea
          id="net-bypass-domains"
          ref="domainsInput"
          v-model="domains"
          class="field data-field"
          rows="2"
          :disabled="pending || conn.mode !== 'system_proxy'"
          :aria-invalid="error === 'invalidDomain'"
          :aria-describedby="error === 'invalidDomain' ? 'net-domain-error' : 'net-mode-help'"
          :placeholder="t('examples')"
          spellcheck="false"
        />
        <p v-if="error === 'invalidDomain'" id="net-domain-error" class="field-error" role="alert">
          {{ t("invalidDomain") }}
        </p>
        <p id="net-mode-help" class="hint">{{ t("modeHelp") }}</p>
      </div>
      <footer class="network-footer">
        <span role="status" :class="{ 'field-error': error === 'failed', saved: status === 'saved' }">
          {{ t(error === "failed" ? "failed" : status || "effective") }}
        </span>
        <button type="submit" class="button" :disabled="pending">
          {{ t(pending ? "saving" : "save") }}
        </button>
      </footer>
    </form>
    <div v-else-if="error" role="alert" class="load-error">
      {{ t(error) }}
      <button class="button" @click="load">{{ t("retry") }}</button>
    </div>
    <p v-else class="hint" role="status">{{ t("loading") }}</p>
  </section>
</template>
<style scoped>
.network-settings {
  color: var(--text);
  min-width: 0;
  padding-block-start: 18px;
  border-top: 1px solid var(--border);
}
h3 {
  margin: 0 0 13px;
  font-size: 14px;
  line-height: 1.4;
  font-weight: 650;
}
.input-pair {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 18px;
  margin-bottom: 14px;
}
label,
.field-name {
  display: block;
  font-size: 13px;
  font-weight: 550;
}
label { margin-bottom: 5px; }
.field {
  display: block;
  width: 100%;
  min-height: 34px;
  padding: 6px 9px;
  font-size: 13px;
  background: var(--surface);
}
.data-field {
  font-family: var(--font-mono, ui-monospace, monospace);
  font-variant-numeric: tabular-nums;
}
.field[aria-invalid="true"] { border-color: var(--red); }
textarea.field {
  resize: vertical;
  min-height: 60px;
}
.network-row,
.network-footer,
.load-error {
  display: flex;
  gap: 8px 16px;
  justify-content: space-between;
  align-items: center;
}
.network-row {
  border-top: 1px solid var(--border);
  padding-block: 10px;
}
.network-row > :first-child { min-width: 0; }
.network-row > :last-child { flex-shrink: 0; }
.bypass {
  border-top: 1px solid var(--border);
  padding-block: 12px;
}
.hint,
.field-error,
.network-footer span {
  margin: 4px 0 0;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.55;
  overflow-wrap: anywhere;
}
.field-error,
.network-footer .field-error { color: var(--red); }
.network-footer .saved { color: var(--green); }
.network-footer {
  flex-wrap: wrap;
  border-top: 1px solid var(--border);
  padding-block-start: 12px;
}
.network-footer span { margin: 0; }
.network-footer .button { min-height: 32px; padding: 5px 10px; font-size: 12px; }
@media (max-width: 420px) {
  .input-pair { gap: 10px; }
}
</style>
