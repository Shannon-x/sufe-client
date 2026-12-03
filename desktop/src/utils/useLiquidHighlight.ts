import { onMounted, onUnmounted } from 'vue';

// Delegation covers route changes and dialogs teleported outside the app shell.
export function useLiquidHighlight() {
  let dispose: (() => void) | undefined;
  onMounted(() => {
    if (!CSS.supports('backdrop-filter', 'blur(1px)') && !CSS.supports('-webkit-backdrop-filter', 'blur(1px)')) return;
    const finePointer = matchMedia('(any-hover: hover) and (any-pointer: fine)');
    const reduced = matchMedia('(prefers-reduced-motion: reduce), (prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active)');
    let surface: HTMLElement | null = null;
    let frame = 0;
    let x = 0;
    let y = 0;

    function clear() {
      cancelAnimationFrame(frame);
      frame = 0;
      surface?.style.removeProperty('--liquid-x');
      surface?.style.removeProperty('--liquid-y');
      surface = null;
    }
    function paint() {
      frame = 0;
      if (!surface?.isConnected) return clear();
      const box = surface.getBoundingClientRect();
      if (!box.width || !box.height) return clear();
      surface.style.setProperty('--liquid-x', ((x - box.left) / box.width * 100).toFixed(1) + '%');
      surface.style.setProperty('--liquid-y', ((y - box.top) / box.height * 100).toFixed(1) + '%');
    }
    function move(event: PointerEvent) {
      const next = event.pointerType !== 'touch' && event.target instanceof Element
        ? event.target.closest<HTMLElement>('.glass-material') : null;
      if (next !== surface) clear();
      if (!next) return;
      surface = next;
      x = event.clientX;
      y = event.clientY;
      if (!frame) frame = requestAnimationFrame(paint);
    }
    function leave(event: PointerEvent) {
      if (surface && !(event.relatedTarget instanceof Node && surface.contains(event.relatedTarget))) clear();
    }
    function disable() {
      clear();
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerdown', move);
      document.removeEventListener('pointerout', leave);
      document.removeEventListener('pointercancel', clear);
      window.removeEventListener('blur', clear);
    }
    function sync() {
      disable();
      if (!finePointer.matches || reduced.matches) return;
      document.addEventListener('pointermove', move, { passive: true });
      document.addEventListener('pointerdown', move, { passive: true });
      document.addEventListener('pointerout', leave);
      document.addEventListener('pointercancel', clear);
      window.addEventListener('blur', clear);
    }

    finePointer.addEventListener('change', sync);
    reduced.addEventListener('change', sync);
    sync();
    dispose = () => {
      disable();
      finePointer.removeEventListener('change', sync);
      reduced.removeEventListener('change', sync);
    };
  });

  onUnmounted(() => dispose?.());
}
