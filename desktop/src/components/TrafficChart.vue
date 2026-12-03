<script setup lang="ts">
// Lightweight SVG sparkline of up/down throughput. Fed by
// `connectionStore.trafficHistory` (one sample/sec). No canvas / Worker —
// the airport use-case never has enough points to need them.
import { computed } from "vue";
import { useI18n } from "vue-i18n";
const { t } = useI18n();

const props = defineProps<{
  history: Array<{ up: number; down: number }>;
  height?: number;
}>();

const VIEW_W = 600;
const WINDOW_SECONDS = 120;
const viewH = computed(() => props.height ?? 110);

function fmtRate(bytes: number): string {
  if (bytes < 1024) return `${bytes} B/s`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB/s`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB/s`;
}

// Headroom so a flat-out line doesn't touch the top edge.
const maxVal = computed(() => {
  let m = 1;
  for (const s of props.history) {
    if (s.up > m) m = s.up;
    if (s.down > m) m = s.down;
  }
  return m * 1.15;
});

function pointsFor(key: "up" | "down"): string {
  const h = props.history;
  const n = h.length;
  if (n === 0) return "";
  const max = maxVal.value;
  const hh = viewH.value;
  return h
    .map((s, i) => {
      // Anchor the newest sample at “now” while the two-minute history fills.
      const x = VIEW_W * (1 - (n - 1 - i) / WINDOW_SECONDS);
      const y = hh - (s[key] / max) * (hh - 6) - 3;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

const upPoints = computed(() => pointsFor("up"));
const downPoints = computed(() => pointsFor("down"));
const latest = computed(
  () => props.history[props.history.length - 1] ?? { up: 0, down: 0 },
);
</script>

<template>
  <div class="traffic-chart">
    <div class="legend">
      <span class="item">
        <i class="dot down" />{{ t('workspace.download') }} {{ fmtRate(latest.down) }}
      </span>
      <span class="item">
        <i class="dot up" />{{ t('workspace.upload') }} {{ fmtRate(latest.up) }}
      </span>
    </div>
    <svg
      class="canvas"
      :viewBox="`0 0 ${VIEW_W} ${viewH}`"
      preserveAspectRatio="none"
    >
      <polyline
        v-if="downPoints"
        :points="downPoints"
        fill="none"
        class="down-line"
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
      <polyline
        v-if="upPoints"
        :points="upPoints"
        fill="none"
        class="up-line" stroke-dasharray="4 3"
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
    </svg>
  </div>
</template>

<style scoped>
.traffic-chart {
  --down-stroke: #117750;
  --up-stroke: #90602f;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
}
[data-theme="dark"] .traffic-chart { --down-stroke: #5bd5a0; --up-stroke: #ddb276; }
.legend { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; font: 11px/1.6 ui-monospace, monospace; color: var(--muted); }
.item { display: inline-flex; align-items: center; gap: 6px; }
.dot { width: 13px; border-top: 2px solid var(--down-stroke); }
.dot.up { border-top: 2px dashed var(--up-stroke); }
.down-line { stroke: var(--down-stroke); }
.up-line { stroke: var(--up-stroke); }
.canvas {
  display: block; width: 100%; height: v-bind('viewH + "px"');
  border-bottom: 1px solid var(--border);
  background-image: linear-gradient(to top, var(--border) 1px, transparent 1px), linear-gradient(to right, var(--border) 1px, transparent 1px);
  background-size: 100% 33.333%, 25% 100%;
}
</style>
