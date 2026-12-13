<script setup lang="ts">
import { toast as message } from "vue-sonner";
import { computed, h, onMounted, onUnmounted, ref, watch } from "vue";
import { useDialog } from "naive-ui";
import UiSwitch from "@/components/UiSwitch.vue";
import { useI18n } from "vue-i18n";
import {
  isPermissionGranted,
  requestPermission,
} from "@tauri-apps/plugin-notification";
import { open as shellOpen } from "@tauri-apps/plugin-shell";
import NetworkSettingsPanel from "@/components/NetworkSettings.vue";
import NetworkDiagnostics from "@/components/NetworkDiagnostics.vue";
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
import { isDesktop, listen } from "@/platform";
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
  KernelVersion,
  KernelUpdateInfo,
  KernelUpdateProgress,
  HelperStatus,
  HotkeyAction,
  HotkeyBinding,
  LaunchSettings,
} from "@/types";
const theme = useThemeStore(),
  conn = useConnectionStore(),
  features = useFeaturesStore(),
  background = useBackgroundStore(),
  dialog = useDialog(),
  { t, locale } = useI18n({ useScope: "global" });
const { t: localLabel } = useI18n({
  useScope: "local",
  messages: {
    "zh-CN": { unavailableTun: "当前环境无法启用 TUN，可选择系统代理。" },
    "en-US": {
      unavailableTun:
        "TUN is unavailable in this environment. You can use system proxy.",
    },
  },
});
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
  kernel = ref<KernelVersion | null>(null),
  kernelUpdate = ref<KernelUpdateInfo | null>(null),
  kernelBusy = ref<"" | "check" | "apply" | "restore">(""),
  kernelProgress = ref<KernelUpdateProgress | null>(null),
  health = ref<KernelHealth | null>(null),
  helper = ref<HelperStatus | null>(null),
  launch = ref<LaunchSettings | null>(null),
  launchBusy = ref(false),
  hotkeys = ref<HotkeyBinding[]>([]),
  recording = ref<HotkeyAction | null>(null),
  hotkeyBusy = ref(false),
  error = ref("");
const isMac = /Mac/i.test(navigator.userAgent);
const hotkeyActions = computed<
  { action: HotkeyAction; title: string; description: string }[]
