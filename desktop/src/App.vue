<script setup lang="ts">
import { Toaster } from "vue-sonner";
import { useI18n } from "vue-i18n";
import { computed, defineAsyncComponent, onMounted, onUnmounted, watch } from "vue";
import { useRouter, useRoute } from "vue-router";
import { isDesktop, listen } from "@/platform";
import { api } from "@/api";
import { notifyInBackground } from "@/utils/notify";
import type { UnlistenFn } from "@tauri-apps/api/event";
import AuthLayout from "@/components/AuthLayout.vue";
import {
  darkTheme,
  NConfigProvider,
  NDialogProvider,
  NLoadingBarProvider,
  NSpin,
  enUS,
  dateEnUS,
  zhCN,
  dateZhCN,
} from "naive-ui";
import { useThemeStore } from "@/stores/theme";
import { useAuthStore } from "@/stores/auth";
import { useSiteStore } from "@/stores/site";
import { useConnectionStore } from "@/stores/connection";
import { useNodesStore } from "@/stores/nodes";
import { useNodePreferences } from "@/stores/nodePreferences";
import { usePlanStore } from "@/stores/plan";
import { useFeaturesStore } from "@/stores/features";
import { isRouteEnabled } from "@/router";
import type { OutboundMode, TraySnapshot, TunnelMode, WindowLayout } from "@/types";

const AppShell = defineAsyncComponent(() => import("@/components/AppShell.vue"));
const { t, locale } = useI18n();
const theme = useThemeStore();
const auth = useAuthStore();
const site = useSiteStore();
const conn = useConnectionStore();
const router = useRouter();
const route = useRoute();
const resolvingSession = computed(() =>
  auth.bootstrapping || !route.matched.length || (route.meta.requiresAuth === true && !auth.session)
);
watch(() => auth.session, (next, prev) => {
  if (!next && prev) {
    useNodesStore().reset();
    usePlanStore().reset();
    void conn.endSession().catch(() => undefined);
    void router.replace('/login');
  }
}, { flush: 'sync' });
const features = useFeaturesStore();
watch(() => [features.config, route.name], () => {
  if (auth.session && route.meta.requiresAuth && !isRouteEnabled(route.name))
    void router.replace({ name: 'home' });
});

