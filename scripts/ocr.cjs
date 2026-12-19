'use strict';
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');

const root = fs.realpathSync(path.resolve(__dirname, '..'));
const source = 'src/ocr.rs', pin = 'docs/ocr.sha256';
const digest = text => createHash('sha256').update(text).digest('hex');

function read(dir, file) {
  const name = path.join(dir, file);
  if (!fs.lstatSync(name).isFile() || fs.realpathSync(name) !== name)
    throw Error('Expected a regular file / 需要普通文件 ' + name);
  return fs.readFileSync(name, 'utf8').replace(/\r\n/g, '\n');
}

function inspect(dir, product) {
  if (JSON.parse(read(dir, 'tauri.conf.json')).productName !== product)
    throw Error('Expected project / 需要指定项目 ' + product);
  const text = read(dir, source);
  const hash = digest(text);
  if (read(dir, pin).trim() !== hash)
    throw Error('Review the OCR source and pin / 请核对 OCR 源码与摘要 ' + dir);
  return {text, hash};
}

function compare(local, peer) {
  if (local.text !== peer.text)
    throw Error('OCR copies differ / 两份 OCR 代码不一致');
}

const product = 'AutoFlow';
const other = 'DocNest';
function check(args = []) {
  const local = inspect(root, product);
  if (args.length === 2 && args[0] === '--compare' && args[1]) {
    compare(local, inspect(fs.realpathSync(args[1]), other));
  } else if (args.length) {
    throw Error('Usage / 用法  node scripts/ocr.cjs [--compare ../docnest]');
  }
  console.log('OCR verified / OCR 校验通过', local.hash);
}

module.exports = {check, root, source, pin, read, inspect, compare, digest};
if (require.main === module) {
  try {
    check(process.argv.slice(2));
  } catch (error) {
    console.error('OCR check failed / OCR 校验失败', error.message);
    process.exitCode = 1;
  }
}
