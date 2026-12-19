(() => {
  const zh = location.hash.startsWith('#zh'),
    detail = location.hash.endsWith('detail'),
    language = zh ? 'zh-CN' : 'en';
  localStorage.setItem('language', language);
  const list = ['Screenshots', 'Documents', 'Receipts', 'Reports'].map((name, id) => ({
    id,
    name,
    source: 'D:/Samples/' + name,
    dest: 'D:/Archive/' + name,
    trigger: ['arrival', 'timer', 'manual', 'timer'][id],
    action: id % 2 ? 'copy' : 'ocr',
    history: [
      { time: '2026-12-18 10:25', count: 4 },
      { time: '2026-12-18 09:35', count: 2 },
    ],
  }));
  const result = [
    'Meeting.png  →  Meeting-6a590cda3e9fc01d.ocr.txt',
    'Diagram.png  →  Diagram-1cebe1d2fd473902.ocr.txt',
  ];
  let fail = false;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, { op, check }) => {
        if (cmd === 'release_info') {
          if (check) throw 'offline';
          return { version: '0.1.3', windows: true, repo: 'yemuysy/autoflow' };
        }
        if (fail) throw 'network';
        return op === 'list' ? list : result;
      },
    },
  };
  window.addEventListener('load', async () => {
    const el = (id) => document.getElementById(id);
    const wait = () => new Promise((res) => setTimeout(res, 40));
    const check = (yes, key) => {
      if (!yes) throw Error(key);
    };
    try {
      await wait();
      el('search').focus();
      const shortcut = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: ',', ctrlKey: true }));
      shortcut();
      shortcut();
      const settings = document.querySelector('dialog.settings');
      check(settings?.open && document.activeElement === el('lang'), 'focus');
      check(el('lang').value === language, 'legacy');
      el('lang').value = 'system';
      el('lang').dispatchEvent(new Event('change'));
      check(!localStorage.getItem('language') && document.documentElement.lang ===
        (/^zh/i.test(navigator.language) ? 'zh-CN' : 'en'), 'system');
      for (const x of [zh ? 'en' : 'zh-CN', language]) {
        el('lang').value = x;
        el('lang').dispatchEvent(new Event('change'));
        check(
          document.documentElement.lang === x && localStorage.getItem('language') === x,
          'lang',
        );
      }
      const write = Storage.prototype.setItem;
      try {
        Storage.prototype.setItem = () => { throw Error('denied'); };
        el('lang').value = zh ? 'en' : 'zh-CN';
        el('lang').dispatchEvent(new Event('change'));
        check(el('lang').value === language && settings.querySelector('[role=alert]').textContent, 'denied');
      } finally {
        Storage.prototype.setItem = write;
      }
      settings.querySelector('.tools button').click();
      await wait();
      check(settings.querySelector('.updateStatus').classList.contains('danger'), 'offline');
      settings.querySelector('.close').click();
      await wait();
      check(document.activeElement === el('search'), 'restore');
      fail = true;
      document.querySelector('[data-key=list]').click();
      await wait();
      check(el('notice').classList.contains('error'), 'error');
      fail = false;
      document.querySelector('[data-key=list]').click();
      await wait();
      if (detail && document.title === 'ProjectHub') el('item1').click();
      if (detail || document.title === 'ProjectHub') {
        document.querySelector('[data-key=preview]').click();
        await wait();
        check(el('view').textContent.includes('Diagram'), 'result');
      }
      check(
        !document.body.innerText.includes('undefined') && document.body.scrollWidth <= innerWidth,
        'layout',
      );
      document.body.dataset.qa = 'pass';
    } catch (e) {
      document.body.dataset.qa = e.message;
    }
  });
})();
