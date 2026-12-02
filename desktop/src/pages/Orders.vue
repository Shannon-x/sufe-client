<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { NButton, NEmpty, NPopconfirm, NSkeleton, useMessage } from "naive-ui";
import { api } from "@/api";
import type { Order } from "@/types";
import { formatError } from "@/utils/error";
import { money, periodName } from "@/utils/billing";
import PurchaseModal from "@/components/PurchaseModal.vue";
import AppIcon from "@/components/AppIcon.vue";
import { useAuthStore } from "@/stores/auth";
const { t, locale } = useI18n();
const router = useRouter();
const toast = useMessage();
const auth = useAuthStore();
const orders = ref<Order[]>([]);
const loading = ref(true);
const error = ref("");
const cancelling = ref<number | null>(null);
const filter = ref("all");
const showPurchase = ref(false);
const selected = ref<Order | null>(null);
const planNames = ref<Record<number, string>>({});
const statuses = computed<Record<number, string>>(() => ({
  0: t('ui.orders.unpaid'),
  1: t('ui.orders.activatingPlan'),
  2: t('ui.orders.cancelled'),
  3: t('ui.orders.complete'),
  4: t('ui.orders.credited'),
}));
const pending = computed(() => orders.value.filter((o) => o.status === 0));
const completed = computed(() =>
  orders.value.filter((o) => o.status === 3 || o.status === 4),
);
const shown = computed(() =>
  filter.value === "all"
    ? orders.value
    : filter.value === "pending"
      ? pending.value
      : completed.value,
);
let fetching = false;
let active = true;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
async function load() {
  if (fetching) return;
  fetching = true;
  loading.value = true;
  error.value = "";
  if (refreshTimer) clearTimeout(refreshTimer);
  try {
    const result = await api.fetchOrders();
    if (active) orders.value = result;
  } catch (e) {
    if (active) error.value = formatError(e, t);
  } finally {
    fetching = false;
    loading.value = false;
    if (active && orders.value.some((o) => o.status === 1))
      refreshTimer = setTimeout(() => void load(), 15000);
  }
}
function resume(order: Order) {
  selected.value = order;
  showPurchase.value = true;
}
async function cancel(order: Order) {
  cancelling.value = order.id;
  try {
    await api.cancelOrder(order.trade_no);
    toast.success(t('ui.orders.cancelSuccess'));
    await load();
    void auth.refreshUser().catch(() => {});
  } catch (e) {
    toast.error(formatError(e, t));
  } finally {
    cancelling.value = null;
  }
}
function done() {
  void load();
  void Promise.allSettled([auth.refreshUser(), auth.refreshSubscribe()]);
}
function name(order: Order) {
  return planNames.value[order.plan_id ?? 0] || t('ui.account.subscriptionPlan');
}
function date(value: number | null | undefined) {
  return value
    ? new Date(value * 1000).toLocaleString(locale.value, {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
      })
    : "—";
}
onMounted(() => {
  void load();
  window.addEventListener("focus", load);
  void api
    .fetchPlans()
    .then((rows) => {
      planNames.value = Object.fromEntries(rows.map((p) => [p.id, p.name]));
    })
    .catch(() => {});
});
onBeforeUnmount(() => {
  active = false;
  window.removeEventListener("focus", load);
  if (refreshTimer) clearTimeout(refreshTimer);
});
</script>
<template>
  <section class="orders-page">
    <div class="orders-intro">
      <div>
        <h1>{{ $t('ui.orders.orderHistory') }}</h1>
        <p>{{ $t('ui.orders.orderDescription') }}</p>
      </div>
      <NButton type="primary" round @click="router.push({ name: 'plans' })"
        >{{ $t('ui.orders.shopPlans') }} <span style="margin-left: 14px">→</span></NButton
      >
    </div>
    <div class="order-stats">
      <div>
        <span class="stat-icon lavender"
          ><AppIcon name="bag" :size="20"
        /></span>
        <section>
          <small>{{ $t('ui.orders.allOrders') }}</small><strong>{{ orders.length }}<em>{{ $t('ui.orders.ordersUnit') }}</em></strong>
        </section>
      </div>
      <div>
        <span class="stat-icon peach"><AppIcon name="card" :size="20" /></span>
        <section>
          <small>{{ $t('ui.orders.outstanding') }}</small><strong>{{ pending.length }}<em>{{ $t('ui.orders.ordersUnit') }}</em></strong>
        </section>
      </div>
      <div>
        <span class="stat-icon mint"><AppIcon name="check" :size="20" /></span>
        <section>
          <small>{{ $t('ui.orders.settled') }}</small
          ><strong>{{ completed.length }}<em>{{ $t('ui.orders.ordersUnit') }}</em></strong>
        </section>
      </div>
    </div>
    <div class="orders-card">
      <div class="orders-toolbar">
        <div class="tabs">
          <button
            type="button"
            :class="{ active: filter === 'all' }"
            @click="filter = 'all'"
          >
            {{ $t('ui.orders.allOrders') }}</button
          ><button
            type="button"
            :class="{ active: filter === 'pending' }"
            @click="filter = 'pending'"
          >
            {{ $t('ui.orders.unpaid') }}
            <span v-if="pending.length">{{ pending.length }}</span></button
          ><button
            type="button"
            :class="{ active: filter === 'complete' }"
            @click="filter = 'complete'"
          >
            {{ $t('ui.orders.complete') }}
          </button>
        </div>
        <NButton text :loading="loading" @click="load"
          ><AppIcon name="refresh" :size="15"
        /></NButton>
      </div>
      <div v-if="loading && !orders.length" class="empty">
        <NSkeleton text :repeat="6" />
      </div>
      <div v-else-if="error && !orders.length" class="empty">
        <NEmpty :description="error"
          ><template #extra
            ><NButton @click="load">{{ $t('ui.orders.retry') }}</NButton></template
          ></NEmpty
        >
      </div>
      <div v-else-if="!shown.length" class="empty">
        <div class="empty-bag"><AppIcon name="bag" :size="31" /></div>
        <h3>
          {{ filter === "pending" ? $t('ui.orders.noUnpaid') : $t('ui.orders.noOrders') }}
        </h3>
        <p>
          {{
            filter === "pending"
              ? $t('ui.orders.upToDate')
              : $t('ui.orders.chooseFirstPlan')
          }}
        </p>
        <NButton
          v-if="filter === 'all'"
          type="primary"
          secondary
          @click="router.push({ name: 'plans' })"
          >{{ $t('ui.orders.viewPlans') }}</NButton
        >
      </div>
      <template v-else
        ><div class="order-table-head">
          <span>{{ $t('ui.orders.planAndOrder') }}</span><span>{{ $t('ui.orders.amount') }}</span><span>{{ $t('ui.orders.status') }}</span
          ><span>{{ $t('ui.orders.actions') }}</span>
        </div>
        <article v-for="order in shown" :key="order.id" class="order-row">
          <div class="order-info">
            <span class="order-icon"><AppIcon name="bag" :size="18" /></span>
            <div>
              <strong
                >{{ name(order) }}
                <small>{{
                  periodName(order.period, t)
                }}</small></strong
              ><code>{{ order.trade_no }}</code
              ><time>{{ date(order.created_at) }}</time>
            </div>
          </div>
          <div class="order-amount">
            <strong>¥{{ money(order.total_amount) }}</strong
            ><small v-if="order.balance_amount"
              >{{ $t('ui.orders.balanceDeduction') }}{{ money(order.balance_amount) }}</small
            >
          </div>
          <div>
            <span class="status" :class="'status-' + order.status"
              ><i />{{ statuses[order.status] || $t('ui.orders.unknownStatus') }}</span
            >
          </div>
          <div class="order-actions">
            <template v-if="order.status === 0"
              ><NButton
                size="small"
                type="primary"
                secondary
                :disabled="cancelling === order.id"
                @click="resume(order)"
                >{{ $t('ui.orders.continuePayment') }}</NButton
              ><NPopconfirm
                :positive-text="$t('ui.orders.confirmCancel')"
                :negative-text="$t('ui.orders.keepOrder')"
                @positive-click="cancel(order)"
                ><template #trigger
                  ><NButton text size="tiny" :loading="cancelling === order.id"
                    >{{ $t('ui.orders.cancelOrder') }}</NButton
                  ></template
                >{{ $t('ui.orders.cancelPrompt') }}</NPopconfirm
              ></template
            ><NButton
              v-else-if="order.status === 1"
              size="small"
              text
              @click="load"
              >{{ $t('ui.orders.checkProgress') }}</NButton
            ><span v-else class="dash">—</span>
          </div>
        </article></template
      >
    </div>
    <p class="order-footnote">
      <AppIcon
        name="check"
        :size="13"
      />{{ $t('ui.orders.paymentHelp') }}
    </p>
    <PurchaseModal
      v-model:show="showPurchase"
      :plan="null"
      :period-key="null"
      :price-cents="selected?.total_amount ?? null"
      :existing-trade-no="selected?.trade_no"
      :display-name="selected ? name(selected) : null"
      :display-period="periodName(selected?.period, t)"
      @done="done"
    />
  </section>
