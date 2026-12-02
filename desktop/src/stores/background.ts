// Preferences for work the app does on its own: keeping the subscription
// fresh and checking for a new version at startup.

import { defineStore } from "pinia";
import { ref } from "vue";

const REFRESH_KEY = "sufe.subscriptionRefreshMinutes";
const UPDATE_KEY = "sufe.autoCheckUpdate";
export const SUBSCRIPTION_REFRESH_CHOICES = [
  { minutes: 0, label: "ui.preferences.interval0" },
  { minutes: 30, label: "ui.preferences.interval30" },
  { minutes: 60, label: "ui.preferences.interval60" },
  { minutes: 360, label: "ui.preferences.interval360" },
  { minutes: 1440, label: "ui.preferences.interval1440" },
] as const;
const DEFAULT_REFRESH_MINUTES = 60;

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* The choice still applies for this session. */
  }
}
function savedRefreshMinutes(): number {
  const saved = Number(read(REFRESH_KEY));
  return read(REFRESH_KEY) !== null &&
    SUBSCRIPTION_REFRESH_CHOICES.some((c) => c.minutes === saved)
    ? saved
    : DEFAULT_REFRESH_MINUTES;
}

export const useBackgroundStore = defineStore("background", () => {
  const subscriptionRefreshMinutes = ref(savedRefreshMinutes());
  const autoCheckUpdate = ref(read(UPDATE_KEY) !== "0");
  // Set when a background refresh found a different node list while a
  // connection built from the old list is still running.
  const nodesChanged = ref(false);
  const lastSubscriptionRefresh = ref<number | null>(null);

  function setSubscriptionRefreshMinutes(minutes: number) {
    subscriptionRefreshMinutes.value = minutes;
    write(REFRESH_KEY, String(minutes));
  }
  function setAutoCheckUpdate(enabled: boolean) {
    autoCheckUpdate.value = enabled;
    write(UPDATE_KEY, enabled ? "1" : "0");
  }

  return {
    subscriptionRefreshMinutes,
    autoCheckUpdate,
    nodesChanged,
    lastSubscriptionRefresh,
    setSubscriptionRefreshMinutes,
    setAutoCheckUpdate,
  };
});
