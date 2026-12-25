'use strict';
// Sends one report to a Discord webhook. The address and the report arrive on
// stdin, so neither shows up in the process list.
const cut = (value, max) => [...String(value ?? '')].slice(0, max).join('');
async function report({url, tool, title, version, text}, request = fetch) {
  if (!url || !String(text ?? '').trim()) throw Error('input');
  const result = await request(url + '?wait=true', {
    method: 'POST',
    redirect: 'error',
    signal: AbortSignal.timeout(10000),
    headers: {'content-type': 'application/json'},
    body: JSON.stringify({
      username: 'Game Addons reports',
      // A report must never ping anyone.
      allowed_mentions: {parse: []},
      embeds: [{
        title: cut(title, 200),
        description: cut(String(text).trim(), 2000),
        color: 0x6ec8ff,
        footer: {text: cut(`Game Addons ${version}, ${tool}`, 200)},
      }],
    }),
  });
  if (!result.ok) throw Error('HTTP ' + result.status);
}
module.exports = report;
if (!module.parent) {
  Promise.resolve()
    .then(() => report(JSON.parse(require('node:fs').readFileSync(0, 'utf8'))))
    .catch(e => {
      process.stderr.write(/^HTTP \d+$/.test(e.message) ? e.message : 'Report failed');
      process.exitCode = 1;
    });
}
