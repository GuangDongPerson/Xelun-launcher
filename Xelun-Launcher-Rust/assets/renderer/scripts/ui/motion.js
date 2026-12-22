/**
 * Motion layer (the single place responsible for "how things move").
 *
 * Rules:
 *   1. No business terms here: no pid, injection, JVMTI, client names; only scene names.
 *   2. Only classes / CSS variables / one-shot animations; no state machine is held.
 *   3. To swap the whole feel: replace this file + styles/motion.css, nothing else.
 *
 * 动效层（唯一负责"怎么动"的地方）。
 *
 * 规则：
 *   1. 这里不出现 pid、注入、JVMTI、客户端名等任何业务词；只认场景名。
 *   2. 只操作 class / CSS 变量 / 一次性动画，不持有状态机。
 *   3. 想整体换一套观感：替换本文件 + styles/motion.css，其它文件不用动。
 */

const SCENES = new Set(['idle', 'scanning', 'injecting', 'attached', 'failed']);

/** Class toggled on <body> while the shell plays its "window is back" reveal (motion.css). · 外壳播放"窗口回来了"入场时挂在 <body> 上的 class（见 motion.css）。 */
const REVEAL_CLASS = 'is-revealing';

/** Signature of the last card list `stagger` animated, null before the first call. · 上一次被 stagger 做成入场的卡片列表指纹，首次调用前为 null。 */
let staggeredSignature = null;

let revealBound = false;

function reducedMotion() {
  return Boolean(window.matchMedia
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}

/**
 * Replay the reveal whenever the page becomes visible again — a window restored from the taskbar
 * or re-shown from the tray. A hidden window is not a change of scene: nothing is reset, the shell
 * only steps forward once.
 *
 * 页面重新可见时重播一次露面——从任务栏还原、或从托盘重新显示的窗口。被隐藏的窗口不是换场景：
 * 什么都不重置，外壳只是走上前一步。
 */
function bindReveal() {
  if (revealBound) {
    return;
  }
  revealBound = true;
  const body = document.body;
  const shell = document.querySelector('.shell');

  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'visible') {
      body.classList.remove(REVEAL_CLASS);
      return;
    }
    // The first show is already covered by the mount entrance; do not play two arrivals at once.
    // 第一次显示已经有首屏入场接着，不再叠第二遍。
    if (body.dataset.mounted !== '1') {
      return;
    }
    // Drop the class, force a style flush, put it back: the only reliable restart for a keyframe
    // animation on an element that stays in the DOM.
    // 先摘 class、冲一次样式、再挂回去：常驻 DOM 的元素想重播一条 keyframe，这是唯一可靠的重启方式。
    body.classList.remove(REVEAL_CLASS);
    void body.offsetWidth;
    body.classList.add(REVEAL_CLASS);
  });

  if (shell) {
    shell.addEventListener('animationend', (event) => {
      if (event.target === shell && event.animationName === 'window-reveal') {
        body.classList.remove(REVEAL_CLASS);
      }
    });
  }
}

/**
 * First-screen entrance: mark body; rise-in / card-in in CSS start from it.
 * Also arms the "window is back" reveal listener.
 *
 * 首屏入场：给 body 打标记，CSS 里的 rise-in / card-in 按它启动。
 * 顺带装上"窗口回来了"的露面监听。
 */
export function mount() {
  bindReveal();
  requestAnimationFrame(() => {
    document.body.dataset.mounted = '1';
  });
}

/** Animate the page title block when its content changes. · 标题文案变化时播放页头切换动效。 */
export function animateHeaderSwap(element) {
  if (!element || reducedMotion()) {
    return;
  }
  const duration = 420;
  element.animate([
    { opacity: 0, transform: 'translateY(5px)', filter: 'blur(5px)' },
    { opacity: 1, transform: 'none', filter: 'none' }
  ], {
    duration,
    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
    fill: 'none'
  });
}

const sizeAnimations = new WeakMap();
let sizeAnimationSequence = 0;
const swapAnimations = new WeakMap();

function motionBlurFor(element) {
  const value = window.getComputedStyle(element)
    .getPropertyValue('--motion-blur')
    .trim();
  return value || 'blur(5px)';
}

