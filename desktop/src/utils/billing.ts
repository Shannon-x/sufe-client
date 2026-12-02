/** Money is always integer cents, matching Xboard's PHP checkout. */
export function paymentFee(total: number, fixed = 0, percent = 0): number {
  if (total <= 0) return 0;
  return Math.round(
    (total * Math.max(0, Math.min(100, percent))) / 100 + Math.max(0, fixed),
  );
}

export function couponDiscount(
  base: number,
  type: number,
  value: number,
): number {
  if (type === 1) return Math.min(base, Math.max(0, Math.round(value)));
  if (type === 2)
    return Math.round((base * Math.max(0, Math.min(100, value))) / 100);
  return 0;
}

export function paymentState(
  status: number,
): "pending" | "activating" | "cancelled" | "complete" {
  if (status === 1) return "activating";
  if (status === 2) return "cancelled";
  if (status === 3 || status === 4) return "complete";
  return "pending";
}

const periodKeys: Record<string, string> = {
  month_price: "plans.period.month",
  quarter_price: "plans.period.quarter",
  half_year_price: "plans.period.halfYear",
  year_price: "plans.period.year",
  two_year_price: "plans.period.twoYear",
  three_year_price: "plans.period.threeYear",
  onetime_price: "plans.period.onetime",
  reset_price: "plans.resetPrice",
  monthly: "plans.period.month",
  quarterly: "plans.period.quarter",
  half_yearly: "plans.period.halfYear",
  yearly: "plans.period.year",
  two_yearly: "plans.period.twoYear",
  three_yearly: "plans.period.threeYear",
  onetime: "plans.period.onetime",
  reset: "plans.resetPrice",
};

export function periodName(period: string | null | undefined, t: (key: string) => string): string {
  const key = period && periodKeys[period];
  return key ? t(key) : period || "";
}

export function money(cents: number): string {
  return (Number(cents || 0) / 100).toFixed(2);
}
