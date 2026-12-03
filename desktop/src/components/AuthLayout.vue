<script setup lang="ts">
import { ref } from "vue";
import GlassRefraction from "./GlassRefraction.vue";
import { useI18n } from "vue-i18n";
import LocaleSelect from "./LocaleSelect.vue";
import AppIcon from "./AppIcon.vue";
import { useFeaturesStore } from "@/stores/features";
import { useThemeStore } from "@/stores/theme";
import { isDesktop, isPreview } from "@/platform";
const contours = ref<SVGGElement | null>(null);
const bands = [
  { x: -15, y: -43, fill: 'var(--contour-shore)' },
  { x: -8, y: -23, fill: 'var(--contour-shore)' },
  { x: 0, y: 0, fill: 'var(--contour-sand)' },
  { x: 4, y: 18, fill: 'var(--contour-sand)' },
  { x: 11, y: 45, fill: 'var(--contour-land)' },
  { x: 18, y: 85, fill: 'var(--contour-land)' },
  { x: 31, y: 141, fill: 'var(--contour-deep)' },
];
const { t } = useI18n();
const features = useFeaturesStore();
const theme = useThemeStore();
const development = import.meta.env.DEV;
</script>

<template>
  <div class="auth-layout">
    <svg class="atlas-contours" viewBox="0 0 1280 850" preserveAspectRatio="xMidYMid slice" aria-hidden="true" focusable="false">
      <defs>
        <path id="auth-shoreline" d="M-340 680 C-150 530 42 654 172 577 S342 394 478 434 S650 557 785 427 S907 239 1094 272 S1343 179 1590 39 L1740 1350 H-390 Z" />
      </defs>
      <g id="auth-contour-field" ref="contours">
        <rect width="1280" height="850" fill="var(--contour-water)" />
        <use v-for="band in bands" :key="band.y" href="#auth-shoreline"
          :transform="`translate(${band.x}, ${band.y})`" :fill="band.fill" stroke="var(--contour-ink)" stroke-width="1" />
      </g>
    </svg>
    <header class="auth-toolbar">
      <LocaleSelect />
      <button
        class="appearance"
        :aria-label="t(theme.dark ? 'workspace.lightTheme' : 'workspace.darkTheme')"
        :title="t(theme.dark ? 'workspace.lightTheme' : 'workspace.darkTheme')"
        @click="theme.toggle"
      >
        <AppIcon :name="theme.dark ? 'sun' : 'moon'" :size="18" />
      </button>
    </header>
    <main class="auth-body">
      <div class="auth-card-layout glass-material">
        <GlassRefraction :source="contours" />
        <div class="auth-atlas">
          <RouterLink to="/login" class="auth-brand"
            ><span class="auth-mark"><AppIcon name="lightning" :size="22" /></span
            >{{ features.config?.brand_name || "Sufe" }}</RouterLink
          >
        </div>
        <section class="auth-form-area"><slot /></section>
      </div>
      <div v-if="!isDesktop && !isPreview" class="browser-tools">
        <p class="browser-note"><AppIcon name="info" :size="14" />{{ t("workspace.browserNote") }}</p>
        <a v-if="development" href="/?preview=1#/" class="preview-link"
          >{{ t("workspace.previewLink") }}<AppIcon name="arrow" :size="14"
        /></a>
      </div>
    </main>
  </div>
</template>

<style scoped>
.auth-layout {
  --contour-ink: #678c8166;
  --contour-water: #e1eeec;
  --contour-shore: #d1e3dc;
  --contour-sand: #e7e9d6;
  --contour-land: #c8d6b9;
  --contour-deep: #b9ccb0;
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  min-height: 100vh;
  color: var(--text);
  background: var(--bg);
}
html[data-theme="dark"] .auth-layout {
  --contour-ink: #9fc3a654;
  --contour-water: #182c30;
  --contour-shore: #21413f;
  --contour-sand: #314c45;
  --contour-land: #385342;
  --contour-deep: #304738;
}
.auth-toolbar {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 9px;
  padding: 18px clamp(16px, 3.5vw, 50px) 0;
}
.auth-toolbar :deep(.locale-select) {
  min-height: 34px;
  font-size: 12px;
  border-radius: 6px;
}
.appearance {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  padding: 0;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--muted);
}
.appearance:hover {
  color: var(--primary);
}
.auth-body {
  width: min(100%, 492px);
  margin: auto;
  padding: 30px 22px 70px;
}
.auth-card-layout {
  position: relative;
  isolation: isolate;
  border-radius: 24px;
  overflow: hidden;
}
.auth-atlas {
  min-height: 72px;
  display: flex;
  align-items: center;
  padding: 18px 30px;
  border-bottom: 1px solid var(--border);
}

.atlas-contours {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  z-index: -1;
  pointer-events: none;
}
.auth-brand {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  color: var(--text);
  line-height: 1;
  font-size: 26px;
  font-weight: 700;
  letter-spacing: -1.4px;
}
.auth-mark {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 10px;
  box-shadow: inset 0 0 0 1px #7a955842;
  background: #d4ecb4;
  color: #223d2e;
}
.auth-brand:focus-visible {
  outline-color: var(--primary);
}
.auth-form-area {
  min-width: 0;
  padding: 26px 30px 27px;
}
.auth-form-area :deep(.login-head),
.auth-form-area :deep(.auth-head) {
  margin-bottom: 24px;
}
.auth-form-area :deep(.brand) {
  margin: 0;
  font-size: 24px;
  line-height: 1.35;
  font-weight: 650;
  letter-spacing: -0.7px;
  color: var(--text);
}
.auth-form-area :deep(.n-image) {
  margin-bottom: 9px;
}
.auth-form-area :deep(.n-form-item-label) {
  font-size: 12px;
  font-weight: 550;
}
.auth-form-area :deep(.n-input__placeholder) {
  color: var(--muted);
}
.auth-form-area :deep(.n-button--primary-type) {
  height: 41px;
  font-size: 14px;
  font-weight: 600;
}
.auth-form-area :deep(.n-button--text-type) {
  font-size: 12px;
  min-height: 32px;
}
.browser-tools {
  display: grid;
  justify-items: center;
  gap: 6px;
  margin: 16px 0 0;
}
.browser-note,
.preview-link {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  margin: 0;
  line-height: 1.55;
}
.browser-note {
  color: var(--muted);
  font-size: 11px;
}
.browser-note svg,
.preview-link svg {
  flex: none;
}
.preview-link {
  min-height: 30px;
  font-size: 12px;
  font-weight: 550;
}
@media (max-width: 480px) {
  .auth-body {
    padding: 20px 15px 50px;
  }
  .auth-atlas {
    min-height: 64px;
    padding: 16px 21px;
  }
  .auth-form-area {
    padding: 23px 21px;
  }
}
@media (forced-colors: active), (prefers-contrast: more), (prefers-reduced-transparency: reduce) {
  .atlas-contours {
    display: none;
  }
}
@media (max-height: 660px) {
  .auth-body {
    padding-bottom: 25px;
  }
}
</style>
