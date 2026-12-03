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
// Lambert cylindrical equal-area projection, north up. Cropping the display
// below 60°S leaves room for the longitude scale without stretching the land.
const degrees = Math.PI / 180;
const project = (lon: number, lat: number) => [
  (lon + 180) * 2,
  (Math.sin(85 * degrees) - Math.sin(lat * degrees)) * 2 / degrees,
];
const meridians = [-180, -120, -60, 0, 60, 120, 180];
const parallels = [-60, -30, 0, 30, 60];
const southEdge = project(0, -60)[1];
function coordinate(value: number, positive: string, negative: string, precision = 0) {
  const suffix = value === 0 ? "" : value > 0 ? positive : negative;
  return Math.abs(value).toFixed(precision) + "°" + suffix;
}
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
import { computed, ref, useId } from "vue";
import { useI18n } from "vue-i18n";
import { useNodesStore } from "@/stores/nodes";
import { locateNode } from "@/utils/geo";

const { t, locale } = useI18n();
const props = defineProps<{ selected?: string | null; connected?: boolean }>();
const nodes = useNodesStore();
const terrainId = "atlas-terrain-" + useId();
const terrain = ref<SVGGElement | null>(null);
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
  const current = nodes.sidebarNodes.find(node => node.name === props.selected);
  const g = current?.geo ?? (props.connected ? locateNode(props.selected || "") : null);
  return g ? { ...g, point: project(g.lon, g.lat) } : null;
});
const labelBox = computed(() => {
  const point = selectedPoint.value;
  if (!point) return null;
  const name = locale.value === "en-US" ? point.label : point.country;
  const width = Math.max(40, 16 + name.length * (locale.value === "en-US" ? 6 : 10));
  const [x, y] = point.point;
  // Leave nearby stations visible when choosing the callout position.
  const verticalOptions = y < 35 ? [y + 7, y - 25] : [y - 25, y + 7];
  const positions = [x + 14, x - width - 14].flatMap(left =>
    verticalOptions.map(top => ({
      left: Math.max(2, Math.min(718 - width, left)),
      top: Math.max(2, Math.min(southEdge - 21, top)),
    }))
  );
  const clear = positions.find(pos => dots.value.every(dot =>
    dot.x < pos.left - 5 || dot.x > pos.left + width + 5 || dot.y < pos.top - 5 || dot.y > pos.top + 24
  ));
  const { left, top } = clear ?? positions[0];
  return { name, left, top, width, anchor: left > x ? left : left + width };
});
const overlayClearance = computed(() => {
  const visible = dots.value.map(dot => ({ x: dot.x - 5, y: dot.y - 5 }));
  const point = selectedPoint.value?.point;
  if (point) visible.push({ x: point[0] - 10, y: point[1] - 10 });
  const box = labelBox.value;
  if (box) visible.push({ x: box.left, y: box.top });
  // The status panel fits in the western 40% on wide maps. A narrow map can
  // put any station beneath it. Keep the panel clear of the northernmost one.
  function room(right: number) {
    const top = Math.min(85, ...visible.filter(p => p.x <= right).map(p => p.y));
    // ViewBox starts at -10 and spans 764 units. Allow for the SVG side padding.
    return `${(top + 10) / 764 * 94}%`;
  }
  return { "--west-room": room(325), "--world-room": room(720) };
});
</script>
<template>
  <figure class="network-map" :style="overlayClearance">
    <div class="map-stage">
      <div class="status-overlay"><slot name="status" :terrain="terrain" :clearance="overlayClearance" /></div>
      <svg class="geography" viewBox="-26 -10 764 228" role="img" :aria-label="t('workspace.mapLabel')">
      <defs>
        <pattern id="atlas-land" patternUnits="userSpaceOnUse" width="4" height="4">
          <rect width="4" height="4" class="land-base" />
          <circle cx="1" cy="1" r=".5" class="land-grain" />
        </pattern>
        <clipPath id="atlas-frame"><rect x="0" y="0" width="720" :height="southEdge" /></clipPath>
      </defs>
      <g :id="terrainId" ref="terrain">
        <rect x="-26" y="-10" width="764" height="228" fill="var(--sea)" />
        <g clip-path="url(#atlas-frame)">
        <path v-for="(outline, i) in outlines" :key="i" :d="outline" class="land" fill="url(#atlas-land)" />
        <g class="graticule" aria-hidden="true">
          <line v-for="lon in meridians" :key="'lon-' + lon" :x1="project(lon, 0)[0]" y1="0" :x2="project(lon, 0)[0]" :y2="southEdge" />
          <line v-for="lat in parallels" :key="'lat-' + lat" x1="0" :y1="project(0, lat)[1]" x2="720" :y2="project(0, lat)[1]" />
        </g>
        </g>
        <path :d="`M0,0 h720 v${southEdge} h-720 Z`" class="scale-line" />
      </g>
      <g clip-path="url(#atlas-frame)">
        <g v-for="dot in dots" :key="dot.x + ':' + dot.y">
          <circle :cx="dot.x" :cy="dot.y" r="4.2" class="station"/>
          <title>{{ dot.label }} · {{ t('workspace.estimatedLocation') }}</title>
        </g>
      </g>
      <g v-if="selectedPoint && labelBox" class="active-station">
        <circle :cx="selectedPoint.point[0]" :cy="selectedPoint.point[1]" r="9" class="locator" :class="{ pulse: connected }" />
        <circle :cx="selectedPoint.point[0]" :cy="selectedPoint.point[1]" r="3.4" class="station" />
        <path :d="`M${selectedPoint.point[0]},${selectedPoint.point[1]} L${labelBox.anchor},${labelBox.top + 9}`" class="leader desktop-callout" />
        <rect :x="labelBox.left" :y="labelBox.top" :width="labelBox.width" height="19" rx="2" class="place-box desktop-callout" />
        <text :x="labelBox.left + labelBox.width / 2" :y="labelBox.top + 13" class="place-name desktop-callout" text-anchor="middle">{{ labelBox.name }}</text>
      </g>
      <g class="scale" aria-hidden="true">
        <g v-for="lat in parallels.slice(1)" :key="lat" :transform="`translate(0,${project(0,lat)[1]})`">
          <text x="-5" y="2.5" text-anchor="end">{{ coordinate(lat, 'N', 'S') }}</text>
        </g>
      </g>
      </svg>
      <div class="controls-overlay"><slot name="controls" :terrain="terrain" :clearance="overlayClearance" /></div>
    </div>
    <svg class="longitude-axis" viewBox="-26 0 764 17" aria-hidden="true">
      <g class="scale">
        <g v-for="lon in meridians" :key="lon" :transform="`translate(${project(lon,0)[0]},0)`">
          <path d="M0,0 v4" class="scale-line" />
          <text y="14" text-anchor="middle">{{ coordinate(lon, 'E', 'W') }}</text>
        </g>
      </g>
    </svg>
    <figcaption>
      <span>{{ t('workspace.mapHint') }}</span>
      <span v-if="selectedPoint" class="coordinates"><b class="mobile-place">{{ labelBox?.name }} · </b>{{ coordinate(selectedPoint.lat, 'N', 'S', 1) }} · {{ coordinate(selectedPoint.lon, 'E', 'W', 1) }}</span>
    </figcaption>
  </figure>
