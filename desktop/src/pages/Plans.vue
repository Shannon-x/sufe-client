<script setup lang="ts">
import { toast } from 'vue-sonner';
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { NButton, NEmpty, NSkeleton } from "naive-ui";
import { api } from "@/api";
import type { Plan } from "@/types";
import { formatError } from "@/utils/error";
import { money, periodName } from "@/utils/billing";
import PurchaseModal from "@/components/PurchaseModal.vue";
import { useAuthStore } from "@/stores/auth";
import { useFeaturesStore } from "@/stores/features";
const { t } = useI18n();
const router = useRouter();

const auth = useAuthStore();
const featuresConfig = useFeaturesStore();
const plans = ref<Plan[]>([]);
const loading = ref(true);
const failed = ref(false);
const showPurchase = ref(false);
const purchasePlan = ref<Plan | null>(null);
const purchasePeriodKey = ref<string | null>(null);
const purchasePriceCents = ref<number | null>(null);
const selected = ref<Record<number, string>>({});
const periods = [
  "month_price",
  "quarter_price",
  "half_year_price",
  "year_price",
  "two_year_price",
  "three_year_price",
  "onetime_price",
];
const visible = computed(() =>
  plans.value
    .filter((p) => p.show || p.id === auth.userInfo?.plan_id)
    .sort((a, b) => (a.sort ?? 0) - (b.sort ?? 0)),
);
function prices(p: Plan) {
  return periods.flatMap((key) => {
    const value = p[key as keyof Plan];
    return typeof value === "number" && value >= 0
      ? [{ key, cents: value, label: periodName(key, t) }]
      : [];
  });
}
function activePrice(p: Plan) {
  const rows = prices(p);
  return rows.find((row) => row.key === selected.value[p.id]) || rows[0];
}
function canBuy(p: Plan) {
  return (
    featuresConfig.enabled("purchase") &&
    (p.id === auth.userInfo?.plan_id ? p.renew : p.sell)
  );
}
function buy(p: Plan, reset = false) {
  const price = activePrice(p);
  if (!reset && !price) return;
  purchasePlan.value = p;
  purchasePeriodKey.value = reset ? "reset_price" : price!.key;
  purchasePriceCents.value = reset ? p.reset_price : price!.cents;
  showPurchase.value = true;
}
async function load() {
  loading.value = true;
  failed.value = false;
  try {
    plans.value = await api.fetchPlans();
  } catch (e) {
    failed.value = true;
    toast.error(formatError(e, t));
  } finally {
    loading.value = false;
  }
}
function onDone() {
  void Promise.allSettled([auth.refreshUser(), auth.refreshSubscribe()]);
}
function features(content: string): { text: string; support: boolean }[] {
  if (!content) return [];
  try {
    const value: unknown = JSON.parse(content);
    if (Array.isArray(value))
      return value
        .filter((v) => v && typeof v.feature === "string")
        .map((v) => ({ text: v.feature, support: v.support !== false }));
  } catch {}
  const plain = content
    .replace(/<\s*br\s*\/?\s*>|<\/(?:p|div|li|h[1-6])>/gi, "\n")
    .replace(/<[^>]*>/g, "")
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"');
  return plain
    .split("\n")
    .map((text) => text.trim())
    .filter(Boolean)
    .map((text) => ({ text, support: true }));
}
onMounted(load);
</script>
<template>
  <section class="plans-page">
    <div class="page-heading">
      <div>
        <h1>{{ $t('ui.plans.choosePlan') }}</h1>
        <p>{{ $t('ui.plans.plansDescription') }}</p>
      </div>
      <NButton secondary @click="router.push({ name: 'orders' })"
        >{{ $t('ui.plans.myOrders') }}</NButton
      >
    </div>
    <div class="catalog-bar">
      <div class="small-label">
        {{ $t('ui.plans.allPlans') }} <b>{{ visible.length }}</b>
      </div>
      <NButton text :loading="loading" @click="load">{{ $t('ui.plans.refreshPlans') }}</NButton>
    </div>
    <div v-if="loading && !plans.length" class="plan-grid">
      <div v-for="i in 3" :key="i" class="plan-card">
        <NSkeleton height="28px" width="55%" /><NSkeleton
          text
          :repeat="8"
          style="margin-top: 30px"
        />
      </div>
    </div>
    <div v-else-if="!visible.length" class="empty-card">
      <NEmpty
        :description="
          failed ? $t('ui.plans.plansLoadFailed') : $t('ui.plans.noPlans')
        "
        ><template #extra
          ><NButton @click="load">{{ $t('ui.plans.reload') }}</NButton></template
        ></NEmpty
      >
    </div>
    <div v-else class="plan-grid">
      <article
        v-for="plan in visible"
        :key="plan.id"
        class="plan-card"
        :class="{ current: plan.id === auth.userInfo?.plan_id }"
      >
        <div class="plan-top">
          <h2>{{ plan.name }}</h2>
          <span v-if="plan.id === auth.userInfo?.plan_id" class="plan-badge"
            >{{ $t('ui.plans.currentPlan') }}</span
          ><span v-else-if="!plan.sell" class="unavailable-badge">{{ $t('ui.plans.notSelling') }}</span
          >
        </div>
        <p class="plan-description">
          {{ plan.transfer_enable }} GB
          {{
            activePrice(plan)?.key === "onetime_price" ? $t('ui.plans.totalData') : $t('ui.plans.planData')
          }}
        </p>
        <div class="plan-price">
          <template v-if="activePrice(plan)"
            ><span>¥</span
            ><strong>{{ money(activePrice(plan)!.cents).split(".")[0] }}</strong
            ><small>.{{ money(activePrice(plan)!.cents).split(".")[1] }}</small
            ><em>/ {{ activePrice(plan)!.label }}</em></template
          ><span v-else class="no-price">{{ $t('ui.plans.noPrice') }}</span>
        </div>
        <div class="period-selector">
          <button
            v-for="row in prices(plan)"
            :key="row.key"
            type="button"
            :class="{ active: activePrice(plan)?.key === row.key }"
            :aria-pressed="activePrice(plan)?.key === row.key"
            @click="selected[plan.id] = row.key"
          >
            {{ row.label }}
          </button>
        </div>
        <div class="plan-divider" />
        <ul v-if="features(plan.content).length" class="plan-features">
          <li
            v-for="(feature, i) in features(plan.content)"
            :key="i"
            :class="{ unsupported: !feature.support }"
          >
            <span class="check">{{ feature.support ? "✓" : "−" }}</span
            ><span>{{ feature.text }}</span>
          </li>
        </ul>
        <NButton
          class="buy-button"
          type="primary"
          size="large"
          :disabled="!canBuy(plan) || !activePrice(plan)"
          @click="buy(plan)"
          >{{
            !canBuy(plan)
              ? plan.id === auth.userInfo?.plan_id
                ? $t('ui.plans.noRenewal')
                : $t('ui.plans.unavailable')
              : plan.id === auth.userInfo?.plan_id
                ? $t('ui.plans.renew')
                : $t('ui.plans.select')
          }}
          <span class="button-arrow">→</span></NButton
        ><button
          v-if="plan.id === auth.userInfo?.plan_id && plan.reset_price != null"
          type="button"
          class="reset-link"
          @click="buy(plan, true)"
        >
          {{ $t('ui.plans.outOfData') }}{{ money(plan.reset_price) }} {{ $t('ui.account.resetData') }}
        </button>
      </article>
    </div>
    <div class="purchase-note">
      <div>
        <p>
          {{ $t('ui.plans.checkoutHelp') }}
        </p>
      </div>
      <button type="button" @click="router.push({ name: 'support' })">
        {{ $t('ui.plans.needHelp') }}
      </button>
    </div>
    <PurchaseModal
      v-model:show="showPurchase"
      :plan="purchasePlan"
      :period-key="purchasePeriodKey"
      :price-cents="purchasePriceCents"
      @done="onDone"
    />
  </section>
