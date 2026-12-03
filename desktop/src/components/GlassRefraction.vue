<script setup lang="ts">
import { ref, shallowRef, useId, watch } from "vue";

const props = defineProps<{
  source: SVGGElement | null;
  clearance?: Record<string, string>;
}>();
const viewport = ref<SVGSVGElement | null>(null);
const rimId = "surface-rim-" + useId();
const filterId = "surface-refraction-" + useId();
const bend = 12;
const rim = 8;
const shape = shallowRef<{ width: number; height: number; radius: number; field: string } | null>(null);
const transform = ref("");
const available = "SVGFEDisplacementMapElement" in window && (
  CSS.supports("backdrop-filter", "blur(1px)") || CSS.supports("-webkit-backdrop-filter", "blur(1px)")
);

// R/G encode the x/y sampling offset. Across the rounded rim the offset starts
// at zero, rises along the outward surface normal and returns to zero inside.
function makeField(width: number, height: number, radius: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const map = ctx.createImageData(width, height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const dx = x + .5 - width / 2;
      const dy = y + .5 - height / 2;
      const qx = Math.abs(dx) - width / 2 + radius;
      const qy = Math.abs(dy) - height / 2 + radius;
      const nx = Math.max(qx, 0);
      const ny = Math.max(qy, 0);
      const length = Math.hypot(nx, ny);
      const depth = radius - length - Math.min(Math.max(qx, qy), 0);
      const offset = depth > 0 && depth < rim ? 127 * Math.sin(Math.PI * depth / rim) : 0;
      const i = 4 * (y * width + x);
      map.data[i] = 128 + offset * Math.sign(dx) * (length ? nx / length : +(qx > qy));
      map.data[i + 1] = 128 + offset * Math.sign(dy) * (length ? ny / length : +(qy >= qx));
      map.data[i + 3] = 255;
    }
  }
  ctx.putImageData(map, 0, 0);
  return canvas.toDataURL("image/png");
}

function align() {
  const svg = viewport.value;
  const panel = svg?.parentElement;
  if (!available || !svg || !panel || !svg.clientWidth || !svg.clientHeight) return;
  const own = svg.getScreenCTM();
  const source = props.source?.getScreenCTM();
  if (!own || !source) return;
  const matrix = own.inverse().multiply(source);
  transform.value = `matrix(${matrix.a} ${matrix.b} ${matrix.c} ${matrix.d} ${matrix.e} ${matrix.f})`;
  const width = svg.clientWidth;
  const height = svg.clientHeight;
  const radius = Math.min(width / 2, height / 2, parseFloat(getComputedStyle(panel).borderTopLeftRadius));
  const old = shape.value;
  if (old && width === old.width && height === old.height && radius === old.radius) return;
  const field = makeField(width, height, radius);
  shape.value = field ? { width, height, radius, field } : null;
}

watch([viewport, () => props.source], ([svg, source], _, cleanup) => {
  if (!available || !svg?.parentElement || !source?.ownerSVGElement) return;
  // Only layout changes need another alignment. Scrolling moves both together.
  const observer = new ResizeObserver(align);
  observer.observe(svg);
  observer.observe(svg.parentElement);
  observer.observe(source.ownerSVGElement);
  const stage = source.ownerSVGElement.parentElement;
  if (stage) observer.observe(stage);
  align();
  cleanup(() => observer.disconnect());
}, { flush: "post" });
watch(() => props.clearance, align, { flush: "post" });
</script>

<template>
  <svg ref="viewport" class="glass-refraction" aria-hidden="true" focusable="false">
    <template v-if="shape && source && transform">
      <defs>
        <filter :id="filterId" filterUnits="userSpaceOnUse" primitiveUnits="userSpaceOnUse"
          :x="-bend" :y="-bend" :width="shape.width + 2 * bend" :height="shape.height + 2 * bend"
          color-interpolation-filters="sRGB">
          <feImage :href="shape.field" x="0" y="0" :width="shape.width" :height="shape.height" preserveAspectRatio="none" result="field" />
          <feDisplacementMap in="SourceGraphic" in2="field" :scale="bend * 2" xChannelSelector="R" yChannelSelector="G" />
        </filter>
        <mask :id="rimId" maskUnits="userSpaceOnUse" x="0" y="0" :width="shape.width" :height="shape.height">
          <rect :x="rim / 2" :y="rim / 2" :width="shape.width - rim" :height="shape.height - rim"
            :rx="Math.max(0, shape.radius - rim / 2)" fill="none" stroke="white" :stroke-width="rim" style="filter: blur(1px)" />
        </mask>
      </defs>
      <g :mask="`url(#${rimId})`">
        <g :filter="`url(#${filterId})`">
          <use :href="`#${source.id}`" :transform="transform" />
        </g>
      </g>
    </template>
  </svg>
</template>

<style scoped>
.glass-refraction {
  display: none;
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border-radius: inherit;
  overflow: hidden;
  pointer-events: none;
  z-index: -1;
  opacity: .74;
}
@supports ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
  .glass-refraction { display: block; }
}
@media (prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active) {
  .glass-refraction { display: none; }
}
</style>