/**
 * Run a content update and animate any resulting box-size change.
 *
 * <p>The update runs between two measurements, in the same task, before the browser paints. The
 * animation therefore starts from the exact old box instead of letting the new box flash first.
 * Width and height are the only layout properties animated because size is the requested effect;
 * the shared 5px blur rides on the same timeline and is cancelled on completion so nothing remains.
 * A newer update captures the currently visible intermediate size before superseding the old
 * animation, so rapid launch-status or account changes stay continuous.
 *
 * 执行一次内容更新，并给由此产生的盒子尺寸变化加过渡。
 *
 * <p>更新夹在两次同任务的测量之间，浏览器尚未绘制，所以动画一定从精确的旧盒子开始，不会先闪一下
 * 新尺寸。因为需求就是尺寸变化，这里只给宽高做布局过渡；统一的 5px 模糊附着在同一条时间线上，
 * 结束后取消动画，不留下任何模糊。连续更新会先取得当前可见的中间尺寸，再接管旧动画，所以快速切换
 * 启动状态或账号时不会跳动。
 *
 * @template T
 * @param {HTMLElement} element
 * @param {() => T} update
 * @returns {T}
 */
export function animateSizeChange(element, update) {
  const change = typeof update === 'function' ? update : () => undefined;
  if (!element) {
    return change();
  }

  const current = element.getBoundingClientRect();
  const running = sizeAnimations.get(element);
  if (running) {
    running.animation.cancel();
    element.classList.remove('is-size-changing');
    sizeAnimations.delete(element);
  }

  const result = change();
  const target = element.getBoundingClientRect();
  if (reducedMotion()
    || !current.width || !target.width
    || (Math.abs(current.width - target.width) < 0.5
      && Math.abs(current.height - target.height) < 0.5)
    || typeof Element === 'undefined' || typeof Element.prototype.animate !== 'function') {
    return result;
  }

  const id = ++sizeAnimationSequence;
  const blur = motionBlurFor(element);
  const animation = element.animate([
    {
      width: current.width + 'px',
      height: current.height + 'px',
      filter: blur
    },
    {
      width: target.width + 'px',
      height: target.height + 'px',
      filter: 'none'
    }
  ], {
    duration: 260,
    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
    fill: 'both'
  });
  const record = { id, animation };
  element.classList.add('is-size-changing');
  sizeAnimations.set(element, record);

  animation.finished.then(() => {
    if (sizeAnimations.get(element)?.id !== id) {
      return;
    }
    animation.cancel();
    element.classList.remove('is-size-changing');
    sizeAnimations.delete(element);
  }, () => {
    // Cancelled by a newer size update; that update owns the cleanup.
  });
  return result;
}

/**
 * Bring an already-replaced visual back in without flashing the resting frame first.
 * Used for small identity swaps such as an avatar or label changing in place.
 *
 * 把已经替换好的视觉内容平滑地带回终态，不先闪一下静止帧。用于头像或标签原地更新这类小型身份切换。
 *
 * @param {HTMLElement} element
 * @param {{duration?: number, fromOpacity?: number, fromScale?: number, fromY?: number}} [options]
 */
export function animateVisualSwap(element, options = {}) {
  if (!element || reducedMotion()
    || typeof Element === 'undefined' || typeof Element.prototype.animate !== 'function') {
    return;
  }
  const duration = Math.max(1, Number(options.duration) || 240);
  const fromOpacity = Number.isFinite(options.fromOpacity) ? options.fromOpacity : 0;
  const fromScale = Number.isFinite(options.fromScale) ? options.fromScale : 0.92;
  const fromY = Number.isFinite(options.fromY) ? options.fromY : 3;
  const blur = motionBlurFor(element);
  const running = swapAnimations.get(element);
  if (running) {
    running.cancel();
  }
  const animation = element.animate([
    {
      opacity: fromOpacity,
      transform: 'translateY(' + fromY + 'px) scale(' + fromScale + ')',
      filter: blur
    },
    {
      opacity: 1,
      transform: 'none',
      filter: 'none'
    }
  ], {
    duration,
    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
    fill: 'none'
  });
  swapAnimations.set(element, animation);
  animation.finished.then(() => {
    if (swapAnimations.get(element) === animation) {
      swapAnimations.delete(element);
    }
  }, () => {
    // A newer replacement animation owns the element now.
  });
}