</template>
<style scoped>
.plans-page {
  color: var(--text);
}

.catalog-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 19px;
}
.small-label {
  display: flex;
  align-items: center;
  gap: 9px;
  font-size: 13px;
  font-weight: 600;
}

.small-label b {
  font-size: 11px;
  color: var(--muted);
  background: var(--green-soft);
  padding: 1px 7px;
  border-radius: 6px;
}
.catalog-bar :deep(.n-button) {
  font-size: 11px;
  color: var(--muted);
}
.plan-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 19px;
}
.plan-card {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 27px 25px 22px;
  display: flex;
  flex-direction: column;
  position: relative;
}

.plan-card.current {
  border-color: var(--primary);
  box-shadow: inset 0 3px 0 var(--primary);
}
.plan-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.plan-badge,
.unavailable-badge {
  background: var(--green-soft);
  color: var(--primary);
  padding: 5px 9px;
  border-radius: 7px;
  font-size: 12px;
}
.unavailable-badge {
  color: var(--muted);
  background: var(--surface-soft);
}
.plan-top h2 {
  font-size: 21px;
  font-weight: 650;
  margin: 0;
  overflow-wrap: anywhere;
}
.plan-description {
  margin: 0;
  color: var(--muted);
  font-size: 12px;
}
.plan-price {
  display: flex;
  align-items: baseline;
  gap: 2px;
  margin: 24px 0 21px;
  white-space: nowrap;
}
.plan-price > span {
  font-size: 18px;
  color: var(--muted);
  margin-right: 4px;
}
.plan-price strong {
  font-size: 40px;
  font-weight: 650;
  letter-spacing: -1.4px;
}
.plan-price small {
  font-size: 22px;
  font-weight: 550;
}
.plan-price em {
  font-style: normal;
  font-size: 11px;
  color: var(--muted);
  margin-left: 5px;
}
.period-selector {
  display: flex;
  gap: 4px;
  flex-wrap: wrap;
  min-height: 28px;
}
.period-selector button {
  border: 0;
  border-radius: 7px;
  color: var(--muted);
  background: var(--surface-soft);
  padding: 6px 8px;
  font-size: 12px;
  cursor: pointer;
}
.period-selector button.active {
  color: var(--primary);
  background: var(--green-soft);
  font-weight: 600;
}
.plan-divider {
  height: 1px;
  background: var(--border);
  margin: 23px 0 21px;
}
.plan-features {
  list-style: none;
  padding: 0;
  margin: 0 0 26px;
  display: grid;
  gap: 14px;
  flex: 1;
  align-content: start;
}
.plan-features li {
  display: flex;
  align-items: start;
  gap: 9px;
  font-size: 11px;
  line-height: 1.8;
  color: var(--muted);
}
.check {
  color: var(--primary);
  font-size: 12px;
  flex-shrink: 0;
}
.unsupported {
  color: var(--muted);
  text-decoration: line-through;
}
.buy-button {
  margin-top: auto;
  width: 100%;
  border-radius: 11px !important;
  font-size: 12px !important;
  height: 42px !important;
}
.button-arrow {
  margin-left: 12px;
}
.reset-link {
  border: 0;
  background: transparent;
  color: var(--primary);
  font-size: 12px;
  margin-top: 13px;
  cursor: pointer;
}
.purchase-note {
  margin-top: 26px;
  border-top: 1px solid var(--border);
  padding: 16px 0;
  display: flex;
  align-items: center;
  gap: 14px;
}

.purchase-note p {
  font-size: 11px;
  color: var(--muted);
  line-height: 1.7;
  margin: 5px 0 0;
}
.purchase-note button {
  border: 0;
  white-space: nowrap;
  background: transparent;
  color: var(--primary);
  font-size: 11px;
  margin-left: auto;
  cursor: pointer;
}
.empty-card {
  background: var(--surface);
  padding: 70px 20px;
  border-radius: 12px;
}
@media (max-width: 1150px) {
  .plan-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 730px) {
  .plan-grid {
    grid-template-columns: 1fr;
  }

  .purchase-note {
    flex-wrap: wrap;
  }
  .purchase-note button {
    margin-left: 44px;
  }
}
</style>