</template>
<style scoped>
.network-map {
  --sea: var(--atlas-sea);
  --land: #a6bca3;
  --grain: #859e83;
  --line: #758f86;
  --station: #127354;
  --callout: #1d483b;
  --caption: #536850;
  margin: 0;
  container-type: inline-size;
  background: var(--sea);
  color: var(--caption);
}
[data-theme="dark"] .network-map {
  --land: #4c6651;
  --grain: #657d64;
  --line: #6d8278;
  --station: #64d9a5;
  --callout: #285e48;
  --caption: #b2c6b6;
}
.map-stage {
  display: grid; grid-template-columns: minmax(0, 1fr);
}
.status-overlay, .controls-overlay {
  z-index: 1; position: relative; width: fit-content; max-width: calc(100% - 32px);
}
.status-overlay { justify-self: start; margin: 10px 16px calc(-1 * min(62px, var(--world-room))); }
.controls-overlay { justify-self: center; margin: max(-46px, -4%) 16px 3px; }
@container (min-width: 810px) {
  .status-overlay { max-width: 40%; margin-bottom: calc(-1 * min(62px, var(--west-room))); }
}
.geography, .longitude-axis { display: block; width: 100%; height: auto; padding: 0 clamp(9px, 1.6vw, 24px); }
.land-base { fill: var(--land); }
.land-grain { fill: var(--grain); }
.land { stroke: var(--line); stroke-width: .55; stroke-linejoin: round; vector-effect: non-scaling-stroke; }
.graticule { stroke: var(--line); stroke-width: .5; stroke-dasharray: 2 3; fill: none; opacity: .8; }
.scale-line { stroke: var(--line); stroke-width: .65; fill: none; }
.scale text { fill: var(--caption); font: 6.7px ui-monospace, monospace; }
.station { fill: var(--station); stroke: var(--sea); stroke-width: 1.4; }
.locator { fill: none; stroke: var(--station); stroke-width: 1.1; }
.leader { fill: none; stroke: var(--station); stroke-width: .9; }
.place-box { fill: var(--callout); }
.place-name { fill: #fff; font-size: 10px; font-weight: 600; }
figcaption { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 2px 12px; padding: 0 18px 10px; font-size: 10px; }
.mobile-place { display: none; }
.coordinates { font: 10px/1.6 ui-monospace, monospace; }
.pulse { animation: station-pulse 2.4s ease-out infinite; transform-box: fill-box; transform-origin: center; }
@keyframes station-pulse { 72%, 100% { transform: scale(1.45); opacity: .2; } }
@media (max-width: 560px) {
  .status-overlay, .controls-overlay { width: 100%; max-width: calc(100% - 20px); }
  .status-overlay { margin: 8px 10px calc(-1 * min(19px, var(--world-room))); }
  .controls-overlay { margin: max(-16px, -4%) 10px 4px; }
  .geography, .longitude-axis { padding: 0 4px; }
  .scale text { font-size: 9px; }
  figcaption { padding: 2px 12px 9px; }
  .desktop-callout { display: none; }
  .mobile-place { display: inline; }
  .station { r: 5px; }
  .locator { r: 12px; }
}
</style>
