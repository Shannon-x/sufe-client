<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, ref, nextTick, onMounted, onUnmounted, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useDialog } from 'naive-ui';
import AppIcon from './AppIcon.vue';
import BrandMark from './BrandMark.vue';
import { useAuthStore } from '@/stores/auth';
import { useConnectionStore } from '@/stores/connection';
import { useThemeStore } from '@/stores/theme';
import { useFeaturesStore, type Feature } from '@/stores/features';
import { usePlanStore } from '@/stores/plan';
import { useSupportStore } from '@/stores/support';
import { useNodesStore } from '@/stores/nodes';
import { useBackgroundStore } from '@/stores/background';
import { useI18n } from 'vue-i18n';
import { isDesktop, isPreview } from '@/platform';
import { bytes } from '@/utils/format';
import { formatError } from '@/utils/error';
import { offerUpdate } from '@/utils/updater';
const auth=useAuthStore(), conn=useConnectionStore(), theme=useThemeStore(), features=useFeaturesStore(), plans=usePlanStore();
const route=useRoute(), router=useRouter(), dialog=useDialog();
const mobileOpen = ref(false);
const mobileQuery = window.matchMedia('(max-width: 760px)');
const compact = ref(mobileQuery.matches);
const menuButton = ref<HTMLButtonElement>();
const closeButton = ref<HTMLButtonElement>();
const mainContent = ref<HTMLElement>();
function updateViewport() {
  compact.value = mobileQuery.matches;
  if (!compact.value) mobileOpen.value = false;
}
async function openMenu() {
  mobileOpen.value = true;
  await nextTick();
  closeButton.value?.focus();
}
async function closeMenu(destination: HTMLElement | undefined = menuButton.value) {
  mobileOpen.value = false;
  await nextTick();
  destination?.focus({ preventScroll: true });
}
function onSidebarClick(event: MouseEvent) {
  if (mobileOpen.value && event.target instanceof Element && event.target.closest('a')) {
    void closeMenu(mainContent.value);
  }
}
function trapMenuFocus(event: KeyboardEvent) {
  if (!compact.value || !mobileOpen.value) return;
  const links = (event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('a[href], button:enabled');
  const first = links[0], last = links[links.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}
onMounted(() => mobileQuery.addEventListener('change', updateViewport));
onUnmounted(() => mobileQuery.removeEventListener('change', updateViewport));
const support=useSupportStore();
watch(()=>[auth.session?.email,features.config?.chatwoot_base_url,features.config?.chatwoot_inbox_identifier,features.enabled('chatwoot')],()=>{
  if(auth.session&&features.enabled('chatwoot'))void support.start();else support.stop();
},{immediate:true});
type NavItem = { label: string; icon: string; path: string; feature?: Feature; also?: string[] };
// Six everyday destinations. Settings, announcements, theme and sign-out are
// utilities and sit in the icon row at the bottom of the sidebar.
const navigation = computed<NavItem[]>(() => {
  const items: NavItem[] = [
    { label: 'workspace.overview', icon: 'home', path: '/' },
    { label: 'workspace.nodes', icon: 'globe', path: '/nodes' },
    { label: 'workspace.plans', icon: 'bag', path: '/plans', feature: 'purchase' },
    { label: 'workspace.orders', icon: 'receipt', path: '/orders' },
    { label: 'workspace.rules', icon: 'rules', path: '/rules', feature: 'custom_rules' },
    { label: 'workspace.account', icon: 'user', path: '/account' },
  ];
  if (features.enabled('chatwoot') || features.enabled('tickets'))
    items.push({ label: 'workspace.help', icon: 'help', path: features.enabled('chatwoot') ? '/support' : '/tickets', also: ['/support', '/tickets'] });
  return items.filter(item => !item.feature || features.enabled(item.feature));
});
const used=computed(()=> (auth.subscribe?.u||0)+(auth.subscribe?.d||0));
const total=computed(()=> auth.subscribe?.transfer_enable||0);
const percent=computed(()=>total.value?Math.min(100,used.value/total.value*100):0);
const active=(path:string)=>path==='/'?route.path==='/':route.path.startsWith(path);
const current = (item: NavItem) => (item.also ?? [item.path]).some(active);
const planName = computed(() => plans.nameFor(auth.subscribe?.plan_id) || (auth.subscribe?.plan_id ? t('workspace.subscription') : t('workspace.noSubscription')));
const daysLeft = computed(() => auth.subscribe?.expired_at ? Math.ceil((auth.subscribe.expired_at * 1000 - Date.now()) / 86400000) : null);
const planState = computed(() => {
  if (!auth.subscribe?.plan_id) return { tone: 'idle', label: t('workspace.pending') };
  if (daysLeft.value !== null && daysLeft.value <= 0) return { tone: 'ended', label: t('workspace.expired') };
  return { tone: 'active', label: t('workspace.active') };
});
const expiryLine = computed(() => {
  if (!auth.subscribe?.plan_id) return t('workspace.noSubscription');
  if (daysLeft.value === null) return t('workspace.noExpiry');
  if (daysLeft.value <= 0) return t('workspace.expired');
  return t('workspace.expiresIn', { days: daysLeft.value });
});
const statusTone = computed(() => ({ online: conn.isConnected, busy: conn.isBusy }));
const statusLabel = computed(() => conn.isConnected ? t('workspace.chipOn') : conn.isBusy ? t('workspace.connecting') : t('workspace.disconnected'));
const userName = computed(() => auth.session?.email?.split('@')[0] || t('workspace.myAccount'));
watch(() => route.path, () => { if (mobileOpen.value) void closeMenu(mainContent.value); });
let timer: number|undefined;
const nodes=useNodesStore(), background=useBackgroundStore(), {t}=useI18n();
// Subscription auto-update: re-read the plan and node list on a timer. A
// running connection is never interrupted; if the node list changed the user
// is offered a reconnect instead.
const nodeSignature=()=>nodes.raw.map(n=>`${n.name}|${n.kind}|${n.server}|${n.port}`).sort().join('\n');
let refreshTimer: number|undefined, refreshing=false;
async function refreshSubscription(){
  if(refreshing||!auth.session)return;
  refreshing=true;
  const owner = auth.session;
  try{
    const before=nodes.fetchedAt?nodeSignature():null;
    const [subscription] = await Promise.allSettled([auth.refreshSubscribe(),nodes.refresh()]);
    if(auth.session !== owner || nodes.lastError)return;
    if (subscription.status === 'fulfilled') background.lastSubscriptionRefresh=Date.now();
    if(before!==null&&before!==nodeSignature()&&conn.isConnected)background.nodesChanged=true;
  }finally{refreshing=false;}
}
watch(()=>background.subscriptionRefreshMinutes,minutes=>{
  clearInterval(refreshTimer);refreshTimer=undefined;
  if(minutes>0)refreshTimer=window.setInterval(()=>void refreshSubscription(),minutes*60000);
},{immediate:true});
// Every new connection downloads the subscription again, so the notice is
// only meaningful for the connection that was running when it appeared.
watch(()=>conn.state.kind,kind=>{if(kind!=='connected')background.nodesChanged=false;});
const reconnecting=ref(false);
async function reconnectForNodes(){
  if(reconnecting.value)return;
  reconnecting.value=true;
  try{await conn.disconnect();await conn.connect();}
  catch(e){message.error(formatError(e,t));}
  finally{reconnecting.value=false;}
}
// One quiet version check per app start, a few seconds in so it never
// competes with sign-in or an automatic connection.
let updateTimer: number|undefined;
function scheduleUpdateCheck(){
  if(!isDesktop||!background.autoCheckUpdate||sessionStorage.getItem('sufe.updateChecked')==='1')return;
  updateTimer=window.setTimeout(()=>{
    if (!background.autoCheckUpdate) return;
    sessionStorage.setItem('sufe.updateChecked','1');
    void offerUpdate({dialog,message,silent:true,describe:e=>formatError(e,t),disconnect:async()=>{if(conn.isConnected||conn.isBusy)await conn.disconnect();}});
  },8000);
}
onMounted(()=>{ void conn.hydrate().catch(()=>undefined); void features.ensure(); void plans.ensure(); timer=window.setInterval(()=>void features.ensure(true),60000); scheduleUpdateCheck(); });
onUnmounted(()=>{clearInterval(timer);clearInterval(refreshTimer);clearTimeout(updateTimer);support.stop();});
async function signOut(){
  try { if(conn.isConnected||conn.isBusy) await conn.disconnect(); await auth.logout(); await router.replace('/login'); }
  catch {message.error(t('workspace.logoutFailed'));}
}
function logout(){dialog.warning({title:t('workspace.logoutHeading'),content:t('workspace.logoutDetail'),positiveText:t('workspace.logout'),negativeText:t('workspace.cancel'),onPositiveClick:signOut});}
</script>
<template>
  <div class="app-layout">
    <div v-if="mobileOpen" class="nav-overlay" aria-hidden="true" @click="closeMenu()" />
    <aside
      id="workspace-navigation"
      class="sidebar"
      :class="{ open: mobileOpen }"
      :inert="compact && !mobileOpen"
      :aria-hidden="(compact && !mobileOpen) || undefined"
      :role="mobileOpen ? 'dialog' : undefined"
      :aria-modal="mobileOpen || undefined"
      :aria-label="t('workspace.navigation')"
      @click="onSidebarClick"
      @keydown.esc="mobileOpen && closeMenu()"
      @keydown.tab="trapMenuFocus"
    >
      <button
        v-if="mobileOpen"
        ref="closeButton"
        class="drawer-close"
        :aria-label="t('workspace.closeNav')"
        @click="closeMenu()"
      >
        <AppIcon name="close" :size="18" />
      </button>
      <RouterLink to="/" class="brand">
        <BrandMark :size="34" />
        <span>{{ features.config?.brand_name || "Sufe" }}</span>
      </RouterLink>
      <nav class="primary-nav" :aria-label="t('workspace.navigation')">
        <RouterLink
          v-for="item in navigation"
          :key="item.label"
          :to="item.path"
          :class="{ active: current(item) }"
          :aria-current="current(item) ? 'page' : undefined"
        >
          <AppIcon :name="item.icon" :size="19" /><span>{{ t(item.label) }}</span>
          <em v-if="item.also && support.unread" class="nav-count">{{ support.unread }}</em>
        </RouterLink>
      </nav>
      <div class="sidebar-bottom">
        <!-- One status pill for the whole app, so every page shows whether
             the connection is up. A narrow window shows it in the top bar. -->
        <span v-if="!compact" class="connection-label wide" :class="statusTone" role="status"><i />{{ statusLabel }}</span>
        <RouterLink :to="features.enabled('purchase') ? '/plans' : '/account'" class="plan-mini">
          <span class="plan-head">
            <strong>{{ planName }}</strong>
            <span class="plan-state" :class="planState.tone">{{ planState.label }}</span>
          </span>
          <template v-if="total">
            <span class="plan-track"><i :style="{ width: percent + '%' }" /></span>
            <span class="plan-line">
              <span>{{ t("workspace.usedShort", { amount: bytes(used) }) }}</span>
              <span>{{ t("workspace.totalShort", { amount: bytes(total, 0) }) }}</span>
            </span>
          </template>
          <span v-else class="plan-line">{{
            auth.subscribe?.plan_id ? t("workspace.managePlan") : t("workspace.chooseSubscription")
          }}</span>
        </RouterLink>
        <RouterLink to="/account" class="me" :title="auth.session?.email">
          <span class="avatar">{{ (auth.session?.email?.[0] || "S").toUpperCase() }}</span>
          <span class="me-copy">
            <strong>{{ userName }}</strong>
            <small>{{ expiryLine }}</small>
          </span>
        </RouterLink>
        <div class="utilities">
          <RouterLink
            to="/settings"
            class="utility"
            :class="{ active: active('/settings') || active('/logs') }"
            :title="t('workspace.settings')"
            :aria-label="t('workspace.settings')"
            :aria-current="active('/settings') ? 'page' : undefined"
          >
            <AppIcon name="settings" :size="19" />
          </RouterLink>
          <RouterLink
            v-if="features.enabled('notice')"
            to="/notices"
            class="utility"
            :class="{ active: active('/notices') }"
            :title="t('workspace.notices')"
            :aria-label="t('workspace.notices')"
            :aria-current="active('/notices') ? 'page' : undefined"
          >
            <AppIcon name="bell" :size="19" />
          </RouterLink>
          <button
            class="utility"
            :title="theme.dark ? t('workspace.lightTheme') : t('workspace.darkTheme')"
            :aria-label="theme.dark ? t('workspace.lightTheme') : t('workspace.darkTheme')"
            @click="theme.toggle"
          >
            <AppIcon :name="theme.dark ? 'sun' : 'moon'" :size="19" />
          </button>
          <button
            class="utility"
            :title="t('workspace.logout')"
            :aria-label="t('workspace.logout')"
            @click="logout"
          >
            <AppIcon name="logout" :size="19" />
          </button>
        </div>
      </div>
    </aside>

    <div class="workspace" :inert="mobileOpen">
      <header v-if="compact" class="workspace-header">
        <button
          class="mobile-menu"
          ref="menuButton"
          :aria-label="t('workspace.openNav')"
          aria-controls="workspace-navigation"
          :aria-expanded="mobileOpen"
          @click="openMenu"
        >
          <AppIcon name="menu" :size="20" />
        </button>
        <span class="header-brand"><BrandMark :size="26" />{{ features.config?.brand_name || "Sufe" }}</span>
        <span class="connection-label" :class="statusTone" role="status"><i />{{ statusLabel }}</span>
      </header>
      <div v-if="isPreview" class="preview-banner">
        <AppIcon name="info" :size="14" />{{ t("workspace.preview") }}
      </div>
      <div v-if="background.nodesChanged && conn.isConnected" class="nodes-notice" role="status">
        <AppIcon name="refresh" :size="15" /><span>{{ t("workspace.nodesChanged") }}</span
        ><button class="text-button" :disabled="reconnecting" @click="reconnectForNodes">
          {{ reconnecting ? t("workspace.reconnecting") : t("workspace.reconnect") }}</button
        ><button class="text-button muted" @click="background.nodesChanged = false">
          {{ t("workspace.later") }}
        </button>
      </div>
      <RouterLink
        v-if="features.enabled('chatwoot') && support.unread && route.path !== '/support'"
        to="/support"
        class="support-notice"
        ><AppIcon name="chat" :size="18" /><span
          >{{ t("workspace.supportUnread", { count: support.unread })
          }}<small>{{ support.latestNotice || t("workspace.viewChat") }}</small></span
        ><AppIcon name="chevron" :size="15"
      /></RouterLink>
      <main ref="mainContent" tabindex="-1" id="main-content" class="workspace-content">
        <RouterView />
      </main>
    </div>
  </div>
</template>
<style scoped>
.app-layout {
  --sidebar-width: 208px;
  --workspace-pad: clamp(20px, 2.5vw, 30px);
  display: flex;
  min-height: 100vh;
}
.sidebar {
  position: fixed;
  inset: 0 auto 0 0;
  z-index: 40;
  display: flex;
  flex-direction: column;
  width: var(--sidebar-width);
  padding: 22px 14px 14px;
  background: var(--side);
  color: var(--text);
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--border) transparent;
  overscroll-behavior: contain;
}
.sidebar > * {
  flex-shrink: 0;
}
.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 8px 20px;
  color: var(--text);
  font: 800 22px/1 var(--font-brand);
  letter-spacing: -0.01em;
}
.brand > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding-block: 4px;
}
.primary-nav {
  display: grid;
  gap: 3px;
}
.primary-nav a {
  display: flex;
  align-items: center;
  gap: 11px;
  min-height: 42px;
  padding: 0 12px;
  border-radius: 13px;
  color: var(--muted);
  font-weight: 550;
  transition: background-color 140ms ease, color 140ms ease;
}
.primary-nav a svg {
  flex: none;
}
.primary-nav a:hover {
  background: color-mix(in srgb, var(--surface) 55%, transparent);
  color: var(--text);
}
.primary-nav a.active {
  background: var(--surface);
  color: var(--text);
  font-weight: 650;
  box-shadow: var(--shadow-raised);
}
.primary-nav a.active svg {
  color: var(--primary);
}
.nav-count {
  margin-left: auto;
  min-width: 20px;
  height: 20px;
  padding: 0 6px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--primary);
  font-size: 11px;
  font-style: normal;
  font-weight: 700;
  line-height: 20px;
  text-align: center;
}
.sidebar-bottom {
  margin-top: auto;
  padding-top: 20px;
}
.plan-mini {
  display: block;
  padding: 14px;
  border-radius: 18px;
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow);
  transition: transform 140ms ease;
}
.plan-mini:hover {
  transform: translateY(-1px);
}
.plan-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.plan-head strong {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 700;
}
.plan-state {
  flex: none;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--sunken);
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 600;
}
.plan-state.active {
  background: var(--green-soft);
  color: var(--green);
}
.plan-state.ended {
  background: var(--red-soft);
  color: var(--red);
}
.plan-track {
  display: block;
  height: 7px;
  margin: 11px 0 8px;
  border-radius: 4px;
  background: var(--sunken);
  overflow: hidden;
}
.plan-track i {
  display: block;
  height: 100%;
  min-width: 7px;
  border-radius: 4px;
  background: linear-gradient(90deg, var(--peach), var(--accent));
}
.plan-line {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  color: var(--muted);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}
.plan-head + .plan-line {
  margin-top: 6px;
}
.me {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 8px;
  padding: 8px 6px;
  border-radius: 14px;
  color: var(--text);
}
.me:hover {
  background: color-mix(in srgb, var(--surface) 55%, transparent);
}
.avatar {
  display: grid;
  place-items: center;
  flex: none;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  background: var(--warning-soft);
  color: var(--warning);
  font-weight: 750;
}
.me-copy {
  min-width: 0;
  line-height: 1.3;
}
.me-copy strong,
.me-copy small {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.me-copy strong {
  font-size: 13px;
  font-weight: 650;
}
.me-copy small {
  color: var(--muted);
  font-size: 11.5px;
}
.utilities {
  display: flex;
  justify-content: space-between;
  margin-top: 4px;
  padding: 0 2px;
}
.utility,
.drawer-close,
.mobile-menu {
  display: inline-grid;
  place-items: center;
  width: 38px;
  height: 38px;
  padding: 0;
  border: 0;
  border-radius: var(--r-sm);
  background: transparent;
  color: var(--muted);
  transition: background-color 140ms ease, color 140ms ease;
}
.utility:hover,
.drawer-close:hover,
.mobile-menu:hover {
  background: var(--surface);
  color: var(--text);
}
.utility.active {
  background: var(--surface);
  color: var(--primary);
  box-shadow: var(--shadow-raised);
}
.drawer-close {
  position: absolute;
  top: 20px;
  right: 12px;
}
.workspace {
  flex: 1;
  margin-left: var(--sidebar-width);
  min-width: 0;
  display: flex;
  flex-direction: column;
}
/* The top bar only exists in a narrow window, where the sidebar is a drawer. */
.workspace-header {
  position: sticky;
  top: 0;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 52px;
  padding: 0 12px 0 8px;
  background: color-mix(in srgb, var(--bg) 92%, transparent);
  backdrop-filter: blur(10px);
}
.header-brand {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  font: 800 18px/1 var(--font-brand);
}
.connection-label {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  margin-left: auto;
  padding: 0 11px;
  height: 28px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--text) 6%, transparent);
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 650;
  white-space: nowrap;
}
.connection-label.wide {
  display: flex;
  margin: 0 0 10px;
  height: 32px;
  padding: 0 12px;
}
.connection-label i {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--faint);
}
.connection-label.online {
  background: var(--green-soft);
  color: var(--green);
}
.connection-label.online i {
  background: var(--green-dot);
}
.connection-label.busy {
  background: var(--warning-soft);
  color: var(--warning);
}
.connection-label.busy i {
  background: currentColor;
}
.workspace-content {
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 1480px;
  min-width: 0;
  margin: 0 auto;
  padding: 26px var(--workspace-pad) 28px;
  flex: 1;
}
/* Pages keep their natural height; the home page may grow to fill the window. */
.workspace-content > :deep(*) {
  flex: 0 0 auto;
}
.workspace-content > :deep(.dashboard) {
  flex: 1 0 auto;
}
.workspace-content:focus {
  outline: none;
}
.preview-banner,
.nodes-notice {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 12px var(--workspace-pad) -10px;
  padding: 8px 14px;
  border-radius: var(--r-sm);
  font-size: 12.5px;
  line-height: 1.5;
}
.preview-banner {
  background: var(--sunken);
  color: var(--muted);
}
.preview-banner svg,
.nodes-notice svg {
  flex: none;
}
.nodes-notice {
  flex-wrap: wrap;
  background: var(--accent-soft);
  color: var(--primary);
}
.nodes-notice span {
  margin-right: auto;
}
.nodes-notice .text-button {
  font-size: 12.5px;
}
.nodes-notice .text-button.muted {
  color: var(--muted);
}
.support-notice {
  position: fixed;
  right: 24px;
  bottom: 24px;
  z-index: 30;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 13px 16px;
  border-radius: var(--r-md);
  background: var(--surface);
  color: var(--primary);
  box-shadow: var(--shadow-float);
  font-size: 13px;
  max-width: calc(100vw - 36px);
}
.support-notice small {
  display: block;
  margin-top: 3px;
  color: var(--muted);
  font-size: 12px;
  max-width: 240px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.nav-overlay {
  position: fixed;
  inset: 0;
  z-index: 39;
  background: rgba(58, 46, 40, 0.38);
}
@media (max-height: 700px) {
  .sidebar {
    padding-top: 16px;
  }
  .brand {
    padding-bottom: 14px;
  }
  .primary-nav a {
    min-height: 38px;
  }
  .sidebar-bottom {
    padding-top: 12px;
  }
}
@media (max-width: 760px) {
  :global(body:has(.sidebar.open)) {
    overflow: hidden;
  }
  .app-layout {
    --workspace-pad: 16px;
  }
  .sidebar {
    width: 240px;
    max-width: calc(100vw - 40px);
    transform: translateX(-100%);
    visibility: hidden;
    transition: transform 0.18s ease;
    box-shadow: var(--shadow-float);
  }
  .sidebar.open {
    transform: translateX(0);
    visibility: visible;
  }
  .brand {
    padding-right: 42px;
  }
  .workspace {
    margin-left: 0;
  }
  .workspace :deep(:focus-visible) {
    scroll-margin-block-start: 64px;
  }
  .workspace-content {
    padding-top: 14px;
  }
  .preview-banner,
  .nodes-notice {
    margin-top: 6px;
    margin-bottom: 0;
    font-size: 11.5px;
  }
}
@media (forced-colors: active) {
  .sidebar {
    border-inline-end: 1px solid CanvasText;
  }
  .primary-nav a.active,
  .utility.active {
    outline: 1px solid Highlight;
    outline-offset: -1px;
  }
}
@media (prefers-reduced-motion: reduce) {
  .sidebar {
    transition: none;
  }
}
</style>
