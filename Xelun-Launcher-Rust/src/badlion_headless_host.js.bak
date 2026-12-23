'use strict';

// This file is embedded into the Rust executable by include_str!. Rust owns all path discovery,
// process creation and logging; this small host only bridges Electron's Node runtime to
// native-modules/launcher.node, whose public API is callback based.

const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const PROGRESS_PREFIX = '__XELUN_PROGRESS__';
// Native return-code tables recovered from Lunar 3.8.9-ow's bundled Electron launcher.
// 从 Lunar 3.8.9-ow 自带的 Electron 启动器中还原的原生返回码表。
const BADLION_LAUNCH_CODES = Object.freeze({
  '-1': ['badlion-create-native-folder', 'CANT_CREATE_NATIVE_FOLDER'],
  '-2': ['badlion-parse-download-json', 'CANT_PARSE_AND_DOWNLOAD_JSON'],
  '-3': ['badlion-move-files', 'CANT_MOVE_FILES'],
  '-4': ['badlion-build-arguments', 'CANT_BUILD_ARGUMENTS'],
  '-5': ['badlion-mc-already-running', 'MC_ALREADY_RUNNING'],
  '-6': ['badlion-create-blclient-folder', 'CANT_CREATE_BLCLIENT_FOLDER'],
  '-7': ['badlion-unknown-error', 'UNKNOWN_ERROR'],
  '-8': ['badlion-paranoia-check', 'PARA_CHECK_FAIL'],
  '-9': ['badlion-launch-failed', 'LAUNCH_FAIL'],
  '-10': ['badlion-contact-optifine', 'CANT_CONTACT_OPTIFINE'],
  '-11': ['badlion-bac-running', 'BAC_RUNNING'],
  '-12': ['badlion-optifine-not-installed', 'OPTIFINE_NOT_INSTALLED'],
  '-13': ['badlion-vanilla-first', 'USER_NEEDS_TO_RUN_MINECRAFT_ONCE'],
  '-14': ['badlion-invalid-version', 'INVALID_MC_VERSION'],
  '-15': ['badlion-profile-parse', 'PROFILE_PARSING_ERROR'],
  '-16': ['badlion-closed-beta', 'NO_CLOSED_BETA_ACCESS'],
  '-17': ['badlion-banned', 'BANNED'],
  '-18': ['badlion-servers-unavailable', 'BADLION_SERVERS_DOWN'],
  '-19': ['badlion-internal-error', 'INTERNAL_1'],
  '-20': ['badlion-patching-error', 'PATCHING_ERROR'],
  '-21': ['badlion-missing-token', 'MISSING_TOKEN'],
  '-22': ['badlion-not-enough-memory', 'NOT_ENOUGH_MEMORY'],
  '-23': ['badlion-grpc-start-failed', 'FAILED_TO_START_GRPC_SERVER'],
  '-24': ['badlion-download-dependency', 'DOWNLOAD_DEPENDENCY_ISSUE'],
  '-25': ['badlion-delete-dependency', 'DELETE_DEPENDENCY_ISSUE'],
  '-26': ['badlion-macos-beta-unavailable', 'NO_MAC_OS_X_BETA_ACCESS'],
  '-27': ['badlion-java-not-verified', 'JAVA_NOT_VERIFIED'],
  '-30': ['badlion-os-unsupported', 'PROCESS_UNSUPPORTED_OS'],
  '-31': ['badlion-no-graphics-driver', 'NO_GRAPHICS_DRIVER'],
  '-100': ['badlion-ipc-error', 'JS_COULDNT_CALL_C'],
});
const BADLION_LAUNCH_NONFATAL = new Set(['-12', '-31']);
const BADLION_JAR_CODES = Object.freeze({
  '-9': ['badlion-download-patches-failed', 'ERROR_DOWNLOADING_PATCHES'],
  '-13': ['badlion-download-json-failed', 'ERROR_DOWNLOADING_JSON'],
  '-23': ['badlion-invalid-version', 'INVALID_MC_VERSION'],
  '-25': ['badlion-version-disabled', 'VERSION_DISABLED'],
  '-26': ['badlion-update-check-failed', 'ERROR_CHECKING_FOR_UPDATES'],
  '-27': ['badlion-update-required', 'MINECRAFT_UPDATE_REQUIRED'],
  '-29': ['badlion-assets-update-failed', 'ERROR_UPDATING_ASSETS'],
  '-31': ['badlion-beta-access-required', 'REQUIRES_BETA_ACCESS'],
  '-32': ['badlion-servers-unavailable', 'BL_SERVERS_OFFLINE'],
  '-33': ['badlion-windows10-required', 'UPGRADE_TO_WINDOWS10'],
  '-34': ['badlion-device-unsupported', 'UPGRADE_MACHINE'],
  '-36': ['badlion-update-aborted', 'ABORTED'],
});
const BADLION_JAVA_DIR_CODES = Object.freeze({
  '-1': ['badlion-java-path-not-set', 'JAVA_PATH_NOT_SPECIFIED'],
  '-2': ['badlion-java-path-missing', 'JAVA_PATH_DOES_NOT_EXIST'],
  '-3': ['badlion-java-invalid', 'JAVA_VERSION_INVALID'],
  '-4': ['badlion-java-check-aborted', 'ABORTED'],
});
let terminalStage = '';

