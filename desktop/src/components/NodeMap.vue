<script setup lang="ts">
// Where the lines are. Stations come from node names (see utils/geo.ts), so a
// dot means "roughly here", not a surveyed address. The map engine and its
// coastline data are loaded only when a map is actually shown.
import { computed, defineAsyncComponent, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "./AppIcon.vue";
import { useNodesStore } from "@/stores/nodes";
import { useThemeStore } from "@/stores/theme";
import { locateNode, placeName } from "@/utils/geo";
import type { MapPalette, MapStation, NodeMapHandle } from "./map/nodeMap";

const StaticMap = defineAsyncComponent(() => import("./map/StaticMap.vue"));
const props = withDefaults(defineProps<{
  /** Name of the selected node. */
  selected?: string | null;
  connected?: boolean;
  /** Wheel zoom suits a full-page map; a map inside a scrolling page leaves the wheel alone. */
  wheelZoom?: boolean;
  padding?: number;
}>(), { selected: null, connected: false, wheelZoom: false, padding: 56 });
const emit = defineEmits<{ select: [stationId: string] }>();

const { t, locale } = useI18n();
const nodes = useNodesStore(), theme = useThemeStore();
const stations = computed<MapStation[]>(() => {
  const byPlace = new Map<string, MapStation>();
  for (const node of nodes.sidebarNodes) {
    if (!node.geo) continue;
    const station = byPlace.get(node.geo.label);
    if (station) station.count++;
    else byPlace.set(node.geo.label, {
      id: node.geo.label,
      name: placeName(node.geo, locale.value),
      lon: node.geo.lon,
      lat: node.geo.lat,
      count: 1,
    });
  }
  return [...byPlace.values()];
});
const selectedId = computed(() => {
  if (!props.selected) return null;
  const geo = nodes.sidebarNodes.find(node => node.name === props.selected)?.geo ?? locateNode(props.selected);
  return geo?.label ?? null;
});

const canvas = ref<HTMLElement>();
const mode = ref<"loading" | "live" | "static">("loading");
let handle: NodeMapHandle | undefined;
let framed = "";
function palette(): MapPalette {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string, fallback: string) => style.getPropertyValue(name).trim() || fallback;
  return { sea: read("--map-sea", "#fffcf6"), land: read("--map-land", "#f1e2ce"), shore: read("--map-shore", "#e4d0b6") };
}
function sync() {
  if (!handle) return;
  handle.setStations(stations.value, selectedId.value, props.connected);
  // Frame the stations once per set, so the view does not jump when a
  // latency test or a selection merely re-renders the list.
  const signature = stations.value.map(station => station.id).sort().join("|");
  if (signature !== framed) {
    framed = signature;
    handle.fitAll();
  }
}
onMounted(async () => {
  try {
    const engine = await import("./map/nodeMap");
    if (!canvas.value) return;
    if (!engine.webglAvailable()) throw new Error("WebGL is not available");
    handle = engine.createNodeMap(canvas.value, {
      palette: palette(),
      wheelZoom: props.wheelZoom,
      padding: props.padding,
      onSelect: id => emit("select", id),
    });
    mode.value = "live";
    sync();
  } catch {
    handle = undefined;
    mode.value = "static";
  }
});
watch([stations, selectedId, () => props.connected], sync);
// The stylesheet has already switched when the store changes, so the new
// colours can be read straight back.
watch(() => theme.dark, () => handle?.setPalette(palette()), { flush: "post" });
onBeforeUnmount(() => {
  handle?.destroy();
  handle = undefined;
});
</script>
<template>
  <figure class="node-map" :aria-label="t('workspace.mapLabel')">
    <div v-show="mode !== 'static'" ref="canvas" class="node-map-canvas" />
    <StaticMap
      v-if="mode === 'static'"
      :stations="stations"
      :selected-id="selectedId"
      :active="connected"
      @select="emit('select', $event)"
    />
    <slot />
    <div v-if="mode === 'live'" class="map-zoom">
      <button type="button" :title="t('workspace.zoomIn')" :aria-label="t('workspace.zoomIn')" @click="handle?.zoomBy(0.8)">
        <AppIcon name="plus" :size="17" />
      </button>
      <button type="button" :title="t('workspace.zoomOut')" :aria-label="t('workspace.zoomOut')" @click="handle?.zoomBy(-0.8)">
        <AppIcon name="minus" :size="17" />
      </button>
      <button type="button" :title="t('workspace.showAll')" :aria-label="t('workspace.showAll')" @click="handle?.fitAll()">
        <AppIcon name="fit" :size="17" />
      </button>
    </div>
  </figure>
</template>
<style scoped>
.node-map {
  position: relative;
  margin: 0;
  min-height: 0;
  overflow: hidden;
  background: var(--map-sea);
}
.node-map-canvas {
  position: absolute;
  inset: 0;
}
.node-map > :deep(.static-map) {
  position: absolute;
  inset: 0;
}
.map-zoom {
  position: absolute;
  right: 14px;
  bottom: 14px;
  display: grid;
  border-radius: 14px;
  background: var(--float);
  box-shadow: var(--shadow-float);
  backdrop-filter: blur(10px);
  overflow: hidden;
}
.map-zoom button {
  display: grid;
  place-items: center;
  width: 36px;
  height: 34px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--muted);
}
.map-zoom button + button {
  border-top: 1px solid var(--border);
}
.map-zoom button:hover {
  color: var(--primary);
}
.map-zoom button:focus-visible {
  outline-offset: -3px;
}
</style>
<style>
/* Pins are created by the map engine outside this component's template, so
   their styles cannot be scoped. */
.node-map .maplibregl-canvas:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: -3px;
}
.node-pin {
  all: unset;
  position: relative;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  cursor: pointer;
}
.node-pin-dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0.82;
  box-shadow: 0 0 0 3px var(--surface), 0 2px 6px rgba(160, 80, 40, 0.28);
  transition: width 160ms ease, height 160ms ease;
}
.node-pin:hover .node-pin-dot {
  opacity: 1;
}
.node-pin:focus-visible .node-pin-dot {
  box-shadow: 0 0 0 3px var(--surface), 0 0 0 5px var(--primary);
}
.node-pin-label {
  position: absolute;
  left: 50%;
  bottom: 26px;
  display: none;
  padding: 5px 11px;
  border-radius: 999px;
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow-float);
  font: 650 12.5px/1.4 var(--font);
  white-space: nowrap;
  transform: translateX(-50%);
}
.node-pin:hover .node-pin-label,
.node-pin:focus-visible .node-pin-label,
.node-pin.selected .node-pin-label {
  display: block;
}
.node-pin.selected .node-pin-dot {
  width: 14px;
  height: 14px;
  opacity: 1;
  box-shadow:
    0 0 0 4px var(--surface),
    0 0 0 13px color-mix(in srgb, var(--accent) 20%, transparent),
    0 2px 8px rgba(160, 80, 40, 0.4);
}
.node-pin.active .node-pin-dot {
  animation: node-pin-pulse 2.6s ease-out infinite;
}
@keyframes node-pin-pulse {
  0% {
    box-shadow:
      0 0 0 4px var(--surface),
      0 0 0 6px color-mix(in srgb, var(--accent) 36%, transparent),
      0 2px 8px rgba(160, 80, 40, 0.4);
  }
  70%,
  100% {
    box-shadow:
      0 0 0 4px var(--surface),
      0 0 0 22px color-mix(in srgb, var(--accent) 0%, transparent),
      0 2px 8px rgba(160, 80, 40, 0.4);
  }
}
</style>
