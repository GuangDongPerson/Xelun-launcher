/**
 * Theme state and palette metadata.
 *
 * Two attributes drive the stylesheet:
 *   · data-theme   — the resolved light/dark base, keeping every existing light/dark rule valid;
 *   · data-palette — the selected theme, which layers a palette's semantic tokens on top.
 *
 * The custom-image theme deliberately keeps one of the two base modes. Its picture lives behind
 * the normal launcher surfaces, while a tone-specific blur and scrim keep foreground contrast.
 *
 * 主题状态与调色板元数据。
 *
 * 两个属性驱动样式表：
 *   · data-theme   — 解析后的深浅基础，现有所有深浅规则继续有效；
 *   · data-palette — 选中的主题，在基础令牌之上覆盖一层调色板语义令牌。
 *
 * 自定义图片主题有意沿用浅色或深色基础。图片位于正常启动器表面之后，再由对应明暗的模糊与
 * 遮罩保证前景对比度。
 */

/** Theme choices shown in Settings. Stable values are persisted in theme.json. */
export const THEME_OPTIONS = Object.freeze([
  {
    value: 'auto',
    labelKey: 'injector.theme.auto',
    swatches: ['#f2f2f0', '#141414', '#1e1e1c', '#ececea']
  },
  {
    value: 'light',
    labelKey: 'injector.theme.light',
    swatches: ['#f2f2f0', '#fcfcfa', '#1e1e1c', '#1b1b1a']
  },
  {
    value: 'dark',
    labelKey: 'injector.theme.dark',
    swatches: ['#141414', '#1d1d1d', '#e8e8e6', '#ececea']
  },
  {
    value: 'mist',
    labelKey: 'injector.theme.mist',
    swatches: ['#eef2ed', '#476255', '#a96046', '#24352e']
  },
  {
    value: 'tide',
    labelKey: 'injector.theme.tide',
    swatches: ['#ecf1f5', '#46677d', '#477687', '#1d2a33']
  },
  {
    value: 'ember',
    labelKey: 'injector.theme.ember',
    swatches: ['#1d1916', '#c6985a', '#d9754e', '#f3e9dc']
  },
  {
    value: 'neon',
    labelKey: 'injector.theme.neon',
    swatches: ['#0d0b18', '#7c4dee', '#22d3ee', '#f4f1ff']
  },
  {
    value: 'terminal',
    labelKey: 'injector.theme.terminal',
    swatches: ['#0c1210', '#37b77a', '#d6a84b', '#d7e7dc']
  },
  {
    value: 'aurora',
    labelKey: 'injector.theme.aurora',
    swatches: ['#0b1220', '#5bb8d6', '#a78bfa', '#edf5ff']
  },
  {
    value: 'custom',
    labelKey: 'injector.theme.custom',
    swatches: ['#20242c', '#3b4352', '#b7c3d7', '#f5f7fb'],
    custom: true
  }
]);

const OPTIONS = new Map(THEME_OPTIONS.map((option) => [option.value, option]));
const PRIMARY = ['auto', 'light', 'dark'];
const THEME_TRANSITION_MS = 340;
const FIXED_TONES = Object.freeze({
  light: 'light',
  dark: 'dark',
  mist: 'light',
  tide: 'light',
  ember: 'dark',
  neon: 'dark',
  terminal: 'dark',
  aurora: 'dark'
});

function isKnown(value) {
  return typeof value === 'string' && OPTIONS.has(value);
}

function normaliseBase(value) {
  return value === 'light' || value === 'dark' ? value : 'auto';
}

/**
 * Keep the title-bar shortcut compatible with the original three-step cycle. From any palette,
 * one click returns to Auto; the full catalogue belongs in Settings.
 *
 * 标题栏快捷键继续按原来的自动 → 浅色 → 深色三态循环；从其它调色板点击一次会回到自动，
 * 完整主题目录放在设置页。
 */
