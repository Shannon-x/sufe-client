<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useMessage, NModal, NSwitch } from "naive-ui";
import { useI18n } from "vue-i18n";
import AppIcon from "@/components/AppIcon.vue";
import { invoke } from "@/platform";
import { api } from "@/api";
import { useConnectionStore } from "@/stores/connection";
import { formatError } from "@/utils/error";
import type { RuleItem } from "@/types";
interface CustomRule {
  id: string;
  kind: string;
  value: string;
  target: string;
  enabled: boolean;
}
const conn = useConnectionStore(),
  message = useMessage(),
  { t } = useI18n();
const custom = ref<CustomRule[]>([]),
  system = ref<RuleItem[]>([]),
  query = ref(""),
  tab = ref("custom"),
  show = ref(false),
  busy = ref(false),
  loaded = ref(false),
  error = ref(""),
  needsReconnect = ref(false);
const kind = ref("DOMAIN-SUFFIX"),
  value = ref(""),
  target = ref("PROXY"),
  formError = ref("");
const kinds = computed(() => [
  { value: "DOMAIN-SUFFIX", label: t('ui.routing.domainSuffix'), placeholder: "example.com" },
  { value: "DOMAIN", label: t('ui.routing.domain'), placeholder: "www.example.com" },
  { value: "DOMAIN-KEYWORD", label: t('ui.routing.domainKeyword'), placeholder: "example" },
  { value: "IP-CIDR", label: t('ui.routing.ipv4'), placeholder: "192.168.0.0/16" },
  { value: "IP-CIDR6", label: t('ui.routing.ipv6'), placeholder: "2001:db8::/32" },
]);
const labels = computed<Record<string, string>>(() => ({
  PROXY: t('ui.routing.proxy'),
  DIRECT: t('ui.routing.direct'),
  REJECT: t('ui.routing.reject'),
}));
const visibleCustom = computed(() =>
  custom.value.filter((r) =>
    `${r.value} ${r.kind} ${labels.value[r.target]}`
      .toLowerCase()
      .includes(query.value.toLowerCase()),
  ),
);
const visibleSystem = computed(() =>
  system.value
    .filter((r) =>
      `${r.type} ${r.payload} ${r.proxy}`
        .toLowerCase()
        .includes(query.value.toLowerCase()),
    )
    .slice(0, 300),
);
async function load() {
  busy.value = true;
  error.value = "";
  try {
    custom.value = await invoke<CustomRule[]>("fetch_custom_rules");
    loaded.value = true;
    if (conn.isConnected) system.value = await api.rules();
  } catch (e) {
    error.value = formatError(e, t);
  } finally {
    busy.value = false;
  }
}
async function save(next: CustomRule[]) {
  if (busy.value || !loaded.value) return false;
  busy.value = true;
  try {
    await invoke("save_custom_rules", { rules: next });
    custom.value = next;
    needsReconnect.value = conn.isConnected;
    message.success(
      conn.isConnected
        ? t('ui.routing.savedReconnect')
        : t('ui.routing.savedNext'),
    );
    return true;
  } catch (e) {
    error.value = formatError(e, t);
    message.error(error.value);
    return false;
  } finally {
    busy.value = false;
  }
}
async function add() {
  formError.value = "";
  const text = value.value.trim();
  if (!text || text.length > 253 || /[\s,]/.test(text)) {
    formError.value = t('ui.routing.invalidRule');
    return;
  }
  if (
    !kind.value.startsWith("IP-CIDR") &&
    !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(text)
  ) {
    formError.value =
      t('ui.routing.invalidDomain');
    return;
  }
  const ok = await save([
    ...custom.value,
    {
      id: crypto.randomUUID(),
      kind: kind.value,
      value: text,
      target: target.value,
      enabled: true,
    },
  ]);
  if (ok) {
    show.value = false;
    value.value = "";
  }
}
async function toggle(rule: CustomRule, enabled: boolean) {
  await save(
    custom.value.map((r) => (r.id === rule.id ? { ...r, enabled } : r)),
  );
}
async function remove(id: string) {
  await save(custom.value.filter((r) => r.id !== id));
}
async function apply() {
  busy.value = true;
  try {
    await conn.disconnect();
    await conn.connect();
    needsReconnect.value = false;
    system.value = await api.rules();
    message.success(t('ui.routing.rulesApplied'));
  } catch (e) {
    error.value = formatError(e, t);
  } finally {
    busy.value = false;
  }
}
onMounted(load);
</script>
<template>
  <div>
    <div class="page-heading">
      <div>
        <h1>{{ $t('ui.routing.routingRules') }}</h1>
        <p>{{ $t('ui.routing.routingDescription') }}</p>
      </div>
      <button
        class="button primary"
        :disabled="busy || !loaded || custom.length >= 200"
        @click="show = true"
      >
        <AppIcon name="plus" :size="16" />{{ $t('ui.routing.addRule') }}
      </button>
    </div>
    <section class="rules-intro">
      <span class="intro-icon"><AppIcon name="rules" :size="26" /></span>
      <div>
        <strong>{{ $t('ui.routing.ruleOrder') }}</strong>
        <p>
          {{ $t('ui.routing.ruleOrderHelp') }}
        </p>
      </div>
      <span class="badge"
        >{{ custom.filter((r) => r.enabled).length }} {{ $t('ui.routing.enabledCount') }}</span
      >
    </section>
    <div v-if="error" class="error-note" role="alert">
      {{ error }} <button class="text-button" @click="load">{{ $t('ui.orders.retry') }}</button>
    </div>
    <div v-if="needsReconnect" class="apply-note">
      <span
        ><AppIcon
          name="info"
          :size="15"
        />{{ $t('ui.routing.pendingRules') }}</span
      ><button class="button soft" :disabled="busy" @click="apply">
        {{ $t('ui.routing.reconnectApply') }}
      </button>
    </div>
    <section class="panel rules-panel">
      <div class="rules-toolbar">
        <div class="rules-tabs">
          <button :class="{ active: tab === 'custom' }" @click="tab = 'custom'">
            {{ $t('ui.routing.customRules') }} <span>{{ custom.length }}</span></button
          ><button
            :class="{ active: tab === 'system' }"
            @click="tab = 'system'"
          >
            {{ $t('ui.routing.activeRules') }}
          </button>
        </div>
        <label class="rules-search"
          ><AppIcon name="search" :size="15" /><input
            v-model="query"
            :aria-label="$t('ui.routing.searchRules')"
            :placeholder="$t('ui.routing.rulePlaceholder')"
        /></label>
      </div>
      <template v-if="tab === 'custom'"
        ><div v-if="!visibleCustom.length" class="empty-state">
          <span class="empty-rule-icon"
            ><AppIcon name="rules" :size="34"
          /></span>
          <h3>{{ query ? $t('ui.routing.noMatches') : $t('ui.routing.emptyRules') }}</h3>
          <p>
            {{ $t('ui.routing.emptyRulesHelp') }}
          </p>
          <button
            class="button soft"
            :disabled="busy || !loaded"
            @click="show = true"
          >
            <AppIcon name="plus" :size="15" />{{ $t('ui.routing.addFirst') }}
          </button>
        </div>
        <div v-else class="rule-list">
          <div
            v-for="(rule, index) in visibleCustom"
            :key="rule.id"
            class="rule-row"
          >
            <span class="rule-index">{{
              String(index + 1).padStart(2, "0")
            }}</span
            ><span class="rule-icon"
              ><AppIcon
                :name="
                  rule.target === 'REJECT'
                    ? 'shield'
                    : rule.target === 'DIRECT'
                      ? 'link'
                      : 'globe'
                "
                :size="19"
            /></span>
            <div class="rule-description">
              <strong>{{ rule.value }}</strong
              ><small>{{
                kinds.find((k) => k.value === rule.kind)?.label || rule.kind
              }}</small>
            </div>
            <span class="target-tag" :class="rule.target.toLowerCase()">{{
              labels[rule.target]
            }}</span
            ><NSwitch
              :value="rule.enabled"
              :disabled="busy"
              :aria-label="$t('ui.routing.enablePrefix') + rule.value"
              @update:value="(v) => toggle(rule, v)"
            /><button
              class="icon-button delete-rule"
              :disabled="busy"
              :aria-label="$t('ui.routing.removePrefix') + rule.value"
              @click="remove(rule.id)"
            >
              <AppIcon name="trash" :size="15" />
            </button>
          </div></div
      ></template>
      <template v-else
        ><div v-if="!conn.isConnected" class="empty-state">
          <AppIcon name="activity" :size="34" />
          <h3>{{ $t('ui.routing.connectForRules') }}</h3>
          <p>{{ $t('ui.routing.activeHelp') }}</p>
        </div>
        <div v-else class="system-list">
          <div
            class="system-rule"
            v-for="(rule, index) in visibleSystem"
            :key="index"
          >
            <span>{{ index + 1 }}</span
            ><code>{{ rule.type }}</code
            ><strong>{{ rule.payload || $t('ui.routing.unmatched') }}</strong
            ><span class="badge">{{ rule.proxy }}</span>
          </div>
          <p v-if="system.length > 300" class="muted">
            {{ $t('ui.routing.ruleLimit') }}
          </p>
        </div></template
      >
    </section>
    <p class="rule-footnote">
      <AppIcon
        name="shield"
        :size="13"
      />{{ $t('ui.routing.localRules') }}
    </p>
    <NModal
      v-model:show="show"
      preset="card"
      :title="$t('ui.routing.addRoutingRule')"
      style="width: 460px"
      :mask-closable="!busy"
      ><form @submit.prevent="add" class="rule-form">
        <label
          ><span class="field-label">{{ $t('ui.routing.matchType') }}</span
          ><select v-model="kind" class="field">
            <option v-for="k in kinds" :key="k.value" :value="k.value">
              {{ k.label }}
            </option>
          </select></label
        ><label
          ><span class="field-label">{{ $t('ui.routing.matchValue') }}</span
          ><input
            v-model="value"
            class="field"
            :placeholder="kinds.find((k) => k.value === kind)?.placeholder"
            maxlength="253"
            autofocus /></label
        ><label
          ><span class="field-label">{{ $t('ui.routing.routeAction') }}</span
          ><select v-model="target" class="field">
            <option value="PROXY">{{ $t('ui.routing.proxyOption') }}</option>
            <option value="DIRECT">{{ $t('ui.routing.directOption') }}</option>
            <option value="REJECT">{{ $t('ui.routing.rejectOption') }}</option>
          </select></label
        >
        <div v-if="formError" class="error-note">{{ formError }}</div>
        <button
          class="button primary"
          :disabled="busy || !value.trim()"
          type="submit"
        >
          {{ busy ? $t('ui.routing.saving') : $t('ui.routing.saveRule') }}
        </button>
      </form></NModal
    >
  </div>
