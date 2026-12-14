<script lang="ts">
// Fallback for a webview without WebGL: the same land shape as one static SVG
// in a plain longitude/latitude grid. No panning or zooming, but every
// station is still shown and can be picked.
import { feature } from "topojson-client";
import type { Topology, GeometryCollection } from "topojson-specification";
import land from "world-atlas/land-110m.json";

type Ring = number[][];
const topology = land as unknown as Topology;
const shape = feature(topology, topology.objects.land as GeometryCollection) as unknown as {
  features: { geometry: { type: string; coordinates: Ring[] | Ring[][] } }[];
};
const project = (lon: number, lat: number) => [(lon + 180) * 2, (90 - lat) * 2];
// A ring that crosses the date line is drawn continuously and then repeated
// one world to the left and right, so nothing cuts across the map.
function outline(polygon: Ring[]): string {
  return [-720, 0, 720].map(offset => polygon.map(ring => {
    let last = polygon[0][0][0];
    return ring.map(([lon, lat], index) => {
      last = lon + 360 * Math.round((last - lon) / 360);
      const [x, y] = project(last, lat);
      return `${index ? "L" : "M"}${(x + offset).toFixed(1)},${y.toFixed(1)}`;
    }).join("") + "Z";
  }).join("")).join("");
}
const path = shape.features.flatMap(({ geometry }) =>
  (geometry.type === "Polygon" ? [geometry.coordinates as Ring[]] : (geometry.coordinates as Ring[][])).map(outline),
).join("");
</script>
<script setup lang="ts">
import { computed } from "vue";
import type { MapStation } from "./nodeMap";

const props = defineProps<{ stations: MapStation[]; selectedId: string | null; active: boolean }>();
defineEmits<{ select: [id: string] }>();
// Frame the stations the way the live map does: across the Pacific when that
// is the shorter way round, and never closer than a minimum extent.
const frame = computed(() => {
  if (!props.stations.length) return { shift: false, x: 0, y: 20, width: 720, height: 250 };
  const lons = props.stations.map(station => station.lon);
  const shifted = lons.map(lon => (lon < 0 ? lon + 360 : lon));
  const span = (values: number[]) => Math.max(...values) - Math.min(...values);
  const shift = span(shifted) < span(lons);
  const xs = (shift ? shifted : lons).map(lon => project(lon, 0)[0]);
  const ys = props.stations.map(station => project(0, station.lat)[1]);
  const extent = (values: number[], least: number) => {
    const size = Math.max(least, span(values) + 72);
    return { start: (Math.max(...values) + Math.min(...values) - size) / 2, size };
  };
  const horizontal = extent(xs, 240), vertical = extent(ys, 160);
  return { shift, x: horizontal.start, y: vertical.start, width: horizontal.size, height: vertical.size };
});
const points = computed(() => props.stations.map(station => {
  const [x, y] = project(frame.value.shift && station.lon < 0 ? station.lon + 360 : station.lon, station.lat);
  return { ...station, x, y };
}));
// Dot sizes are in map units, so they follow the frame to stay the same on screen.
const dot = computed(() => frame.value.width / 130);
</script>
<template>
  <svg class="static-map" :viewBox="`${frame.x} ${frame.y} ${frame.width} ${frame.height}`" preserveAspectRatio="xMidYMid meet">
    <path :d="path" class="static-land" />
    <g
      v-for="point in points"
      :key="point.id"
      class="static-station"
      :class="{ selected: point.id === selectedId }"
      role="button"
      tabindex="0"
      :aria-label="point.name"
      :aria-pressed="point.id === selectedId"
      @click="$emit('select', point.id)"
      @keydown.enter.prevent="$emit('select', point.id)"
      @keydown.space.prevent="$emit('select', point.id)"
    >
      <circle v-if="point.id === selectedId" :cx="point.x" :cy="point.y" :r="dot * 2.6" class="static-halo" />
      <circle :cx="point.x" :cy="point.y" :r="point.id === selectedId ? dot * 1.3 : dot" class="static-dot" :stroke-width="dot * 0.45" />
      <title>{{ point.name }}</title>
    </g>
  </svg>
</template>
<style scoped>
.static-map {
  display: block;
  width: 100%;
  height: 100%;
  background: var(--map-sea);
}
.static-land {
  fill: var(--map-land);
  stroke: var(--map-shore);
  stroke-width: 1px;
  stroke-linejoin: round;
  vector-effect: non-scaling-stroke;
}
.static-station {
  cursor: pointer;
  outline: none;
}
.static-dot {
  fill: var(--accent);
  stroke: var(--surface);
}
.static-halo {
  fill: color-mix(in srgb, var(--accent) 22%, transparent);
}
.static-station:focus-visible .static-dot {
  stroke: var(--primary);
}
</style>
