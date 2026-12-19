'use strict';
// Only the main webview loads the workflow scheduler.
const $ = (id) => document.getElementById(id);
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const macSettings = /Mac/.test(navigator.platform);
const separate = document.body.classList.contains('preferences');
const preference = {
  value: 'system',
  error: '',
  language() {
    return this.value === 'system'
      ? (/^zh/i.test(navigator.language) ? 'zh-CN' : 'en')
      : this.value;
  },
  read() {
    try {
      const value = localStorage.getItem('language');
      this.value = ['zh-CN', 'en'].includes(value) ? value : 'system';
      this.error = '';
    } catch {
      this.error = 'loadLanguage';
    }
  },
  save(value) {
    try {
      // An absent key also means "follow system" in earlier versions.
      if (value === 'system') localStorage.removeItem('language');
      else localStorage.setItem('language', value);
      this.value = value;
      this.error = '';
    } catch {
      this.error = 'saveLanguage';
    }
    applyLanguage();
  },
};
preference.read();
let lang = preference.language();
const t = (key) => messages[key]?.[lang === 'en' ? 1 : 0] || key;

let settings;
function applyLanguage() {
  const before = lang;
  lang = preference.language();
  document.documentElement.lang = lang;
  settings?.translate();
  if (!separate) {
    $('openSettings').textContent = t('settings');
    if (before !== lang) window.translateWorkflow?.();
  } else {
    document.title = t('settingsTitle');
  }
  if (macSettings) {
    invoke('settings_language', { zh: lang === 'zh-CN' }).catch(() => {
      if (!separate) $('openSettings').hidden = false;
    });
  }
}
window.addEventListener('storage', (event) => {
  if (event.key === 'language' || event.key === null) {
    preference.read();
    applyLanguage();
  }
});
window.addEventListener('languagechange', () => {
  if (preference.value === 'system') applyLanguage();
});

function createSettings() {
  const labels = [];
  function add(parent, tag, key, className) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (key) labels.push([node, key]);
    parent.append(node);
    return node;
  }
  const panel = add(document.body, separate ? 'main' : 'dialog', '', 'settings');
  panel.setAttribute('aria-labelledby', 'settingsTitle');
  add(panel, 'h1', 'settingsTitle').id = 'settingsTitle';
  add(panel, 'h2', 'general');
  const general = add(panel, 'div', '', 'row');
  add(general, 'label', 'language').htmlFor = 'lang';
  const language = add(general, 'select');
  language.id = 'lang';
  for (const value of ['system', 'zh-CN', 'en']) {
    add(language, 'option', value).value = value;
  }
  language.onchange = () => preference.save(language.value);
  const saveError = add(panel, 'p', '', 'danger');
  saveError.setAttribute('role', 'alert');
  add(panel, 'h2', 'updates');
  const current = add(panel, 'div', '', 'row');
  add(current, 'span', 'current');
  const version = add(current, 'strong');
  const status = add(panel, 'p', '', 'updateStatus');
  status.setAttribute('role', 'status');
  const actions = add(panel, 'div', '', 'tools');
  const check = add(actions, 'button', 'check');
  const download = add(actions, 'button', 'download', 'primary');
  const restore = add(actions, 'button', 'rollback');
  add(panel, 'p', 'onRequest', 'meta');
  const url = add(panel, 'code');
  const close = add(panel, 'button', 'close', 'close');
  const dismiss = () => {
    if (!separate) return panel.close();
    invoke('dismiss_settings').catch(() => {
      closeError = true;
      translate();
    });
  };
  close.onclick = dismiss;
  if (separate) {
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !e.isComposing && !e.defaultPrevented) dismiss();
    });
  }

  let meta, release, state = '', closeError = false, launching = false;
  function translate() {
    for (const [node, key] of labels) node.textContent = t(key);
    language.value = preference.value;
    saveError.textContent = t(preference.error);
    version.textContent = meta?.version || '…';
    url.textContent = meta ? 'https://github.com/' + meta.repo + '/releases' : '';
    let message = t(state);
    if (release && ['latest', 'upToDate'].includes(state)) {
      message += '   ' + release.latest;
      if (meta.windows && release.bytes) {
        message += ' · ' + (release.bytes / 1048576).toFixed(1) + ' MiB';
      }
      if (release.notes) message += '\n' + release.notes;
    }
    status.textContent = closeError ? t('failed') : message;
    status.classList.toggle('danger', closeError || state === 'updateError');
    check.disabled = launching || state === 'checking';
    download.disabled = launching;
    download.hidden = !(release?.newer && meta?.windows && release.bytes && state === 'latest');
    check.hidden = state === 'started' || !download.hidden;
    restore.hidden = !meta?.windows || state === 'started';
    restore.disabled = check.disabled;
  }
  async function load(checkOnline) {
    if (checkOnline) state = 'checking';
    translate();
    try {
      if (!meta) meta = await invoke('release_info', { check: false });
      if (checkOnline) {
        release = await invoke('release_info', { check: true });
        state = release.newer ? 'latest' : 'upToDate';
      }
    } catch {
      state = 'updateError';
    }
    translate();
  }
  async function run(rollback) {
    if (!confirm(t('confirmUpdate') + '\n\n' + t('portable'))) return;
    launching = true;
    translate();
    try {
      await invoke('release_task', {
        rollback, zh: lang === 'zh-CN', version: rollback ? '' : release.latest,
      });
      state = 'started';
    } catch {
      state = 'updateError';
    } finally {
      launching = false;
      translate();
    }
  }
  check.onclick = () => load(true);
  download.onclick = () => run(false);
  restore.onclick = () => run(true);
  void load(false);
  return {
    translate,
    open() {
      if (!separate && !panel.open) {
        if (state === 'started') {
          state = '';
          translate();
        }
        panel.onclose = window.restoreControl();
        panel.showModal();
      }
      language.focus();
    },
  };
}

if (separate) {
  settings = createSettings();
  settings.open();
} else {
  const entry = $('openSettings');
  entry.hidden = macSettings;
  entry.dataset.shortcut = macSettings ? '⌘,' : 'Ctrl+,';
  if (macSettings) entry.setAttribute('aria-keyshortcuts', 'Meta+,');
  window.showLocalSettings = () => {
    if ($('modal').open) return;
    settings ??= createSettings();
    settings.open();
  };
  entry.onclick = window.showLocalSettings;
  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.isComposing || e.altKey || e.shiftKey || $('modal').open) return;
    if (e.key === ',' && (macSettings ? e.metaKey && !entry.hidden : e.ctrlKey)) {
      e.preventDefault();
      window.showLocalSettings();
    }
  });
}
applyLanguage();
