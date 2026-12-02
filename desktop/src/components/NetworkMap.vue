<script lang="ts">
import { feature } from "topojson-client";
import world from "world-atlas/countries-110m.json";
import type { Topology, GeometryCollection } from "topojson-specification";
type MapFeature = {
  geometry: { type: string; coordinates: number[][][] | number[][][][] };
};
const countries = (
  feature(
    world as unknown as Topology,
    world.objects.countries as GeometryCollection,
  ) as unknown as { features: MapFeature[] }
).features;
const project = (lon: number, lat: number) => [
  (lon + 180) * 2,
  (80 - lat) * 2.6,
];
// Unwrap rings crossing the date line before projecting. Drawing a segment
// directly from +179° to −179° would cut across the entire map.
function projectedOutlines(polygon: number[][][]): string[] {
  let minX = Infinity, maxX = -Infinity;
  const rings = polygon.map(ring => {
    let lastLongitude = ring[0][0];
    return ring.map(([longitude, latitude]) => {
      const unwrapped = longitude + 360 * Math.round((lastLongitude - longitude) / 360);
      lastLongitude = unwrapped;
      const point = project(unwrapped, latitude);
      minX = Math.min(minX, point[0]);
      maxX = Math.max(maxX, point[0]);
      return point;
    });
  });
  const offsets = [0];
  if (minX < 0) offsets.push(720);
  if (maxX > 720) offsets.push(-720);
  return offsets.map(offset => rings.map(ring =>
    ring.map(([x, y], i) => `${i ? "L" : "M"}${(x + offset).toFixed(1)},${y.toFixed(1)}`).join(" ") + "Z"
  ).join(" "));
}

const outlines = countries.flatMap(({ geometry }) => {
  const polygons = geometry.type === "Polygon"
    ? [geometry.coordinates as number[][][]]
    : geometry.coordinates as number[][][][];
  return polygons.flatMap(projectedOutlines);
});
</script>
<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useNodesStore } from "@/stores/nodes";
import { locateNode } from "@/utils/geo";

const { t, locale } = useI18n();
const props = defineProps<{ selected?: string | null; connected?: boolean }>();
const nodes = useNodesStore();
const dots = computed(() => {
  const unique = new Map<string, { label: string; x: number; y: number }>();
  for (const n of nodes.sidebarNodes) {
    if (n.geo) {
      const [x, y] = project(n.geo.lon, n.geo.lat);
      unique.set(n.geo.label, { label: locale.value === "en-US" ? n.geo.label : n.geo.country, x, y });
    }
  }
  return [...unique.values()];
});
const selectedPoint = computed(() => {
  const g = locateNode(props.selected || "");
  return g ? { ...g, point: project(g.lon, g.lat) } : null;
});
</script>
<template>
  <div class="network-map">
    <svg
      viewBox="0 0 720 360"
      role="img"
      :aria-label="t('workspace.mapLabel')"
    >
      <defs>
        <pattern
          id="map-dots"
          width="5"
          height="5"
          patternUnits="userSpaceOnUse"
        >
          <circle cx="2" cy="2" r="1" fill="currentColor" />
        </pattern>
      </defs>
      <g class="map-land">
        <path
          v-for="(outline, i) in outlines"
          :key="i"
          :d="outline"
          fill="url(#map-dots)"
        />
      </g>
      <g v-for="dot in dots" :key="dot.x + ':' + dot.y">
        <circle :cx="dot.x" :cy="dot.y" r="7" class="map-halo" />
        <circle :cx="dot.x" :cy="dot.y" r="2.8" class="map-dot" />
        <title>{{ dot.label }} · {{ t('workspace.estimatedLocation') }}</title>
      </g>
      <g v-if="selectedPoint">
        <circle
          :cx="selectedPoint.point[0]"
          :cy="selectedPoint.point[1]"
          r="19"
          class="selected-halo"
          :class="{ pulse: connected }"
        />
        <circle
          :cx="selectedPoint.point[0]"
          :cy="selectedPoint.point[1]"
          r="6"
          class="selected-dot"
        />
        <rect
          :x="Math.min(625, selectedPoint.point[0] + 13)"
          :y="selectedPoint.point[1] - 14"
          width="80"
          height="28"
          rx="8"
          class="map-label"
        />
        <text
          :x="Math.min(625, selectedPoint.point[0] + 13) + 40"
          :y="selectedPoint.point[1] + 4"
          text-anchor="middle"
        >
          {{ locale === "en-US" ? selectedPoint.label : selectedPoint.country }}
        </text>
      </g></svg
    ><span class="map-caption">{{ t('workspace.mapHint') }}</span>
  </div>
</template>
<style scoped>
.network-map {
  position: relative;
  width: 100%;
  height: 100%;
  min-height: 210px;
  display: flex;
  align-items: center;
  overflow: hidden;
}
.network-map svg {
  width: 100%;
  height: auto;
  overflow: hidden;
}
.map-land {
  color: #cdc5ec;
  opacity: 0.9;
}
.map-halo {
  fill: #8c74df14;
}
.map-dot {
  fill: #dcd4ff;
}
.selected-halo {
  fill: #9c80ec22;
}
.selected-dot {
  fill: #8c69dc;
  stroke: white;
  stroke-width: 2;
}
.map-label {
  fill: var(--surface);
  filter: drop-shadow(0 4px 6px #5d487218);
}
text {
  font-size: 11px;
  fill: var(--primary);
}
.map-caption {
  position: absolute;
  bottom: 0;
  right: 0;
  font-size: 8px;
  color: #d0cadd;
}
.pulse {
  animation: mapPulse 2.5s ease-in-out infinite;
  transform-box: fill-box;
  transform-origin: center;
}
@keyframes mapPulse {
  50% {
    transform: scale(1.4);
    opacity: 0.4;
  }
}
</style>