/**
 * Switch the overall scene. CSS takes over subsequent animations via body[data-phase="..."] selectors.
 * @param {'idle'|'scanning'|'injecting'|'attached'|'failed'} scene
 *
 * 切换整体场景。CSS 用 body[data-phase="..."] 选择器接管后续动效。
 */
export function setScene(scene) {
  const next = SCENES.has(scene) ? scene : 'idle';
  if (document.body.dataset.phase === next) {
    return;
  }
  document.body.dataset.phase = next;
}

/**
 * Stagger cards in: write --i so CSS offsets the delay, and mark the fresh nodes `.is-entering`.
 *
 * <p>The class is only stamped when the *set of processes* changed. The grid is rebuilt on every
 * selection click, and replaying the whole stagger then reads as a flicker rather than as an
 * entrance — the list did not change, only which card is lit. On a real change (a client opened,
 * closed or renamed) the signature differs and the cards enter again.
 *
 * 卡片逐个入场：写入 --i 让 CSS 错开 delay，同时给新节点打上 `.is-entering`。
 *
 * <p>只有**进程集合**变了才盖这个 class。选中一张卡也会整片重建网格，这时把整串错峰入场重放一遍
 * 读起来是闪，而不是入场——列表没变，变的只是哪张卡亮着。真的变了（客户端打开、关闭、改名）时
 * 指纹不同，卡片才重新入场。
 */
export function stagger(nodes) {
  const list = Array.from(nodes || []);
  const signature = list.map((node) => node.dataset.pid || '').join('|');
  const entering = signature !== staggeredSignature;
  staggeredSignature = signature;
  list.forEach((node, index) => {
    node.style.setProperty('--i', String(index));
    if (!entering) {
      return;
    }
    node.classList.add('is-entering');
    // Hand transform back to the stylesheet once the entrance is over, so :hover / :active can move the card.
    // 入场播完就把 transform 还给样式表，hover / active 才推得动这张卡。
    node.addEventListener('animationend', () => node.classList.remove('is-entering'), { once: true });
  });
}

/**
 * Click ripple. Position is the pointer offset from the element centre; size fills the diagonal.
 *
 * 点击涟漪。位置取指针相对元素中心的偏移，尺寸撑满元素对角线。
 * @param {PointerEvent|MouseEvent} event
 * @param {HTMLElement} host needs position: relative / overflow: hidden · 需要 position: relative / overflow: hidden
 * @param {'light'|'dark'} [tone]
 */
export function ripple(event, host, tone = 'light') {
  const rect = host.getBoundingClientRect();
  const x = (event.clientX || rect.left + rect.width / 2) - rect.left;
  const y = (event.clientY || rect.top + rect.height / 2) - rect.top;
  const size = Math.hypot(Math.max(x, rect.width - x), Math.max(y, rect.height - y)) * 2;

  const node = document.createElement('span');
  node.className = 'ripple' + (tone === 'dark' ? ' ripple--dark' : '');
  node.style.width = size + 'px';
  node.style.height = size + 'px';
  node.style.left = x + 'px';
  node.style.top = y + 'px';
  host.appendChild(node);
  node.addEventListener('animationend', () => node.remove(), { once: true });
  // Fallback: still clean up when the animation is disabled by reduced-motion
  // 兜底：动画被 reduced-motion 关掉时也要清理
  setTimeout(() => node.remove(), 900);
}

/**
 * Soft card glow that follows the pointer.
 *
 * 卡片柔光跟随指针。
 */
export function trackPointer(host) {
  const move = (event) => {
    const rect = host.getBoundingClientRect();
    host.style.setProperty('--mx', ((event.clientX - rect.left) / rect.width) * 100 + '%');
    host.style.setProperty('--my', ((event.clientY - rect.top) / rect.height) * 100 + '%');
  };
  host.addEventListener('pointermove', move);
  host.addEventListener('pointerleave', () => {
    host.style.removeProperty('--mx');
    host.style.removeProperty('--my');
  });
}

