'use strict';
// Run the real UI handlers against an in-memory list and a manually advanced clock.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { runInNewContext } = require('node:vm');
const source = ['ui/messages.js', 'ui/settings.js', 'ui/app.js'].map((p) => readFileSync(p, 'utf8')).join('\n');
const flush = () => new Promise((resolve) => setImmediate(resolve));

async function fixture(language, count) {
  let now = 0, alarm, closeListener, running = 0;
  const runs = [];
  const jobs = (count === undefined ? ['arrival', 'timer', 'arrival', 'manual'] : Array(count).fill('arrival')).map((trigger, i) => ({
    name: 'rule' + i, source: 'in' + i, dest: 'out' + i, trigger, action: 'copy', history: [],
  }));
  const mock = { async run() { return []; } };
  async function invoke(cmd, { op, data }) {
    assert.equal(cmd, 'call');
    if (op === 'run') {
      assert.equal(++running, 1, 'runs must be serialized');
      runs.push([jobs[data.id].name, data.auto]);
      try { return await mock.run(); } finally { running--; }
    }
    if (op === 'forget') jobs.splice(data.id, 1);
    else assert.equal(op, 'list');
    if (mock.listError) throw 'config';
    return jobs.map((r,id) => ({ ...r, id }));
  }
  function element() {
    const children = [];
    children.namedItem = (id) => children.find((c) => c.id === id);
    return {
      children, value: '', dataset: {}, setAttribute() {}, focus() {},
      addEventListener(name, fn) { if (name === 'close') closeListener = fn; },
      append(...items) { children.push(...items); },
      replaceChildren(...items) { children.splice(0, children.length, ...items); },
      showModal() { this.open = true; },
      close(answer) {
        assert.ok(this.open);
        this.open = false;
        this.returnValue = answer;
        closeListener();
        this.onclose();
      },
    };
  }
  const dom = {};
  const byId = (id) => (dom[id] ??= element());
  runInNewContext(source, {
    window: { __TAURI__: { core: { invoke } }, addEventListener() {} },
    navigator: { platform: 'Linux', language },
    localStorage: { getItem: () => language },
    document: {
      body: { classList: { contains: () => false } }, documentElement: {}, getElementById: byId,
      createElement: element, createElementNS: element,
      querySelector: (selector) => selector === 'dialog[open]' && byId('modal').open,
      addEventListener() {},
    },
    Date: { now: () => now },
    setTimeout(fn, delay) {
      assert.equal(alarm, undefined, 'only one timeout may be armed');
      return (alarm = { fn, due: now + delay });
    },
    clearTimeout(id) { if (id === alarm) alarm = undefined; },
  });
  await flush();
  const button = (key) => {
    const direct = [...dom.view.children, ...dom.bar.children];
    const found = direct.flatMap((e) => e.children.length ? e.children : [e])
      .find((e) => e.dataset.key === key);
    assert.ok(found, 'missing button ' + key);
    return found;
  };
  function delay(ms) {
    assert.equal(alarm && alarm.due - now, ms, 'next wake-up');
  }
  async function tick(ms) {
    now += ms;
    if (alarm && alarm.due <= now) {
      const current = alarm;
      alarm = undefined;
      current.fn();
    }
    await flush();
  }
  function select(id) { dom.nav.children[id].onclick(); }
  async function accept(key) {
    const action = button(key).onclick();
    delay(undefined);
    dom.modal.close('yes');
    await action;
    await flush();
  }
  async function start(id) { select(id); await accept('start'); }
  return { dom, jobs, runs, mock, button, delay, tick, select, accept, start };
}

async function test(lang) {
  {
    const { delay, tick, start, select, accept, button, runs } = await fixture(lang);
    delay(undefined);
    await start(1);
    delay(300000);
    await start(2);
    await tick(1000);
    await start(0);
    delay(14000);
    await accept('forget'); // Timers now use IDs 0 and 1.
    delay(14000);
    await tick(14000);
    assert.deepEqual(runs, [['rule2', true]]);
    select(1);
    await button('pause').onclick();
    delay(285000);
    select(0);
    await button('pause').onclick();
    delay(undefined);
    await tick(600000);
    assert.equal(runs.length, 1);
  }
  {
    const { delay, tick, start, runs, mock, button, dom } = await fixture(lang);
    await start(0);
    await start(2);
    let finish;
    mock.run = () => new Promise((resolve) => { finish = resolve; });
    await tick(15000);
    delay(undefined);
    await tick(60000);
    assert.deepEqual(runs, [['rule0', true]]);
    mock.run = async () => { throw 'write'; };
    finish([]);
    await flush();
    delay(0);
    await tick(0);
    assert.deepEqual(runs, [['rule0', true], ['rule2', true]]);
    assert.equal(dom.notice.className, 'error');
    assert.equal(button('start').textContent, lang === 'en' ? 'Enable trigger' : '启用触发器');
    delay(15000);
    mock.run = async () => [];
    mock.listError = true;
    await tick(15000);
    delay(undefined);
    assert.equal(runs.length, 3);
  }
  {
    const { delay, tick, start, runs, button, dom, jobs } = await fixture(lang);
    await start(0);
    const pending = button('run').onclick();
    await tick(90000);
    delay(undefined);
    assert.equal(runs.length, 0);
    dom.modal.close('yes');
    await pending;
    assert.deepEqual(runs, [['rule0', false]]);
    delay(15000);
    const cancelled = button('forget').onclick();
    await tick(30000);
    dom.modal.close('no');
    await cancelled;
    delay(0);
    await tick(0);
    assert.deepEqual(runs, [['rule0', false], ['rule0', true]]);
    delay(15000);
    jobs[0].source = 'changed';
    await button('list').onclick();
    delay(undefined);
  }
  console.error('OK AutoFlow', lang);
}
async function stress(language, count) {
  const { start, delay, tick, select, button, runs } = await fixture(language, count);
  delay(undefined);
  for (let i = 0; i < count; i++) await start(i);
  delay(count ? 15000 : undefined);
  for (let round = 0; round < 240; round++) {
    await tick(15000);
    for (let i = 1; i < count; i++) {
      delay(0);
      await tick(0);
    }
    delay(count ? 15000 : undefined);
  }
  assert.equal(runs.length, 240 * count);
  const perRule = [];
  for (let i = 0; i < count; i++) {
    const events = runs.filter(([name, auto]) => auto && name === 'rule' + i).length;
    assert.equal(events, 240);
    perRule.push(events);
    select(i);
    await button('pause').onclick();
  }
  delay(undefined);
  await tick(3600000);
  assert.equal(runs.length, 240 * count);
  return { language, count, runs: runs.length, perRule, afterPause: 0 };
}

(async () => {
  const results = [];
  for (const lang of ['en', 'zh-CN']) {
    await test(lang);
    for (const count of [0, 1, 10]) results.push(await stress(lang, count));
  }
  console.log(JSON.stringify({
    version: require('../tauri.conf.json').version,
    fixture: 'VM handlers, simulated 1h at 15s intervals then 1h paused, mock RPC',
    results,
  }, null, 2));
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
