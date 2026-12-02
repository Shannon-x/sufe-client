<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { NSwitch, useMessage, useDialog } from "naive-ui";
import { useI18n } from "vue-i18n";
import {
  isPermissionGranted,
  requestPermission,
} from "@tauri-apps/plugin-notification";
import NetworkSettingsPanel from "@/components/NetworkSettings.vue";
import LocaleSelect from "@/components/LocaleSelect.vue";
import AppIcon from "@/components/AppIcon.vue";
import { useThemeStore } from "@/stores/theme";
import { useConnectionStore } from "@/stores/connection";
import { useFeaturesStore } from "@/stores/features";
import {
  SUBSCRIPTION_REFRESH_CHOICES,
  useBackgroundStore,
} from "@/stores/background";
import { api } from "@/api";
import { isDesktop } from "@/platform";
import { formatError } from "@/utils/error";
import { offerUpdate } from "@/utils/updater";
import {
  acceleratorFromEvent,
  formatAccelerator,
  hasStrongModifier,
} from "@/utils/hotkey";
import type {
  TunnelMode,
  KernelHealth,
  HelperStatus,
  HotkeyAction,
  HotkeyBinding,
  LaunchSettings,
} from "@/types";
const theme = useThemeStore(),
  conn = useConnectionStore(),
  features = useFeaturesStore(),
  background = useBackgroundStore(),
  message = useMessage(),
  dialog = useDialog(),
  { t, locale } = useI18n();
const autoConnect = ref(
    localStorage.getItem("xboard.autoConnectOnStart") === "1",
  ),
  guard = ref(true),
  notifications = ref(false),
  loading = ref(false),
  serviceBusy = ref(false),
  updateBusy = ref(false),
  appVersion = ref(""),
  kernelVersion = ref(""),
  health = ref<KernelHealth | null>(null),
  helper = ref<HelperStatus | null>(null),
  launch = ref<LaunchSettings | null>(null),
  launchBusy = ref(false),
  hotkeys = ref<HotkeyBinding[]>([]),
  recording = ref<HotkeyAction | null>(null),
  hotkeyBusy = ref(false),
  error = ref("");
