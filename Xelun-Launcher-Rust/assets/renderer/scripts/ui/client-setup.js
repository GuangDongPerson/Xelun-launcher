/**
 * Installed-client selection cards for the first launcher page.
 * 启动器首页的已安装客户端选择卡片。
 */

import { t } from '../i18n.js';
import { toast } from './toast.js';

const ICONS = Object.freeze({
  lunar: { src: './assets/lunar.png', className: 'client-install-card__icon--lunar' },
  badlion: { src: './assets/badlion.png', className: '' }
});

function make(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

export function createClientSetup(refs, deps) {
  let setup = null;
  let busy = false;
  let renderedSignature = '';

  function subtitleFor(client) {
    return client.id === 'badlion'
      ? t('clientSetup.subtitleBadlion')
      : t('clientSetup.subtitleLunar');
  }

  function applySetup(payload) {
    const next = payload && payload.setup ? payload.setup : payload;
    if (!next || typeof next !== 'object') {
      return;
    }
    setup = next;
    paint();
  }

  function paint() {
    const clients = setup && Array.isArray(setup.clients) ? setup.clients : [];
    const selected = setup && setup.selected ? String(setup.selected) : '';
    refs.grid.hidden = clients.length === 0;
    refs.empty.hidden = clients.length !== 0;

    const electron = setup && setup.lunarElectron ? String(setup.lunarElectron) : '';
    refs.electronRow.classList.toggle('is-missing', !electron);
    refs.electron.textContent = electron || t('clientSetup.electronMissing');
    refs.electron.title = electron;

    const signature = clients
      .map((client) => {
        const id = String(client.id || '');
        return `${id}|${String(client.name || '')}|${subtitleFor(client)}`;
      })
      .join('~');

    // Rebuild only when the detected client list (or locale) changes. Selection updates happen on
    // the existing nodes, so CSS can animate background, shadow, border and radio state instead of
    // destroying the old card and painting a freshly-created selected card on the next frame.
    // 只有检测列表（或语言）改变时才重建。选择变化直接更新现有节点，让 CSS 可以平滑过渡背景、阴影、
    // 边框和单选状态，而不是销毁旧卡片后下一帧直接画出一张已选中的新卡片。
    if (signature !== renderedSignature) {
      refs.grid.replaceChildren();
      for (const client of clients) {
        const id = String(client.id || '');
        const card = make('article', 'client-install-card');
        card.dataset.clientId = id;

        const select = make('button', 'client-install-card__select');
        select.type = 'button';
        select.setAttribute('role', 'radio');
        const iconInfo = ICONS[id] || { src: '', className: '' };
        const icon = make('span', `client-install-card__icon ${iconInfo.className}`.trim());
        if (iconInfo.src) {
          const image = document.createElement('img');
          image.src = iconInfo.src;
          image.alt = '';
          image.draggable = false;
          icon.append(image);
        }
        const copy = make('span', 'client-install-card__copy');
        copy.append(
          make('b', '', String(client.name || id)),
          make('small', '', subtitleFor(client))
        );
        const radio = make('span', 'client-install-card__radio');
        select.append(icon, copy, radio);
        select.addEventListener('click', () => {
          const nowSelected = setup && String(setup.selected || '') === id;
          if (!nowSelected && !busy) {
            void choose(id, String(client.name || id));
          }
        });
        card.append(select);
        refs.grid.append(card);
      }
      renderedSignature = signature;
    }

    for (const card of Array.from(refs.grid.children)) {
      const active = card.dataset.clientId === selected;
      const select = card.querySelector('.client-install-card__select');
      card.classList.toggle('is-selected', active);
      if (select) {
        select.disabled = busy;
        select.setAttribute('aria-checked', active ? 'true' : 'false');
      }
    }

    const selectedClient = clients.find((client) => String(client.id) === selected);
    deps.onSelection(selected, selectedClient ? String(selectedClient.name || selected) : '');
    refs.rescan.disabled = busy;
    refs.replaceElectron.disabled = busy;
  }

  async function refresh(forceRescan = false) {
    if (busy) {
      return;
    }
    busy = true;
    if (refs.rescan) {
      refs.rescan.disabled = true;
    }
    try {
      const result = await deps.bridge.clientSetup(forceRescan === true);
      applySetup(result);
      if (deps.onElectronSourcesChanged) {
        deps.onElectronSourcesChanged(forceRescan === true);
      }
    } catch (_) {
      setup = { selected: '', clients: [], lunarElectron: '' };
      paint();
    } finally {
      busy = false;
      paint();
    }
  }

  async function choose(id, name) {
    busy = true;
    paint();
    try {
      const result = await deps.bridge.selectLaunchTarget(id);
      if (!result || !result.ok) {
        toast(deps.toasts, {
          level: 'error',
          text: t('clientSetup.selectFailed')
        });
        return;
      }
      applySetup(result);
      toast(deps.toasts, { level: 'success', text: t('clientSetup.selected', name) });
    } catch (_) {
      toast(deps.toasts, { level: 'error', text: t('clientSetup.selectFailed') });
    } finally {
      busy = false;
      paint();
    }
  }

  async function replacePath() {
    busy = true;
    paint();
    try {
      const result = await deps.bridge.replaceClientPath();
      if (!result || result.cancelled) {
        return;
      }
      if (!result.ok) {
        toast(deps.toasts, { level: 'error', text: t('clientSetup.replaceFailed') });
        return;
      }
      applySetup(result);
      if (deps.onElectronSourcesChanged) {
        deps.onElectronSourcesChanged(true);
      }
      toast(deps.toasts, { level: 'success', text: t('clientSetup.replaced') });
    } catch (_) {
      toast(deps.toasts, { level: 'error', text: t('clientSetup.replaceFailed') });
    } finally {
      busy = false;
      paint();
    }
  }

  refs.rescan.addEventListener('click', () => {
    void refresh(true);
  });
  refs.replaceElectron.addEventListener('click', () => {
    if (!busy) {
      void replacePath();
    }
  });

  return {
    refresh,
    repaint() {
      paint();
    }
  };
}
