<script setup lang="ts">
import { useI18n } from "vue-i18n";
const { t, locale } = useI18n();
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { NAlert, NButton, NInput, NSpin } from "naive-ui";
import { open as shellOpen } from "@tauri-apps/plugin-shell";
import { useSupportStore } from "@/stores/support";
import { useFeaturesStore } from "@/stores/features";
import AppIcon from "@/components/AppIcon.vue";
const router = useRouter();
const support = useSupportStore();
const features = useFeaturesStore();
const draft = ref("");
const stream = ref<HTMLDivElement | null>(null);
const attachmentError = ref("");
async function send() {
  const text = draft.value;
  if (await support.send(text)) draft.value = "";
}
function keydown(event: KeyboardEvent) {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    void send();
  }
}
function date(timestamp: number) {
  return new Date(timestamp * 1000).toLocaleTimeString(locale.value, {
    hour: "2-digit",
    minute: "2-digit",
  });
}
async function openAttachment(url: string) {
  try {
    if (new URL(url).protocol !== "https:") throw new Error();
    await shellOpen(url);
  } catch {
    attachmentError.value = t('ui.support.attachmentError');
  }
}
watch(
  () => support.currentMessages.length,
  async () => {
    await nextTick();
    if (stream.value) stream.value.scrollTop = stream.value.scrollHeight;
    support.markRead();
  },
);
onMounted(() => {
  support.setViewing(true);
  void support.start();
});
onBeforeUnmount(() => support.setViewing(false));
</script>
<template>
  <section class="support-page">
    <div class="support-intro">
      <div>
        <h1>{{ $t('ui.support.supportTitle') }}</h1>
        <p>{{ $t('ui.support.supportIntro') }}</p>
      </div>
      <NButton
        v-if="features.enabled('tickets')"
        secondary
        round
        @click="router.push({ name: 'tickets' })"
        >{{ $t('ui.support.myTickets') }}</NButton
      >
    </div>
    <div class="support-layout">
      <aside class="support-sidebar">
        <div class="advisor">
          <div class="advisor-icon">
            <AppIcon name="headphones" :size="28" />
          </div>
          <h3>{{ $t('ui.support.support') }}</h3>
          <p>{{ $t('ui.support.supportAvailable') }}</p>
          <span class="availability">{{
            support.enabled ? $t('ui.support.replyHelp') : $t('ui.support.ticketHelp')
          }}</span>
        </div>
        <div v-if="support.enabled" class="conversations">
          <label>{{ $t('ui.support.conversations') }}</label
          ><button
            v-for="conversation in support.conversations"
            :key="conversation.id"
            type="button"
            :class="{ active: support.selectedId === conversation.id }"
            @click="support.select(conversation.id)"
          >
            <AppIcon name="chat" :size="17" /><span
              >{{ $t('ui.support.conversationPrefix') }}{{ conversation.id
              }}<small>{{
                conversation.status === "resolved" ? $t('ui.support.resolved') : $t('ui.support.open')
              }}</small></span
            ><AppIcon name="chevron" :size="14" /></button
          ><NButton
            v-if="support.conversations.length"
            text
            type="primary"
            :loading="support.loading"
            @click="support.begin"
            >{{ $t('ui.support.newConversation') }}</NButton
          >
        </div>
        <div class="support-tips">
          <label>{{ $t('ui.support.messageTips') }}</label>
          <p>{{ $t('ui.support.messageTipsHelp') }}</p>
          <p>{{ $t('ui.support.sensitiveInfo') }}</p>
        </div>
      </aside>
      <main class="chat-panel">
        <div class="chat-header">
          <div class="agent-avatar"><AppIcon name="chat" :size="20" /></div>
          <div>
            <strong>{{
              support.selected
                ? $t('ui.support.supportConversation', { value: support.selected.id })
                : $t('ui.support.stayConnected')
            }}</strong
            ><small>{{
              support.selected?.status === "resolved"
                ? $t('ui.support.conversationResolved')
                : support.enabled
                  ? $t('ui.support.messageDelivery')
                  : $t('ui.support.getHelp')
            }}</small>
          </div>
          <NButton
            v-if="support.enabled && support.selected"
            text
            :loading="support.loading"
            @click="support.refresh"
            ><AppIcon name="refresh" :size="17"
          /></NButton>
        </div>
        <div v-if="support.loading && !support.selected" class="chat-empty">
          <NSpin />
          <p>{{ $t('ui.support.connectingSupport') }}</p>
        </div>
        <div v-else-if="!support.enabled" class="chat-empty">
          <div class="empty-illustration">
            <div class="bubble-shape">···</div>
            <div class="small-bubble">♡</div>
          </div>
          <h3>{{ $t('ui.support.helpAvailable') }}</h3>
          <p>
            {{ $t('ui.support.chatUnavailable') }}<br />{{ $t('ui.support.ticketFollowup') }}
          </p>
          <NButton
            v-if="features.enabled('tickets')"
            type="primary"
            round
            @click="router.push({ name: 'tickets' })"
            >{{ $t('ui.support.contactTickets') }} <span class="space-arrow">→</span></NButton
          >
          <p v-else class="disabled-hint">
            {{ $t('ui.support.noSupportChannel') }}
          </p>
        </div>
        <div v-else-if="!support.selected" class="chat-empty">
          <div class="empty-illustration">
            <div class="bubble-shape">···</div>
            <div class="small-bubble">♡</div>
          </div>
          <h3>{{ $t('ui.support.welcomeMessage') }}</h3>
          <p>
            {{ $t('ui.support.startDescription') }}<br />{{ $t('ui.support.conversationHistory') }}
          </p>
          <NButton
            type="primary"
            round
            :loading="support.loading"
            @click="support.begin"
            >{{ $t('ui.support.startConversation') }} <span class="space-arrow">→</span></NButton
          >
        </div>
        <template v-else
          ><div ref="stream" class="message-stream">
            <div class="conversation-start">{{ $t('ui.support.conversationStart') }}</div>
            <div
              v-if="!support.currentMessages.length"
              class="conversation-welcome"
            >
              {{ $t('ui.support.supportGreeting') }}
            </div>
            <div
              v-for="message in support.currentMessages"
              :key="message.id"
              class="message-row"
              :class="{
                mine: message.message_type === 0,
                activity: message.message_type === 2,
              }"
            >
              <div
                v-if="message.message_type !== 0 && message.message_type !== 2"
                class="message-avatar"
              >
                <AppIcon name="headphones" :size="16" />
              </div>
              <div class="message-group">
                <span v-if="message.message_type === 1" class="sender-name">{{
                  message.sender?.available_name ||
                  message.sender?.name ||
                  $t('ui.support.support')
                }}</span>
                <div class="message-bubble">
                  <p v-if="message.content">{{ message.content }}</p>
                  <button
                    v-for="file in message.attachments"
                    :key="file.id"
                    type="button"
                    class="attachment"
                    @click="openAttachment(file.data_url)"
                  >
                    <AppIcon name="arrow" :size="14" />{{
                      file.fallback_title || $t('ui.support.viewAttachment')
                    }}
                  </button>
                </div>
                <span class="message-time">{{ date(message.created_at) }}</span>
              </div>
            </div>
          </div>
          <div class="composer">
            <NInput
              v-model:value="draft"
              type="textarea"
              :placeholder="$t('ui.support.messagePlaceholder')"
              :autosize="{ minRows: 2, maxRows: 5 }"
              :disabled="support.sending"
              maxlength="4000"
              @keydown="keydown"
            />
            <div class="composer-actions">
              <span>{{ $t('ui.support.keyboardSend') }}</span
              ><NButton
                type="primary"
                :loading="support.sending"
                :disabled="!draft.trim()"
                @click="send"
                >{{ $t('ui.support.send') }} <AppIcon name="arrow" :size="15" style="margin-left: 8px"
              /></NButton>
            </div></div
        ></template>
        <NAlert
          v-if="support.error || attachmentError"
          type="warning"
          :show-icon="false"
          class="support-error"
          >{{ support.error || attachmentError
          }}<NButton
            v-if="support.enabled"
            text
            type="primary"
            @click="support.refresh"
            >{{ $t('ui.support.resync') }}</NButton
          ></NAlert
        >
      </main>
    </div>
  </section>
