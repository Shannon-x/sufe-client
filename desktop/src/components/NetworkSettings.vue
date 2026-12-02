<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { NSwitch } from "naive-ui";
import AppIcon from "./AppIcon.vue";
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
async function save() {
  if (!draft.value || pending.value) return;
  status.value = "";
  error.value = "";
  const mixed_port = port.value.trim() ? Number(port.value) : null;
  if (
    mixed_port !== null &&
    (!Number.isInteger(mixed_port) || mixed_port < 1024 || mixed_port > 65535)
  ) {
    error.value = "invalid";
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
  <section class="panel network-settings">
    <h2><AppIcon name="settings" :size="18" />{{ t("title") }}</h2>
    <form
      v-if="draft"
      @submit.prevent="save"
      @input="
        status = '';
        error = '';
      "
    >
      <label class="network-row"
        ><span>{{ t("port") }}</span>
        <input
          v-model="port"
          type="text"
          inputmode="numeric"
          class="field"
          maxlength="5"
          :placeholder="t('auto')"
        />
      </label>
      <p v-if="conn.state.kind === 'connected'" class="network-hint">
        {{ t("activePort", { port: conn.state.mixed_port }) }}
      </p>
      <label class="network-row"
        ><span>{{ t("log") }}</span>
        <select v-model="draft.log_level" class="field">
          <option v-for="level in levels" :key="level" :value="level">
            {{ t(level) }}
          </option>
        </select>
      </label>
      <p class="network-hint mode-hint">{{ t("modeHelp") }}</p>
      <div class="network-row">
        <div>
          <strong>{{ t("lan") }}</strong>
          <p class="network-hint">{{ t("lanHelp") }}</p>
        </div>
        <NSwitch
          :value="conn.mode === 'system_proxy' && draft.allow_lan"
          :aria-label="t('lan')"
          :disabled="conn.mode !== 'system_proxy'"
          @update:value="
            (v) => {
              if (draft) draft.allow_lan = v;
              status = '';
              error = '';
            }
          "
        />
      </div>
      <div class="network-row">
        <span>IPv6</span>
        <NSwitch
          :value="conn.mode === 'tun' || draft.ipv6"
          aria-label="IPv6"
          :disabled="conn.mode !== 'system_proxy'"
          @update:value="
            (v) => {
              if (draft) draft.ipv6 = v;
              status = '';
              error = '';
            }
          "
        />
      </div>
      <label class="domain-label"
        ><span>{{ t("bypass") }}</span>
        <textarea
          v-model="domains"
          class="field"
          rows="2"
          :disabled="conn.mode !== 'system_proxy'"
          :placeholder="t('examples')"
          spellcheck="false"
        />
      </label>
      <div class="network-footer">
        <span aria-live="polite" :class="{ 'err-text': error }">{{
          t(error || status || "effective")
        }}</span>
        <button type="submit" class="button" :disabled="pending">
          {{ t(pending ? "saving" : "save") }}
        </button>
      </div>
    </form>
    <div v-else-if="error" role="alert">
      {{ t(error) }}
      <button class="button" @click="load">{{ t("retry") }}</button>
    </div>
  </section>
</template>
<style scoped>
.network-settings {
  padding: 22px;
}
h2 {
  margin: 0 0 8px;
  display: flex;
  gap: 8px;
  align-items: center;
  font-size: 16px;
}
.network-row,
.network-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 0;
}
.network-row {
  border-bottom: 1px solid var(--border);
}
.network-row > span,
.domain-label > span,
.network-row strong {
  font-weight: 600;
  font-size: 14px;
}
.network-row .field {
  width: 112px;
  flex-shrink: 0;
}
.network-hint,
.network-footer span {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.6;
  margin: 4px 0 0;
}
.mode-hint {
  margin-top: 14px;
}
.domain-label {
  display: grid;
  gap: 8px;
  margin-top: 12px;
}
.domain-label textarea {
  resize: vertical;
  min-height: 52px;
}
.network-footer {
  flex-wrap: wrap;
  padding-bottom: 0;
}
.network-footer .err-text {
  color: var(--danger, #b94141);
}
</style>
