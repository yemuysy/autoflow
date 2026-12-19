'use strict';
const rpc = (op, data = {}) => window.__TAURI__.core.invoke('call', { op, data });
let rows = [],
  selected = 0,
  busy = false,
  cancellable = false,
  details = null;
const active = () => rows[selected];
function make(tag, text, cls) {
  const e = document.createElement(tag);
  if (text != null) e.textContent = text;
  if (cls) e.className = cls;
  return e;
}
function btn(key, fn, cls) {
  const e = make('button', t(key), cls);
  e.type = 'button';
  e.onclick = fn;
  e.dataset.key = key;
  return e;
}
function notify(key, bad = false) {
  $('notice').dataset.key = key;
  $('notice').textContent = t(key);
  $('notice').className = bad ? 'error' : '';
}
function ask(title, text, fields = []) {
  const modal = $('modal');
  $('question').dataset.key = title;
  $('question').textContent = t(title);
  const explanation = make('p', t(text));
  explanation.dataset.key = text;
  $('form').replaceChildren(explanation);
  const values = {};
  for (const [key, opts] of fields) {
    const label = make('label'),
      select = make('select');
    for (const opt of opts) select.add(new Option(t(opt), opt));
    values[key] = select;
    const caption = make('span', t(key));
    caption.dataset.key = key;
    label.append(caption, select);
    $('form').append(label);
  }
  return new Promise((resolve) => {
    $('choices').replaceChildren(
      btn('cancel', () => modal.close('no')),
      btn('ok', () => modal.close('yes'), 'primary'),
    );
    modal.returnValue = 'no';
    modal.onclose = () =>
      resolve(
        modal.returnValue === 'yes'
          ? Object.fromEntries(Object.entries(values).map(([k, v]) => [k, v.value]))
          : null,
      );
    modal.showModal();
    schedule();
  });
}
async function task(fn, canStop = false) {
  if (busy) return;
  busy = true;
  schedule();
  notify('working');
  $('view').inert = true;
  $('nav').inert = true;
  cancellable = canStop;
  toolbar();
  try {
    const msg = await fn();
    notify(msg || '');
  } catch (e) {
    notify(messages[e] ? e : 'failed', true);
  } finally {
    busy = false;
    $('view').inert = false;
    $('nav').inert = false;
    cancellable = false;
    render();
    schedule();
  }
}
function update(list, removedId) {
  if (!list) return;
  const next = list;
  // The backend uses list indexes as IDs. Deleting one shifts all later IDs.
  const pending = new Map();
  for (const [id, due] of timers) {
    if (id === removedId) continue;
    const nextId = removedId !== undefined && id > removedId ? id - 1 : id;
    if (sameRule(rows[id], next[nextId])) pending.set(nextId, due);
  }
  timers = pending;
  rows = next;
  selected = Math.min(selected, Math.max(0, rows.length - 1));
}
async function refresh() {
  update(await rpc('list'));
}
function reload() {
  return task(async () => {
    details = null;
    await refresh();
  });
}
function change(i) {
  selected = i;
  details = null;
  notify('');
  render();
  $('view').scrollTop = 0;
  $('nav')
    .children.namedItem('item' + i)
    ?.focus();
}
function nav() {
  const n = $('nav');
  n.replaceChildren();
  rows.forEach((r, i) => {
    if (
      ![r.name, r.path, r.source, r.branch]
        .join(' ')
        .toLowerCase()
        .includes($('search').value.toLowerCase())
    )
      return;
    const b = btn('', () => change(i));
    b.id = 'item' + i;
    b.setAttribute('aria-current', String(i === selected));
    b.title = r.name;
    const icon = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    icon.setAttribute('viewBox', '0 0 24 24');
    icon.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(icon.namespaceURI, 'path');
    path.setAttribute(
      'd',
      'M6 4a2 2 0 1 0 0 4a2 2 0 1 0 0-4M18 16a2 2 0 1 0 0 4a2 2 0 1 0 0-4M8 6H18Q23 9 18 12H6Q1 15 6 18H16',
    );
    icon.append(path);
    const text = make('span');
    text.append(make('b', r.name), make('small', subtitle(r)));
    b.append(icon, text);
    n.append(b);
  });
  if (!n.children.length) n.append(make('p', t(rows.length ? 'nothing' : 'none'), 'meta'));
}
function toolbar() {
  const bar = $('bar');
  bar.replaceChildren(btn('list', reload), btn('add', add, 'primary'));
  for (const el of bar.children) el.disabled = busy;
  if (cancellable) bar.append(btn('cancel', () => rpc('cancel').catch(() => notify('failed', true))));
}
async function add() {
  const data = await addOptions();
  if (!data) return;
  task(async () => {
    const list = await rpc('add', data);
    if (list) {
      update(list);
      $('search').value = '';
      change(Math.max(0, rows.length - 1));
    }
  });
}
const send = (op, data = {}) => rpc(op, { id: selected, ...data });
const simple = (key) => btn(key, () => task(() => send(key)));
function section(title, ...items) {
  const box = make('div', null, 'group');
  box.append(...items);
  if (title) $('view').append(make('h2', t(title)));
  $('view').append(box);
}
function row(a, b, cls) {
  const e = make('div', null, 'row');
  e.append(make('span', a, b != null ? 'dim' : ''));
  if (b != null) e.append(make('span', b, cls));
  return e;
}
function actions(...buttons) {
  const div = make('div', null, 'actions');
  div.append(...buttons);
  $('view').append(div);
}
function render() {
  document.documentElement.lang = lang;
  $('title').textContent = t('title');
  $('subtitle').textContent = t('subtitle');
  $('search').placeholder = t('search');
  $('search').setAttribute('aria-label', t('search'));
  $('listTitle').textContent = t('library') + '   ·   ' + rows.length;
  nav();
  toolbar();
  const r = active(),
    v = $('view');
  v.replaceChildren(
    make('h1', r ? r.name : t('subtitle')),
    make('p', r ? r.path || r.source : t('empty'), 'dim'),
  );
  detail(r);
  if (r && !r.preset)
    actions(
      btn(
        'forget',
        async () => {
          if (await ask('forget', 'forgetAsk'))
            task(async () => {
              update(await rpc('forget', { id: r.id }), r.id);
              details = null;
            });
        },
        'danger',
      ),
    );
}
$('search').oninput = nav;
// Restore the equivalent control if a running task or a language change replaced it.
window.restoreControl = () => {
  const prior = document.activeElement;
  const id = prior?.id;
  const key = prior?.dataset.key;
  return () => {
    if (!prior || prior.isConnected) return;
    const next = id ? $(id) : key && document.querySelector('button[data-key="' + key + '"]');
    (next || $('search')).focus({ preventScroll: true });
  };
};
window.translateWorkflow = () => {
  const restore = window.restoreControl();
  const navTop = $('nav').scrollTop, viewTop = $('view').scrollTop;
  $('notice').textContent = t($('notice').dataset.key || '');
  if ($('modal').open) {
    // A macOS settings window can be open while a confirmation is pending.
    for (const node of $('modal').querySelectorAll('[data-key]')) {
      node.textContent = t(node.dataset.key);
    }
    for (const opt of $('form').querySelectorAll('option')) opt.textContent = t(opt.value);
  }
  render();
  $('nav').scrollTop = navTop;
  $('view').scrollTop = viewTop;
  restore();
};
document.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key === 'f' && !document.querySelector('dialog[open]')) {
    e.preventDefault();
    $('search').focus();
  }
});

