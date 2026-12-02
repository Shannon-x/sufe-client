<script setup lang="ts">
import { computed, ref, nextTick, onMounted, onUnmounted, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useDialog, useMessage } from 'naive-ui';
import AppIcon from './AppIcon.vue';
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
import { version } from '../../package.json';
import { offerUpdate } from '@/utils/updater';
const auth=useAuthStore(), conn=useConnectionStore(), theme=useThemeStore(), features=useFeaturesStore(), plans=usePlanStore();
const route=useRoute(), router=useRouter(), dialog=useDialog(), message=useMessage();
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
const used=computed(()=> (auth.subscribe?.u||0)+(auth.subscribe?.d||0));
const total=computed(()=> auth.subscribe?.transfer_enable||0);
const percent=computed(()=>total.value?Math.min(100,used.value/total.value*100):0);
const active=(path:string)=>path==='/'?route.path==='/':route.path.startsWith(path);
const pageKeys: Record<string, string> = {
  ...Object.fromEntries([...navigation, ...tools].map(item => [item.path, item.label])),
  '/notices': 'workspace.notices', '/account': 'workspace.account', '/support': 'workspace.support', '/tickets': 'workspace.tickets',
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
    <aside id="workspace-navigation" class="sidebar" :class="{open:mobileOpen}"
      :inert="compact && !mobileOpen" :aria-hidden="compact && !mobileOpen || undefined" :role="mobileOpen ? 'dialog' : undefined"
      :aria-modal="mobileOpen || undefined" :aria-label="t('workspace.navigation')"
      @keydown.esc="mobileOpen && closeMenu()" @keydown.tab="trapMenuFocus">
      <button v-if="mobileOpen" ref="closeButton" class="drawer-close icon-button" :aria-label="t('workspace.closeNav')" @click="closeMenu()"><AppIcon name="close" /></button>
      <RouterLink to="/" class="brand"><span class="brand-symbol"><AppIcon name="lightning" :size="23" /></span><span class="brand-word">{{features.config?.brand_name||'Sufe'}}</span></RouterLink>
      <div class="sidebar-label">{{ t('workspace.workspace') }}</div>
      <nav @click="mobileOpen && ($event.target as Element).closest('a') && closeMenu(mainContent)" :aria-label="t('workspace.navigation')"><template v-for="item in navigation" :key="item.path"><RouterLink v-if="!item.feature||features.enabled(item.feature)" :to="item.path" :class="{active:active(item.path)}" :aria-current="active(item.path)?'page':undefined"><AppIcon :name="item.icon" :size="19" /><span>{{t(item.label)}}</span><span v-if="active(item.path)" class="nav-dot" /></RouterLink></template></nav>
      <div class="sidebar-label second">{{ t('workspace.tools') }}</div>
      <nav @click="mobileOpen && ($event.target as Element).closest('a') && closeMenu(mainContent)" :aria-label="t('workspace.toolsNav')"><RouterLink v-for="item in tools" :key="item.path" :to="item.path" :class="{active:active(item.path)}"><AppIcon :name="item.icon" :size="19" /><span>{{t(item.label)}}</span></RouterLink></nav>
      <div class="sidebar-bottom">
        <div v-if="features.enabled('purchase')" class="subscription-mini"><div><AppIcon name="lightning" :size="16" /><span>{{plans.nameFor(auth.subscribe?.plan_id)||t('workspace.subscription')}}</span><span class="mini-badge">{{auth.subscribe?.plan_id?t('workspace.subscribed'):t('workspace.inactive')}}</span></div><p>{{ t('workspace.used') }} <strong>{{bytes(used)}} / {{bytes(total)}}</strong></p><div class="mini-track"><i :style="{width:percent+'%'}" /></div><RouterLink to="/plans">{{auth.subscribe?.plan_id?t('workspace.managePlan'):t('workspace.chooseSubscription')}}<AppIcon name="arrow" :size="15" /></RouterLink></div>
        <RouterLink v-if="features.enabled('chatwoot')||features.enabled('tickets')" :to="features.enabled('chatwoot')?'/support':'/tickets'" class="help-link"><AppIcon name="headphones" :size="18" /><span>{{ t('workspace.help') }}</span><AppIcon name="chevron" :size="14" /></RouterLink>
        <div class="sidebar-account"><RouterLink to="/account" class="account-link"><span class="avatar">{{(auth.session?.email?.[0]||'S').toUpperCase()}}</span><div><strong>{{auth.session?.email?.split('@')[0]||t('workspace.myAccount')}}</strong><small>{{ t('workspace.manageAccount') }}</small></div></RouterLink><button class="logout-button" :title="t('workspace.logout')" :aria-label="t('workspace.logout')" @click="logout"><AppIcon name="logout" :size="17" /></button></div>
      </div>
    </aside>
    <div class="workspace" :inert="mobileOpen">
      <header class="workspace-header"><div class="breadcrumb"><button class="mobile-menu icon-button" ref="menuButton" :aria-label="t('workspace.openNav')" aria-controls="workspace-navigation" :aria-expanded="mobileOpen" @click="openMenu"><AppIcon name="menu" /></button><span class="breadcrumb-root">{{ t('workspace.workspace') }}</span><span class="slash">/</span><strong>{{t(pageKeys[route.path] || 'workspace.tickets')}}</strong></div><div class="header-actions"><span class="connection-label" :class="{online:conn.isConnected}"><i class="status-dot" />{{conn.isConnected?t('workspace.connected'):conn.isBusy?t('workspace.connecting'):t('workspace.disconnected')}}</span><span class="header-divider" /><button class="header-icon" :aria-label="theme.dark?t('workspace.lightTheme'):t('workspace.darkTheme')" @click="theme.toggle"><AppIcon :name="theme.dark?'sun':'moon'" :size="19" /></button><RouterLink v-if="features.enabled('notice')" class="header-icon" to="/notices" :aria-label="t('workspace.notices')"><AppIcon name="bell" :size="19" /></RouterLink><RouterLink to="/account" class="avatar small" :aria-label="t('workspace.account')">{{(auth.session?.email?.[0]||'S').toUpperCase()}}</RouterLink></div></header>
      <div v-if="isPreview" class="preview-banner"><AppIcon name="info" :size="14" />{{ t('workspace.preview') }}</div>
      <div v-if="background.nodesChanged&&conn.isConnected" class="nodes-notice" role="status"><AppIcon name="refresh" :size="14" /><span>{{ t('workspace.nodesChanged') }}</span><button class="text-button" :disabled="reconnecting" @click="reconnectForNodes">{{reconnecting?t('workspace.reconnecting'):t('workspace.reconnect')}}</button><button class="text-button muted" @click="background.nodesChanged=false">{{ t('workspace.later') }}</button></div>
      <RouterLink v-if="features.enabled('chatwoot')&&support.unread&&route.path!=='/support'" to="/support" class="support-notice"><AppIcon name="chat" :size="18"/><span>{{ t("workspace.supportUnread", { count: support.unread }) }}<small>{{support.latestNotice||t('workspace.viewChat')}}</small></span><AppIcon name="chevron" :size="15"/></RouterLink>
      <main ref="mainContent" tabindex="-1" id="main-content" class="workspace-content"><RouterView /></main>
      <footer class="workspace-footer"><span><i class="status-dot" /> {{features.config?.brand_name || "Sufe"}}</span><span>Powered by mihomo <i>·</i> v{{version}}</span></footer>
    </div>
  </div>
</template>
<style scoped>
.support-notice{position:fixed;right:28px;bottom:26px;z-index:30;display:flex;align-items:center;gap:13px;padding:17px 21px;border:1px solid #b7a6ee;border-radius:14px;background:var(--surface);color:var(--primary);box-shadow:0 8px 35px #55427420;font-size:12px;max-width:calc(100vw - 36px)}.support-notice small{display:block;font-size:10px;color:var(--muted);margin-top:4px;max-width:240px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.app-layout{display:flex;min-height:100vh}.sidebar{width:222px;position:fixed;inset:0 auto 0 0;background:var(--surface);border-right:1px solid var(--border);padding:32px 18px 0;display:flex;flex-direction:column;z-index:40}.brand{display:flex;align-items:center;gap:10px;color:var(--text);padding:0 10px;margin-bottom:43px}.sidebar-label{font-size:10px;letter-spacing:1.2px;color:var(--muted);padding-left:16px;margin-bottom:12px}.sidebar-label.second{margin-top:33px}.sidebar nav{display:flex;flex-direction:column;gap:7px}.sidebar nav a{padding:12px 16px;display:flex;align-items:center;gap:13px;color:#7d8093;font-size:13px;border-radius:10px;position:relative}.sidebar nav a:hover{background:var(--surface-soft);color:var(--primary)}.sidebar nav a.active{background:var(--lavender);color:var(--primary);font-weight:600}.nav-dot{margin-left:auto;width:5px;height:5px;border-radius:50%;background:var(--primary)}.sidebar-bottom{margin-top:auto;padding-top:36px}.subscription-mini{background:var(--surface-soft);padding:16px 13px;border:1px solid var(--border);border-radius:12px}.subscription-mini>div:first-child{display:flex;align-items:center;gap:6px;font-size:12px;font-weight:600}.subscription-mini svg{color:var(--primary)}.mini-badge{white-space:nowrap;font-size:10px;margin-left:auto;color:var(--primary);font-weight:400;background:var(--lavender);padding:1px 4px;border-radius:3px}.subscription-mini p{font-size:9px;color:var(--muted);margin:14px 0 8px}.subscription-mini p strong{font-weight:400;float:right;font-size:9px}.subscription-mini p{display:flex;flex-wrap:wrap;gap:2px 5px;justify-content:space-between}.mini-track{height:4px;background:var(--border);border-radius:3px;overflow:hidden}.mini-track i{height:100%;display:block;background:var(--primary);border-radius:3px}.subscription-mini>a{display:flex;justify-content:space-between;align-items:center;margin-top:14px;font-size:11px}.help-link{display:flex;align-items:center;gap:10px;padding:22px 13px;color:var(--muted);font-size:12px}.help-link svg:last-child{margin-left:auto}.sidebar-account{display:flex;align-items:center;gap:8px;border-top:1px solid var(--border);padding:20px 4px}.account-link{display:flex;gap:9px;align-items:center;color:var(--text);min-width:0;flex:1}.account-link>div{min-width:0}.account-link strong{display:block;font-size:12px;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.account-link small{display:block;font-size:10px;color:var(--muted);margin-top:2px}.avatar{width:35px;height:35px;border-radius:50%;background:#e9e5f8;color:#8573c1;display:inline-flex;align-items:center;justify-content:center;font-size:14px;font-weight:650;flex-shrink:0}.avatar.small{width:30px;height:30px;font-size:12px;margin-left:8px}.logout-button{padding:6px;background:none;border:0;color:var(--muted)}.workspace{margin-left:222px;min-width:0;flex:1;display:flex;flex-direction:column}.workspace-header{height:80px;display:flex;align-items:center;justify-content:space-between;padding:0 38px;border-bottom:1px solid var(--border);background:var(--surface);gap:12px}.breadcrumb{display:flex;gap:15px;align-items:center;font-size:12px}.breadcrumb-root,.slash{color:var(--muted)}.breadcrumb strong{font-weight:500}.header-actions{display:flex;gap:21px;align-items:center}.connection-label{font-size:11px;color:var(--muted);display:flex;align-items:center;gap:7px}.connection-label.online{color:var(--green)}.header-divider{height:16px;width:1px;background:var(--border)}.header-icon{padding:0;border:0;background:none;color:var(--muted);display:inline-flex}.workspace-content{padding:34px 38px 20px;max-width:1480px;width:100%;margin:0 auto;flex:1;min-width:0}.workspace-footer{display:flex;justify-content:space-between;padding:20px 38px 22px;color:var(--muted);font-size:10px;gap:10px}.workspace-footer span{display:flex;align-items:center;gap:6px}.workspace-footer .status-dot{width:4px;height:4px;color:var(--green)}.workspace-footer i{font-style:normal;margin:0 4px}.preview-banner{font-size:11px;padding:6px 38px;background:var(--lavender);color:var(--primary);display:flex;align-items:center;gap:7px}.nodes-notice{font-size:11px;padding:8px 38px;background:var(--lavender);color:var(--primary);display:flex;align-items:center;gap:10px;flex-wrap:wrap}.nodes-notice span{margin-right:auto}.nodes-notice .text-button{font-size:11px}.nodes-notice .text-button.muted{color:var(--muted)}.mobile-menu{display:none}.nav-overlay{position:fixed;inset:0;background:#11142c50;z-index:39;border:0}
@media(min-width:1550px){.sidebar{width:240px;padding-left:24px;padding-right:24px}.workspace{margin-left:240px}.workspace-content{padding-top:40px}}
@media(max-height:810px) and (min-width:761px){.sidebar{padding-top:22px}.brand{margin-bottom:26px}.sidebar nav a{padding:10px 16px}.sidebar-label.second{margin-top:22px}.sidebar-bottom{padding-top:22px}.subscription-mini{padding:12px}.help-link{padding:16px 13px}.sidebar-account{padding:14px 4px}}
@media(max-width:1100px){.workspace-header{padding:0 26px}.workspace-content{padding:28px 26px 16px}.workspace-footer{padding:18px 26px}.header-actions{gap:15px}.sidebar{width:200px;padding-left:13px;padding-right:13px}.workspace{margin-left:200px}.brand-word small{display:none}}
@media(max-width:760px){.sidebar{transform:translateX(-100%);width:240px;padding:26px 18px 0;transition:transform .2s}.sidebar.open{transform:translateX(0)}.workspace{margin-left:0}.workspace-header{height:66px;padding:0 20px}.workspace-content{padding:24px 18px 16px}.workspace-footer{padding:18px;font-size:9px}.breadcrumb-root,.slash,.header-divider{display:none}.breadcrumb{gap:12px}.mobile-menu{display:flex;width:30px;height:30px;border:0;background:none}.header-actions{gap:15px}.connection-label{font-size:10px}.header-icon{display:none}.preview-banner{padding:7px 20px;font-size:10px}.nodes-notice{padding:8px 20px;font-size:10px}}

.sidebar { overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; }
.sidebar nav a { color: var(--muted); }
.header-icon { align-items: center; justify-content: center; width: 36px; height: 36px; border-radius: 10px; }
.header-icon:hover { color: var(--primary); background: var(--lavender); }
.header-actions { gap: 10px; }
.drawer-close { position: absolute; right: 14px; top: 26px; }
.sidebar nav a.active::before { content: ""; position: absolute; left: 0; top: 26%; bottom: 26%; width: 3px; border-radius: 4px; background: var(--primary); }
.nav-dot { display: none; }
.workspace-content:focus { outline: none; }
@media (max-width: 760px) {
  :global(body:has(.sidebar.open)) { overflow: hidden; }
  .sidebar { max-width: calc(100vw - 40px); visibility: hidden; }
  .sidebar.open { visibility: visible; }
  .sidebar-label.second { margin-top: 22px; }
  .brand { margin-bottom: 26px; }
  .header-actions { gap: 4px; }
  .header-icon { display: inline-flex; width: 32px; height: 36px; }
  .mobile-menu { width: 36px; height: 36px; }
  .breadcrumb { min-width: 0; gap: 6px; }
  .breadcrumb strong { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .workspace-header { padding: 0 12px; }
  .header-actions .avatar { margin-left: 2px; }
  .sidebar-bottom { padding-top: 22px; }
}
@media (max-width: 380px) { .connection-label { display: none; } }
</style>