const isMac = /Mac/i.test(navigator.userAgent);
const hotkeyActions = computed<{ action: HotkeyAction; title: string; description: string }[]>(() => [
  {
    action: "toggle_connection",
    title: t('ui.preferences.toggleConnection'),
    description: t('ui.preferences.toggleConnectionHelp'),
  },
  {
    action: "toggle_window",
    title: t('ui.preferences.toggleWindow'),
    description: t('ui.preferences.toggleWindowHelp'),
  },
]);
const hotkeyRows = computed(() =>
  hotkeyActions.value.map((row) => {
    const binding = hotkeys.value.find((b) => b.action === row.action);
    return {
      ...row,
      bound: !!binding?.accelerator,
      inactive: !!binding?.accelerator && !binding.active,
      label: binding?.accelerator
        ? formatAccelerator(binding.accelerator, isMac, locale.value)
        : t('ui.preferences.recordShortcut'),
    };
  }),
);
const lastRefresh = computed(() =>
  background.lastSubscriptionRefresh
    ? t('ui.preferences.lastSync') +
      new Date(background.lastSubscriptionRefresh).toLocaleTimeString(locale.value, {
        hour: "2-digit",
        minute: "2-digit",
      })
    : "",
);
async function load() {
  loading.value = true;
  error.value = "";
  const result = await Promise.allSettled([
    api.appVersion(),
    api.kernelVersion(),
    api.kernelHealth(),
    api.helperStatus(),
    api.proxyGuardEnabled(),
    api.launchSettings(),
    api.hotkeys(),
  ]);
  if (result[0].status === "fulfilled") appVersion.value = result[0].value;
  if (result[1].status === "fulfilled")
    kernelVersion.value = result[1].value.version || result[1].value.raw;
  if (result[2].status === "fulfilled") health.value = result[2].value;
  if (result[3].status === "fulfilled") helper.value = result[3].value;
  if (result[4].status === "fulfilled") guard.value = result[4].value;
  if (result[5].status === "fulfilled") launch.value = result[5].value;
  if (result[6].status === "fulfilled") hotkeys.value = result[6].value;
  if (result.some((r) => r.status === "rejected"))
    error.value = t('ui.preferences.stateUnavailable');
  if (isDesktop)
    try {
      notifications.value = await isPermissionGranted();
    } catch {}
  loading.value = false;
}
function saveAuto(value: boolean) {
  try {
    localStorage.setItem("xboard.autoConnectOnStart", value ? "1" : "0");
    if (value) localStorage.removeItem("xboard.manualDisconnect");
    autoConnect.value = value;
    message.success(t('ui.preferences.launchSaved'));
  } catch {
    message.error(t('ui.preferences.saveFailed'));
  }
}
async function changeAutostart(value: boolean) {
  if (launchBusy.value) return;
  launchBusy.value = true;
  try {
    launch.value = await api.setAutostart(value);
    message.success(value ? t('ui.preferences.autostartOn') : t('ui.preferences.autostartOff'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    launchBusy.value = false;
  }
}
async function changeSilentStart(value: boolean) {
  if (launchBusy.value) return;
  launchBusy.value = true;
  try {
    launch.value = await api.setSilentStart(value);
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    launchBusy.value = false;
  }
}
async function saveHotkey(action: HotkeyAction, accelerator: string | null) {
  if (hotkeyBusy.value) return;
  hotkeyBusy.value = true;
  try {
    hotkeys.value = await api.setHotkey(action, accelerator);
    recording.value = null;
    message.success(accelerator ? t('ui.preferences.shortcutSaved') : t('ui.preferences.shortcutCleared'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    hotkeyBusy.value = false;
  }
}
// While a row is recording, the next key combination becomes its shortcut.
// Captured at the window so the keys never reach the page underneath.
function onHotkeyKeydown(event: KeyboardEvent) {
  const action = recording.value;
  if (!action) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape") {
    recording.value = null;
    return;
  }
  const accelerator = acceleratorFromEvent(event);
  if (!accelerator) return;
  if (!hasStrongModifier(accelerator)) {
    message.warning(t('ui.preferences.modifierRequired'));
    return;
  }
  void saveHotkey(action, accelerator);
}
function stopRecording(action: HotkeyAction) {
  if (recording.value === action) recording.value = null;
}
async function changeMode(mode: TunnelMode) {
  if (loading.value || conn.isBusy) return;
  loading.value = true;
  try {
    await conn.setMode(mode);
    message.success(t('ui.preferences.modeUpdated'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    loading.value = false;
  }
}
async function changeGuard(value: boolean) {
  if (loading.value) return;
  loading.value = true;
  try {
    await api.setProxyGuardEnabled(value);
    guard.value = value;
    localStorage.setItem("sufe.proxyGuard", value ? "1" : "0");
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    loading.value = false;
  }
}
async function enableNotifications() {
  if (!isDesktop) {
    message.info(t('ui.preferences.desktopNotifications'));
    return;
  }
  try {
    notifications.value = (await requestPermission()) === "granted";
    message.info(
      notifications.value
        ? t('ui.preferences.notificationsEnabled')
        : t('ui.preferences.notificationsOff'),
    );
  } catch (e) {
    message.error(formatError(e, t));
  }
}
async function serviceAction(remove = false) {
  if (serviceBusy.value) return;
  serviceBusy.value = true;
  try {
    if (remove) await api.helperUninstall();
    else await api.helperInstall();
    await load();
    message.success(remove ? t('ui.preferences.helperRemoved') : t('ui.preferences.helperReady'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    serviceBusy.value = false;
  }
}
async function update() {
  if (updateBusy.value) return;
  updateBusy.value = true;
  try {
    await offerUpdate({
      dialog,
      message,
      silent: false,
      describe: (e) => formatError(e, t),
      disconnect: async () => {
        if (conn.isConnected || conn.isBusy) await conn.disconnect();
      },
    });
  } finally {
    updateBusy.value = false;
  }
}
onMounted(() => {
  window.addEventListener("keydown", onHotkeyKeydown, true);
  void load();
});
onUnmounted(() =>
  window.removeEventListener("keydown", onHotkeyKeydown, true),
);
</script>
<template>
  <div>
    <div class="page-heading">
      <div>
        <h1>{{ $t('ui.preferences.settings') }}</h1>
        <p>{{ $t('ui.preferences.settingsDescription') }}</p>
      </div>
      <button class="button" :disabled="loading" @click="load">
        <AppIcon name="refresh" :size="15" :class="{ spin: loading }" />{{ $t('ui.preferences.refreshStatus') }}
      </button>
    </div>
    <div v-if="error" class="error-note">{{ error }}</div>
    <div class="settings-grid">
      <div class="settings-main">
        <section class="panel">
          <h2 class="settings-title">
            <AppIcon name="sun" :size="18" />{{ $t('ui.preferences.appearanceStartup') }}
          </h2>
          <div class="setting-row">
            <strong>{{ $t('ui.preferences.language') }}</strong>
            <LocaleSelect />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.theme') }}</strong>
              <p>{{ $t('ui.preferences.themeDescription') }}</p>
            </div>
            <div class="segmented">
              <button
                :class="{ active: !theme.dark }"
                @click="theme.dark = false"
              >
                <AppIcon name="sun" :size="14" />{{ $t('ui.preferences.light') }}</button
              ><button
                :class="{ active: theme.dark }"
                @click="theme.dark = true"
              >
                <AppIcon name="moon" :size="14" />{{ $t('ui.preferences.dark') }}
              </button>
            </div>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.autoConnect') }}</strong>
              <p>{{ $t('ui.preferences.autoConnectHelp') }}</p>
            </div>
            <NSwitch
              :value="autoConnect"
              :aria-label="$t('ui.preferences.autoConnect')"
              @update:value="saveAuto"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.launchAtLogin') }}</strong>
              <p>
                {{
                  launch && !launch.supported
                    ? $t('ui.preferences.launchUnsupported')
                    : $t('ui.preferences.launchHelp')
                }}
              </p>
            </div>
            <NSwitch
              :value="!!launch?.autostart"
              :disabled="launchBusy || !launch?.supported"
              :aria-disabled="launchBusy || !launch?.supported"
              :aria-label="$t('ui.preferences.launchAtLogin')"
              @update:value="changeAutostart"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.silentStart') }}</strong>
              <p>{{ $t('ui.preferences.silentStartHelp') }}</p>
            </div>
            <NSwitch
              :value="!!launch?.silent_start"
              :disabled="launchBusy || !launch?.autostart"
              :aria-disabled="launchBusy || !launch?.autostart"
              :aria-label="$t('ui.preferences.silentStart')"
              @update:value="changeSilentStart"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.supportNotifications') }}</strong>
              <p>{{ $t('ui.preferences.supportNotificationsHelp') }}</p>
            </div>
            <span v-if="notifications" class="badge enabled"
              ><AppIcon name="check" :size="12" />{{ $t('ui.preferences.allowed') }}</span
            ><button v-else class="button small" @click="enableNotifications">
              {{ $t('ui.preferences.enableNotifications') }}
            </button>
          </div>
        </section>
        <section class="panel">
          <h2 class="settings-title">
            <AppIcon name="shield" :size="18" />{{ $t('ui.preferences.network') }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.connectionMode') }}</strong>
              <p>
                {{
                  health?.tun_supported
                    ? $t('ui.preferences.tunHelp')
                    : $t('ui.preferences.checkingTun')
                }}
              </p>
            </div>
            <select
              :value="conn.mode"
              class="field mode-select"
              :disabled="loading || conn.isBusy"
              :aria-label="$t('ui.preferences.connectionMode')"
              @change="
                changeMode(
                  ($event.target as HTMLSelectElement).value as TunnelMode,
                )
              "
            >
              <option value="system_proxy">{{ $t('ui.preferences.systemProxy') }}</option>
              <option v-if="health?.tun_supported" value="tun">{{ $t('ui.preferences.tun') }}</option>
            </select>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.proxyGuard') }}</strong>
              <p>{{ $t('ui.preferences.proxyGuardHelp') }}</p>
            </div>
            <NSwitch
              :value="guard"
              :disabled="loading"
              :aria-label="$t('ui.preferences.proxyGuard')"
              @update:value="changeGuard"
            />
          </div>
          <div v-if="helper?.supported" class="setting-row helper-row">
            <div>
              <strong
                >{{ $t('ui.preferences.tunService') }}
                <span class="inline-status" :class="{ ok: helper.reachable }">{{
                  helper.reachable
                    ? $t('ui.preferences.serviceRunning')
                    : helper.installed
                      ? $t('ui.preferences.repairNeeded')
                      : $t('ui.preferences.notInstalled')
                }}</span></strong
              >
              <p>{{ $t('ui.preferences.adminRequired') }}</p>
            </div>
            <div class="helper-actions">
              <button
                class="button small"
                :disabled="serviceBusy || conn.isBusy || conn.isConnected"
                @click="serviceAction(false)"
              >
                {{
                  serviceBusy
                    ? $t('ui.account.processing')
                    : helper.installed
                      ? $t('ui.preferences.repairService')
                      : $t('ui.preferences.installService')
                }}</button
              ><button
                v-if="helper.installed"
                class="text-button"
                :disabled="serviceBusy || conn.isConnected"
                @click="serviceAction(true)"
              >
                {{ $t('ui.preferences.uninstall') }}
              </button>
            </div>
          </div>
          <div class="info-note">
            {{ $t('ui.preferences.modeWarning') }}
          </div>
        </section>
        <NetworkSettingsPanel />
        <section class="panel">
          <h2 class="settings-title">
            <AppIcon name="refresh" :size="18" />{{ $t('ui.preferences.subscriptionUpdates') }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.refreshInterval') }}</strong>
              <p>
                {{ $t('ui.preferences.refreshHelp') }}{{ lastRefresh }}
              </p>
            </div>
            <select
              :value="background.subscriptionRefreshMinutes"
              class="field mode-select"
              :aria-label="$t('ui.preferences.refreshInterval')"
              @change="
                background.setSubscriptionRefreshMinutes(
                  Number(($event.target as HTMLSelectElement).value),
                )
              "
            >
              <option
                v-for="choice in SUBSCRIPTION_REFRESH_CHOICES"
                :key="choice.minutes"
                :value="choice.minutes"
              >
                {{ $t(choice.label) }}
              </option>
            </select>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.autoUpdateCheck') }}</strong>
              <p>{{ $t('ui.preferences.autoUpdateHelp') }}</p>
            </div>
            <NSwitch
              :value="background.autoCheckUpdate"
              :aria-label="$t('ui.preferences.autoUpdateCheck')"
              @update:value="background.setAutoCheckUpdate"
            />
          </div>
        </section>
        <section v-if="hotkeys.length" class="panel">
          <h2 class="settings-title">
            <AppIcon name="lightning" :size="18" />{{ $t('ui.preferences.hotkeys') }}
          </h2>
          <div v-for="row in hotkeyRows" :key="row.action" class="setting-row">
            <div>
              <strong
                >{{ row.title }}
                <span
                  v-if="row.inactive"
                  class="inline-status"
                  :title="$t('ui.preferences.shortcutUnavailable')"
                  >{{ $t('ui.preferences.inactive') }}</span
                ></strong
              >
              <p>{{ row.description }}</p>
            </div>
            <div class="helper-actions">
              <button
                class="button small hotkey-button"
                :class="{ recording: recording === row.action }"
                :disabled="hotkeyBusy"
                :aria-label="row.title + $t('ui.preferences.shortcutSuffix')"
                @click="recording = row.action"
                @blur="stopRecording(row.action)"
              >
                {{ recording === row.action ? $t('ui.preferences.pressKeys') : row.label }}</button
              ><button
                v-if="row.bound"
                class="text-button"
                :disabled="hotkeyBusy"
                :aria-label="$t('ui.preferences.clearPrefix') + row.title + $t('ui.preferences.shortcutSuffix')"
                @click="saveHotkey(row.action, null)"
              >
                {{ $t('ui.preferences.clearBinding') }}
              </button>
            </div>
          </div>
          <div class="info-note">
            {{ $t('ui.preferences.hotkeyHelp') }}
          </div>
        </section>
        <section class="panel">
          <h2 class="settings-title">
            <AppIcon name="info" :size="18" />{{ $t('ui.preferences.about') }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>Sufe {{ appVersion || "—" }}</strong>
              <p>{{ $t('ui.preferences.clientDescription') }}</p>
            </div>
            <button class="button small" :disabled="updateBusy" @click="update">
              {{ updateBusy ? $t('ui.preferences.checking') : $t('ui.preferences.checkUpdates') }}
            </button>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t('ui.preferences.kernel') }}</strong>
              <p class="kernel-version">
                {{ features.config?.transport_mode === 'preview' ? $t('ui.preferences.previewKernel') : kernelVersion || $t('ui.preferences.versionUnknown') }}
              </p>
            </div>
            <span class="badge" :class="{ enabled: health?.mihomo_present }">{{
              health?.mihomo_present ? $t('ui.preferences.kernelReady') : $t('ui.preferences.unchecked')
            }}</span>
          </div>
        </section>
      </div>
      <aside>
        <section class="panel security-card">
          <span class="security-icon"
            ><AppIcon name="shield" :size="31"
          /></span>
          <h2>{{ $t('ui.preferences.clientDetails') }}</h2>
          <p>
            {{ $t('ui.preferences.clientDetailsHelp') }}
          </p>
          <div class="diagnostic-row">
            <span>{{ $t('ui.preferences.channel') }}</span
            ><strong>{{
              features.config?.transport_mode === "stealth"
                ? $t('ui.preferences.stealth')
                : features.config?.transport_mode === "preview"
                  ? $t('ui.preferences.preview')
                  : "HTTPS"
            }}</strong>
          </div>
          <div class="diagnostic-row">
            <span>{{ $t('ui.preferences.configSource') }}</span
            ><strong>{{
              features.config?.transport_mode === "preview"
                ? $t('ui.preferences.preview')
                : features.config?.config_source === "built_in"
                ? $t('ui.preferences.builtIn')
                : features.config?.config_source === "unavailable"
                  ? $t('ui.preferences.notReady')
                  : features.config?.config_source || $t('ui.preferences.builtIn')
            }}</strong>
          </div>
          <RouterLink to="/logs" class="text-button"
            >{{ $t('ui.preferences.viewLogs') }}<AppIcon name="arrow" :size="14"
          /></RouterLink>
        </section>
        <section class="help-card">
          <AppIcon name="headphones" :size="22" />
          <h3>{{ $t('ui.preferences.helpTitle') }}</h3>
          <p>{{ $t('ui.preferences.helpDescription') }}</p>
          <RouterLink
            :to="features.enabled('chatwoot') ? '/support' : '/tickets'"
            class="text-button"
            >{{ $t('ui.preferences.contactSupport') }}<AppIcon name="arrow" :size="14"
          /></RouterLink>
        </section>
      </aside>
    </div>
  </div>
</template>
<style scoped>
.settings-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 270px;
  gap: 22px;
}
.settings-main {
  display: flex;
  flex-direction: column;
  gap: 20px;
}
.settings-title {
  display: flex;
  gap: 9px;
  align-items: center;
  margin-bottom: 14px;
  font-size: 15px;
}
.settings-title svg {
  color: #aa9dc6;
}
.setting-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
  padding: 20px 0;
  border-bottom: 1px solid var(--border);
}
.setting-row:last-child {
  border: 0;
  padding-bottom: 0;
}
.setting-row strong {
  font-size: 12px;
  font-weight: 550;
}
.setting-row p {
  font-size: 10px;
  color: var(--muted);
  margin: 5px 0 0;
  line-height: 1.8;
}
.segmented {
  display: flex;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface-soft);
  flex-shrink: 0;
}
.segmented button {
  display: flex;
  gap: 5px;
  align-items: center;
  padding: 6px 10px;
  background: none;
  border: 0;
  border-radius: 6px;
  font-size: 10px;
  color: var(--muted);
}
.segmented button.active {
  background: var(--surface);
  color: var(--primary);
  box-shadow: 0 2px 5px #28284208;
}
.mode-select {
  font-size: 11px;
  max-width: 115px;
  padding: 8px 10px;
}
.hotkey-button {
  min-width: 118px;
  justify-content: center;
  font-variant-numeric: tabular-nums;
}
.hotkey-button.recording {
  border-color: var(--primary);
  color: var(--primary);
}
.button.small {
  font-size: 10px;
  padding: 7px 12px;
}
.badge.enabled {
  color: var(--green);
  background: var(--green-soft);
}
.inline-status {
  color: #c7a05a;
  font-size: 9px;
  font-weight: 400;
  margin-left: 8px;
}
.inline-status.ok {
  color: var(--green);
}
.helper-actions {
  display: flex;
  align-items: center;
  gap: 12px;
}
.helper-actions .text-button {
  font-size: 10px;
}
.info-note {
  font-size: 10px;
  margin-top: 18px;
}
.kernel-version {
  max-width: 280px;
  overflow-wrap: anywhere;
}
.security-card {
  padding: 26px 22px;
}
.security-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 61px;
  height: 61px;
  background: var(--lavender);
  color: var(--primary);
  border-radius: 18px;
  margin-bottom: 22px;
}
.security-card h2 {
  font-size: 15px;
  margin-bottom: 12px;
}
.security-card > p {
  font-size: 11px;
  color: var(--muted);
  line-height: 2;
  margin-bottom: 24px;
}
.diagnostic-row {
  display: flex;
  justify-content: space-between;
  font-size: 10px;
  padding: 10px 0;
  border-bottom: 1px solid var(--border);
  gap: 10px;
}
.diagnostic-row span {
  color: var(--muted);
  flex-shrink: 0;
}
.diagnostic-row strong {
  font-weight: 400;
  text-align: right;
  overflow-wrap: anywhere;
}
.security-card > .text-button {
  margin-top: 22px;
  font-size: 11px;
}
.help-card {
  padding: 27px 22px;
}
.help-card > svg {
  color: #a79cb9;
}
.help-card h3 {
  margin: 12px 0 7px;
  font-size: 13px;
}
.help-card p {
  font-size: 11px;
  color: var(--muted);
  line-height: 1.9;
}
.help-card .text-button {
  font-size: 11px;
}
.error-note {
  margin-bottom: 20px;
}
@media (max-width: 1120px) {
  .settings-grid {
    grid-template-columns: 1fr;
  }
  .settings-grid > aside {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 20px;
  }
  .security-card {
    padding: 22px;
  }
  .setting-row p {
    font-size: 11px;
  }
}
@media (max-width: 560px) {
  .setting-row {
    gap: 13px;
    padding: 18px 0;
  }
  .setting-row > div:first-child {
    min-width: 0;
  }
  .setting-row p {
    font-size: 10px;
    max-width: 195px;
  }
  .setting-row strong {
    font-size: 11px;
  }
  .settings-grid > aside {
    grid-template-columns: 1fr;
  }
  .helper-row {
    flex-wrap: wrap;
  }
  .segmented button {
    padding: 6px 8px;
  }
  .inline-status {
    display: block;
    margin: 4px 0 0;
  }
  .info-note {
    line-height: 1.9;
  }
  .mode-select {
    max-width: 104px;
  }
}
</style>