export function nextMode(mode) {
  const index = PRIMARY.indexOf(mode);
  return index >= 0 ? PRIMARY[(index + 1) % PRIMARY.length] : 'auto';
}

export function createTheme() {
  const root = document.documentElement;
  const initialMode = isKnown(root.dataset.mode)
    ? root.dataset.mode
    : (isKnown(root.dataset.palette) ? root.dataset.palette : 'auto');

  let state = {
    mode: initialMode,
    resolved: root.dataset.theme === 'dark' ? 'dark' : 'light',
    customBase: normaliseBase(root.dataset.customBase),
    background: ''
  };
  let transitionTimer = 0;
  let activeViewTransition = null;
  let pendingVisualKey = '';
  let transitionEpoch = 0;

  function backgroundUrl(name) {
    // The loopback server requires the page's unguessable first path segment. Resolving relative to
    // document.baseURI keeps that token without exposing it to the persisted configuration.
    // 回环服务要求页面首段不可猜测的 token；相对于 document.baseURI 解析既能保留它，又不用写进配置。
    const url = new URL(`theme-background?asset=${encodeURIComponent(name)}`, document.baseURI).href;
    return url.replace(/["\\\n\r]/g, '');
  }

  function reducedMotion() {
    return typeof globalThis.matchMedia === 'function'
      && globalThis.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function fallbackTransition(commit) {
    root.classList.add('is-theme-transitioning');
    // Establish the transition-bearing computed style before changing the tokens. Without this
    // read, Chromium can coalesce both style mutations into one recalc and skip the animation.
    // 在令牌变化前先让带过渡的样式完成一次计算；少了这次读取，Chromium 可能把两次样式变更合并成
    // 一次重算，直接跳过动画。
    if (typeof globalThis.getComputedStyle === 'function') {
      void globalThis.getComputedStyle(root).color;
    }
    commit();
    clearTimeout(transitionTimer);
    transitionTimer = setTimeout(() => {
      root.classList.remove('is-theme-transitioning');
    }, THEME_TRANSITION_MS);
  }

  function visualSignature(snapshot) {
    return `${snapshot.mode}|${snapshot.resolved}|${snapshot.customBase}`;
  }

  function commitBackground(snapshot) {
    if (snapshot.mode === 'custom' && snapshot.background) {
      root.style.setProperty(
        '--custom-background-image',
        `url("${backgroundUrl(snapshot.background)}")`
      );
      root.dataset.hasCustomImage = '1';
    } else {
      root.style.removeProperty('--custom-background-image');
      delete root.dataset.hasCustomImage;
    }
  }

  function commitSnapshot(snapshot) {
    root.dataset.mode = snapshot.mode;
    root.dataset.palette = snapshot.mode;
    root.dataset.theme = snapshot.resolved;
    root.dataset.customBase = snapshot.customBase;
    commitBackground(snapshot);
  }

  function apply(animate = false) {
    // Capture values now. A View Transition callback runs after the old frame has been captured;
    // reading mutable state inside that callback lets a fast IPC confirmation overwrite the target
    // before the first transition commits, which was the source of the light/dark snap.
    // 现在先把值固定下来。View Transition 的回调要等旧画面捕获后才执行；如果在回调里读取可变 state，
    // 很快返回的 IPC 确认会在第一次提交前改写目标，这正是手动浅/深色硬切的原因。
    const snapshot = {
      mode: state.mode,
      resolved: state.resolved,
      customBase: state.customBase,
      background: state.background
    };
    const targetKey = visualSignature(snapshot);

    // A second confirmation for a transition that is already pending (normally the IPC echo of the
    // local click) must not skip and rebuild that same animation.
    // 已排队过渡收到同目标的第二次确认（通常就是本地点击后的 IPC 回声）时，绝不能跳过并重建同一条动画。
    if (activeViewTransition && targetKey === pendingVisualKey) {
      commitBackground(snapshot);
      return;
    }
    if (activeViewTransition) {
      if (typeof activeViewTransition.skipTransition === 'function') {
        activeViewTransition.skipTransition();
      }
      // Chromium may still invoke a skipped transition's update callback. Advancing the epoch makes
      // that stale callback a no-op so it cannot overwrite the newer theme after the newer commit.
      // Chromium 仍可能调用被跳过过渡的更新回调。推进 epoch 让旧回调变成空操作，不能在较新的提交后
      // 又把主题改回旧目标。
      transitionEpoch += 1;
      activeViewTransition = null;
      pendingVisualKey = '';
    }

    const customBaseWasSet = Object.prototype.hasOwnProperty.call(root.dataset, 'customBase');
    const visualChange = root.dataset.theme !== snapshot.resolved
      || root.dataset.palette !== snapshot.mode
      || (customBaseWasSet && root.dataset.customBase !== snapshot.customBase);

    if (!animate || !visualChange || reducedMotion()) {
      pendingVisualKey = '';
      commitSnapshot(snapshot);
      return;
    }

    // Modern WebView2: one compositor crossfade covers tokens, gradients, shadows, text and the
    // custom background together. Rapid changes skip the outgoing snapshot instead of stacking.
    // 新版 WebView2：一次合成器交叉淡化同时覆盖令牌、渐变、阴影、文字和自定义背景。连续切换会跳过
    // 上一条旧快照，而不是把多个动画叠在一起。
    if (typeof document.startViewTransition === 'function') {
      try {
        pendingVisualKey = targetKey;
        const epoch = ++transitionEpoch;
        const transition = document.startViewTransition(() => {
          if (epoch === transitionEpoch) {
            commitSnapshot(snapshot);
          }
        });
        activeViewTransition = transition;
        if (transition && transition.finished && typeof transition.finished.then === 'function') {
          const clear = () => {
            if (activeViewTransition === transition) {
              activeViewTransition = null;
              pendingVisualKey = '';
            }
          };
          transition.finished.then(clear, clear);
        }
        return;
      } catch (_) {
        // Fall through to property transitions on runtimes where the API exists but is unavailable.
        // API 存在但当前不可用时，退回逐属性颜色过渡。
        pendingVisualKey = '';
      }
    }

    fallbackTransition(() => commitSnapshot(snapshot));
  }

  function set(mode) {
    const next = isKnown(mode) ? mode : 'auto';
    state.mode = next;
    if (FIXED_TONES[next]) {
      state.resolved = FIXED_TONES[next];
    } else if (next === 'custom' && state.customBase !== 'auto') {
      state.resolved = state.customBase;
    }
    apply(true);
  }

  function sync(resolved) {
    if (resolved === 'light' || resolved === 'dark') {
      state.resolved = resolved;
      apply(true);
    }
  }

  /**
   * Apply the complete object returned by the host. Partial updates are accepted so a settings
   * change can update only the custom base without discarding the selected palette or picture.
   *
   * 应用宿主返回的完整主题对象。也接受局部更新，因此只改自定义底模时不会丢掉已选主题或图片。
   */
  function configure(info) {
    if (!info || typeof info !== 'object') {
      return;
    }
    if (isKnown(info.mode)) {
      state.mode = info.mode;
    }
    if (info.customBase !== undefined) {
      state.customBase = normaliseBase(info.customBase);
    }
    if (typeof info.background === 'string') {
      state.background = info.background;
    }
    if (info.resolved === 'light' || info.resolved === 'dark') {
      state.resolved = info.resolved;
    } else if (FIXED_TONES[state.mode]) {
      state.resolved = FIXED_TONES[state.mode];
    }
    apply(true);
  }

  apply();
  return {
    get mode() {
      return state.mode;
    },
    get resolved() {
      return state.resolved;
    },
    get customBase() {
      return state.customBase;
    },
    get background() {
      return state.background;
    },
    set,
    sync,
    configure
  };
}
