<script setup lang="ts">
import { onMounted, onUnmounted, ref, computed, watch } from "vue";
import { useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import AppIcon from "@/components/AppIcon.vue";
import { useAuthStore } from "@/stores/auth";
import { useFeaturesStore } from "@/stores/features";
import {
  extensions,
  type GiftCardCheck,
  type GiftCardHistory,
  type Invites,
} from "@/api/extensions";
import { formatError } from "@/utils/error";
import { money, bytes } from "@/utils/format";
import { isDesktop } from "@/platform";
const auth = useAuthStore(),
  features = useFeaturesStore(),
  message = useMessage(),
  { t, locale } = useI18n();
const code = ref(""),
  busy = ref(false),
  error = ref(""),
  preview = ref<GiftCardCheck | null>(null),
  checkedCode = ref(""),
  history = ref<GiftCardHistory | null>(null),
  invites = ref<Invites | null>(null),
  historyError = ref(""),
  inviteError = ref(""),
  inviteBusy = ref(false);
let generation = 0;
watch(() => [features.enabled('gift_card'), features.enabled('invite')], () => {
  generation++;
  preview.value = null;
  checkedCode.value = '';
  error.value = '';
  if (!features.enabled('gift_card')) history.value = null;
  if (!features.enabled('invite')) invites.value = null;
}, { flush: 'sync' });
onUnmounted(() => { generation++; });
const stats = computed(() => invites.value?.stat || []);
const rewardLabels = computed<Record<string, string>>(() => ({
  balance: t('ui.account.balance'),
  commission_balance: t('ui.account.referralBalance'),
  transfer_enable: t('ui.account.dataAllowance'),
  traffic: t('ui.account.data'),
  days: t('ui.account.validity'),
  expire_days: t('ui.account.extendValidity'),
  plan_id: t('ui.account.subscriptionPlan'),
  reset_traffic: t('ui.account.resetData'),
  reset_package: t('ui.account.resetUsedData'),
  device_limit: t('ui.account.additionalDevices'),
  invite_reward_rate: t('ui.account.referralRate'),
}));
const isMystery = computed(
  () =>
    Number(
      (preview.value?.code_info?.template as { type?: number } | undefined)
        ?.type,
    ) === 3,
);
const visibleRewards = computed(() =>
  Object.fromEntries(
    Object.entries(preview.value?.reward_preview || {}).filter(
      ([key]) => !["random_rewards", "weight"].includes(key),
    ),
  ),
);
function displayReward(key: string, value: unknown) {
  if (typeof value === "number") {
    if (/balance|amount/.test(key)) return money(value);
    if (["transfer_enable", "traffic"].includes(key)) return bytes(value);
    if (["days", "expire_days"].includes(key)) return t('ui.account.days', { value });
    if (key === "device_limit") return t('ui.account.devices', { value });
    if (key === "invite_reward_rate") return `${Math.round(value * 100)}%`;
  }
  if (["reset_package", "reset_traffic"].includes(key))
    return value ? t('ui.account.yes') : t('ui.account.no');
  if (key === "plan_id")
    return String(
      (preview.value?.code_info?.plan_info as { name?: string } | undefined)
        ?.name || t('ui.account.planNumber', { value }),
    );
  return typeof value === "object" ? JSON.stringify(value) : String(value);
}
function historyDate(value: string | number) {
  const numeric = Number(value);
  const date = new Date(Number.isFinite(numeric) ? numeric * 1000 : value);
  return Number.isNaN(date.getTime()) ? "" : date.toLocaleDateString(locale.value);
}
async function loadBenefits() {
  await features.ensure();
  const version = generation;
  if (features.enabled("gift_card"))
    try {
      const snapshot = await extensions.giftCardHistory();
      if (version !== generation) return;
      history.value = snapshot;
      historyError.value = "";
    } catch (e) {
      if (version === generation) historyError.value = formatError(e, t);
    }
  if (features.enabled("invite"))
    try {
      const snapshot = await extensions.fetchInvites();
      if (version !== generation) return;
      invites.value = snapshot;
      inviteError.value = "";
    } catch (e) {
      if (version === generation) inviteError.value = formatError(e, t);
    }
}
async function check() {
  if (!features.enabled('gift_card') || !code.value.trim() || busy.value) return;
  const version = generation, requestedCode = code.value.trim();
  busy.value = true;
  error.value = "";
  preview.value = null;
  try {
    const snapshot = await extensions.checkGiftCard(requestedCode);
    if (version !== generation) return;
    preview.value = snapshot;
    checkedCode.value = requestedCode;
  } catch (e) {
    if (version === generation) error.value = formatError(e, t);
  } finally {
    busy.value = false;
  }
}
async function redeem() {
  if (
    !features.enabled('gift_card') ||
    !preview.value?.can_redeem ||
    checkedCode.value !== code.value.trim() ||
    busy.value
  )
    return;
  busy.value = true;
  error.value = "";
  try {
    const result = await extensions.redeemGiftCard(checkedCode.value);
    message.success(result.message || t('ui.account.redeemed'));
    code.value = "";
    preview.value = null;
    await Promise.allSettled([
      auth.refreshUser(),
      auth.refreshSubscribe(),
      loadBenefits(),
    ]);
  } catch (e) {
    error.value = formatError(e, t);
  } finally {
    busy.value = false;
  }
}
async function createInvite() {
  if (!features.enabled('invite') || inviteBusy.value) return;
  inviteBusy.value = true;
  try {
    await extensions.createInvite();
    invites.value = await extensions.fetchInvites();
    message.success(t('ui.account.inviteGenerated'));
  } catch (e) {
    message.error(formatError(e, t));
  } finally {
    inviteBusy.value = false;
  }
}
async function copy(text: string) {
  try {
    if (isDesktop) await writeText(text);
    else await navigator.clipboard.writeText(text);
    message.success(t('ui.account.inviteCopied'));
  } catch {
    message.error(t('ui.account.copyFailed'));
  }
}
onMounted(() => {
  void loadBenefits();
});
</script>
<template>
  <div>
    <div class="page-heading">
      <div>
        <h1>{{ $t('ui.account.myAccount') }}</h1>
        <p>{{ $t('ui.account.accountDescription') }}</p>
      </div>
      <button class="button" @click="loadBenefits">
        <AppIcon name="refresh" :size="15" />{{ $t('ui.account.refreshAccount') }}
      </button>
    </div>
    <section class="panel account-profile">
      <span class="profile-avatar">{{
        auth.session?.email[0]?.toUpperCase()
      }}</span>
      <div>
        <h2>{{ auth.session?.email }}</h2>
        <span class="badge"
          ><AppIcon name="shield" :size="12" />{{
            auth.subscribe?.plan_id ? $t('ui.account.subscriber') : $t('ui.account.welcome')
          }}</span
        >
      </div>
      <RouterLink v-if="features.enabled('purchase')" to="/plans" class="button soft"
        >{{ $t('ui.account.manageSubscription') }}<AppIcon name="arrow" :size="15"
      /></RouterLink>
    </section>
    <div class="balance-grid">
      <section class="panel balance">
        <span class="balance-icon"><AppIcon name="wallet" :size="23" /></span>
        <div>
          <p>{{ $t('ui.account.balance') }}</p>
          <h2>{{ money(auth.userInfo?.balance || 0) }}</h2>
          <small>{{ $t('ui.account.balanceHelp') }}</small>
        </div>
      </section>
      <section class="panel balance">
        <span class="balance-icon green"
          ><AppIcon name="gift" :size="23"
        /></span>
        <div>
          <p>{{ $t('ui.account.commission') }}</p>
          <h2>{{ money(auth.userInfo?.commission_balance || 0) }}</h2>
          <small>{{ $t('ui.account.commissionHelp') }}</small>
        </div>
      </section>
    </div>
    <div class="benefit-grid">
      <section v-if="features.enabled('gift_card')" class="panel">
        <div class="section-title">
          <h2>{{ $t('ui.account.redeemGift') }}</h2>
          <span class="badge">{{ $t('ui.account.giftCard') }}</span>
        </div>
        <p class="benefit-description">
          {{ $t('ui.account.giftInstructions') }}
        </p>
        <form @submit.prevent="check">
          <label class="field-label" for="gift-code">{{ $t('ui.account.giftCode') }}</label>
          <div class="redeem-form">
            <input
              id="gift-code"
              v-model="code"
              class="field"
              :placeholder="$t('ui.account.enterGiftCode')"
              maxlength="128"
              autocomplete="off"
              :disabled="busy"
              @input="preview = null"
            /><button
              class="button primary"
              :disabled="busy || !code.trim()"
              type="submit"
            >
              {{ busy ? $t('ui.account.processing') : $t('ui.account.viewRewards') }}
            </button>
          </div>
        </form>
        <div v-if="error" class="error-note" role="alert">{{ error }}</div>
        <div v-if="preview" class="reward-preview">
          <h3>
            {{
              preview.can_redeem
                ? isMystery
                  ? $t('ui.account.mysteryPreview')
                  : $t('ui.account.giftContents')
                : $t('ui.account.cannotRedeem')
            }}
          </h3>
          <p v-if="preview.reason">{{ preview.reason }}</p>
          <p v-if="isMystery">
            {{ $t('ui.account.mysteryDescription') }}
          </p>
          <dl v-if="preview.reward_preview">
            <template v-for="(value, key) in visibleRewards" :key="key"
              ><dt>{{ rewardLabels[String(key)] || key }}</dt>
              <dd>{{ displayReward(String(key), value) }}</dd></template
            >
          </dl>
          <button
            v-if="preview.can_redeem"
            class="button primary"
            :disabled="busy || checkedCode !== code.trim()"
            @click="redeem"
          >
            {{ $t('ui.account.confirmRedemption') }}
          </button>
        </div>
        <div class="benefit-note">
          <AppIcon name="lock" :size="13" />{{ $t('ui.account.redemptionHelp') }}
        </div>
        <h3 class="history-title">{{ $t('ui.account.recentRedemptions') }}</h3>
        <div v-if="historyError" class="muted">{{ $t('ui.account.redemptionLoadFailed') }}</div>
        <div v-else-if="!history?.data?.length" class="small-empty">
          {{ $t('ui.account.noRedemptions') }}
        </div>
        <div
          v-for="entry in history?.data?.slice(0, 5)"
          :key="entry.id"
          class="history-row"
        >
          <span
            ><AppIcon name="gift" :size="14" />{{ entry.template_name }}</span
          ><small>{{ historyDate(entry.created_at) }}</small>
        </div>
      </section>
      <section v-if="features.enabled('invite')" class="panel">
        <div class="section-title">
          <h2>{{ $t('ui.account.referrals') }}</h2>
          <span class="badge">{{ $t('ui.account.inviteFriends') }}</span>
        </div>
        <p class="benefit-description">
          {{ $t('ui.account.inviteHelp') }}
        </p>
        <div class="invite-stats">
          <div>
            <strong>{{ stats[0] ?? 0 }}</strong
            ><span>{{ $t('ui.account.invitedFriends') }}</span>
          </div>
          <div>
            <strong>{{ money(stats[1] || 0) }}</strong
            ><span>{{ $t('ui.account.earnedCommission') }}</span>
          </div>
          <div>
            <strong>{{ stats[3] ?? 0 }}<small>%</small></strong
            ><span>{{ $t('ui.account.commissionRate') }}</span>
          </div>
        </div>
        <div v-if="inviteError" class="error-note">{{ inviteError }}</div>
        <div
          v-for="invite in invites?.codes"
          :key="invite.id"
          class="invite-code"
        >
          <div>
            <small>{{ $t('ui.account.yourInviteCode') }}</small><strong>{{ invite.code }}</strong>
          </div>
          <button
            class="icon-button"
            :aria-label="$t('ui.account.copyInviteCode')"
            @click="copy(invite.code)"
          >
            <AppIcon name="copy" :size="16" />
          </button>
        </div>
        <button
          class="button soft create-invite"
          :disabled="inviteBusy"
          @click="createInvite"
        >
          <AppIcon name="plus" :size="15" />{{
            inviteBusy ? $t('ui.account.generating') : $t('ui.account.createInvite')
          }}
        </button>
      </section>
    </div>
    <section
      v-if="!features.enabled('gift_card') && !features.enabled('invite')"
      class="panel empty-state"
    >
      <AppIcon name="gift" :size="34" />
      <h3>{{ $t('ui.account.noBenefits') }}</h3>
      <p>{{ $t('ui.account.benefitsHelp') }}</p>
    </section>
  </div>
</template>
<style scoped>
.account-profile {
  display: flex;
  align-items: center;
  gap: 20px;
  padding: 28px;
}
.profile-avatar {
  width: 68px;
  height: 68px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 30px;
  border-radius: 20px;
  background: var(--lavender);
  color: var(--primary);
}
.account-profile h2 {
  margin: 5px 0 10px;
  font-size: 20px;
  overflow-wrap: anywhere;
}
.account-profile > .button {
  margin-left: auto;
  font-size: 11px;
}
.balance-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 20px;
  margin: 20px 0;
}
.balance {
  display: flex;
  align-items: center;
  gap: 20px;
}
.balance-icon {
  width: 50px;
  height: 50px;
  border-radius: 15px;
  background: var(--lavender);
  color: var(--primary);
  display: flex;
  align-items: center;
  justify-content: center;
}
.balance-icon.green {
  background: var(--green-soft);
  color: var(--green);
}
.balance p {
  font-size: 11px;
  color: var(--muted);
  margin: 0 0 6px;
}
.balance h2 {
  font-size: 28px;
  margin: 0;
  letter-spacing: -0.9px;
}
.balance small {
  font-size: 10px;
  color: var(--muted);
}
.benefit-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 20px;
  align-items: start;
}
.benefit-description {
  font-size: 11px;
  color: var(--muted);
  margin-bottom: 22px;
}
.redeem-form {
  display: flex;
  gap: 10px;
}
.redeem-form .field {
  min-width: 0;
  font-size: 12px;
}
.redeem-form .button {
  font-size: 11px;
  padding: 10px 12px;
}
.benefit-note {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  font-size: 9px;
  margin: 14px 0 22px;
}
.history-title {
  font-size: 12px;
  border-top: 1px solid var(--border);
  padding-top: 20px;
}
.small-empty {
  font-size: 11px;
  color: var(--muted);
  padding: 10px 0;
}
.history-row {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 12px 0;
  border-top: 1px solid var(--border);
  font-size: 11px;
}
.history-row > span {
  display: flex;
  align-items: center;
  gap: 7px;
}
.history-row small {
  font-size: 9px;
  color: var(--muted);
}
.invite-stats {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  padding: 18px 0;
  background: var(--surface-soft);
  border-radius: 12px;
  margin-bottom: 20px;
}
.invite-stats > div {
  text-align: center;
  border-right: 1px solid var(--border);
}
.invite-stats > div:last-child {
  border: 0;
}
.invite-stats strong {
  display: block;
  font-size: 20px;
  font-weight: 600;
}
.invite-stats span {
  display: block;
  font-size: 9px;
  color: var(--muted);
  margin-top: 4px;
}
.invite-stats small {
  font-size: 10px;
}
.invite-code {
  display: flex;
  align-items: center;
  justify-content: space-between;
  background: var(--lavender);
  padding: 15px 18px;
  border-radius: 10px;
  margin-top: 10px;
}
.invite-code small {
  font-size: 9px;
  color: var(--muted);
  display: block;
  margin-bottom: 5px;
}
.invite-code strong {
  letter-spacing: 2px;
  font-size: 17px;
  font-weight: 550;
}
.invite-code .icon-button {
  background: transparent;
  border: 0;
  color: var(--primary);
}
.create-invite {
  width: 100%;
  margin-top: 15px;
  font-size: 11px;
}
.error-note,
.reward-preview {
  margin-top: 16px;
}
.reward-preview {
  background: var(--green-soft);
  padding: 18px;
  border-radius: 12px;
  font-size: 12px;
}
.reward-preview dl {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}
.reward-preview dd {
  margin: 0;
  text-align: right;
  overflow-wrap: anywhere;
}
.reward-preview .button {
  margin-top: 10px;
  font-size: 11px;
}
@media (max-width: 1050px) {
  .benefit-grid {
    grid-template-columns: 1fr;
  }
  .account-profile {
    padding: 22px;
  }
}
@media (max-width: 560px) {
  .account-profile {
    gap: 14px;
    flex-wrap: wrap;
  }
  .account-profile h2 {
    font-size: 16px;
  }
  .profile-avatar {
    width: 48px;
    height: 48px;
    font-size: 24px;
    border-radius: 14px;
  }
  .account-profile > .button {
    margin-left: 62px;
  }
  .balance-grid {
    gap: 12px;
  }
  .balance {
    padding: 18px 14px;
    gap: 10px;
  }
  .balance-icon {
    width: 33px;
    height: 38px;
    border-radius: 10px;
    flex-shrink: 0;
  }
  .balance h2 {
    font-size: 22px;
  }
  .balance small {
    font-size: 8px;
  }
  .balance-icon svg {
    width: 18px;
  }
  .redeem-form {
    gap: 7px;
  }
}
</style>
