/**
 * Saved-server card with independent per-row status updates.
 *
 * <p>The saved order is fixed when `servers.dat` is read. A normal refresh marks each existing row
 * as refreshing and updates it in place; it never replaces the list with a global loading panel.
 *
 * 带逐行独立状态更新的已保存服务器卡片。
 *
 * <p>读取 `servers.dat` 后固定保存顺序。普通刷新只把现有行标记为刷新中并就地更新，不会用全局加载
 * 面板替换列表。
 */

import { t } from '../i18n.js';
import { toast } from './toast.js';

function node(tag, className, text) {
  const element = document.createElement(tag);
  if (className) {
    element.className = className;
  }
  if (text !== undefined) {
    element.textContent = text;
  }
  return element;
}

const ERROR_KEYS = {
  'config-missing': 'servers.errorConfig',
  'servers-missing': 'servers.errorMissing',
  'servers-invalid': 'servers.errorInvalid'
};

const OFFLINE_KEYS = {
  timeout: 'servers.offlineTimeout',
  refused: 'servers.offlineRefused',
  resolve: 'servers.offlineResolve',
  protocol: 'servers.offlineProtocol',
  proxy: 'servers.offlineProxy'
};

const LAUNCH_ERROR_KEYS = {
  'no-session': 'clientLaunch.errorNoSession',
  'client-missing': 'clientLaunch.errorMissing',
  'auth-failed': 'clientLaunch.errorAuth',
  'already-launching': 'clientLaunch.errorBusy',
  'unsupported-target': 'clientLaunch.errorUnsupported',
  'launch-failed': 'clientLaunch.errorFailed',
  'server-invalid': 'servers.launchInvalid'
};

const MINECRAFT_COLORS = {
  '0': '#000000', '1': '#0000aa', '2': '#00aa00', '3': '#00aaaa',
  '4': '#aa0000', '5': '#aa00aa', '6': '#ffaa00', '7': '#aaaaaa',
  '8': '#555555', '9': '#5555ff', 'a': '#55ff55', 'b': '#55ffff',
  'c': '#ff5555', 'd': '#ff55ff', 'e': '#ffff55', 'f': '#ffffff'
};

/**
 * Render legacy Minecraft MOTD formatting into safe spans. No server text reaches HTML parsing.
 * 把 Minecraft 旧式 MOTD 格式渲染为安全的 span，服务器文本绝不会进入 HTML 解析。
 */
function renderMotd(container, source) {
  const text = String(source || '');
  let cursor = 0;
  let buffer = '';
  const style = {
    color: '',
    bold: false,
    italic: false,
    underline: false,
    strike: false
  };

  function flush() {
    if (!buffer) {
      return;
    }
    const span = document.createElement('span');
    span.className = 'server-motd__segment';
    if (style.color) {
      span.style.color = style.color;
    }
    span.style.fontWeight = style.bold ? '700' : '';
    span.style.fontStyle = style.italic ? 'italic' : '';
    span.style.textDecoration = [
      style.underline ? 'underline' : '',
      style.strike ? 'line-through' : ''
    ].filter(Boolean).join(' ') || '';
    span.textContent = buffer;
    container.append(span);
    buffer = '';
  }

  while (cursor < text.length) {
    if (text[cursor] === '§' && cursor + 1 < text.length) {
      const code = text[cursor + 1].toLowerCase();
      if (code === 'x' && cursor + 13 < text.length) {
        let hex = '';
        let valid = true;
        for (let offset = 2; offset < 14; offset += 2) {
          if (text[cursor + offset] !== '§') {
            valid = false;
            break;
          }
          const digit = text[cursor + offset + 1];
          if (!/^[0-9a-f]$/i.test(digit || '')) {
            valid = false;
            break;
          }
          hex += digit;
        }
        if (valid) {
          flush();
          Object.assign(style, {
            color: '#' + hex,
            bold: false,
            italic: false,
            underline: false,
            strike: false
          });
          cursor += 14;
          continue;
        }
      }
      if (Object.prototype.hasOwnProperty.call(MINECRAFT_COLORS, code)) {
        flush();
        Object.assign(style, {
          color: MINECRAFT_COLORS[code],
          bold: false,
          italic: false,
          underline: false,
          strike: false
        });
        cursor += 2;
        continue;
      }
      const format = {
        l: 'bold',
        o: 'italic',
        n: 'underline',
        m: 'strike'
      }[code];
      if (format) {
        flush();
        style[format] = true;
        cursor += 2;
        continue;
      }
      if (code === 'r') {
        flush();
        Object.assign(style, {
          color: '',
          bold: false,
          italic: false,
          underline: false,
          strike: false
        });
        cursor += 2;
        continue;
      }
      if (code === 'k') {
        // Obfuscated glyph animation is intentionally not reproduced; its text remains readable.
        // 不制作混淆字符动画，但字符内容仍保持可读。
        flush();
        cursor += 2;
        continue;
      }
    }
    buffer += text[cursor];
    cursor += 1;
  }
  flush();
}

