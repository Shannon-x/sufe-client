<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { useRoute } from "vue-router";
import LocaleSelect from "./LocaleSelect.vue";
import AppIcon from "./AppIcon.vue";
import BrandMark from "./BrandMark.vue";
import { useFeaturesStore } from "@/stores/features";
import { useThemeStore } from "@/stores/theme";
import { isDesktop, isPreview } from "@/platform";
const { t } = useI18n();
const route = useRoute();
const features = useFeaturesStore();
const theme = useThemeStore();
const development = import.meta.env.DEV;
</script>

<template>
  <div class="auth-layout">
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
    <main class="auth-body" :class="{ roomy: route.name === 'login' }">
      <RouterLink to="/login" class="auth-brand" :aria-label="features.config?.brand_name || 'Sufe'">
        <BrandMark :size="route.name === 'login' ? 72 : 48" />
      </RouterLink>
      <section class="auth-form-area"><slot /></section>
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
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  min-height: 100vh;
  overflow: hidden;
  color: var(--text);
  background: var(--bg);
}
/* One soft apricot glow behind the logo is the only decoration. */
.auth-layout::before {
  content: "";
  position: absolute;
  z-index: -1;
  left: 50%;
  top: -250px;
  width: 520px;
  height: 520px;
  translate: -50% 0;
  border-radius: 50%;
  background: radial-gradient(closest-side, color-mix(in srgb, var(--peach) 55%, transparent), transparent);
  pointer-events: none;
}
html[data-theme="dark"] .auth-layout::before {
  background: radial-gradient(closest-side, color-mix(in srgb, var(--accent) 22%, transparent), transparent);
}
.auth-toolbar {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  padding: 14px 16px 0;
}
.auth-toolbar :deep(.locale-select) {
  min-height: 36px;
  border: 0;
  border-radius: var(--r-sm);
  background: var(--float);
  box-shadow: var(--shadow-float);
  font-size: 12.5px;
}
.appearance {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: var(--r-sm);
  background: var(--float);
  box-shadow: var(--shadow-float);
  color: var(--muted);
}
.appearance:hover {
  color: var(--primary);
}
.auth-body {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: min(100%, 456px);
  margin: 0 auto auto;
  padding: 6px 28px 36px;
}
.auth-body.roomy {
  padding-top: 26px;
}
.auth-brand {
  display: block;
  border-radius: 22%;
}
.auth-brand :deep(svg) {
  filter: drop-shadow(0 14px 16px rgba(214, 110, 70, 0.32));
}
.auth-form-area {
  align-self: stretch;
  min-width: 0;
  margin-top: 18px;
}
.auth-form-area :deep(.login-head),
.auth-form-area :deep(.auth-head) {
  margin-bottom: 22px;
  text-align: center;
}
.auth-form-area :deep(.brand) {
  margin: 0;
  color: var(--text);
  font-size: 24px;
  font-weight: 750;
  line-height: 1.35;
  letter-spacing: -0.01em;
}
.auth-form-area :deep(.auth-sub) {
  margin: 4px 0 0;
  color: var(--muted);
}
.auth-form-area :deep(.n-image) {
  margin-bottom: 9px;
}
.auth-form-area :deep(.n-form-item-label) {
  padding-left: 4px;
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 600;
}
.auth-form-area :deep(.n-input) {
  box-shadow: 0 10px 20px -18px rgba(128, 82, 48, 0.5);
}
.auth-form-area :deep(.n-input__placeholder) {
  color: var(--muted);
}
.auth-form-area :deep(.n-button--block) {
  height: 50px;
  border-radius: 16px;
  background-image: linear-gradient(180deg, var(--cta-from), var(--cta-to));
  box-shadow: var(--cta-shadow);
  font-size: 15px;
}
.auth-form-area :deep(.n-button--small-type) {
  --n-text-color: var(--primary) !important;
  --n-text-color-hover: var(--primary-hover) !important;
  --n-text-color-pressed: var(--primary-hover) !important;
  --n-text-color-focus: var(--primary-hover) !important;
  min-height: 32px;
  font-size: 13px;
}
.browser-tools {
  display: grid;
  justify-items: center;
  gap: 6px;
  margin: 18px 0 0;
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
  font-size: 12px;
}
.browser-note svg,
.preview-link svg {
  flex: none;
}
.preview-link {
  min-height: 30px;
  font-size: 12.5px;
  font-weight: 600;
}
@media (max-width: 480px) {
  .auth-body {
    padding-inline: 20px;
  }
}
@media (max-height: 700px) {
  .auth-body.roomy {
    padding-top: 6px;
  }
}
</style>
