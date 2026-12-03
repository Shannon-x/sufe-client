<script setup lang="ts">
import { toast as message } from 'vue-sonner';
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  NButton,
  NEmpty,
  NSkeleton,
} from "naive-ui";
import { api } from "@/api";
import type { Notice } from "@/types";
import { formatError } from "@/utils/error";

const { t, locale } = useI18n();
const router = useRouter();


const notices = ref<Notice[]>([]);
const loading = ref(true);

async function load() {
  loading.value = true;
  try {
    notices.value = await api.fetchNotices();
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    loading.value = false;
  }
}

onMounted(load);

// Backend stores HTML for content. We render it as plain text — strip tags
// and decode common entities to keep the UI safe and readable. Keep the
// transform here (not on the server) so a future "show original HTML"
// affordance can opt in deliberately.
function plainContent(html: string): string {
  if (!html) return "";
  // 1. Insert blank lines between block-level closes so paragraphs survive.
  const withBreaks = html
    .replace(/<\s*br\s*\/?\s*>/gi, "\n")
    .replace(/<\/(p|div|li|h[1-6])>/gi, "\n\n");
  // 2. Drop every tag.
  const stripped = withBreaks.replace(/<[^>]+>/g, "");
  // 3. Decode the handful of HTML entities we'll actually see in panels.
  const decoded = stripped
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'");
  // 4. Collapse runs of >2 blank lines.
  return decoded.replace(/\n{3,}/g, "\n\n").trim();
}

function fmtDate(unix: number | null | undefined): string {
  if (!unix) return "";
  return new Date(unix * 1000).toLocaleString(locale.value);
}

const empty = computed(() => !loading.value && notices.value.length === 0);
</script>

<template>
  <section class="notices-shell">
    <header class="page-heading">
      <h1>{{ t("notices.title") }}</h1>
      <div class="notice-actions">
        <NButton secondary size="small" @click="router.push({ name: 'home' })">← {{ t("notices.back") }}</NButton>
        <NButton secondary size="small" :loading="loading" @click="load">{{ t("notices.refresh") }}</NButton>
      </div>
    </header>
    <div class="panel">
      <NSkeleton v-if="loading && !notices.length" text :repeat="5" />
      <NEmpty v-else-if="empty" :description="t('notices.empty')" />
      <article v-for="notice in notices" :key="notice.id" class="notice">
        <div class="notice-meta">
          <time v-if="notice.created_at">{{ fmtDate(notice.created_at) }}</time>
          <span v-for="tag in notice.tags" :key="tag" class="tag">{{ tag }}</span>
        </div>
        <h2>{{ notice.title || t("notices.untitled") }}</h2>
        <img v-if="notice.img_url" :src="notice.img_url" :alt="notice.title" class="notice-img" loading="lazy" />
        <p class="notice-body">{{ plainContent(notice.content) }}</p>
      </article>
    </div>
  </section>
</template>

<style scoped>
.notice-actions,
.notice-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
.notice {
  overflow-wrap: anywhere;
}
.notice + .notice {
  border-top: 1px solid var(--border);
  margin-top: 24px;
  padding-top: 24px;
}
.notice-meta {
  color: var(--muted);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.tag {
  border-inline-start: 1px solid var(--border);
  padding-inline-start: 8px;
}
.notice h2 {
  margin: 8px 0;
}
.notice-img {
  display: block;
  max-width: 100%;
  max-height: 360px;
  object-fit: contain;
  margin-bottom: 12px;
}
.notice-body {
  max-width: 78ch;
  margin: 0;
  white-space: pre-wrap;
  line-height: 1.75;
}
</style>