const naiveTheme = computed(() => (theme.dark ? darkTheme : null));
// Naive UI still draws the forms, dialogs and tables on the pages that have
// not been rebuilt yet. These overrides give it the same warm palette as
// styles/design.css. Naive does colour maths on these values, so they have to
// be literal colours rather than var(--token) references.
const themeOverrides = computed(() => {
  const c = theme.dark
    ? { bg: '#1d1815', surface: '#2a2320', sunken: '#221c19', border: '#3b312c', line: '#4a3e37', text: '#f6ede3', muted: '#c0aea0',
        primary: '#f6ab89', primaryHover: '#fbc3a8', primaryPressed: '#e89a78', fill: '#f2a680', fillHover: '#f7b794', fillPressed: '#e6966f',
        success: '#9fd3b2', warning: '#ecc88a', error: '#ffaaa3', info: '#a9c8da' }
    : { bg: '#faf4ea', surface: '#fffdf9', sunken: '#f6eee2', border: '#efe4d4', line: '#e6d8c5', text: '#3a2e28', muted: '#756358',
        primary: '#b4472a', primaryHover: '#983a20', primaryPressed: '#83321b', fill: '#f7b790', fillHover: '#f9c4a2', fillPressed: '#f2a67b',
        success: '#356b4e', warning: '#7a5a1e', error: '#a5372f', info: '#44657a' };
  const onFill = '#4a2415';
  return {
    common: {
      primaryColor: c.primary,
      primaryColorHover: c.primaryHover,
      primaryColorPressed: c.primaryPressed,
      primaryColorSuppl: c.primary,
      successColor: c.success, successColorHover: c.success, successColorPressed: c.success, successColorSuppl: c.success,
      warningColor: c.warning, warningColorHover: c.warning, warningColorPressed: c.warning, warningColorSuppl: c.warning,
      errorColor: c.error, errorColorHover: c.error, errorColorPressed: c.error, errorColorSuppl: c.error,
      infoColor: c.info, infoColorHover: c.info, infoColorPressed: c.info, infoColorSuppl: c.info,
      textColorBase: c.text,
      textColor1: c.text,
      textColor2: c.text,
      textColor3: c.muted,
      placeholderColor: c.muted,
      bodyColor: c.bg,
      cardColor: c.surface,
      modalColor: c.surface,
      popoverColor: c.surface,
      tableColor: c.surface,
      inputColor: c.surface,
      actionColor: c.sunken,
      hoverColor: c.sunken,
      borderColor: c.line,
      dividerColor: c.border,
      borderRadius: '12px',
      borderRadiusSmall: '10px',
      heightMedium: '40px',
      heightLarge: '48px',
      fontWeightStrong: '650',
      fontFamily: '"Plus Jakarta Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif',
    },
    Card: { borderRadius: '20px', borderColor: c.border },
    Dialog: { borderRadius: '20px' },
    Button: {
      fontWeight: '650',
      borderRadiusSmall: '10px',
      borderRadiusMedium: '12px',
      borderRadiusLarge: '15px',
      colorPrimary: c.fill,
      colorHoverPrimary: c.fillHover,
      colorPressedPrimary: c.fillPressed,
      colorFocusPrimary: c.fillHover,
      colorDisabledPrimary: c.fill,
      borderPrimary: '1px solid transparent',
      borderHoverPrimary: '1px solid transparent',
      borderPressedPrimary: '1px solid transparent',
      borderFocusPrimary: '1px solid transparent',
      borderDisabledPrimary: '1px solid transparent',
      textColorPrimary: onFill,
      textColorHoverPrimary: onFill,
      textColorPressedPrimary: onFill,
      textColorFocusPrimary: onFill,
      textColorDisabledPrimary: onFill,
      rippleColorPrimary: c.fill,
    },
    Input: {
      borderRadius: '14px',
      border: `1px solid ${c.line}`,
      borderHover: `1px solid ${theme.dark ? '#75655a' : '#f0c3a2'}`,
      borderFocus: '1px solid #ee8262',
      boxShadowFocus: '0 0 0 4px rgba(238, 130, 98, .16)',
      caretColor: c.primary,
    },
  };
});

// Tray menu → store/router. Keeping the action logic in the store (not the
// Rust tray handler) means auth/kernel-readiness checks live in one place.
const trayUnlisten: UnlistenFn[] = [];
let disposed = false;
function keepTrayListener(off: UnlistenFn) {
  if (disposed) off();
  else trayUnlisten.push(off);
}

// Tray and global-shortcut actions usually run while the window is hidden,
// so a failure is reported through a system notification (when allowed)
// instead of an in-app toast nobody would see.
const describe = (error: unknown) =>
  error instanceof Error
    ? error.message
    : typeof error === "object" && error && "message" in error
      ? String((error as { message: unknown }).message)
      : String(error);
async function trayConnect() {
  if (!auth.session) return;
  try {
    await conn.connect();
    localStorage.removeItem("xboard.manualDisconnect");
  } catch (error) {
    void notifyInBackground(t('ui.app.connectFailed'), describe(error));
  }
}
async function trayDisconnect() {
  try {
    await conn.disconnect();
    localStorage.setItem("xboard.manualDisconnect", "1");
  } catch (error) {
    void notifyInBackground(t('ui.app.disconnectFailed'), describe(error));
  }
}