function log(...args) {
  console.log(new Date().toISOString(), ...args);
}

function progress(stage, code = '', extra = {}) {
  if (terminalStage) return;
  console.log(PROGRESS_PREFIX + JSON.stringify({ target: 'badlion', stage, code, ...extra }));
  if (stage === 'success' || stage === 'failed') {
    terminalStage = stage;
  }
}

// Badlion's native BuildArguments parser accepts an empty string for a normal launch, or
// `multiplayer:<address>` for quick join. A bare address is rejected with status -4 even though
// every preceding launch stage succeeded.
function quickLaunchString(raw) {
  const value = String(raw || '').trim();
  if (!value) {
    return '';
  }
  return value.startsWith('multiplayer:') ? value : 'multiplayer:' + value;
}

function nativeError(stableCode, nativeCode, nativeName) {
  const error = new Error(`${nativeName || 'BADLION_ERROR'} (${nativeCode})`);
  error.xelunCode = stableCode;
  error.nativeCode = nativeCode;
  error.nativeName = nativeName || '';
  return error;
}

function mappedNativeError(table, nativeCode, fallbackCode, fallbackName) {
  const entry = table[String(nativeCode)] || [fallbackCode, fallbackName];
  return nativeError(entry[0], nativeCode, entry[1]);
}

function failureCode(error) {
  if (error && typeof error.xelunCode === 'string' && error.xelunCode) {
    return error.xelunCode;
  }
  const message = String(error && (error.message || error) || '').toLowerCase();
  if (message.includes('oauth') || message.includes('account is incomplete')) {
    return 'auth-failed';
  }
  if (message.includes('not found') || message.includes('missing') ||
      message.includes('does not exist') || message.includes('unsupported')) {
    return 'client-missing';
  }
  return 'launch-failed';
}

function announceFailure(error, explicitCode = '', directCode, directName = '') {
  const nativeCode = directCode !== undefined
    ? directCode
    : (error && error.nativeCode !== undefined ? error.nativeCode : undefined);
  const nativeName = directName ||
    (error && error.nativeName ? error.nativeName : '');
  const extra = nativeCode === undefined ? {} : { nativeCode, nativeName };
  progress('failed', explicitCode || failureCode(error), extra);
}

progress('preparing');

const nativePath = process.env.BADLION_NATIVE_PATH;
let native;
try {
  if (!nativePath || !fs.existsSync(nativePath)) {
    throw new Error('BADLION_NATIVE_PATH is missing or does not exist: ' + nativePath);
  }

  native = require(nativePath);
  const requiredFunctions = [
    'newMicrosoftOAuth',
    'getDefaultMinecraftDir',
    'setMinecraftDir',
    'getMinecraftDir',
    'setJavaDir',
    'getJavaDir',
    'setAdditionalArgs',
    'messageBroker',
    'checkForJavaVersion',
    'hasOptifineInstalled',
    'installOptifine',
    'checkForJarUpdates',
    'launchClient',
    'isClientOpen',
  ];
  const missingFunctions = requiredFunctions.filter((name) => typeof native[name] !== 'function');
  if (missingFunctions.length) {
    throw new Error(
      'Unsupported Badlion launcher runtime; missing native functions: ' +
        missingFunctions.join(', '),
    );
  }
} catch (error) {
  announceFailure(error, 'client-missing');
  throw error;
}

function accountsPath() {
  return process.env.BADLION_ACCOUNTS_PATH ||
    path.join(process.env.USERPROFILE || '', '.lunarclient', 'settings', 'game', 'accounts.json');
}

function accountPairs(root) {
  if (Array.isArray(root.accounts)) {
    return root.accounts.map((entry, index) => [String(entry.localId || index), entry]);
  }
  return Object.entries(root.accounts || {});
}