</template>
<style scoped>
.rules-intro {
  display: flex;
  align-items: center;
  gap: 18px;
  background: var(--lavender);
  padding: 23px 25px;
  border: 1px solid #a891ee20;
  border-radius: 16px;
  margin-bottom: 24px;
}
.intro-icon {
  width: 51px;
  height: 51px;
  border-radius: 15px;
  background: var(--surface);
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--primary);
  flex-shrink: 0;
}
.rules-intro strong {
  font-size: 14px;
  font-weight: 550;
}
.rules-intro p {
  font-size: 11px;
  color: var(--muted);
  margin: 6px 0 0;
}
.rules-intro > .badge {
  margin-left: auto;
  flex-shrink: 0;
}
.rules-panel {
  padding: 0 24px;
}
.rules-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border);
  gap: 18px;
}
.rules-tabs {
  display: flex;
  gap: 24px;
}
.rules-tabs button {
  background: none;
  border: 0;
  border-bottom: 2px solid transparent;
  padding: 20px 0;
  font-size: 12px;
  color: var(--muted);
}
.rules-tabs button.active {
  border-bottom-color: var(--primary);
  color: var(--primary);
  font-weight: 550;
}
.rules-tabs span {
  background: var(--lavender);
  padding: 1px 5px;
  border-radius: 4px;
  font-size: 10px;
  margin-left: 5px;
}
.rules-search {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--muted);
}
.rules-search input {
  width: 175px;
  border: 0;
  font-size: 11px;
  background: none;
  outline: none;
  color: var(--text);
}
.empty-rule-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 78px;
  height: 78px;
  background: var(--surface-soft);
  border: 1px solid var(--border);
  border-radius: 22px;
  color: #b6a8d9;
}
.empty-state {
  padding: 65px 16px;
}
.empty-state h3 {
  font-size: 16px;
  margin-top: 22px;
}
.empty-state p {
  font-size: 12px;
  max-width: 340px;
}
.empty-state .button {
  font-size: 12px;
}
.rule-row {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 19px 0;
  border-bottom: 1px solid var(--border);
}
.rule-row:last-child {
  border: 0;
}
.rule-index {
  font-size: 10px;
  color: var(--muted);
}
.rule-icon {
  width: 34px;
  height: 34px;
  background: var(--surface-soft);
  color: #a69aba;
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
}
.rule-description {
  min-width: 0;
  flex: 1;
}
.rule-description strong {
  font-size: 12px;
  display: block;
  overflow-wrap: anywhere;
}
.rule-description small {
  font-size: 10px;
  color: var(--muted);
  display: block;
  margin-top: 3px;
}
.target-tag {
  font-size: 10px;
  border-radius: 5px;
  padding: 4px 9px;
  background: var(--lavender);
  color: var(--primary);
}
.target-tag.direct {
  background: var(--green-soft);
  color: var(--green);
}
.target-tag.reject {
  background: #ef9aab18;
  color: var(--red);
}
.delete-rule {
  border: 0;
  width: 30px;
  height: 30px;
}
.rule-footnote {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 10px;
  color: var(--muted);
  margin-top: 20px;
}
.rule-form {
  display: flex;
  flex-direction: column;
  gap: 20px;
}
.rule-form .button {
  margin-top: 5px;
}
.system-rule {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 14px 0;
  font-size: 11px;
  border-bottom: 1px solid var(--border);
}
.system-rule > span:first-child {
  color: var(--muted);
  font-size: 10px;
  width: 26px;
}
.system-rule strong {
  flex: 1;
  font-weight: 400;
  overflow-wrap: anywhere;
}
.system-rule code {
  width: 100px;
  color: var(--muted);
}
.error-note {
  margin-bottom: 20px;
}
.apply-note {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 20px;
  padding: 14px 18px;
  border-radius: 12px;
  background: var(--surface);
  margin-bottom: 20px;
  font-size: 11px;
}
.apply-note > span {
  display: flex;
  gap: 8px;
  align-items: center;
  color: var(--muted);
}
.apply-note button {
  font-size: 10px;
}
@media (max-width: 850px) {
  .rules-toolbar {
    flex-wrap: wrap;
    padding-bottom: 14px;
    gap: 8px;
  }
  .rules-intro > .badge {
    display: none;
  }
  .rule-row {
    gap: 10px;
  }
  .rules-intro {
    padding: 20px;
  }
  .rules-panel {
    padding: 0 18px;
  }
}
@media (max-width: 560px) {
  .rules-intro {
    align-items: flex-start;
    gap: 12px;
  }
  .intro-icon {
    width: 40px;
    height: 40px;
  }
  .rules-intro strong {
    font-size: 12px;
  }
  .rules-intro p {
    font-size: 10px;
    line-height: 1.9;
  }
  .rule-index,
  .rule-icon {
    display: none;
  }
  .rule-description strong {
    font-size: 11px;
  }
  .target-tag {
    font-size: 9px;
    padding: 3px 6px;
  }
  .rule-row {
    gap: 9px;
  }
  .rule-footnote {
    font-size: 9px;
    align-items: flex-start;
  }
  .rule-footnote svg {
    flex-shrink: 0;
  }
  .rules-tabs {
    gap: 20px;
  }
  .apply-note {
    flex-wrap: wrap;
    gap: 12px;
  }
  .system-rule {
    gap: 7px;
    font-size: 10px;
  }
  .system-rule code {
    width: 76px;
  }
  .system-rule .badge {
    max-width: 80px;
    white-space: normal;
  }
}
</style>