async function setupTrayListeners() {
  keepTrayListener(await listen("tray://connect", () => void trayConnect()));
  keepTrayListener(
    await listen("tray://disconnect", () => void trayDisconnect()),
  );
  keepTrayListener(
    await listen("tray://toggle-connection", () => {
      void (conn.isConnected || conn.isBusy ? trayDisconnect() : trayConnect());
    }),
  );
  keepTrayListener(
    await listen<string>("tray://set-mode", (e) => {
      const next = e.payload === "system_proxy" ? "system_proxy" : "tun";
      void conn
        .setMode(next as TunnelMode)
        .catch((error) => notifyInBackground(t('ui.app.tunnelChangeFailed'), describe(error)));
    }),
  );
  keepTrayListener(
    await listen<OutboundMode>("tray://set-outbound", (e) => {
      void conn
        .setOutboundMode(e.payload)
        .catch((error) => notifyInBackground(t('ui.app.modeChangeFailed'), describe(error)));
    }),
  );
  keepTrayListener(
    await listen<{ group: string; name: string }>("tray://select-node", (e) => {
      const { group, name } = e.payload;
      void conn
        .selectProxy(group, name)
        .then(() => {
          if (group === conn.primaryGroup?.name) useNodePreferences().select(name);
        })
        .catch((error) => notifyInBackground(t('ui.app.nodeChangeFailed'), describe(error)));
    }),
  );
  keepTrayListener(
    await listen("tray://open-nodes", () => {
      void router.push("/nodes").catch(() => undefined);
    }),
  );
  keepTrayListener(
    await listen("tray://open-logs", () => {
      void router.push({ name: "logs" }).catch(() => undefined);
    }),
  );
}

// Keep the native tray menu in step with what the stores know. The Rust side
// ignores a snapshot identical to the last one, so this can run freely.
const traySnapshot = computed<TraySnapshot>(() => ({
  locale: locale.value === "en-US" ? "en-US" : "zh-CN",
  signed_in: !!auth.session,
  connected: conn.isConnected,
  busy: conn.isBusy,
  tunnel_mode: conn.mode,
  outbound_mode: conn.outboundMode,
  group: conn.primaryGroup?.name ?? null,
  nodes: conn.primaryGroup?.all ?? [],
  current: conn.primaryGroup?.now ?? null,
}));
if (isDesktop)
  watch(
    traySnapshot,
    (snapshot) => void api.updateTray(snapshot).catch(() => undefined),
    { immediate: true },
  );

// The sign-in screens get a compact window and the workspace a roomy one.
// Nothing is reported while the session is still being resolved, so the
// window never resizes for a screen that is not actually shown.
const windowLayout = computed<WindowLayout | null>(() =>
  resolvingSession.value ? null : route.meta.requiresAuth ? "workspace" : "sign_in",
);
if (isDesktop)
  watch(
    windowLayout,
    (layout) => {
      if (layout) void api.setWindowLayout(layout).catch(() => undefined);
    },
    { immediate: true },
  );

// Hydrate session + warm site config in parallel. Bootstrap rejection is
// already swallowed inside the store; we don't surface anything here.
onMounted(() => {
  auth.bootstrap();
  site.ensure().catch(() => undefined);
  void setupTrayListeners().catch(() => undefined);
});

onUnmounted(() => {
  disposed = true;
  trayUnlisten.forEach((fn) => fn());
  trayUnlisten.length = 0;
});
</script>

<template>
  <NConfigProvider :theme="naiveTheme" :theme-overrides="themeOverrides" :locale="locale === 'en-US' ? enUS : zhCN" :date-locale="locale === 'en-US' ? dateEnUS : dateZhCN">
    <NLoadingBarProvider>
      <NDialogProvider>
        <NSpin :show="resolvingSession" :aria-busy="resolvingSession" class="bootstrap-veil">
          <template v-if="!resolvingSession">
            <AppShell v-if="route.meta.requiresAuth" />
            <AuthLayout v-else><RouterView /></AuthLayout>
          </template>
        </NSpin>
        <Toaster
          position="bottom-right"
          :theme="theme.dark ? 'dark' : 'light'"
          :offset="20"
          :container-aria-label="locale === 'en-US' ? 'Notifications' : '通知'"
        />
      </NDialogProvider>
    </NLoadingBarProvider>
  </NConfigProvider>
</template>

<style scoped>
.bootstrap-veil {
  min-height: 100vh;
}
.bootstrap-veil :deep(.n-spin-content) {
  min-height: 100vh;
}
</style>
