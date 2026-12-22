/**
 * Pointer glow, press compression and drag elasticity for `.fx-btn`.
 *
 * Ported from the supplied button-fx.js reference. The launcher only uses the mobile capsule
 * variant, so the icon-button and segmented-control binders are intentionally omitted.
 *
 * `.fx-btn` 的指针光斑、按下压缩与拖拽弹性。
 *
 * 移植自提供的 button-fx.js 参照包。启动器只使用胶囊按钮，因此没有引入圆钮和分段控件绑定器。
 */

const BTN_SEL = '.fx-btn';

function isElement(node) {
  return Boolean(node && node.nodeType === 1);
}

function bindLiquid(element) {
  if (!isElement(element) || element.__fxLiquid) {
    return false;
  }
  element.__fxLiquid = true;

  let pointerId = null;
  let originX = 0;
  let originY = 0;
  let rect = null;
  let moving = false;
  let dragged = false;
  let rafId = 0;
  let currentX = 0;
  let currentY = 0;
  // High damping / anchored feel: only a few pixels of travel, with a progressively tighter
  // resistance curve instead of letting the capsule follow the pointer across the page.
  // 高阻尼、钉定感：最多只移动几个像素，位移随拉扯距离逐渐收紧，而不是让胶囊大幅追随指针。
  const MAX_TRANSLATE = 4;
  const STIFFNESS = 0.075;
  const DEAD_ZONE = 3;

  function measure() {
    rect = element.getBoundingClientRect();
  }

  function applyGlow() {
    rafId = 0;
    if (!rect) {
      return;
    }
    const x = currentX - rect.left;
    const y = currentY - rect.top;
    element.style.setProperty('--bx', x.toFixed(1) + 'px');
    element.style.setProperty('--by', y.toFixed(1) + 'px');
  }

  function place(clientX, clientY, immediate) {
    currentX = clientX;
    currentY = clientY;
    if (immediate) {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      applyGlow();
      return;
    }
    if (!rafId) {
      rafId = requestAnimationFrame(applyGlow);
    }
  }

  element.addEventListener('pointerenter', (event) => {
    if (element.disabled) {
      return;
    }
    measure();
    place(event.clientX, event.clientY, true);
    element.classList.add('is-glow');
  });

  element.addEventListener('pointerdown', (event) => {
    if (element.disabled) {
      return;
    }
    measure();
    pointerId = event.pointerId;
    originX = event.clientX;
    originY = event.clientY;
    moving = false;
    dragged = false;
    element.setAttribute('data-drag', '');
    element.classList.add('is-glow', 'is-press');
    place(event.clientX, event.clientY, true);
    element.style.transform = 'translate3d(0,0,0) scale(.972,.972)';
    if (element.setPointerCapture) {
      try {
        element.setPointerCapture(pointerId);
      } catch (_) {
        // Synthetic pointer events do not always own a capturable pointer.
        // 合成指针事件不一定拥有可捕获的真实指针。
      }
    }
  });

  element.addEventListener('pointermove', (event) => {
    if (pointerId === null) {
      if (!rect) {
        measure();
      }
      place(event.clientX, event.clientY, false);
      return;
    }
    if (event.pointerId !== pointerId) {
      return;
    }
    place(event.clientX, event.clientY, false);
    const dx = event.clientX - originX;
    const dy = event.clientY - originY;
    const length = Math.hypot(dx, dy);
    if (!moving && length > DEAD_ZONE) {
      moving = true;
      dragged = true;
      element.setAttribute('data-moving', '');
    }
    if (!moving) {
      return;
    }
    const tx = Math.max(-MAX_TRANSLATE, Math.min(MAX_TRANSLATE, dx * STIFFNESS));
    const ty = Math.max(-MAX_TRANSLATE, Math.min(MAX_TRANSLATE, dy * STIFFNESS));
    const strength = Math.min(length / 180, 1);
    const axisX = length ? Math.abs(dx) / length : 0;
    const axisY = length ? Math.abs(dy) / length : 0;
    const stretch = 0.972 + 0.020 * strength;
    const pinch = 0.972 - 0.012 * strength;
    const scaleX = stretch * axisX + pinch * (1 - axisX);
    const scaleY = stretch * axisY + pinch * (1 - axisY);
    element.style.transform =
      `translate3d(${tx.toFixed(2)}px,${ty.toFixed(2)}px,0) scale(${scaleX.toFixed(3)},${scaleY.toFixed(3)})`;
  });

  function end(event) {
    if (pointerId === null) {
      return;
    }
    if (event && event.pointerId !== undefined && event.pointerId !== pointerId) {
      return;
    }
    pointerId = null;
    moving = false;
    element.removeAttribute('data-drag');
    element.removeAttribute('data-moving');
    element.classList.remove('is-press');
    if (event && event.pointerType && event.pointerType !== 'mouse') {
      element.classList.remove('is-glow');
    }
    element.style.transform = '';
  }

  element.addEventListener('pointerup', end);
  element.addEventListener('pointercancel', end);
  element.addEventListener('pointerleave', (event) => {
    end(event);
    element.classList.remove('is-glow');
    rect = null;
  });

  // A drag that releases over the same button still emits click. Swallow only that click; ordinary
  // keyboard and non-drag mouse clicks keep their existing handlers untouched.
  // 在同一按钮上松开拖拽仍会触发 click。这里只吞掉这一次点击；普通键盘与未拖动鼠标点击保持原逻辑。
  element.addEventListener('click', (event) => {
    if (dragged) {
      dragged = false;
      event.preventDefault();
      event.stopPropagation();
    }
  }, true);

  return true;
}

function bind(root) {
  if (!root) {
    return;
  }
  if (isElement(root) && root.matches && root.matches(BTN_SEL)) {
    bindLiquid(root);
  }
  if (root.querySelectorAll) {
    for (const element of root.querySelectorAll(BTN_SEL)) {
      bindLiquid(element);
    }
  }
}

let observing = false;

/**
 * Bind all current `.fx-btn` elements and take over future dynamically inserted ones.
 * 绑定当前全部 `.fx-btn`，并接管之后动态插入的按钮。
 */
export function mountButtonFx(root = document) {
  bind(root);
  if (observing || typeof MutationObserver === 'undefined' || !document.documentElement) {
    return;
  }
  observing = true;
  new MutationObserver((mutations) => {
    for (const mutation of mutations) {
      for (const added of mutation.addedNodes) {
        if (isElement(added)) {
          bind(added);
        }
      }
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
}