function selectAccount() {
  const file = accountsPath();
  if (!file || !fs.existsSync(file)) {
    throw new Error('accounts.json not found: ' + file);
  }
  const root = JSON.parse(fs.readFileSync(file, 'utf8'));
  const pairs = accountPairs(root);
  const wanted = process.env.BADLION_ACCOUNT ||
    root.activeAccountLocalId ||
    (pairs[0] && pairs[0][0]) ||
    '';
  const found = pairs.find(([id, entry]) =>
    id === wanted ||
    entry?.localId === wanted ||
    entry?.username === wanted ||
    entry?.minecraftProfile?.name === wanted);
  if (!found) {
    throw new Error('Lunar account not found in accounts.json: ' + wanted);
  }
  const entry = found[1];
  if (!entry?.accessToken || !entry?.remoteId ||
      !entry?.minecraftProfile?.id || !entry?.minecraftProfile?.name) {
    throw new Error('The selected Lunar account is incomplete');
  }
  return { id: found[0], entry };
}

function decodeJwtExpiry(token) {
  try {
    const parts = String(token).split('.');
    if (parts.length < 2) return null;
    let payload = parts[1].replace(/-/g, '+').replace(/_/g, '/');
    while (payload.length % 4) payload += '=';
    const value = JSON.parse(Buffer.from(payload, 'base64').toString('utf8'));
    return value.exp ? new Date(value.exp * 1000) : null;
  } catch {
    return null;
  }
}

function encryptAccount(entry) {
  const payload = JSON.stringify({
    accessToken: entry.accessToken,
    mojangUuid: entry.minecraftProfile.id,
    mojangUserId: entry.remoteId,
    displayName: entry.minecraftProfile.name,
    gamerTag: '',
  });
  const key = Buffer.from(process.env.BADLION_ACCOUNT_CIPHER_KEY ||
    'CE4DA329622C0FA7CDD2FB6777D8E227F7CAF20ABD911F8FAEE4F5B9AD6F5D3F', 'hex');
  const cipher = crypto.createCipheriv('aes-256-ecb', key, null);
  return cipher.update(payload, 'utf8', 'base64') + cipher.final('base64');
}

function callbackSummary(name, value) {
  if (name === 'newMicrosoftOAuth' && typeof value === 'string') {
    try {
      const parsed = JSON.parse(value);
      return {
        err: parsed.err,
        error: parsed.error,
        hasAccessToken: typeof parsed.accessToken === 'string' && parsed.accessToken.length > 0,
        hasRefreshToken: typeof parsed.refreshToken === 'string' && parsed.refreshToken.length > 0,
      };
    } catch {
      return { malformed: true, length: value.length };
    }
  }
  return typeof value === 'string' ? value.slice(0, 300) : value;
}

function waitOneCallback(name, invoke, timeoutMs = 30000) {
  return new Promise((resolve, reject) => {
    let done = false;
    const timer = setTimeout(() => {
      if (done) return;
      done = true;
      log(name + ' timeout');
      resolve(undefined);
    }, timeoutMs);
    const finish = (value) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      log(name + ' callback', callbackSummary(name, value));
      resolve(value);
    };
    try {
      invoke(finish);
    } catch (error) {
      if (done) return;
      done = true;
      clearTimeout(timer);
      reject(error);
    }
  });
}

function waitTwoCallbacks(name, invoke, timeoutMs = 180000) {
  return new Promise((resolve, reject) => {
    let done = false;
    const timer = setTimeout(() => {
      if (done) return;
      done = true;
      log(name + ' timeout');
      resolve(undefined);
    }, timeoutMs);
    const finish = (value) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      log(name + ' complete', typeof value === 'string' ? value.slice(0, 500) : value);
      resolve(value);
    };
    try {
      invoke(
        (value) => log(
          name + ' progress',
          typeof value === 'string' ? value.slice(0, 200) : value,
        ),
        finish,
      );
    } catch (error) {
      if (done) return;
      done = true;
      clearTimeout(timer);
      reject(error);
    }
  });
}

let gameStarted = false;
let gameStopped = false;
let launchCompleted = false;
let launchCode;
let launchAccepted = false;
let missedClientChecks = 0;

function handleBrokerMessage(raw) {
  let message = raw;
  if (typeof message === 'string') {
    try {
      message = JSON.parse(message);
    } catch {
      // Keep the raw message for diagnostics.
    }
  }
  const event = message && typeof message === 'object' ? message.event : undefined;
  if (event === 'minecraft_start') {
    gameStarted = true;
    missedClientChecks = 0;
    log('BROKER event=minecraft_start');
    progress('success');
  } else if (event === 'minecraft_stop') {
    gameStopped = true;
    log('BROKER event=minecraft_stop');
    setTimeout(() => process.exit(0), 1200);
  } else {
    log('BROKER', typeof raw === 'string' ? raw.slice(0, 500) : raw);
  }
}

