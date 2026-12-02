import { watch } from "vue";
import { createI18n } from "vue-i18n";
import zhCN from "./zh-CN";
import enUS from "./en-US";
import clientZh from "./client-zh";
import clientEn from "./client-en";
import * as workspace from "./workspace";
import * as nodeViews from "./nodeViews";

export type AppLocale = "zh-CN" | "en-US";
const storageKey = "xboard.locale";
function savedLocale(): AppLocale {
  try {
    return localStorage.getItem(storageKey) === "en-US" ? "en-US" : "zh-CN";
  } catch {
    return "zh-CN";
  }
}

export const i18n = createI18n({
  legacy: false,
  locale: savedLocale(),
  fallbackLocale: "zh-CN",
  messages: {
    "zh-CN": { ...zhCN, ui: clientZh, workspace: workspace.zh, nodeViews: nodeViews.zh },
    "en-US": { ...enUS, ui: clientEn, workspace: workspace.en, nodeViews: nodeViews.en },
  },
});

watch(i18n.global.locale, (locale) => {
  document.documentElement.lang = locale;
  try {
    localStorage.setItem(storageKey, locale);
  } catch {
    // The selection still applies when persistent storage is unavailable.
  }
}, { immediate: true });