/**
 * Primary button highlight that follows the pointer (the MCHOSE-style glow: the spot tracks the mouse,
 * edges softened with blur). Only --lx / --ly percentage variables are written; the actual radius,
 * colour and blur radius all live in tokens.css, so retheming needs no changes here.
 *
 * 主按钮的光斑跟随指针（MCHOSE 那套光效：光斑随鼠标走，边缘用 blur 软化）。
 * 只写 --lx / --ly 两个百分比变量，具体半径、颜色、模糊半径都在 tokens.css 里，
 * 换主题时不用动这里。
 */
export function trackGlow(host) {
  if (!host) {
    return;
  }
  const move = (event) => {
    const rect = host.getBoundingClientRect();
    host.style.setProperty('--lx', ((event.clientX - rect.left) / rect.width) * 100 + '%');
    host.style.setProperty('--ly', ((event.clientY - rect.top) / rect.height) * 100 + '%');
  };
  host.addEventListener('pointermove', move);
  // Return to the centre after leaving, so the next entry does not "jump" from the previous spot
  // 离开后回到中心，下次进入时不会从上次的位置"跳"一下
  host.addEventListener('pointerleave', () => {
    host.style.setProperty('--lx', '50%');
    host.style.setProperty('--ly', '50%');
  });
}

/**
 * Segmented control: the slider follows the selected item.
 *
 * 分段控件的滑块跟随选中项。
 */
const segmentAnimations = new WeakMap();
const SEGMENT_SLIDE_MS = 260;
const SEGMENT_MAX_OVERSHOOT = 6;

function currentSegmentOffset(track) {
  const transform = getComputedStyle(track).transform;
  if (!transform || transform === 'none') {
    return 0;
  }
  try {
    return new DOMMatrixReadOnly(transform).m41;
  } catch (_) {
    // Fallback for an environment without DOMMatrixReadOnly.
    // 没有 DOMMatrixReadOnly 的环境走字符串回退。
    const values = transform.match(/^matrix\(([^)]+)\)$/);
    if (values) {
      return parseFloat(values[1].split(',')[4]) || 0;
    }
    const values3d = transform.match(/^matrix3d\(([^)]+)\)$/);
    return values3d ? (parseFloat(values3d[1].split(',')[12]) || 0) : 0;
  }
}

function currentSegmentWidth(track) {
  const measured = track.getBoundingClientRect().width;
  if (measured > 0) {
    return measured;
  }
  return parseFloat(getComputedStyle(track).width) || 0;
}

