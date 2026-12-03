<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, ref, nextTick, onMounted, onUnmounted, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useDialog } from 'naive-ui';
import AppIcon from './AppIcon.vue';
import QuickJump from './QuickJump.vue';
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
const navigation: {label:string;icon:string;path:string;feature?:Feature}[]=[
  {label:'workspace.overview',icon:'grid',path:'/'},{label:'workspace.nodes',icon:'globe',path:'/nodes'},
  {label:'workspace.plans',icon:'bag',path:'/plans',feature:'purchase'},
  {label:'workspace.orders',icon:'card',path:'/orders'},
  {label:'workspace.rules',icon:'rules',path:'/rules',feature:'custom_rules'},
];
const tools=[{label:'workspace.connections',icon:'activity',path:'/connections'},{label:'workspace.logs',icon:'terminal',path:'/logs'},{label:'workspace.settings',icon:'settings',path:'/settings'}];
const secondaryNavigation: typeof navigation = [
  { label: 'workspace.account', icon: 'user', path: '/account' },
  { label: 'workspace.notices', icon: 'bell', path: '/notices', feature: 'notice' },
  { label: 'workspace.support', icon: 'chat', path: '/support', feature: 'chatwoot' },
  { label: 'workspace.tickets', icon: 'headphones', path: '/tickets', feature: 'tickets' },
];
const quickItems = computed(() => {
  const entries: typeof navigation = [...navigation, ...tools, ...secondaryNavigation];
  return entries.filter(item => !item.feature || features.enabled(item.feature))
    .map(item => ({ path: item.path, label: t(item.label), icon: item.icon }));
});
const used=computed(()=> (auth.subscribe?.u||0)+(auth.subscribe?.d||0));
const total=computed(()=> auth.subscribe?.transfer_enable||0);
const percent=computed(()=>total.value?Math.min(100,used.value/total.value*100):0);
const active=(path:string)=>path==='/'?route.path==='/':route.path.startsWith(path);
const pageKeys: Record<string, string> = {
  ...Object.fromEntries([...navigation, ...tools, ...secondaryNavigation].map(item => [item.path, item.label])),
};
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
        <span class="brand-mark"><AppIcon name="lightning" :size="22" /></span>
        <span>{{ features.config?.brand_name || "Sufe" }}</span>
      </RouterLink>
      <div class="sidebar-groups">
        <div class="sidebar-label">{{ t("workspace.workspace") }}</div>
        <nav :aria-label="t('workspace.navigation')">
          <template v-for="item in navigation" :key="item.path">
            <RouterLink
              v-if="!item.feature || features.enabled(item.feature)"
              :to="item.path"
              :class="{ active: active(item.path) }"
              :aria-current="active(item.path) ? 'page' : undefined"
            >
              <AppIcon :name="item.icon" :size="18" />{{ t(item.label) }}
            </RouterLink>
          </template>
        </nav>
        <div class="sidebar-label second">{{ t("workspace.tools") }}</div>
        <nav :aria-label="t('workspace.toolsNav')">
          <RouterLink
            v-for="item in tools"
            :key="item.path"
            :to="item.path"
            :class="{ active: active(item.path) }"
            :aria-current="active(item.path) ? 'page' : undefined"
          >
            <AppIcon :name="item.icon" :size="18" />{{ t(item.label) }}
          </RouterLink>
        </nav>
      </div>
      <div class="sidebar-bottom">
        <RouterLink
          v-if="features.enabled('purchase')"
          to="/plans"
          class="subscription-mini"
          :title="t('workspace.managePlan')"
        >
          <span class="subscription-title"
            ><AppIcon name="wallet" :size="15" /><strong>{{
              plans.nameFor(auth.subscribe?.plan_id) || t("workspace.subscription")
            }}</strong
            ><AppIcon name="chevron" :size="13"
          /></span>
          <template v-if="total">
            <span class="mini-track"><i :style="{ width: percent + '%' }" /></span>
            <span class="quota-line"
              ><span>{{ t("workspace.used") }}</span>
              <span>{{ bytes(used) }} / {{ bytes(total) }}</span></span
            >
          </template>
          <span v-else class="quota-line">{{
            auth.subscribe?.plan_id ? t("workspace.managePlan") : t("workspace.chooseSubscription")
          }}</span>
        </RouterLink>
        <RouterLink
          v-if="features.enabled('chatwoot') || features.enabled('tickets')"
          :to="features.enabled('chatwoot') ? '/support' : '/tickets'"
          class="help-link"
          :class="{ active: ['/tickets', '/support'].some(active) }"
        >
          <AppIcon name="headphones" :size="17" /><span>{{ t("workspace.help") }}</span
          ><AppIcon name="chevron" :size="13" />
        </RouterLink>
        <div class="sidebar-account">
          <RouterLink to="/account" class="account-link" :title="auth.session?.email">
            <span class="avatar">{{ (auth.session?.email?.[0] || "S").toUpperCase() }}</span>
            <span class="account-copy"
              ><strong>{{ auth.session?.email?.split("@")[0] || t("workspace.myAccount") }}</strong
              ><small>{{ t("workspace.account") }}</small></span
            >
          </RouterLink>
          <button
            class="logout-button"
            :title="t('workspace.logout')"
            :aria-label="t('workspace.logout')"
            @click="logout"
          >
            <AppIcon name="logout" :size="17" />
          </button>
        </div>
      </div>
    </aside>

    <div class="workspace" :inert="mobileOpen">
      <header class="workspace-header glass-material">
        <div class="breadcrumb">
          <button
            class="mobile-menu"
            ref="menuButton"
            :aria-label="t('workspace.openNav')"
            aria-controls="workspace-navigation"
            :aria-expanded="mobileOpen"
            @click="openMenu"
          >
            <AppIcon name="menu" :size="19" />
          </button>
          <span class="breadcrumb-root">{{ t("workspace.workspace") }}</span
          ><AppIcon class="breadcrumb-chevron" name="chevron" :size="12" />
          <strong>{{ t(pageKeys[route.path] || "workspace.tickets") }}</strong>
        </div>
        <div class="header-actions">
          <QuickJump :items="quickItems" />
          <span class="connection-label" :class="{ online: conn.isConnected, busy: conn.isBusy }"
            ><i />{{
              conn.isConnected
                ? t("workspace.connected")
                : conn.isBusy
                  ? t("workspace.connecting")
                  : t("workspace.disconnected")
            }}</span
          >
          <span class="header-divider" />
          <button
            class="header-icon"
            :title="theme.dark ? t('workspace.lightTheme') : t('workspace.darkTheme')"
            :aria-label="theme.dark ? t('workspace.lightTheme') : t('workspace.darkTheme')"
            @click="theme.toggle"
          >
            <AppIcon :name="theme.dark ? 'sun' : 'moon'" :size="18" />
          </button>
          <RouterLink
            v-if="features.enabled('notice')"
            class="header-icon"
            to="/notices"
            :title="t('workspace.notices')"
            :aria-label="t('workspace.notices')"
            ><AppIcon name="bell" :size="18"
          /></RouterLink>
          <RouterLink to="/account" class="avatar header-avatar" :aria-label="t('workspace.account')">{{
            (auth.session?.email?.[0] || "S").toUpperCase()
          }}</RouterLink>
        </div>
      </header>
      <div v-if="isPreview" class="preview-banner">
        <AppIcon name="info" :size="13" />{{ t("workspace.preview") }}
      </div>
      <div v-if="background.nodesChanged && conn.isConnected" class="nodes-notice" role="status">
        <AppIcon name="refresh" :size="14" /><span>{{ t("workspace.nodesChanged") }}</span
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
  --sidebar-width: 200px;
  --workspace-pad: clamp(20px, 2.35vw, 38px);
  --nav-surface: #192f27;
  --nav-text: #eaf0e6;
  --nav-secondary: #aec1b5;
  --nav-line: #3a4c42;
  --nav-active: #d4ecb4;
  --nav-rim: #e6f1d333;
  display: flex;
  min-height: 100vh;
}
html[data-theme="dark"] .app-layout {
  --nav-surface: #11231c;
  --nav-line: #34473b;
  --nav-active: #bedc9c;
}
.sidebar {
  position: fixed;
  inset: 0 auto 0 0;
  z-index: 40;
  display: flex;
  flex-direction: column;
  width: var(--sidebar-width);
  padding: 0 14px;
  background: var(--nav-surface);
  color: var(--nav-text);
  box-shadow: inset -1px 0 var(--nav-rim);
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--nav-line) var(--nav-surface);
  overscroll-behavior: contain;
}
.sidebar > * {
  flex-shrink: 0;
}
.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 24px 9px 22px;
  color: #f7faf2;
  font-size: 25px;
  font-weight: 700;
  letter-spacing: -1.4px;
  line-height: 1.1;
}
.brand > span:last-child {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.brand-mark {
  width: 31px;
  height: 31px;
  flex: none;
  display: grid;
  place-items: center;
  color: #223d2e;
  background: var(--nav-active);
  border-radius: 9px;
}
.sidebar-label {
  color: var(--nav-secondary);
  margin: 6px 10px 9px;
  font-size: 10px;
  line-height: 1.4;
  font-weight: 600;
  letter-spacing: 0.065em;
  text-transform: uppercase;
}
.sidebar-label.second {
  margin-top: 23px;
}
.sidebar nav {
  display: grid;
  gap: 3px;
}
.sidebar nav a,
.help-link {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 0 11px;
  min-height: 36px;
  color: var(--nav-text);
  border-radius: 6px;
  font-size: 13px;
  line-height: 1.4;
}
.sidebar nav a svg,
.help-link svg {
  color: var(--nav-secondary);
  flex: none;
}
.sidebar nav a:hover,
.help-link:hover,
.help-link.active {
  background: #ffffff0d;
  color: white;
}
.sidebar nav a.active {
  border-radius: 10px;
  background: var(--nav-active);
  box-shadow: inset 0 1px #f7ffed80, inset 0 0 0 1px #d4eac399, 0 1px 3px #071c1515;
  color: #1d3828;
  font-weight: 650;
}
.sidebar nav a.active svg {
  color: inherit;
}
.sidebar :is(a, button):focus-visible {
  outline: 2px solid var(--nav-active);
  outline-offset: 2px;
}
.sidebar-bottom {
  margin-top: auto;
  padding-top: 24px;
}
.subscription-mini {
  display: block;
  color: var(--nav-text);
  border: 1px solid var(--nav-line);
  border-radius: 8px;
  padding: 11px 10px;
  margin: 0 0 8px;
  background: #ffffff05;
}
.subscription-mini:hover {
  background: #ffffff0c;
}
.subscription-title,
.quota-line {
  display: flex;
  align-items: center;
  gap: 6px;
}
.subscription-title strong {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  line-height: 1.45;
  font-weight: 600;
}
.subscription-title svg {
  color: var(--nav-secondary);
}
.quota-line {
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 0 3px;
  color: var(--nav-secondary);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
  line-height: 1.6;
}
.subscription-title + .quota-line {
  margin-top: 7px;
}
.mini-track {
  display: block;
  margin: 10px 0 6px;
  height: 4px;
  background: #45574c;
  border-radius: 4px;
  overflow: hidden;
}
.mini-track i {
  display: block;
  height: 100%;
  background: var(--nav-active);
  border-radius: inherit;
}
.help-link {
  font-size: 12px;
}
.help-link svg:last-child {
  margin-left: auto;
}
.sidebar-account {
  border-top: 1px solid var(--nav-line);
  margin-top: 9px;
  padding: 13px 2px;
  display: flex;
  align-items: center;
  gap: 4px;
}
.account-link {
  display: flex;
  align-items: center;
  gap: 9px;
  flex: 1;
  min-width: 0;
  color: var(--nav-text);
}
.account-copy {
  display: grid;
  min-width: 0;
}
.account-copy strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  font-weight: 600;
  line-height: 1.5;
}
.account-copy small {
  color: var(--nav-secondary);
  font-size: 10px;
}
.avatar {
  width: 32px;
  height: 32px;
  border-radius: 50%;
  flex: none;
  display: inline-grid;
  place-items: center;
  line-height: 1;
  font-size: 13px;
  font-weight: 650;
}
.account-link .avatar {
  background: #405949;
  color: #f1f7e9;
}
.drawer-close,
.logout-button,
.header-icon,
.mobile-menu {
  display: inline-grid;
  place-items: center;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: inherit;
}
.logout-button {
  width: 30px;
  height: 34px;
  color: var(--nav-secondary);
}
.drawer-close {
  position: absolute;
  top: 21px;
  right: 13px;
  width: 32px;
  height: 32px;
  color: var(--nav-text);
}
.logout-button:hover,
.drawer-close:hover {
  background: #ffffff12;
  color: white;
}
.workspace {
  flex: 1;
  margin-left: var(--sidebar-width);
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.workspace-header {
  position: sticky;
  top: 8px;
  z-index: 20;
  flex-shrink: 0;
  margin: 8px var(--workspace-pad);
  min-height: 48px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 0 14px;
  border-radius: 15px;
}
.breadcrumb,
.header-actions {
  display: flex;
  align-items: center;
}
.breadcrumb {
  gap: 10px;
  min-width: 0;
  font-size: 12px;
}
.breadcrumb-root,
.breadcrumb-chevron {
  color: var(--muted);
}
.breadcrumb strong {
  font-weight: 600;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.header-actions {
  gap: 4px;
}
.header-icon,
.mobile-menu {
  width: 34px;
  height: 34px;
  color: var(--muted);
}
.header-icon:hover,
.mobile-menu:hover {
  background: var(--surface-soft);
  color: var(--text);
}
.header-avatar {
  width: 28px;
  height: 28px;
  margin-left: 5px;
  background: var(--accent-soft);
  color: var(--primary);
}
.header-divider {
  width: 1px;
  height: 16px;
  margin: 0 6px;
  background: var(--border);
}
.connection-label {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  margin-left: 8px;
  white-space: nowrap;
  font-size: 11px;
  font-weight: 500;
  color: var(--muted);
}
.connection-label i {
  width: 7px;
  height: 7px;
  border: 1.5px solid currentColor;
  border-radius: 50%;
}
.connection-label.online {
  color: var(--green);
}
.connection-label.online i,
.connection-label.busy i {
  background: currentColor;
}
.connection-label.busy {
  color: var(--warning);
}
.mobile-menu {
  display: none;
}
.workspace-content {
  width: 100%;
  max-width: 1540px;
  min-width: 0;
  margin: 0 auto;
  padding: 26px var(--workspace-pad) 36px;
  flex: 1;
}
.workspace :deep(:focus-visible) {
  scroll-margin-block-start: 72px;
}
.workspace-content:focus {
  outline: none;
}
.preview-banner,
.nodes-notice {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px var(--workspace-pad);
  font-size: 11px;
  line-height: 1.5;
}
.preview-banner {
  color: var(--muted);
  background: var(--surface-soft);
  border-bottom: 1px solid var(--border);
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
  font-size: 11px;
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
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
  color: var(--primary);
  box-shadow: 0 4px 20px #10271820;
  font-size: 12px;
  max-width: calc(100vw - 36px);
}
.support-notice small {
  display: block;
  margin-top: 3px;
  color: var(--muted);
  font-size: 11px;
  max-width: 240px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.nav-overlay {
  position: fixed;
  inset: 0;
  z-index: 39;
  background: #0b201766;
}
@media (max-height: 740px) {
  .brand {
    padding-top: 18px;
    padding-bottom: 18px;
  }
  .sidebar-label.second {
    margin-top: 18px;
  }
  .sidebar-bottom {
    padding-top: 14px;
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
    width: 232px;
    max-width: calc(100vw - 40px);
    transform: translateX(-100%);
    visibility: hidden;
    transition: transform 0.16s;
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
  .workspace-header {
    top: 6px;
    min-height: 44px;
    margin: 6px 8px;
    padding-inline: 7px;
    border-radius: 13px;
  }
  .workspace-content {
    padding-top: 20px;
  }
  .breadcrumb {
    gap: 5px;
  }
  .breadcrumb-root,
  .breadcrumb-chevron,
  .header-divider {
    display: none;
  }
  .mobile-menu {
    display: inline-grid;
  }
  .connection-label {
    font-size: 10px;
    margin-right: 4px;
  }
  .preview-banner {
    font-size: 10px;
  }
}
@media (max-width: 390px) {
  .connection-label {
    display: none;
  }
}
@media (forced-colors: active) {
  .sidebar {
    border-inline-end: 1px solid CanvasText;
  }
  .sidebar nav a.active {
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