</template>
<style scoped>
.support-page {
  color: var(--text);
}
.support-intro {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  margin: 5px 0 28px;
}
.support-intro h1 {
  font-size: 27px;
  letter-spacing: -0.6px;
  font-weight: 650;
  margin: 11px 0 10px;
}
.support-intro p {
  font-size: 13px;
  color: var(--muted);
  margin: 0;
}
.support-layout {
  display: grid;
  grid-template-columns: 240px minmax(0, 1fr);
  gap: 22px;
  min-height: 570px;
}
.support-sidebar {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 24px;
  overflow: hidden;
  padding: 28px 19px;
  display: flex;
  flex-direction: column;
}
.advisor {
  text-align: center;
}
.advisor-icon {
  width: 65px;
  height: 65px;
  border-radius: 22px;
  background: var(--lavender);
  display: grid;
  place-items: center;
  color: var(--primary);
  margin: 0 auto 15px;
}
.advisor h3 {
  font-size: 17px;
  margin: 0 0 6px;
}
.advisor p {
  font-size: 11px;
  color: var(--muted);
  margin: 0;
}
.availability {
  display: inline-block;
  font-size: 10px;
  color: var(--muted);
  background: var(--surface-soft);
  border-radius: 6px;
  margin: 16px 0 26px;
  padding: 6px 9px;
}
.conversations {
  border-top: 1px solid var(--border);
  padding-top: 20px;
}
.conversations label,
.support-tips label {
  font-size: 10px;
  color: var(--muted);
  display: block;
  margin: 0 8px 12px;
}
.conversations > button {
  display: flex;
  align-items: center;
  width: 100%;
  text-align: left;
  padding: 12px 9px;
  gap: 10px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.conversations > button.active {
  background: var(--lavender);
  color: var(--primary);
}
.conversations > button span {
  flex: 1;
  font-size: 11px;
}
.conversations > button small {
  display: block;
  font-size: 11px;
  margin-top: 3px;
  color: var(--muted);
}
.conversations :deep(.n-button) {
  font-size: 11px;
  margin: 15px 8px;
}
.support-tips {
  margin-top: auto;
  padding-top: 35px;
}
.support-tips p {
  font-size: 10px;
  line-height: 1.8;
  color: var(--muted);
  margin: 10px 8px;
}
.chat-panel {
  border-radius: 24px;
  background: var(--surface);
  border: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  min-height: 570px;
}
.chat-header {
  display: flex;
  align-items: center;
  gap: 12px;
  border-bottom: 1px solid var(--border);
  padding: 21px 25px;
}
.agent-avatar {
  width: 36px;
  height: 36px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  background: var(--lavender);
  color: var(--primary);
}
.chat-header strong {
  display: block;
  font-size: 12px;
  font-weight: 600;
}
.chat-header small {
  display: block;
  font-size: 10px;
  color: var(--muted);
  margin-top: 5px;
}
.chat-header > div:nth-child(2) {
  flex: 1;
}
.chat-header :deep(.n-button) {
  color: var(--muted);
}
.chat-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 38px 25px;
  text-align: center;
}
.empty-illustration {
  width: 125px;
  height: 103px;
  position: relative;
  margin-bottom: 25px;
}
.bubble-shape {
  width: 88px;
  height: 67px;
  background: var(--lavender);
  border-radius: 23px 23px 7px 23px;
  color: var(--primary);
  font-size: 43px;
  line-height: 45px;
  letter-spacing: 4px;
  transform: rotate(-8deg);
  position: absolute;
  top: 8px;
  left: 6px;
  box-shadow: 0 9px 27px #9380bc09;
}
.small-bubble {
  width: 44px;
  height: 36px;
  position: absolute;
  right: 2px;
  bottom: 5px;
  background: var(--warning-soft);
  border: 4px solid var(--surface);
  color: var(--warning);
  font-size: 19px;
  line-height: 31px;
  border-radius: 14px 14px 14px 4px;
  transform: rotate(9deg);
}
.chat-empty h3 {
  font-size: 19px;
  font-weight: 550;
  margin: 0 0 10px;
}
.chat-empty p {
  font-size: 11px;
  color: var(--muted);
  line-height: 1.9;
  margin: 0 0 24px;
}
.space-arrow {
  margin-left: 20px;
}
.chat-empty :deep(.n-button) {
  font-size: 11px;
  padding: 0 23px;
  height: 37px;
}
.message-stream {
  flex: 1;
  min-height: 280px;
  max-height: 440px;
  overflow: auto;
  padding: 23px;
}
.conversation-start {
  text-align: center;
  color: var(--muted);
  font-size: 10px;
  margin-bottom: 27px;
}
.conversation-welcome {
  font-size: 12px;
  color: var(--muted);
  text-align: center;
  padding: 30px 20px;
}
.message-row {
  display: flex;
  align-items: start;
  gap: 8px;
  margin: 19px 0;
}
.message-avatar {
  width: 29px;
  height: 29px;
  display: grid;
  place-items: center;
  background: var(--lavender);
  color: var(--primary);
  border-radius: 10px;
  flex-shrink: 0;
}
.message-group {
  max-width: 78%;
}
.sender-name {
  display: block;
  font-size: 11px;
  color: var(--muted);
  margin-bottom: 5px;
}
.message-bubble {
  background: var(--surface-soft);
  border-radius: 3px 14px 14px 14px;
  padding: 11px 15px;
  font-size: 12px;
  color: var(--text);
  line-height: 1.8;
  overflow-wrap: anywhere;
}
.message-bubble p {
  margin: 0;
  white-space: pre-wrap;
}
.message-time {
  display: block;
  font-size: 11px;
  color: var(--muted);
  margin-top: 6px;
}
.mine {
  justify-content: flex-end;
}
.mine .message-bubble {
  background: var(--primary);
  color: var(--on-primary, white);
  border-radius: 14px 3px 14px 14px;
}
.mine .message-time {
  text-align: right;
}
.activity {
  justify-content: center;
}
.activity .message-bubble {
  font-size: 10px;
  background: transparent;
  color: var(--muted);
}
.activity .message-time {
  display: none;
}
.attachment {
  background: transparent;
  border: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  color: inherit;
  cursor: pointer;
  padding: 4px 0;
  text-decoration: underline;
}
.composer {
  border-top: 1px solid var(--border);
  padding: 15px 22px 20px;
}
.composer :deep(.n-input) {
  border: 0;
  background: transparent;
  font-size: 12px;
}
.composer :deep(.n-input__border),
.composer :deep(.n-input__state-border) {
  display: none;
}
.composer-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 10px;
}
.composer-actions > span {
  font-size: 11px;
  color: var(--muted);
}
.composer-actions :deep(.n-button) {
  font-size: 11px;
  height: 33px;
  border-radius: 9px;
}
.support-error {
  margin: 12px 20px;
  font-size: 11px;
}
.support-error :deep(.n-button) {
  margin-left: 10px;
  font-size: 11px;
}
@media (max-width: 850px) {
  .support-layout {
    grid-template-columns: 1fr;
  }
  .support-sidebar {
    display: none;
  }
  .support-intro h1 {
    font-size: 23px;
  }
  .chat-panel {
    min-height: 560px;
  }
}
</style>