function prefersReducedSegmentMotion() {
  return Boolean(window.matchMedia
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}

export function slideIndicator(track, activeItem) {
  if (!track || !activeItem) {
    return;
  }
  const host = track.parentElement;
  const parent = host.getBoundingClientRect();
  const rect = activeItem.getBoundingClientRect();
  /*
   * The track is absolutely positioned against the host's *padding* box, so its resting X already
   * equals the host's border + padding. That number used to be hard-coded as 3, which quietly
   * assumed `padding: 3px` and no visible border; with the groove at 4px and a real 1px border the
   * pill would sit 2px right of every tab. Read it from the computed style instead, so the two can
   * never drift apart again.
   *
   * 滑块是相对宿主的 *padding* 盒绝对定位的，所以它的静止 X 本来就等于宿主的边框 + 内边距。这个
   * 数字以前写死成 3，等于默认 `padding: 3px` 且没有可见边框；凹槽改成 4px 并且真的加了 1px
   * 边框之后，滑块会比每个页签偏右 2px。改成从计算样式里读，两者就再也不会各走各的。
   */
  const style = getComputedStyle(host);
  const inset = (parseFloat(style.borderLeftWidth) || 0) + (parseFloat(style.paddingLeft) || 0);
  const targetWidth = rect.width;
  const startWidth = currentSegmentWidth(track);
  const target = rect.left - parent.left - inset;
  const start = currentSegmentOffset(track);
  const running = segmentAnimations.get(track);
  if (running) {
    for (const animation of running) {
      animation.cancel();
    }
    segmentAnimations.delete(track);
  }
  track.style.width = targetWidth + 'px';
  track.style.transform = 'translateX(' + target + 'px)';

  const distance = Math.abs(target - start);
  const widthDelta = Math.abs(targetWidth - startWidth);
  if (distance < 0.5 && widthDelta < 0.5
    || prefersReducedSegmentMotion()
    || typeof Element === 'undefined' || typeof Element.prototype.animate !== 'function') {
    return;
  }

  /*
   * A percentage overshoot on cubic-bezier grows with travel distance: jumping between opposite
   * ends used to carry the pill far past the last tab. Keep the liquid settle, but cap the peak to
   * an absolute six pixels. Width is part of the same animation and is capped to target + 6px by
   * the 78% peak, so even a much longer previous label cannot carry its old width past the end.
   *
   * cubic-bezier 的百分比过冲会随移动距离增长：跨越首尾时，滑块以前会被带到最后一个页签之外
   * 很远。这里保留液体落定感，但把峰值绝对值封顶为 6px；宽度也纳入同一段动画，并在 78% 峰值
   * 前限制为目标宽度 + 6px，因此切换前再长的指示条也不会把旧宽度带到末端之外。
   */
  const direction = Math.sign(target - start);
  const overshoot = Math.min(SEGMENT_MAX_OVERSHOOT, distance * 0.02);
  const peak = target + direction * overshoot;
  const maxWidth = targetWidth + SEGMENT_MAX_OVERSHOOT;
  const transformAnimation = track.animate([
    {
      transform: 'translateX(' + start + 'px)',
      offset: 0,
      easing: 'cubic-bezier(0.34, 1, 0.42, 1)'
    },
    {
      transform: 'translateX(' + peak + 'px)',
      offset: 0.78,
      easing: 'cubic-bezier(0.4, 0, 0.2, 1)'
    },
    { transform: 'translateX(' + target + 'px)', offset: 1 }
  ], {
    duration: SEGMENT_SLIDE_MS,
    fill: 'none'
  });
  const widthAnimation = track.animate([
    {
      width: startWidth + 'px',
      offset: 0,
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
    },
    {
      width: maxWidth + 'px',
      offset: 0.3,
      easing: 'cubic-bezier(0.4, 0, 0.2, 1)'
    },
    { width: targetWidth + 'px', offset: 0.78 },
    { width: targetWidth + 'px', offset: 1 }
  ], {
    duration: SEGMENT_SLIDE_MS,
    fill: 'none'
  });
  const blurAnimation = track.animate([
    { filter: 'blur(5px)' },
    { filter: 'none' }
  ], {
    duration: SEGMENT_SLIDE_MS,
    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
    fill: 'none'
  });
  const animations = [transformAnimation, widthAnimation, blurAnimation];
  segmentAnimations.set(track, animations);
  Promise.all(animations.map((animation) => animation.finished)).then(() => {
    if (segmentAnimations.get(track) === animations) {
      segmentAnimations.delete(track);
    }
    for (const animation of animations) {
      animation.cancel();
    }
  }, () => {
    // Superseded by another slide; the newer call already took over from the current offset.
    // 已被下一次滑动接管；新调用已经从当前位移继续。
  });
}

/**
 * One-shot pulse: add a class to the element and remove it when the animation ends.
 *
 * 一次性脉冲：给元素加 class，动画结束后自动摘掉。
 */
export function pulse(node, className = 'is-pulsing', duration = 700) {
  node.classList.add(className);
  setTimeout(() => node.classList.remove(className), duration);
}

/**
 * New log line slides in (class only; the shape is decided by CSS).
 *
 * 新日志行滑入（只加 class，由 CSS 决定形态）。
 */
export function animateLine(node) {
  node.classList.add('is-fresh');
  node.addEventListener('animationend', () => node.classList.remove('is-fresh'), { once: true });
}

/**
 * Wait for the next layout pass, for "mount DOM first, then play the animation".
 *
 * 等到下一次布局，用于"先挂 DOM 再播动画"。
 */
export function nextFrame() {
  return new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
}