(async () => {
  progress('account');
  const account = selectAccount();
  const entry = account.entry;
  const expiry = decodeJwtExpiry(entry.accessToken);
  log('start', process.version, process.execPath);
  log('account', account.id, entry.username, entry.minecraftProfile.id,
    'tokenExpiry', expiry ? expiry.toISOString() : 'unknown');
  log('clientOpen', native.isClientOpen());

  const minecraftDir = native.getDefaultMinecraftDir();
  const javaDir = process.env.BADLION_JAVA_DIR || '';
  const version = process.env.BADLION_VERSION || '1.8.9';
  const optifine = process.env.BADLION_OPTI_FINE !== '0';
  const memoryMB = Number(process.env.BADLION_MEMORY_MB || 3072);
  const width = Number(process.env.BADLION_WIDTH || 1280);
  const height = Number(process.env.BADLION_HEIGHT || 720);
  const quickJoin = quickLaunchString(process.env.BADLION_QUICK_JOIN);

  if (!javaDir ||
      (!fs.existsSync(path.join(javaDir, 'javaw.exe')) &&
       !fs.existsSync(path.join(javaDir, 'java.exe')))) {
    throw new Error('Badlion Java bin directory not found: ' + javaDir);
  }
  if (!Number.isFinite(memoryMB) || memoryMB <= 0 ||
      !Number.isFinite(width) || width <= 0 ||
      !Number.isFinite(height) || height <= 0) {
    throw new Error('Invalid Badlion launch dimensions or memory value');
  }

  native.setMinecraftDir(minecraftDir);
  log('minecraftDir', native.getMinecraftDir());

  const javaCode = await waitOneCallback(
    'setJavaDir',
    (callback) => native.setJavaDir(javaDir, callback),
  );
  if (javaCode === undefined) {
    throw nativeError('badlion-java-timeout', 'TIMEOUT', 'SET_JAVA_DIR_TIMEOUT');
  }
  const numericJavaCode = Number(javaCode);
  if (numericJavaCode !== 0 && numericJavaCode !== -1 && numericJavaCode !== -4) {
    throw mappedNativeError(
      BADLION_JAVA_DIR_CODES,
      numericJavaCode,
      'badlion-java-invalid',
      'JAVA_VERSION_INVALID',
    );
  }
  if (numericJavaCode !== 0) {
    log('setJavaDir non-fatal code', numericJavaCode,
      (BADLION_JAVA_DIR_CODES[String(numericJavaCode)] || ['', 'UNKNOWN'])[1]);
  }
  log('javaDir', native.getJavaDir());

  native.setAdditionalArgs(
    `-Xmx${memoryMB}m`,
    width,
    height,
    false,
    false,
    true,
    'forever',
    'forever',
    false,
    false,
    false,
    102400,
  );

  native.messageBroker(handleBrokerMessage, () => {
    log('messageBroker closed');
    if (!terminalStage) {
      announceFailure(null, 'launch-failed');
    }
  });

  progress('auth');
  const encryptedAccount = encryptAccount(entry);
  const oauthResult = await waitOneCallback(
    'newMicrosoftOAuth',
    (callback) => native.newMicrosoftOAuth(encryptedAccount, callback),
    60000,
  );
  if (oauthResult === undefined) {
    throw nativeError('badlion-auth-timeout', 'TIMEOUT', 'MICROSOFT_OAUTH_TIMEOUT');
  }
  if (typeof oauthResult === 'string') {
    let parsed;
    try {
      parsed = JSON.parse(oauthResult);
    } catch {
      throw nativeError('badlion-auth-failed', 'MALFORMED_RESPONSE', 'BADLION_AUTHENTICATION_FAILED');
    }
    if (parsed && (parsed.error || (parsed.err !== undefined && parsed.err !== 0))) {
      const rawCode = parsed.err !== undefined ? parsed.err : (parsed.error || 'AUTH_FAILED');
      throw nativeError('badlion-auth-failed', rawCode, 'BADLION_AUTHENTICATION_FAILED');
    }
  } else if (oauthResult !== null && typeof oauthResult === 'object' &&
      (oauthResult.error || (oauthResult.err !== undefined && oauthResult.err !== 0))) {
    const rawCode = oauthResult.err !== undefined
      ? oauthResult.err : (oauthResult.error || 'AUTH_FAILED');
    throw nativeError('badlion-auth-failed', rawCode, 'BADLION_AUTHENTICATION_FAILED');
  }

  progress('java');
  const javaVerifyCode = await waitTwoCallbacks(
    'checkForJavaVersion',
    (progress, complete) => native.checkForJavaVersion(progress, complete),
    180000,
  );
  if (javaVerifyCode === undefined) {
    throw nativeError('badlion-java-timeout', 'TIMEOUT', 'JAVA_VERIFICATION_TIMEOUT');
  }
  if (Number(javaVerifyCode) !== 0) {
    throw nativeError(
      'badlion-java-install-failed',
      javaVerifyCode,
      'BADLION_JAVA_INSTALL_FAILED',
    );
  }

  progress('optifine');
  const optifineCode = await waitOneCallback(
    'hasOptifineInstalled',
    (callback) => native.hasOptifineInstalled(version, false, false, 4, callback),
    15000,
  );
  if (optifineCode !== 0 && optifine) {
    progress('optifine-install');
    const installCode = await waitTwoCallbacks(
      'installOptifine',
      (progress, complete) =>
        native.installOptifine(version, false, false, 4, progress, complete),
      300000,
    );
    if (installCode === undefined) {
      throw nativeError(
        'badlion-optifine-install-failed',
        'TIMEOUT',
        'BADLION_OPTIFINE_INSTALL_TIMEOUT',
      );
    }
    if (Number(installCode) !== 0) {
      throw nativeError(
        'badlion-optifine-install-failed',
        installCode,
        'BADLION_OPTIFINE_INSTALL_FAILED',
      );
    }
  }

  progress('files');
  const jarCode = await waitTwoCallbacks(
    'checkForJarUpdates',
    (progress, complete) => native.checkForJarUpdates(
      entry.minecraftProfile.id,
      version,
      false,
      false,
      4,
      optifine,
      progress,
      complete,
    ),
    300000,
  );
  if (jarCode === undefined) {
    throw nativeError('badlion-jar-update-timeout', 'TIMEOUT', 'JAR_UPDATE_TIMEOUT');
  }
  const numericJarCode = Number(jarCode);
  if (numericJarCode === -36) {
    log('checkForJarUpdates non-fatal code', numericJarCode, 'ABORTED');
  } else if (numericJarCode !== 0) {
    throw mappedNativeError(
      BADLION_JAR_CODES,
      numericJarCode,
      'badlion-jar-update-failed',
      'ERROR_UPDATING_JAR',
    );
  }

  progress('starting');
  log('launchClient start');
  native.launchClient(
    version,
    optifine,
    false,
    false,
    4,
    (result) => {
      if (typeof result === 'string' && result.includes('error')) {
        log('launchClient progress', result.slice(0, 500));
      }
    },
    (code) => {
      launchCompleted = true;
      launchCode = code;
      log('launchClient complete', code);
      const numericCode = Number(code);
      if (numericCode === 0 || BADLION_LAUNCH_NONFATAL.has(String(numericCode))) {
        launchAccepted = true;
        return;
      }
      const mapped = BADLION_LAUNCH_CODES[String(numericCode)] || [
        'badlion-unknown-launch-error',
        'UNKNOWN_BADLION_ERROR',
      ];
      announceFailure(null, mapped[0], numericCode, mapped[1]);
      setTimeout(() => process.exit(1), 1200);
    },
    quickJoin,
  );

  const keepAlive = setInterval(() => {
    let open = false;
    try {
      open = !!native.isClientOpen();
    } catch {
      open = false;
    }
    log(
      'keepalive',
      'clientOpen=' + open,
      'gameStarted=' + gameStarted,
      'gameStopped=' + gameStopped,
      'launchCompleted=' + launchCompleted,
      'launchCode=' + launchCode,
      'launchAccepted=' + launchAccepted,
    );
    if (open && launchAccepted) {
      progress('success');
    }
    if ((gameStarted || launchAccepted) && !open) {
      missedClientChecks += 1;
      if (missedClientChecks >= 4) {
        log('client closed; exiting headless host');
        clearInterval(keepAlive);
        process.exit(0);
      }
    } else {
      missedClientChecks = 0;
    }
  }, 15000);

  const shutdown = () => {
    log('shutdown requested');
    clearInterval(keepAlive);
    try {
      if (typeof native.closeClient === 'function') {
        native.closeClient(() => process.exit(0));
      }
    } catch {
      process.exit(0);
    }
    setTimeout(() => process.exit(0), 3000);
  };
  process.on('SIGINT', shutdown);
  process.on('SIGTERM', shutdown);
})().catch((error) => {
  announceFailure(error);
  console.error(new Date().toISOString(), 'FATAL', error && error.stack || error);
  process.exit(1);
});