>(() => [
  {
    action: "toggle_connection",
    title: t("ui.preferences.toggleConnection"),
    description: t("ui.preferences.toggleConnectionHelp"),
  },
  {
    action: "toggle_window",
    title: t("ui.preferences.toggleWindow"),
    description: t("ui.preferences.toggleWindowHelp"),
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
        : t("ui.preferences.recordShortcut"),
    };
  }),
);
const lastRefresh = computed(() =>
  background.lastSubscriptionRefresh
    ? t("ui.preferences.lastSync") +
      new Date(background.lastSubscriptionRefresh).toLocaleTimeString(
        locale.value,
        {
          hour: "2-digit",
          minute: "2-digit",
        },
      )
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
  if (result[1].status === "fulfilled") applyKernel(result[1].value);
  if (result[2].status === "fulfilled") health.value = result[2].value;
  if (result[3].status === "fulfilled") helper.value = result[3].value;
  if (result[4].status === "fulfilled") guard.value = result[4].value;
  if (result[5].status === "fulfilled") launch.value = result[5].value;
  if (result[6].status === "fulfilled") hotkeys.value = result[6].value;
  if (result.some((r) => r.status === "rejected"))
    error.value = t("ui.preferences.stateUnavailable");
  if (isDesktop)
    try {
      notifications.value = await isPermissionGranted();
    } catch {}
  loading.value = false;
}
function applyKernel(value: KernelVersion) {
  kernel.value = value;
  kernelVersion.value = value.version || value.raw;
}
async function refreshKernel() {
  try {
    applyKernel(await api.kernelVersion());
  } catch {
    /* Keep the last known version on screen. */
  }
}
const previewTransport = computed(
  () => features.config?.transport_mode === "preview",
);
// "v1.19.31 · 已在线升级 · 安装包自带 v1.19.30" / "v1.19.30 · 随安装包"
const kernelSource = computed(() => {
  const info = kernel.value;
  if (!info?.version) return "";
  return info.source === "upgraded"
    ? t("ui.preferences.kernelUpgraded", {
        version: info.bundled_version || "—",
      })
    : t("ui.preferences.kernelBundled");
});
// Only worth a line when TUN runs something else than the main kernel.
const kernelTunNote = computed(() => {
  const info = kernel.value;
  if (!info?.tun_version || info.tun_version === info.version) return "";
  return (
    t("ui.preferences.kernelTunVersion", { version: info.tun_version }) +
    (info.tun_upgrade_supported === false
      ? t("ui.preferences.kernelTunFollowsInstaller")
      : "")
  );
});
const kernelProgressText = computed(() => {
  const progress = kernelProgress.value;
  if (!progress) return "";
  const percent =
    progress.total > 0
      ? Math.min(100, Math.floor((progress.downloaded * 100) / progress.total))
      : 0;
  return t("ui.preferences.kernelStage." + progress.stage, { percent });
});
const kernelUpdateMeta = computed(() => {
  const info = kernelUpdate.value;
  if (!info?.update_available) return "";
  const date = info.published_at
    ? new Date(info.published_at).toLocaleDateString(locale.value)
    : "—";
  const size = info.size ? Math.max(1, Math.round(info.size / 1048576)) : "—";
  return t("ui.preferences.kernelPublished", { date, size });
});
async function checkKernel() {
  if (kernelBusy.value) return;
  kernelBusy.value = "check";
  try {
    const info = await api.kernelUpdateCheck();
    kernelUpdate.value = info;
    await refreshKernel();
    if (!info.update_available)
      message.success(
        t("ui.preferences.kernelUpToDate", { version: info.latest }),
      );
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    kernelBusy.value = "";
  }
}
async function openKernelNotes() {
  const url = kernelUpdate.value?.notes_url;
  if (!url) return;
  try {
    await shellOpen(url);
  } catch (e) {
    message.error(formatError(e, t));
  }
}
function confirmKernelUpgrade() {
  const info = kernelUpdate.value;
  if (!info?.update_available || kernelBusy.value) return;
  const lines = [t("ui.preferences.kernelConfirmBody")];
  if (conn.isConnected) lines.push(t("ui.preferences.kernelConfirmReconnect"));
  if (info.tun_needs_update) lines.push(t("ui.preferences.kernelConfirmAdmin"));
  dialog.info({
    title: t("ui.preferences.kernelConfirmTitle", { version: info.latest }),
    content: () =>
      h(
        "div",
        lines.map((line) => h("p", { style: "margin: 0 0 6px" }, line)),
      ),
    positiveText: t("ui.preferences.kernelConfirmGo"),
    negativeText: t("ui.preferences.kernelCancel"),
    onPositiveClick: () => void upgradeKernel(),
  });
}
async function upgradeKernel() {
  if (kernelBusy.value) return;
  kernelBusy.value = "apply";
  kernelProgress.value = { stage: "checking", downloaded: 0, total: 0 };
  try {
    const outcome = await api.kernelUpdateApply();
    kernelUpdate.value = null;
    message.success(
      t(
        outcome.reconnected
          ? "ui.preferences.kernelUpgradeDoneReconnected"
          : "ui.preferences.kernelUpgradeDone",
        { version: outcome.version },
      ),
    );
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    kernelBusy.value = "";
    kernelProgress.value = null;
    await refreshKernel();
  }
}
function confirmKernelRestore() {
  if (kernelBusy.value) return;
  dialog.warning({
    title: t("ui.preferences.kernelRestoreTitle"),
    content: t("ui.preferences.kernelRestoreBody", {
      version: kernel.value?.bundled_version || "—",
    }),
    positiveText: t("ui.preferences.kernelRestoreGo"),
    negativeText: t("ui.preferences.kernelCancel"),
    onPositiveClick: () => void restoreKernel(),
  });
}
async function restoreKernel() {
  if (kernelBusy.value) return;
  kernelBusy.value = "restore";
  kernelProgress.value = { stage: "switching", downloaded: 0, total: 0 };
  try {
    await api.kernelUpdateRestore();
    kernelUpdate.value = null;
    message.success(t("ui.preferences.kernelRestored"));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    kernelBusy.value = "";
    kernelProgress.value = null;
    await refreshKernel();
  }
}
function saveAuto(value: boolean) {
  try {
    localStorage.setItem("xboard.autoConnectOnStart", value ? "1" : "0");
    if (value) localStorage.removeItem("xboard.manualDisconnect");
    autoConnect.value = value;
    message.success(t("ui.preferences.launchSaved"));
  } catch {
    message.error(t("ui.preferences.saveFailed"));
  }
}
async function changeAutostart(value: boolean) {
  if (launchBusy.value) return;
  launchBusy.value = true;
  try {
    launch.value = await api.setAutostart(value);
    message.success(
      value
        ? t("ui.preferences.autostartOn")
        : t("ui.preferences.autostartOff"),
    );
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
    message.success(
      accelerator
        ? t("ui.preferences.shortcutSaved")
        : t("ui.preferences.shortcutCleared"),
    );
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
    message.warning(t("ui.preferences.modifierRequired"));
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
    message.success(t("ui.preferences.modeUpdated"));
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
    message.info(t("ui.preferences.desktopNotifications"));
    return;
  }
  try {
    notifications.value = (await requestPermission()) === "granted";
    message.info(
      notifications.value
        ? t("ui.preferences.notificationsEnabled")
        : t("ui.preferences.notificationsOff"),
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
    message.success(
      remove
        ? t("ui.preferences.helperRemoved")
        : t("ui.preferences.helperReady"),
    );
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
const sectionIndex = computed(() => [
  { id: "appearance", key: "appearanceStartup", icon: "sun" },
  { id: "network", key: "network", icon: "shield" },
  { id: "updates", key: "subscriptionUpdates", icon: "refresh" },
  ...(hotkeys.value.length
    ? [{ id: "shortcuts", key: "hotkeys", icon: "keyboard" }]
    : []),
  { id: "diagnostics", key: "diagnostics", icon: "activity" },
  { id: "about", key: "about", icon: "info" },
]);

const activeSection = ref("appearance");
function jumpToSection(id: string) {
  const section = document.getElementById("preferences-" + id);
  if (section) {
    activeSection.value = id;
    section.focus({ preventScroll: true });
    section.scrollIntoView({ block: "start" });
  }
}

let stopKernelProgress: (() => void) | null = null;
let preferencesMounted = false;
onMounted(() => {
  preferencesMounted = true;
  window.addEventListener("keydown", onHotkeyKeydown, true);
  void load();
  void listen<KernelUpdateProgress>("kernel-update://progress", (event) => {
    if (kernelBusy.value === "apply" || kernelBusy.value === "restore")
      kernelProgress.value = event.payload;
  }).then((off) => {
    if (preferencesMounted) stopKernelProgress = off;
    else off();
  });
  watch(
    sectionIndex,
    (index, _, cleanup) => {
      const sections = index.flatMap(({ id }) => {
        const element = document.getElementById("preferences-" + id);
        return element ? [{ id, element }] : [];
      });
      const observer = new IntersectionObserver(
        () => {
          const edge = window.innerHeight * 0.22;
          const visible = sections.filter(
            ({ element }) => element.getBoundingClientRect().top <= edge,
          );
          const atEnd =
            window.scrollY + window.innerHeight >=
            document.documentElement.scrollHeight - 2;
          activeSection.value =
            (atEnd ? sections.at(-1) : visible.at(-1))?.id ?? "appearance";
        },
        { rootMargin: "0px 0px -78% 0px" },
      );
      for (const { element } of sections) observer.observe(element);
      cleanup(() => observer.disconnect());
    },
    { immediate: true, flush: "post" },
  );
});
onUnmounted(() => {
  preferencesMounted = false;
  window.removeEventListener("keydown", onHotkeyKeydown, true);
  stopKernelProgress?.();
});
</script>
<template>
  <div class="preferences-page">
    <header class="page-heading prefs-heading">
      <h1>{{ $t("ui.preferences.settings") }}</h1>
      <button class="button small" :disabled="loading" @click="load">
        <AppIcon name="refresh" :size="15" :class="{ spin: loading }" />{{
          $t("ui.preferences.refreshStatus")
        }}
      </button>
    </header>
    <div v-if="error" class="error-note" role="alert">{{ error }}</div>
    <div class="settings-layout">
      <nav class="section-index" :aria-label="$t('ui.preferences.settings')">
        <button
          v-for="item in sectionIndex"
          :key="item.id"
          type="button"
          :aria-controls="'preferences-' + item.id"
          :aria-current="activeSection === item.id ? 'location' : undefined"
          @click="jumpToSection(item.id)"
        >
          <AppIcon :name="item.icon" :size="16" />
          <span>{{ $t("ui.preferences." + item.key) }}</span>
        </button>
      </nav>
      <div class="settings-main">
        <section
          id="preferences-appearance"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-appearance-title"
        >
          <h2 class="settings-title" id="prefs-appearance-title">
            {{ $t("ui.preferences.appearanceStartup") }}
          </h2>
          <div class="setting-row">
            <strong>{{ $t("ui.preferences.language") }}</strong>
            <LocaleSelect />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.theme") }}</strong>
            </div>
            <div
              class="segmented"
              role="group"
              :aria-label="$t('ui.preferences.theme')"
            >
              <button
                :class="{ active: !theme.dark }"
                :aria-pressed="!theme.dark"
                @click="theme.dark = false"
              >
                <AppIcon name="sun" :size="14" />{{
                  $t("ui.preferences.light")
                }}</button
              ><button
                :class="{ active: theme.dark }"
                :aria-pressed="theme.dark"
                @click="theme.dark = true"
              >
                <AppIcon name="moon" :size="14" />{{
                  $t("ui.preferences.dark")
                }}
              </button>
            </div>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.autoConnect") }}</strong>
              <p>{{ $t("ui.preferences.autoConnectHelp") }}</p>
            </div>
            <UiSwitch
              :value="autoConnect"
              :aria-label="$t('ui.preferences.autoConnect')"
              @update:value="saveAuto"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.launchAtLogin") }}</strong>
              <p>
                {{
                  launch && !launch.supported
                    ? $t("ui.preferences.launchUnsupported")
                    : $t("ui.preferences.launchHelp")
                }}
              </p>
            </div>
            <UiSwitch
              :value="!!launch?.autostart"
              :disabled="launchBusy || !launch?.supported"
              :aria-disabled="launchBusy || !launch?.supported"
              :aria-label="$t('ui.preferences.launchAtLogin')"
              @update:value="changeAutostart"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.silentStart") }}</strong>
              <p>{{ $t("ui.preferences.silentStartHelp") }}</p>
            </div>
            <UiSwitch
              :value="!!launch?.silent_start"
              :disabled="launchBusy || !launch?.autostart"
              :aria-disabled="launchBusy || !launch?.autostart"
              :aria-label="$t('ui.preferences.silentStart')"
              @update:value="changeSilentStart"
            />
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.supportNotifications") }}</strong>
              <p>{{ $t("ui.preferences.supportNotificationsHelp") }}</p>
            </div>
            <span v-if="notifications" class="badge enabled"
              ><AppIcon name="check" :size="12" />{{
                $t("ui.preferences.allowed")
              }}</span
            ><button v-else class="button small" @click="enableNotifications">
              {{ $t("ui.preferences.enableNotifications") }}
            </button>
          </div>
        </section>
        <section
          id="preferences-network"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-network-title"
        >
          <h2 class="settings-title" id="prefs-network-title">
            {{ $t("ui.preferences.network") }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.connectionMode") }}</strong>
              <p>
                {{
                  !health
                    ? $t("ui.preferences.checkingTun")
                    : health.tun_supported
                      ? $t("ui.preferences.tunHelp")
                      : localLabel("unavailableTun")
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
              <option value="system_proxy">
                {{ $t("ui.preferences.systemProxy") }}
              </option>
              <option
                v-if="health?.tun_supported || conn.mode === 'tun'"
                :disabled="!health?.tun_supported"
                value="tun"
              >
                {{ $t("ui.preferences.tun") }}
              </option>
            </select>
          </div>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.proxyGuard") }}</strong>
              <p>{{ $t("ui.preferences.proxyGuardHelp") }}</p>
            </div>
            <UiSwitch
              :value="guard"
              :disabled="loading"
              :aria-label="$t('ui.preferences.proxyGuard')"
              @update:value="changeGuard"
            />
          </div>
          <div v-if="helper?.supported" class="setting-row helper-row">
            <div>
              <strong
                >{{ $t("ui.preferences.tunService") }}
                <span class="inline-status" :class="{ ok: helper.reachable }">{{
                  helper.reachable
                    ? $t("ui.preferences.serviceRunning")
                    : helper.installed
                      ? $t("ui.preferences.repairNeeded")
                      : $t("ui.preferences.notInstalled")
                }}</span></strong
              >
              <p>{{ $t("ui.preferences.adminRequired") }}</p>
            </div>
            <div class="helper-actions">
              <button
                class="button small"
                :disabled="serviceBusy || conn.isBusy || conn.isConnected"
                @click="serviceAction(false)"
              >
                {{
                  serviceBusy
                    ? $t("ui.account.processing")
                    : helper.installed
                      ? $t("ui.preferences.repairService")
                      : $t("ui.preferences.installService")
                }}</button
              ><button
                v-if="helper.installed"
                class="text-button"
                :disabled="serviceBusy || conn.isBusy || conn.isConnected"
                @click="serviceAction(true)"
              >
                {{ $t("ui.preferences.uninstall") }}
              </button>
            </div>
          </div>
          <div v-if="conn.isConnected" class="info-note">
            {{ $t("ui.preferences.modeWarning") }}
          </div>
          <NetworkSettingsPanel />
        </section>
        <section
          id="preferences-updates"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-updates-title"
        >
          <h2 class="settings-title" id="prefs-updates-title">
            {{ $t("ui.preferences.subscriptionUpdates") }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.refreshInterval") }}</strong>
              <p>{{ $t("ui.preferences.refreshHelp") }}{{ lastRefresh }}</p>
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
              <strong>{{ $t("ui.preferences.autoUpdateCheck") }}</strong>
              <p>{{ $t("ui.preferences.autoUpdateHelp") }}</p>
            </div>
            <UiSwitch
              :value="background.autoCheckUpdate"
              :aria-label="$t('ui.preferences.autoUpdateCheck')"
              @update:value="background.setAutoCheckUpdate"
            />
          </div>
        </section>
        <section
          v-if="hotkeys.length"
          id="preferences-shortcuts"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-shortcuts-title"
        >
          <h2 class="settings-title" id="prefs-shortcuts-title">
            {{ $t("ui.preferences.hotkeys") }}
          </h2>
          <div v-for="row in hotkeyRows" :key="row.action" class="setting-row">
            <div>
              <strong
                >{{ row.title }}
                <span
                  v-if="row.inactive"
                  class="inline-status"
                  :title="$t('ui.preferences.shortcutUnavailable')"
                  >{{ $t("ui.preferences.inactive") }}</span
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
                {{
                  recording === row.action
                    ? $t("ui.preferences.pressKeys")
                    : row.label
                }}</button
              ><button
                v-if="row.bound"
                class="text-button"
                :disabled="hotkeyBusy"
                :aria-label="
                  $t('ui.preferences.clearPrefix') +
                  row.title +
                  $t('ui.preferences.shortcutSuffix')
                "
                @click="saveHotkey(row.action, null)"
              >
                {{ $t("ui.preferences.clearBinding") }}
              </button>
            </div>
          </div>
          <div class="info-note">
            {{ $t("ui.preferences.hotkeyHelp") }}
          </div>
        </section>
        <section
          id="preferences-diagnostics"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-diagnostics-title"
        >
          <h2 class="settings-title" id="prefs-diagnostics-title">
            {{ $t("ui.preferences.diagnostics") }}
          </h2>
          <p class="diagnostics-hint">{{ $t("ui.preferences.diagnosticsHint") }}</p>
          <NetworkDiagnostics />
          <div class="setting-row">
            <div>
              <strong>{{ $t("ui.preferences.runtimeLogs") }}</strong>
              <p>{{ $t("ui.preferences.runtimeLogsHint") }}</p>
            </div>
            <RouterLink to="/logs" class="button small logs-link">
              <AppIcon name="terminal" :size="15" />{{ $t("ui.preferences.viewLogs") }}
            </RouterLink>
          </div>
        </section>
        <section
          id="preferences-about"
          class="settings-section"
          tabindex="-1"
          aria-labelledby="prefs-about-title"
        >
          <h2 class="settings-title" id="prefs-about-title">
            {{ $t("ui.preferences.about") }}
          </h2>
          <div class="setting-row">
            <div>
              <strong>Sufe {{ appVersion || "—" }}</strong>
            </div>
            <button class="button small" :disabled="updateBusy" @click="update">
              {{
                updateBusy
                  ? $t("ui.preferences.checking")
                  : $t("ui.preferences.checkUpdates")
              }}
            </button>
          </div>
          <div class="setting-row kernel-row">
            <div>
              <strong
                >{{ $t("ui.preferences.kernel") }}
                <span
                  class="inline-status"
                  :class="{ ok: health?.mihomo_present }"
                  >{{
                    health?.mihomo_present
                      ? $t("ui.preferences.kernelReady")
                      : $t("ui.preferences.unchecked")
                  }}</span
                ></strong
              >
              <p>
                <span class="kernel-version">{{
                  previewTransport
                    ? $t("ui.preferences.previewKernel")
                    : kernelVersion || $t("ui.preferences.versionUnknown")
                }}</span
                ><template v-if="!previewTransport && kernelSource">
                  · {{ kernelSource }}</template
                >
              </p>
              <p v-if="!previewTransport && kernelTunNote">
                {{ kernelTunNote }}
              </p>
            </div>
            <div v-if="isDesktop && !previewTransport" class="helper-actions">
              <button
                v-if="kernel?.source === 'upgraded'"
                class="text-button"
                :disabled="!!kernelBusy || conn.isBusy"
                @click="confirmKernelRestore"
              >
                {{ $t("ui.preferences.kernelRestore") }}</button
              ><button
                class="button small"
                :disabled="!!kernelBusy"
                @click="checkKernel"
              >
                {{
                  kernelBusy === "check"
                    ? $t("ui.preferences.kernelChecking")
                    : $t("ui.preferences.kernelCheck")
                }}
              </button>
            </div>
          </div>
          <div
            v-if="kernelProgress"
            class="kernel-update"
            role="status"
            aria-live="polite"
          >
            <span>{{ kernelProgressText }}</span>
            <progress
              v-if="kernelProgress.stage === 'downloading' && kernelProgress.total"
              :value="kernelProgress.downloaded"
              :max="kernelProgress.total"
            />
          </div>
          <div
            v-else-if="kernelUpdate?.update_available"
            class="kernel-update"
          >
            <div>
              <strong>{{
                $t(
                  kernelUpdate.current === kernelUpdate.latest
                    ? "ui.preferences.kernelFoundTunOnly"
                    : "ui.preferences.kernelFound",
                  { version: kernelUpdate.latest },
                )
              }}</strong>
              <p>{{ kernelUpdateMeta }}</p>
            </div>
            <div class="helper-actions">
              <button
                v-if="kernelUpdate.notes_url && isDesktop"
                class="text-button"
                @click="openKernelNotes"
              >
                {{ $t("ui.preferences.kernelNotes") }}</button
              ><button
                class="button small primary"
                :disabled="!!kernelBusy || conn.isBusy"
                @click="confirmKernelUpgrade"
              >
                {{ $t("ui.preferences.kernelUpgrade") }}
              </button>
            </div>
          </div>
          <dl class="client-metadata">
            <div class="diagnostic-row">
              <dt>{{ $t("ui.preferences.channel") }}</dt>
              <dd>
                {{
                  features.config?.transport_mode === "stealth"
                    ? $t("ui.preferences.stealth")
                    : features.config?.transport_mode === "preview"
                      ? $t("ui.preferences.preview")
                      : "HTTPS"
                }}
              </dd>
            </div>
            <div class="diagnostic-row">
              <dt>{{ $t("ui.preferences.configSource") }}</dt>
              <dd>
                {{
                  features.config?.transport_mode === "preview"
                    ? $t("ui.preferences.preview")
                    : features.config?.config_source === "built_in"
                      ? $t("ui.preferences.builtIn")
                      : features.config?.config_source === "unavailable"
                        ? $t("ui.preferences.notReady")
                        : features.config?.config_source ||
                          $t("ui.preferences.builtIn")
                }}
              </dd>
            </div>
          </dl>
          <div class="support-links">
            <RouterLink
              :to="features.enabled('chatwoot') ? '/support' : '/tickets'"
              class="text-button"
            >
              <AppIcon name="headphones" :size="15" />{{
                $t("ui.preferences.contactSupport")
              }}
            </RouterLink>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
<style scoped>
.preferences-page {
  min-width: 0;
}
.prefs-heading {
  align-items: center;
  padding-bottom: 18px;
  margin-bottom: 0;
  border-bottom: 1px solid var(--border);
}
.prefs-heading h1 {
  margin: 0;
}
.settings-layout {
  display: grid;
  grid-template-columns: minmax(146px, 175px) minmax(0, 1fr);
  align-items: start;
}
.section-index {
  position: sticky;
  top: 16px;
  min-width: 0;
  display: grid;
  gap: 3px;
  padding: 20px 13px 16px 0;
}
.section-index button {
  display: flex;
  align-items: center;
  text-align: start;
  gap: 9px;
  padding: 9px 8px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 13px;
  line-height: 1.35;
}
.section-index svg {
  flex: 0 0 auto;
}
.section-index button[aria-current="location"] {
  background: var(--accent-soft);
  color: var(--primary);
  font-weight: 600;
}
.section-index button:hover,
.section-index button:focus-visible {
  background: var(--surface-soft);
  color: var(--primary);
}
.settings-main {
  min-width: 0;
  border-inline-start: 1px solid var(--border);
  padding-inline-start: clamp(20px, 3vw, 46px);
}
.settings-section {
  scroll-margin-block-start: 18px;
  padding: 24px 0 22px;
  border-bottom: 1px solid var(--border);
}
.settings-section:last-child {
  border-bottom: 0;
}
.settings-section:focus {
  outline: none;
}
.settings-section:focus-visible .settings-title {
  text-decoration: underline var(--primary);
  text-underline-offset: 5px;
}
.diagnostics-hint {
  margin: 0 0 14px;
  color: var(--muted);
  font-size: 13px;
}
.settings-title {
  font-size: 18px;
  line-height: 1.4;
  color: var(--text);
  margin: 0 0 8px;
  letter-spacing: -0.02em;
}
.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px 18px;
  padding: 12px 0;
  border-bottom: 1px solid var(--border);
}
.setting-row:last-child,
.setting-row:has(+ .info-note) {
  border-bottom: 0;
}
.setting-row > div:first-child {
  min-width: 0;
}
.setting-row strong {
  font-size: 13px;
  font-weight: 600;
  line-height: 1.5;
}
.setting-row p,
.info-note {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.6;
  overflow-wrap: anywhere;
}
.setting-row p {
  margin: 3px 0 0;
  max-width: 53ch;
}
.logs-link {
  flex-shrink: 0;
  color: var(--text);
}
.setting-row > button,
.setting-row > :deep([role="switch"]) {
  flex-shrink: 0;
}
.segmented {
  display: inline-flex;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--surface-soft);
}
.segmented button {
  background: transparent;
  border: 1px solid transparent;
  border-radius: 4px;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.4;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 8px;
}
.segmented .active {
  color: var(--text);
  background: var(--surface);
  border-color: var(--border);
}
.mode-select,
.setting-row :deep(.locale-select) {
  width: auto;
  max-width: 100%;
  min-height: 34px;
  padding: 5px 9px;
  font-size: 13px;
  border-radius: 5px;
}
.helper-actions,
.support-links {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 12px;
}
.hotkey-button,
.kernel-version {
  font-family: ui-monospace, "SFMono-Regular", monospace;
}
.kernel-row:has(+ .kernel-update) {
  border-bottom: 0;
}
.kernel-update {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px 18px;
  margin-bottom: 4px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--surface-soft);
  font-size: 12px;
  line-height: 1.6;
}
.kernel-update strong {
  font-size: 13px;
  font-weight: 600;
}
.kernel-update p {
  margin: 2px 0 0;
  color: var(--muted);
  overflow-wrap: anywhere;
}
.kernel-update progress {
  flex: 1 1 160px;
  max-width: 260px;
  height: 6px;
  accent-color: var(--primary);
}
.hotkey-button {
  border-bottom-width: 2px;
}
.hotkey-button.recording {
  border-color: var(--primary);
  color: var(--primary);
}
.badge,
.inline-status {
  font-size: 12px;
  color: var(--muted);
  background: transparent;
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.inline-status {
  margin-inline-start: 5px;
}
.badge.enabled,
.inline-status.ok {
  color: var(--green);
}
.info-note {
  margin: 8px 0 0;
  padding-inline-start: 10px;
  border-inline-start: 2px solid var(--border);
}
.client-metadata {
  margin: 0;
}
.diagnostic-row {
  display: flex;
  justify-content: space-between;
  gap: 14px;
  padding: 9px 0;
  border-bottom: 1px solid var(--border);
  font-size: 12px;
}
.diagnostic-row dt {
  color: var(--muted);
}
.diagnostic-row dd {
  margin: 0;
  overflow-wrap: anywhere;
}
.support-links {
  padding-top: 14px;
  gap: 14px;
}
.support-links .text-button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
@media (max-width: 980px) {
  .settings-layout {
    display: block;
  }
  .section-index {
    position: static;
    display: flex;
    flex-wrap: wrap;
    padding: 9px 0;
    gap: 2px 8px;
    border-bottom: 1px solid var(--border);
  }
  .section-index button {
    padding: 6px 4px;
    font-size: 12px;
  }
  .section-index svg {
    display: none;
  }
  .settings-main {
    border: 0;
    padding: 0;
  }
}
@media (max-width: 520px) {
  .settings-section {
    padding: 18px 0;
  }
  .setting-row {
    align-items: flex-start;
    flex-wrap: wrap;
  }
  .setting-row > div:first-child {
    flex: 1 1 125px;
  }
  .setting-row > .helper-actions {
    justify-content: flex-end;
  }
  .setting-row :deep([role="switch"]) {
    margin-top: 1px;
  }
  .mode-select {
    max-width: 52%;
  }
  .hotkey-button {
    white-space: normal;
  }
}
</style>
