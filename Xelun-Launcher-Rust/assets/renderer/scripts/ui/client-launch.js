/**
 * Device-page header controls: direct Lunar/Badlion launch and the active player card.
 *
 * The controller owns only presentation and IPC calls. Session parsing, token refresh and both
 * client launch chains stay in the host, so this file never sees an access token.
 *
 * 设备页页头控件：直接启动 Lunar/Badlion，以及当前玩家卡片。
 *
 * 本控制器只负责展示与 IPC 调用。会话解析、令牌刷新和两套客户端启动链都留在宿主中，因此这个文件
 * 不会接触 access token。
 */

import { t } from '../i18n.js';
import { toast } from './toast.js';
import { animateSizeChange, animateVisualSwap } from './motion.js';

const CLIENTS = Object.freeze({
  lunar: { labelKey: 'clientLaunch.lunar' },
  badlion: { labelKey: 'clientLaunch.badlion' }
});

const BADLION_PROGRESS_KEYS = Object.freeze({
  preparing: 'clientLaunch.progressPreparing',
  account: 'clientLaunch.progressAccount',
  auth: 'clientLaunch.progressAuth',
  java: 'clientLaunch.progressJava',
  optifine: 'clientLaunch.progressOptifine',
  'optifine-install': 'clientLaunch.progressOptifineInstall',
  files: 'clientLaunch.progressFiles',
  starting: 'clientLaunch.progressStarting'
});

const ERROR_KEYS = Object.freeze({
  'no-session': 'clientLaunch.errorNoSession',
  'client-missing': 'clientLaunch.errorMissing',
  'auth-failed': 'clientLaunch.errorAuth',
  'already-launching': 'clientLaunch.errorBusy',
  'unsupported-target': 'clientLaunch.errorUnsupported',
  'launch-failed': 'clientLaunch.errorFailed'
});

const BADLION_ERROR_KEYS = Object.freeze({
  'badlion-auth-failed': 'clientLaunch.badlionAuthFailed',
  'badlion-auth-timeout': 'clientLaunch.badlionAuthTimeout',
  'badlion-java-path-missing': 'clientLaunch.badlionJavaPathMissing',
  'badlion-java-invalid': 'clientLaunch.badlionJavaInvalid',
  'badlion-java-timeout': 'clientLaunch.badlionJavaTimeout',
  'badlion-java-install-failed': 'clientLaunch.badlionJavaInstallFailed',
  'badlion-optifine-install-failed': 'clientLaunch.badlionOptifineInstallFailed',
  'badlion-invalid-version': 'clientLaunch.badlionInvalidVersion',
  'badlion-version-disabled': 'clientLaunch.badlionVersionDisabled',
  'badlion-download-patches-failed': 'clientLaunch.badlionDownloadPatchesFailed',
  'badlion-download-json-failed': 'clientLaunch.badlionDownloadJsonFailed',
  'badlion-update-check-failed': 'clientLaunch.badlionUpdateCheckFailed',
  'badlion-update-required': 'clientLaunch.badlionUpdateRequired',
  'badlion-beta-access-required': 'clientLaunch.badlionBetaAccessRequired',
  'badlion-assets-update-failed': 'clientLaunch.badlionAssetsUpdateFailed',
  'badlion-servers-unavailable': 'clientLaunch.badlionServersUnavailable',
  'badlion-windows10-required': 'clientLaunch.badlionWindows10Required',
  'badlion-device-unsupported': 'clientLaunch.badlionDeviceUnsupported',
  'badlion-jar-update-failed': 'clientLaunch.badlionJarUpdateFailed',
  'badlion-jar-update-timeout': 'clientLaunch.badlionJarUpdateTimeout',
  'badlion-create-native-folder': 'clientLaunch.badlionCreateNativeFolder',
  'badlion-parse-download-json': 'clientLaunch.badlionParseDownloadJson',
  'badlion-move-files': 'clientLaunch.badlionMoveFiles',
  'badlion-build-arguments': 'clientLaunch.badlionBuildArguments',
  'badlion-mc-already-running': 'clientLaunch.badlionMcAlreadyRunning',
  'badlion-create-blclient-folder': 'clientLaunch.badlionCreateBlclientFolder',
  'badlion-unknown-error': 'clientLaunch.badlionUnknownError',
  'badlion-paranoia-check': 'clientLaunch.badlionParanoiaCheck',
  'badlion-launch-failed': 'clientLaunch.badlionLaunchFailed',
  'badlion-contact-optifine': 'clientLaunch.badlionContactOptifine',
  'badlion-bac-running': 'clientLaunch.badlionBacRunning',
  'badlion-vanilla-first': 'clientLaunch.badlionVanillaFirst',
  'badlion-profile-parse': 'clientLaunch.badlionProfileParse',
  'badlion-closed-beta': 'clientLaunch.badlionClosedBeta',
  'badlion-banned': 'clientLaunch.badlionBanned',
  'badlion-internal-error': 'clientLaunch.badlionInternalError',
  'badlion-patching-error': 'clientLaunch.badlionPatchingError',
  'badlion-missing-token': 'clientLaunch.badlionMissingToken',
  'badlion-not-enough-memory': 'clientLaunch.badlionNotEnoughMemory',
  'badlion-grpc-start-failed': 'clientLaunch.badlionGrpcStartFailed',
  'badlion-download-dependency': 'clientLaunch.badlionDownloadDependency',
  'badlion-delete-dependency': 'clientLaunch.badlionDeleteDependency',
  'badlion-macos-beta-unavailable': 'clientLaunch.badlionMacosBetaUnavailable',
  'badlion-java-not-verified': 'clientLaunch.badlionJavaNotVerified',
  'badlion-os-unsupported': 'clientLaunch.badlionOsUnsupported',
  'badlion-ipc-error': 'clientLaunch.badlionIpcError',
  'badlion-unknown-launch-error': 'clientLaunch.badlionUnknownLaunchError'
});