export function createServerList(refs, deps) {
  let rows = [];
  let loadError = '';
  let initialLoading = false;
  let busy = false;
  let pendingReload = false;
  let epoch = 0;
  let viewportObserver = null;
  let viewportSyncFrame = 0;
  const MAX_VISIBLE_ROWS = 5;

  function empty(text) {
    refs.body.replaceChildren(node('div', 'server-panel__empty', text));
  }

  function syncChrome() {
    const anyLoading = busy || rows.some((row) => row.loading);
    refs.panel.setAttribute('aria-busy', anyLoading ? 'true' : 'false');
    refs.refresh.disabled = busy;
  }

  function serverIcon(row) {
    const slot = node('span', 'server-row__icon');
    if (row.icon && /^data:image\/png;base64,/i.test(row.icon)) {
      const image = document.createElement('img');
      image.src = row.icon;
      image.alt = '';
      image.draggable = false;
      slot.append(image);
    } else {
      slot.textContent = 'MC';
    }
    return slot;
  }

  function statusText(row) {
    if (row.launching) {
      return t('servers.launching');
    }
    if (row.loading) {
      return t('servers.refreshing');
    }
    return t(row.online === true ? 'servers.online' : 'servers.offline');
  }

  function serverRow(row) {
    const online = row.online === true && row.status === 'online';
    const offline = row.online === false && row.status === 'offline';
    const classes = ['server-row'];
    if (row.launching) {
      classes.push('is-launching');
    }
    if (row.loading) {
      classes.push('is-loading');
    }
    if (online) {
      classes.push('is-online');
    } else if (offline) {
      classes.push('is-offline');
    }
    const element = node('article', classes.join(' '));
    element.dataset.serverIndex = String(row.index);
    element.title = t('servers.doubleClickLaunch');

    const copy = node('div', 'server-row__copy');
    const heading = node('div', 'server-row__heading');
    const name = node('strong', 'server-row__name', String(row.name || row.address || ''));
    name.title = name.textContent;
    heading.append(name);
    const address = node('code', 'server-row__address', String(row.address || ''));
    address.title = address.textContent;

    const motd = node('p', 'server-row__motd');
    if (row.loading && !row.hasStatus) {
      motd.textContent = t('servers.loadingServer');
    } else if (online) {
      const raw = String(row.motd || '');
      if (raw) {
        renderMotd(motd, raw);
      } else {
        motd.textContent = t('servers.noMotd');
      }
    } else if (row.loading && row.hasStatus) {
      // Keep the previous MOTD and row height while the new status is in flight.
      // 新状态在途时保留上一次 MOTD 和行高，避免刷新引起抖动。
      const raw = String(row.motd || '');
      if (online) {
        renderMotd(motd, raw);
      } else {
        motd.textContent = t(OFFLINE_KEYS[row.error] || 'servers.offlineGeneral');
        motd.classList.add('is-offline');
      }
    } else if (offline) {
      motd.textContent = t(OFFLINE_KEYS[row.error] || 'servers.offlineGeneral');
      motd.classList.add('is-offline');
    }
    copy.append(heading, address, motd);

    const meta = node('div', 'server-row__meta');
    meta.append(node('span', 'server-row__state', statusText(row)));
    if (row.hasStatus) {
      if (online && row.players
        && Number.isFinite(Number(row.players.online))
        && Number.isFinite(Number(row.players.max))) {
        meta.append(node('span', '', t('servers.players', row.players.online, row.players.max)));
      }
      if (online && row.version) {
        meta.append(node('span', '', String(row.version)));
      }
      if (online && Number.isFinite(Number(row.latencyMs))) {
        meta.append(node('span', '', t('servers.latency', row.latencyMs)));
      }
    }
    element.append(serverIcon(row), copy, meta);
    element.addEventListener('dblclick', () => {
      void launchServer(row);
    });
    return element;
  }

  async function launchServer(row) {
    if (row.launching) {
      return;
    }
    row.launching = true;
    updateRow(row);
    const headerTicket = typeof deps.onLaunchStart === 'function'
      ? deps.onLaunchStart()
      : 0;

    try {
      const result = await deps.bridge.launchServer(row.address);
      if (typeof deps.onLaunchFinish === 'function') {
        deps.onLaunchFinish(headerTicket, result);
      }
      if (result && result.ok) {
        const target = String(result.target || '');
        if (result.code === 'already-running') {
          toast(deps.toasts, {
            level: 'info',
            text: t('servers.alreadyRunning')
          });
        } else if (target === 'badlion' && result.code === 'starting') {
          // The header button remains in its progress state until Badlion reports success/failure.
          // 顶部按钮会保持进度状态，直到 Badlion 宿主报告成功或失败。
        } else {
          const client = target === 'lunar'
            ? t('clientLaunch.lunar')
            : t('clientLaunch.badlion');
          toast(deps.toasts, {
            level: 'success',
            text: t('servers.launched', client)
          });
          if (deps.onLaunched) {
            deps.onLaunched();
          }
        }
      } else {
        const code = result && result.code ? String(result.code) : 'launch-failed';
        toast(deps.toasts, {
          level: 'error',
          text: t(LAUNCH_ERROR_KEYS[code] || 'clientLaunch.errorFailed')
        });
      }
    } catch (_) {
      if (typeof deps.onLaunchFinish === 'function') {
        deps.onLaunchFinish(headerTicket, { ok: false, code: 'launch-failed' });
      }
      toast(deps.toasts, {
        level: 'error',
        text: t('clientLaunch.errorFailed')
      });
    } finally {
      row.launching = false;
      updateRow(row);
    }
  }

  function updateRow(row) {
    const current = refs.body.querySelector(`[data-server-index="${row.index}"]`);
    if (current) {
      current.replaceWith(serverRow(row));
      queueListViewportSync();
    }
  }

  function syncListViewport() {
    const list = refs.body.querySelector('.server-panel__list');
    if (!list) {
      return;
    }
    const items = Array.from(list.children);
    const scrollable = items.length > MAX_VISIBLE_ROWS;
    list.classList.toggle('is-scrollable', scrollable);
    if (!scrollable) {
      list.style.removeProperty('--server-list-visible-height');
      return;
    }
    const visible = items.slice(0, MAX_VISIBLE_ROWS);
    const style = window.getComputedStyle(list);
    const gap = parseFloat(style.rowGap || style.gap) || 0;
    const height = visible.reduce(
      (sum, item) => sum + item.getBoundingClientRect().height,
      gap * Math.max(0, visible.length - 1)
    );
    if (height > 0) {
      list.style.setProperty('--server-list-visible-height', Math.ceil(height) + 'px');
    }
  }

  function queueListViewportSync() {
    if (viewportSyncFrame) {
      return;
    }
    viewportSyncFrame = window.requestAnimationFrame(() => {
      viewportSyncFrame = 0;
      syncListViewport();
    });
  }

  function paintList() {
    const list = node('div', 'server-panel__list');
    for (const row of rows) {
      list.append(serverRow(row));
    }
    refs.body.replaceChildren(list);
    if (viewportObserver) {
      viewportObserver.disconnect();
      viewportObserver = null;
    }
    if (typeof ResizeObserver === 'function') {
      viewportObserver = new ResizeObserver(queueListViewportSync);
      viewportObserver.observe(list);
    }
    queueListViewportSync();
  }

  function paint() {
    syncChrome();
    if (rows.length) {
      // Callers that repaint the whole page (language changes) rebuild the list once. Per-server
      // updates use updateRow() and never disturb scroll or order.
      // 整页语言重绘只重建一次列表；单服务器更新走 updateRow()，不会扰动滚动位置或顺序。
      if (!refs.body.querySelector('.server-panel__list')) {
        paintList();
      }
      return;
    }
    if (initialLoading) {
      empty(t('servers.loadingList'));
    } else if (loadError) {
      empty(t(loadError));
    } else {
      empty(t('servers.empty'));
    }
  }

  function markRowsLoading() {
    for (const row of rows) {
      row.loading = true;
      updateRow(row);
    }
    syncChrome();
  }

  async function probeRows(currentEpoch) {
    if (!rows.length) {
      return;
    }
    let cursor = 0;
    const workerCount = Math.min(8, rows.length);
    const workers = [];
    for (let worker = 0; worker < workerCount; worker += 1) {
      workers.push((async () => {
        while (cursor < rows.length) {
          const row = rows[cursor++];
          if (currentEpoch !== epoch) {
            return;
          }
          try {
            const result = await deps.bridge.probeServer(row.index);
            if (currentEpoch !== epoch) {
              return;
            }
            Object.assign(row, {
              loading: false,
              hasStatus: true,
              online: result && result.online === true,
              status: result && result.online === true ? 'online' : 'offline',
              motd: result && result.motd || '',
              icon: result && result.icon || row.icon || null,
              players: result && result.players || null,
              version: result && result.version || null,
              latencyMs: result && result.latencyMs,
              error: result && result.error || 'offline'
            });
          } catch (_) {
            if (currentEpoch !== epoch) {
              return;
            }
            Object.assign(row, {
              loading: false,
              hasStatus: true,
              online: false,
              status: 'offline',
              players: null,
              version: null,
              latencyMs: null,
              error: 'offline'
            });
          }
          updateRow(row);
        }
      })());
    }
    await Promise.all(workers);
  }

  function mergedRows(saved) {
    const previous = [...rows];
    return saved.map((server, index) => {
      const matchIndex = previous.findIndex(
        (row) => row.name === server.name && row.address === server.address
      );
      const previousRow = matchIndex >= 0 ? previous.splice(matchIndex, 1)[0] : null;
      return {
        index,
        name: String(server.name || server.address || ''),
        address: String(server.address || ''),
        loading: true,
        hasStatus: Boolean(previousRow),
        online: previousRow ? previousRow.online : undefined,
        status: previousRow ? previousRow.status : undefined,
        motd: previousRow ? previousRow.motd : '',
        icon: previousRow ? previousRow.icon : server.icon || null,
        players: previousRow ? previousRow.players : null,
        version: previousRow ? previousRow.version : null,
        latencyMs: previousRow ? previousRow.latencyMs : null,
        error: previousRow ? previousRow.error : null
      };
    });
  }

  async function refresh(reloadList = false) {
    if (busy) {
      pendingReload = pendingReload || reloadList === true;
      return;
    }
    busy = true;
    const currentEpoch = ++epoch;
    syncChrome();
    try {
      if (!rows.length || reloadList === true) {
        const hadRows = rows.length > 0;
        if (!hadRows) {
          initialLoading = true;
          loadError = '';
          paint();
        }
        const result = await deps.bridge.serverList();
        if (currentEpoch !== epoch) {
          return;
        }
        initialLoading = false;
        if (!result || result.ok !== true) {
          const code = result && result.code;
          loadError = ERROR_KEYS[code] || 'servers.errorGeneral';
          if (!hadRows) {
            rows = [];
            paint();
          }
          return;
        }
        const saved = Array.isArray(result.servers) ? result.servers : [];
        rows = mergedRows(saved);
        loadError = '';
        if (!rows.length) {
          paint();
          return;
        }
        paintList();
      } else {
        markRowsLoading();
      }
      await probeRows(currentEpoch);
    } catch (_) {
      if (currentEpoch === epoch) {
        loadError = 'servers.errorGeneral';
        initialLoading = false;
        if (!rows.length) {
          paint();
        } else {
          for (const row of rows) {
            row.loading = false;
            updateRow(row);
          }
        }
      }
    } finally {
      if (currentEpoch === epoch) {
        busy = false;
        syncChrome();
        if (pendingReload) {
          pendingReload = false;
          void refresh(true);
        }
      }
    }
  }

  refs.refresh.addEventListener('click', () => {
    void refresh(false);
  });
  refs.body.addEventListener('pointerenter', syncListViewport);

  return {
    refresh,
    repaint() {
      if (rows.length) {
        paintList();
        syncChrome();
      } else {
        paint();
      }
    }
  };
}