let timers = new Map();
const subtitle = (r) => t(r.action);
function sameRule(a, b) {
  return a && b && ['source', 'dest', 'action', 'trigger'].every((key) => a[key] === b[key]);
}
const addOptions = () =>
  ask('add', 'addHelp', [
    ['trigger', ['manual', 'arrival', 'timer']],
    ['action', ['ocr', 'copy']],
  ]);
function period(r) {
  return r.trigger === 'arrival' ? 15000 : 300000;
}
// Keep at most one wake-up. Task completion and dialog dismissal rearm it.
let wakeup;
function schedule(runDue = false) {
  clearTimeout(wakeup);
  wakeup = undefined;
  if (!timers.size || busy || $('modal').open) return;
  let next;
  for (const [id, due] of timers)
    if (next === undefined || due < timers.get(next)) next = id;
  const delay = timers.get(next) - Date.now();
  if (runDue && delay <= 0) {
    void execute(rows[next], true);
    return;
  }
  wakeup = setTimeout(() => schedule(true), Math.max(0, delay));
}
$('modal').addEventListener('close', () => schedule());
async function execute(r, auto = false) {
  if (!auto && !(await ask('run', 'runAsk'))) return;
  await task(async () => {
    // A failed run or failed refresh leaves only this trigger paused.
    const enabled = timers.delete(r.id);
    try {
      const files = await rpc('run', { id: r.id, auto });
      if (r.id === selected) details = { files, title: 'written' };
    } catch (e) {
      details = null;
      throw e;
    } finally {
      await refresh();
    }
    // Skip missed ticks after a long run, including a manual run of an enabled rule.
    if (enabled && sameRule(r, rows[r.id])) timers.set(r.id, Date.now() + period(r));
  }, true);
}
function detail(r) {
  if (!r) return;
  const on = timers.has(r.id);
  actions(
    btn(
      'preview',
      () =>
        task(async () => {
          details = { title: 'pending', files: await send('preview') };
        }, true),
      'primary',
    ),
    btn(r.history[0]?.error ? 'retry' : 'run', () => execute(r)),
    ...(r.trigger === 'manual'
      ? []
      : [
          btn(on ? 'pause' : 'start', async () => {
            if (on) timers.delete(r.id);
            else if (await ask('start', 'runAsk')) timers.set(r.id, Date.now() + period(r));
            schedule();
            render();
          }),
        ]),
    simple('open'),
  );
  section(
    '',
    row(
      '01   ' + t('trigger'),
      t(r.trigger) + (r.trigger === 'manual' ? '' : '   ·   ' + t(on ? 'on' : 'paused')),
      'accent',
    ),
    row('02   ' + t('action'), t(r.action)),
    row('03   ' + t('output'), r.dest),
  );
  $('view').append(make('p', t('help'), 'meta'));
  if (details)
    section(
      t(details.title) + '  ·  ' + details.files.length,
      ...(details.files.length ? details.files : [t('none')]).map((x) => row(x)),
    );
  section(
    'history',
    ...(r.history.length
      ? r.history.map((h) =>
          row(
            h.time,
            h.error ? t(h.error) : t('written') + '  ' + h.count,
            h.error ? 'danger' : '',
          ),
        )
      : [row(t('none'))]),
  );
}

render();
reload();