const ACCOUNT_ERROR_KEYS = Object.freeze({
  'no-session': 'account.errorNoSession',
  'account-not-found': 'account.errorNotFound',
  'account-unavailable': 'account.errorUnavailable',
  'account-write-failed': 'account.errorWriteFailed',
  'accounts-invalid': 'account.errorInvalid'
});

export function createClientHeader(refs, deps) {
  let session = null;
  let accountMenuState = 'closed';
  let accountMenuTimer = 0;
  let busy = false;
  let busyTarget = '';
  let selectedTarget = '';
  let selectingAccount = '';
  let avatarKey = '';
  let avatarRequest = 0;
  let avatarLoaded = false;
  let launchStage = '';
  let launchTicket = 0;
  let launchTerminal = false;
  let headerVisible = !refs.header.hidden;
  let headerTimer = 0;

  function accountMenuExpanded() {
    return accountMenuState === 'opening' || accountMenuState === 'open';
  }

  function prefersReducedMotion() {
    return window.matchMedia
      && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function finishAccountMenuClose() {
    window.clearTimeout(accountMenuTimer);
    accountMenuTimer = 0;
    refs.accountMenu.classList.remove('is-opening', 'is-closing');
    refs.accountMenu.hidden = true;
    accountMenuState = 'closed';
    refs.chip.setAttribute('aria-expanded', 'false');
  }

  function openAccountMenu() {
    window.clearTimeout(accountMenuTimer);
    accountMenuTimer = 0;
    refs.accountMenu.classList.remove('is-opening', 'is-closing');
    refs.accountMenu.hidden = false;
    void refs.accountMenu.offsetWidth;
    accountMenuState = 'opening';
    refs.chip.setAttribute('aria-expanded', 'true');
    if (prefersReducedMotion()) {
      accountMenuState = 'open';
      return;
    }
    refs.accountMenu.classList.add('is-opening');
    accountMenuTimer = window.setTimeout(() => {
      if (accountMenuState === 'opening') {
        refs.accountMenu.classList.remove('is-opening');
        accountMenuState = 'open';
      }
    }, 240);
  }

  function closeAccountMenu() {
    if (accountMenuState === 'closed' || accountMenuState === 'closing') {
      return;
    }
    window.clearTimeout(accountMenuTimer);
    accountMenuTimer = 0;
    refs.accountMenu.classList.remove('is-opening');
    accountMenuState = 'closing';
    refs.chip.setAttribute('aria-expanded', 'false');
    if (prefersReducedMotion()) {
      finishAccountMenuClose();
      return;
    }
    void refs.accountMenu.offsetWidth;
    refs.accountMenu.classList.add('is-closing');
    accountMenuTimer = window.setTimeout(finishAccountMenuClose, 240);
  }

  function toggleAccountMenu() {
    if (accountMenuState === 'closed' || accountMenuState === 'closing') {
      paintAccountMenu();
      openAccountMenu();
    } else {
      closeAccountMenu();
    }
  }

  function paintButton() {
    animateSizeChange(refs.button, () => {
      const client = CLIENTS[busyTarget || selectedTarget];
      let label = t('clientLaunch.action');
      if (busy) {
        label = busyTarget === 'badlion'
          ? t(BADLION_PROGRESS_KEYS[launchStage] || BADLION_PROGRESS_KEYS.preparing)
          : t('clientLaunch.starting', client ? t(client.labelKey) : '');
      }
      refs.label.textContent = label;
      refs.button.disabled = busy || !selectedTarget;
      refs.button.classList.toggle('is-busy', busy);
      refs.button.setAttribute('aria-busy', busy ? 'true' : 'false');
    });
    paintAccountMenu();
  }

  function accountOptionAvatar(account) {
    const wrap = document.createElement('span');
    wrap.className = 'account-option__avatar';
    const fallback = document.createElement('span');
    fallback.className = 'account-option__fallback';
    const username = String(account.username || '');
    fallback.textContent = username ? Array.from(username)[0].toUpperCase() : '?';
    const image = document.createElement('img');
    image.alt = '';
    image.draggable = false;
    image.hidden = true;
    const urls = [account.avatar, account.avatarFallback]
      .filter((value) => typeof value === 'string' && value);
    let index = 0;
    const attempt = () => {
      if (index >= urls.length) {
        image.hidden = true;
        fallback.hidden = false;
        return;
      }
      image.onload = () => {
        image.hidden = false;
        fallback.hidden = true;
      };
      image.onerror = attempt;
      image.src = urls[index++];
    };
    wrap.append(image, fallback);
    attempt();
    return wrap;
  }

  function paintAccountMenu() {
    const accounts = session && Array.isArray(session.accounts) ? session.accounts : [];
    refs.chevron.hidden = accounts.length <= 1;
    refs.chip.setAttribute('aria-expanded', accountMenuExpanded() ? 'true' : 'false');
    refs.accountMenuList.replaceChildren();

    if (!accounts.length) {
      const empty = document.createElement('div');
      empty.className = 'account-menu__empty';
      empty.textContent = t('account.empty');
      refs.accountMenuList.append(empty);
      return;
    }

    for (const account of accounts) {
      const option = document.createElement('button');
      option.type = 'button';
      option.className = 'account-option' + (account.active ? ' is-active' : '');
      option.setAttribute('role', 'menuitemradio');
      option.setAttribute('aria-checked', account.active ? 'true' : 'false');
      option.disabled = busy || Boolean(selectingAccount) || account.available !== true;
      option.dataset.accountId = String(account.id || '');

      const copy = document.createElement('span');
      copy.className = 'account-option__copy';
      const name = document.createElement('b');
      name.textContent = String(account.username || t('account.unknown'));
      const hint = document.createElement('small');
      hint.textContent = account.available !== true
        ? t('account.unavailable')
        : (account.active ? t('account.active') : t('account.ready'));
      copy.append(name, hint);

      const check = document.createElement('span');
      check.className = 'account-option__check';
      check.textContent = account.active ? '✓' : '';
      option.append(accountOptionAvatar(account), copy, check);
      option.addEventListener('click', (event) => {
        event.stopPropagation();
        if (account.available === true && !selectingAccount && !busy) {
          void selectAccount(String(account.id || ''));
        }
      });
      refs.accountMenuList.append(option);
    }
  }

  function paintAvatar(force = false, previousIdentity = null) {
    const authenticated = session && session.authenticated === true;
    const username = authenticated ? String(session.username || '') : '';
    const first = username ? Array.from(username)[0].toUpperCase() : '?';
    const displayName = username || t('account.notSignedIn');
    animateSizeChange(refs.chip, () => {
      refs.avatarFallback.textContent = first;
      refs.accountName.textContent = displayName;
      refs.accountStatus.textContent = authenticated ? t('account.current') : t('account.hint');
      refs.chip.title = authenticated ? username : '';
      paintAccountMenu();
    });

    const urls = authenticated
      ? [session.avatar, session.avatarFallback].filter((value) => typeof value === 'string' && value)
      : [];
    const key = authenticated ? `${session.uuid || username}|${urls.join('|')}` : '';
    const nameChanged = Boolean(previousIdentity && previousIdentity.name !== displayName);
    const avatarChanged = Boolean(previousIdentity && previousIdentity.avatarKey !== key);
    if (nameChanged) {
      animateVisualSwap(refs.accountName, {
        duration: 220,
        fromOpacity: 0,
        fromScale: 0.96,
        fromY: 2
      });
    }
    if (avatarChanged && refs.avatar.parentElement) {
      animateVisualSwap(refs.avatar.parentElement, {
        duration: 260,
        fromOpacity: 0.1,
        fromScale: 0.82,
        fromY: 0
      });
    }
    if (!force && key === avatarKey) {
      refs.avatar.hidden = !avatarLoaded;
      refs.avatarFallback.hidden = avatarLoaded;
      return;
    }
    avatarKey = key;
    avatarLoaded = false;
    const request = ++avatarRequest;
    refs.avatar.onload = null;
    refs.avatar.onerror = null;
    refs.avatar.removeAttribute('src');
    refs.avatar.hidden = true;
    refs.avatarFallback.hidden = false;
    if (!urls.length) {
      return;
    }

    let index = 0;
    const attempt = () => {
      if (request !== avatarRequest) {
        return;
      }
      if (index >= urls.length) {
        avatarLoaded = false;
        refs.avatar.hidden = true;
        refs.avatarFallback.hidden = false;
        return;
      }
      const url = urls[index++];
      refs.avatar.onload = () => {
        if (request !== avatarRequest) {
          return;
        }
        avatarLoaded = true;
        refs.avatar.hidden = false;
        refs.avatarFallback.hidden = true;
      };
      refs.avatar.onerror = attempt;
      refs.avatar.src = url;
    };
    attempt();
  }

  async function refreshSession() {
    try {
      const next = await deps.bridge.clientSession();
      session = next && typeof next === 'object' ? next : null;
    } catch (_) {
      session = null;
    }
    paintAvatar(true);
  }

  async function selectAccount(accountId) {
    if (!accountId || selectingAccount || busy) {
      return;
    }
    selectingAccount = accountId;
    paintAccountMenu();
    try {
      const result = await deps.bridge.selectClientAccount(accountId);
      if (!result || !result.ok) {
        const code = result && result.code ? String(result.code) : 'account-unavailable';
        toast(deps.toasts, {
          level: 'error',
          text: t(ACCOUNT_ERROR_KEYS[code] || ACCOUNT_ERROR_KEYS['account-unavailable'])
        });
        return;
      }
      session = result.session || session;
      closeAccountMenu();
      const previousIdentity = {
        name: refs.accountName.textContent,
        avatarKey
      };
      avatarKey = '';
      paintAvatar(true, previousIdentity);
      toast(deps.toasts, {
        level: 'success',
        text: t('account.switched', String(session && session.username || ''))
      });
    } catch (_) {
      toast(deps.toasts, {
        level: 'error',
        text: t(ACCOUNT_ERROR_KEYS['account-unavailable'])
      });
    } finally {
      selectingAccount = '';
      paintAccountMenu();
    }
  }

  function settleLaunchSuccess(target, code, notify = true) {
    if (launchTerminal) {
      return;
    }
    launchTerminal = true;
    const actualTarget = target || busyTarget || selectedTarget;
    const client = CLIENTS[actualTarget] || CLIENTS[selectedTarget];
    if (notify) {
      const clientName = client ? t(client.labelKey) : actualTarget;
      toast(deps.toasts, {
        level: 'success',
        text: t(
          code === 'already-running'
            ? 'clientLaunch.alreadyRunning'
            : 'clientLaunch.success',
          clientName
        )
      });
    }
    busy = false;
    busyTarget = '';
    launchStage = '';
    paintButton();
    void refreshSession();
    deps.onLaunched(actualTarget);
  }

  function failureText(code, rawCode) {
    const errorCode = code ? String(code) : 'launch-failed';
    const key = ERROR_KEYS[errorCode] ||
      BADLION_ERROR_KEYS[errorCode] ||
      ERROR_KEYS['launch-failed'];
    const text = t(key);
    if (rawCode !== null && rawCode !== undefined && rawCode !== '') {
      return `${text} [${rawCode}]`;
    }
    return text;
  }

  function settleLaunchFailure(code, notify = true, rawCode = null) {
    if (launchTerminal) {
      return;
    }
    launchTerminal = true;
    if (notify) {
      toast(deps.toasts, {
        level: 'error',
        text: failureText(code, rawCode)
      });
    }
    busy = false;
    busyTarget = '';
    launchStage = '';
    paintButton();
  }

  function beginExternalLaunch(targetHint = '') {
    if (busy) {
      return 0;
    }
    const ticket = ++launchTicket;
    busy = true;
    busyTarget = CLIENTS[targetHint]
      ? targetHint
      : (CLIENTS[selectedTarget] ? selectedTarget : '');
    launchStage = busyTarget === 'badlion' ? 'preparing' : '';
    launchTerminal = false;
    paintButton();
    return ticket;
  }

  function finishExternalLaunch(ticket, result) {
    if (!ticket || ticket !== launchTicket || launchTerminal) {
      return;
    }
    if (!result || !result.ok) {
      settleLaunchFailure(result && result.code, false);
      return;
    }
    const actualTarget = CLIENTS[result.target] ? result.target : busyTarget;
    if (actualTarget) {
      busyTarget = actualTarget;
    }
    if (actualTarget === 'badlion' && result.code === 'starting') {
      paintButton();
      return;
    }
    settleLaunchSuccess(actualTarget, result.code, false);
  }

  function handleLaunchProgress(event) {
    const target = String(event && event.target || '');
    const stage = String(event && event.stage || '');
    if (!busy || (busyTarget && target !== busyTarget) || launchTerminal) {
      return;
    }
    if (!busyTarget && CLIENTS[target]) {
      busyTarget = target;
    }
    if (stage === 'success') {
      settleLaunchSuccess(target, 'launched');
      return;
    }
    if (stage === 'failed') {
      settleLaunchFailure(event && event.code, true, event && event.nativeCode);
      return;
    }
    if (BADLION_PROGRESS_KEYS[stage]) {
      launchStage = stage;
      paintButton();
    }
  }

  async function launchSelected() {
    if (busy || !selectedTarget) {
      return;
    }
    const ticket = ++launchTicket;
    busy = true;
    busyTarget = selectedTarget;
    launchStage = 'preparing';
    launchTerminal = false;
    paintButton();
    try {
      const result = await deps.bridge.launchSelectedClient();
      if (ticket !== launchTicket || launchTerminal) {
        return;
      }
      if (!result || !result.ok) {
        settleLaunchFailure(result && result.code);
        return;
      }
      const actualTarget = result.target || selectedTarget;
      if (actualTarget === 'badlion' && result.code === 'starting') {
        // Spawn succeeded; authentication and native launch work continue through progress events.
        // 进程已创建；认证和原生启动流程会继续通过进度事件汇报，按钮保持等待态。
        paintButton();
        return;
      }
      settleLaunchSuccess(actualTarget, result.code);
    } catch (_) {
      if (ticket === launchTicket && !launchTerminal) {
        settleLaunchFailure('launch-failed');
      }
    }
  }

  refs.button.addEventListener('click', (event) => {
    event.stopPropagation();
    closeAccountMenu();
    void launchSelected();
  });

  refs.chip.addEventListener('click', (event) => {
    event.stopPropagation();
    toggleAccountMenu();
  });

  document.addEventListener('click', (event) => {
    if (accountMenuExpanded() && !refs.accountPicker.contains(event.target)) {
      closeAccountMenu();
    }
  });
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      closeAccountMenu();
    }
  });
  deps.bridge.onClientLaunchProgress(handleLaunchProgress);

  function clearHeaderTransition() {
    window.clearTimeout(headerTimer);
    headerTimer = 0;
    refs.header.classList.remove('is-opening', 'is-closing');
  }

  function setHeaderVisible(visible) {
    const next = Boolean(visible);
    if (next === headerVisible) {
      return;
    }
    headerVisible = next;
    window.clearTimeout(headerTimer);
    headerTimer = 0;

    if (next) {
      const wasHidden = refs.header.hidden;
      refs.header.classList.remove('is-closing');
      if (wasHidden) {
        refs.header.classList.add('is-opening');
        refs.header.hidden = false;
        if (prefersReducedMotion()) {
          clearHeaderTransition();
          return;
        }
        void refs.header.offsetWidth;
        refs.header.classList.remove('is-opening');
        return;
      }
      refs.header.classList.remove('is-opening');
      return;
    }

    closeAccountMenu();
    refs.header.classList.remove('is-opening');
    if (prefersReducedMotion()) {
      refs.header.hidden = true;
      refs.header.classList.remove('is-closing');
      return;
    }
    void refs.header.offsetWidth;
    refs.header.classList.add('is-closing');
    headerTimer = window.setTimeout(() => {
      if (headerVisible) {
        return;
      }
      refs.header.hidden = true;
      refs.header.classList.remove('is-closing');
      headerTimer = 0;
    }, 260);
  }

  return {
    refreshSession,
    setLaunchSelection(target) {
      selectedTarget = CLIENTS[target] ? target : '';
      paintButton();
    },
    repaint() {
      paintAvatar();
      paintButton();
    },
    setVisible(visible) {
      setHeaderVisible(visible);
    },
    closeAccountMenu,
    beginExternalLaunch,
    finishExternalLaunch
  };
}
