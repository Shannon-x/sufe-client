import { computed, ref, watch } from "vue";
import { defineStore } from "pinia";
import { useAuthStore } from "./auth";
export const useNodePreferences = defineStore("nodePreferences", () => {
  const auth = useAuthStore();
  const revision = ref(0);
  const latency = ref<Record<string, number | null>>(Object.create(null));
  const key = computed(() => `sufe.nodes.${auth.session?.email || "guest"}`);
  watch(
    key,
    () => {
      latency.value = Object.create(null);
    },
    { flush: "sync" },
  );
  function read(): {
    favorite: string[];
    selected: string | null;
    pending: string | null;
  } {
    revision.value;
    try {
      const stored = JSON.parse(localStorage.getItem(key.value) || "{}");
      return {
        favorite: Array.isArray(stored?.favorite) ? stored.favorite : [],
        selected: stored?.selected ?? null,
        pending:
          stored && "pending" in stored
            ? stored.pending
            : (stored?.selected ?? null),
      };
    } catch {
      return { favorite: [], selected: null, pending: null };
    }
  }
  const favorites = computed(() => read().favorite);
  const selected = computed(() => read().selected);
  function save(next: ReturnType<typeof read>) {
    localStorage.setItem(key.value, JSON.stringify(next));
    revision.value++;
  }
  function toggleFavorite(name: string) {
    const v = read();
    v.favorite = v.favorite.includes(name)
      ? v.favorite.filter((n) => n !== name)
      : [...v.favorite, name];
    save(v);
  }
  const pending = computed(() => read().pending);
  function select(name: string, nextConnection = false) {
    save({ ...read(), selected: name, pending: nextConnection ? name : null });
  }
  return {
    accountKey: key,
    latency,
    favorites,
    selected,
    pending,
    toggleFavorite,
    select,
  };
});