</template>
<style scoped>
.orders-page {
  color: var(--text);
}
.orders-intro {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  margin: 5px 0 28px;
}
.orders-intro h1 {
  font-size: 27px;
  letter-spacing: -0.6px;
  font-weight: 650;
  margin: 11px 0 10px;
}
.orders-intro p {
  font-size: 13px;
  color: var(--muted);
  margin: 0;
}
.order-stats {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 19px;
  margin-bottom: 24px;
}
.order-stats > div {
  display: flex;
  align-items: center;
  gap: 15px;
  background: var(--surface);
  border: 1px solid var(--border);
  padding: 21px 25px;
  border-radius: 20px;
}
.stat-icon {
  height: 44px;
  width: 44px;
  border-radius: 14px;
  display: grid;
  place-items: center;
  flex-shrink: 0;
}
.lavender {
  background: var(--lavender);
  color: var(--primary);
}
.peach {
  background: var(--warning-soft);
  color: var(--warning);
}
.mint {
  background: var(--green-soft);
  color: var(--green);
}
.order-stats small {
  display: block;
  font-size: 10px;
  color: var(--muted);
  margin-bottom: 5px;
}
.order-stats strong {
  font-size: 23px;
  line-height: 1.2;
  font-weight: 600;
}
.order-stats em {
  font-size: 10px;
  font-style: normal;
  color: var(--muted);
  font-weight: 400;
  margin-left: 7px;
}
.orders-card {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 24px;
  overflow: hidden;
}
.orders-toolbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  border-bottom: 1px solid var(--border);
  padding: 20px 26px 0;
}
.orders-toolbar :deep(.n-button) {
  margin-bottom: 19px;
  color: var(--muted);
}
.tabs {
  display: flex;
  gap: 25px;
}
.tabs button {
  position: relative;
  border: 0;
  background: transparent;
  padding: 0 0 21px;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.tabs button.active {
  color: var(--primary);
  font-weight: 600;
}
.tabs button.active:after {
  position: absolute;
  content: "";
  bottom: 0;
  left: 0;
  right: 0;
  height: 2px;
  background: var(--primary);
  border-radius: 5px;
}
.tabs span {
  display: inline-block;
  background: var(--lavender);
  color: var(--primary);
  font-size: 11px;
  padding: 0 5px;
  border-radius: 4px;
  margin-left: 5px;
}
.order-table-head,
.order-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 150px 115px 115px;
  gap: 15px;
  align-items: center;
  padding: 16px 27px;
}
.order-table-head {
  font-size: 10px;
  color: var(--muted);
  background: var(--surface-soft);
}
.order-row {
  padding-top: 23px;
  padding-bottom: 23px;
  border-top: 1px solid var(--border);
}
.order-info {
  display: flex;
  align-items: center;
  gap: 13px;
  min-width: 0;
}
.order-icon {
  height: 39px;
  width: 39px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  background: var(--lavender);
  color: var(--primary);
  flex-shrink: 0;
}
.order-info > div {
  min-width: 0;
}
.order-info strong {
  font-size: 12px;
  font-weight: 550;
  display: block;
}
.order-info strong small {
  font-size: 10px;
  color: var(--muted);
  font-weight: 400;
  margin-left: 4px;
}
.order-info code {
  font-size: 11px;
  color: var(--muted);
  display: block;
  margin: 5px 0;
  overflow-wrap: anywhere;
}
.order-info time {
  font-size: 11px;
  color: var(--muted);
}
.order-amount strong {
  display: block;
  font-size: 14px;
  font-weight: 550;
}
.order-amount small {
  display: block;
  font-size: 11px;
  color: var(--muted);
  margin-top: 6px;
}
.status {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  background: var(--surface-soft);
  padding: 5px 8px;
  border-radius: 6px;
  color: var(--muted);
  font-size: 10px;
  white-space: nowrap;
}
.status i {
  height: 4px;
  width: 4px;
  border-radius: 50%;
  background: currentColor;
}
.status-0 {
  color: var(--warning);
  background: var(--warning-soft);
}
.status-1 {
  color: var(--primary);
  background: var(--lavender);
}
.status-3,
.status-4 {
  color: var(--green);
  background: var(--green-soft);
}
.order-actions {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 9px;
}
.order-actions :deep(.n-button) {
  font-size: 10px;
  border-radius: 7px;
}
.order-actions :deep(.n-button--text-type) {
  color: var(--primary);
}
.dash {
  color: var(--muted);
}
.order-footnote {
  font-size: 10px;
  line-height: 1.7;
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--muted);
  margin: 21px 7px;
}
.empty {
  padding: 58px 25px;
  text-align: center;
}
.empty-bag {
  width: 70px;
  height: 70px;
  border-radius: 23px;
  background: var(--lavender);
  display: grid;
  place-items: center;
  color: var(--primary);
  margin: 0 auto 22px;
}
.empty h3 {
  font-size: 17px;
  font-weight: 500;
}
.empty p {
  font-size: 12px;
  color: var(--muted);
  margin-bottom: 23px;
}
@media (max-width: 900px) {
  .order-table-head,
  .order-row {
    grid-template-columns: minmax(0, 1fr) 100px 85px;
    gap: 10px;
    padding-left: 20px;
    padding-right: 20px;
  }
  .order-table-head > span:nth-child(3) {
    display: none;
  }
  .order-row > div:nth-child(3) {
    grid-column: 2;
    grid-row: auto;
  }
  .order-row .order-actions {
    grid-column: 3;
    grid-row: 1 / span 2;
  }
  .order-row .order-info {
    grid-row: 1 / span 2;
  }
  .order-stats > div {
    padding: 18px 16px;
    gap: 10px;
  }
  .order-stats {
    gap: 12px;
  }
}
@media (max-width: 650px) {
  .orders-intro h1 {
    font-size: 23px;
  }
  .order-stats > div {
    padding: 17px 11px;
  }
  .stat-icon {
    display: none;
  }
  .order-stats small {
    font-size: 11px;
  }
  .order-icon {
    display: none;
  }
}
</style>
