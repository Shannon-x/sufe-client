<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { useRouter } from 'vue-router';
import {
  ComboboxContent, ComboboxEmpty, ComboboxInput, ComboboxItem, ComboboxRoot, ComboboxViewport,
  DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle, DialogTrigger,
} from 'reka-ui';
import AppIcon from './AppIcon.vue';

defineProps<{ items: { path: string; label: string; icon: string }[] }>();
const { t } = useI18n({
  useScope: 'local',
  messages: {
    'zh-CN': { jump: '快速跳转', search: '搜索页面…', noResults: '没有匹配的页面', close: '关闭' },
    'en-US': { jump: 'Quick navigation', search: 'Find a page…', noResults: 'No matching pages', close: 'Close' },
  },
});
const open = ref(false);
const router = useRouter();
const apple = /Mac|iPhone|iPad/.test(navigator.platform);
let navigating = false;

function shortcut(event: KeyboardEvent) {
  if (event.defaultPrevented || event.repeat || event.isComposing || event.altKey || event.shiftKey) return;
  if (!(apple ? event.metaKey : event.ctrlKey) || event.key.toLowerCase() !== 'k') return;
  if (!open.value && document.querySelector('[role="dialog"][aria-modal="true"], .n-modal, .n-dialog')) return;
  event.preventDefault();
  open.value = !open.value;
}
onMounted(() => window.addEventListener('keydown', shortcut));
onUnmounted(() => window.removeEventListener('keydown', shortcut));

async function navigate(path: string) {
  navigating = true;
  open.value = false;
  try {
    await router.push(path);
    await nextTick();
    document.getElementById('main-content')?.focus({ preventScroll: true });
  } finally {
    // DialogContent restores focus as it unmounts.
    window.requestAnimationFrame(() => { navigating = false; });
  }
}
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogTrigger class="jump-trigger" :aria-label="t('jump')" :title="t('jump')">
      <AppIcon name="search" :size="16" />
      <span>{{ t('jump') }}</span>
      <kbd>{{ apple ? '⌘ K' : 'Ctrl K' }}</kbd>
    </DialogTrigger>
    <DialogPortal>
      <DialogOverlay class="jump-overlay" />
      <DialogContent class="jump-dialog glass-material" :aria-describedby="undefined" @close-auto-focus="event => { if (navigating) event.preventDefault() }">
        <DialogTitle class="sr-only">{{ t('jump') }}</DialogTitle>
        <ComboboxRoot open>
          <div class="jump-search">
            <AppIcon name="search" :size="19" />
            <ComboboxInput class="jump-input" :placeholder="t('search')" :aria-label="t('search')" auto-focus />
            <DialogClose class="jump-close" :aria-label="t('close')"><AppIcon name="close" :size="17" /></DialogClose>
          </div>
          <ComboboxContent :aria-label="t('jump')" @escape-key-down.prevent="open = false">
            <ComboboxViewport class="jump-results">
              <ComboboxEmpty class="jump-empty">{{ t('noResults') }}</ComboboxEmpty>
              <ComboboxItem v-for="item in items" :key="item.path" :value="item.path" :text-value="item.label" class="jump-row" @select="navigate(item.path)">
                <AppIcon :name="item.icon" :size="18" />
                <span>{{ item.label }}</span>
                <AppIcon class="jump-arrow" name="arrow" :size="16" />
              </ComboboxItem>
            </ComboboxViewport>
          </ComboboxContent>
        </ComboboxRoot>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

<style scoped>
.jump-trigger, .jump-close {
  display: inline-flex; align-items: center; justify-content: center; gap: 8px;
  padding: 5px 9px; min-height: 32px;
  border: 1px solid var(--glass-edge); border-radius: 20px; background: transparent; color: var(--muted); font-size: 12px;
}
.jump-trigger:hover, .jump-close:hover { border-color: var(--control-border); color: var(--text); }
kbd { padding-inline-start: 7px; border-inline-start: 1px solid var(--border); font: 10px var(--mono); }
.jump-overlay { position: fixed; inset: 0; z-index: 1100; background: #10221b45; }
.jump-dialog {
  position: fixed; z-index: 1101; top: min(15vh, 110px); left: 50%; transform: translateX(-50%);
  width: min(460px, calc(100vw - 32px)); color: var(--text); border-radius: 21px;
  --glass-shadow: 0 22px 64px -18px #091a1259, 0 4px 12px -4px #091a1224;
  --glass-blur: 16px;
}
.jump-search { display: flex; align-items: center; gap: 10px; padding: 12px 4px; margin: 0 14px; color: var(--muted); border-bottom: 1px solid var(--border); }
.jump-input { flex: 1; min-width: 0; border: 0; outline: 0; color: var(--text); background: transparent; }
.jump-input::placeholder { color: var(--muted); }
.jump-input:focus-visible { outline: none; }
.jump-search:focus-within { box-shadow: inset 0 -2px var(--primary); }
.jump-close { width: 30px; min-height: 30px; border-color: transparent; }
.jump-dialog :deep(.jump-results) { max-height: min(52vh, 370px); overflow-y: auto; padding: 6px 8px 9px; }
.jump-row { display: flex; align-items: center; gap: 12px; padding: 9px 12px; font-size: 14px; border-radius: 12px; cursor: pointer; }
.jump-row svg { color: var(--muted); }
.jump-row[data-highlighted] { background: var(--accent-soft); color: var(--text); }
.jump-arrow { margin-inline-start: auto; visibility: hidden; }
.jump-row[data-highlighted] .jump-arrow { visibility: visible; color: var(--primary); }
.jump-empty { padding: 24px; text-align: center; color: var(--muted); }
@media (max-width: 760px) {
  .jump-trigger { padding: 0; width: 32px; border-color: transparent; background: transparent; }
  .jump-trigger span, kbd { display: none; }
}
</style>
