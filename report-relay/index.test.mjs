import assert from 'node:assert/strict';
import test from 'node:test';
import relay from './index.mjs';
const good = {tool: 'capture', title: 'Recording', version: '1.21.1', text: ' @everyone it broke '};
const allow = {limit: async () => ({success: true})};
const deny = {limit: async () => ({success: false})};
const env = {PERSON: allow, EVERYONE: allow, WEBHOOK: 'https://discord.test/secret\n'};
async function send(body, settings = env, options = {}) {
  const calls = [];
  const original = globalThis.fetch;
  globalThis.fetch = async (url, init) => {
    calls.push({url, ...init});
    if (options.offline) throw Error('secret offline');
    return new Response('{"channel_id":"1"}', {status: options.status ?? 200});
  };
  try {
    const text = typeof body === 'string' ? body : JSON.stringify(body);
    const response = await relay.fetch(new Request('https://relay.test/', {
      method: 'POST', body: text, headers: {'content-length': String(Buffer.byteLength(text))},
    }), settings);
    return {status: response.status, text: await response.text(), calls};
  } finally {
    globalThis.fetch = original;
  }
}
test('a report reaches Discord without pinging anyone', async () => {
  const {status, text, calls} = await send(good);
  assert.deepEqual([status, text, calls.length], [204, '', 1]);
  assert.equal(calls[0].url, 'https://discord.test/secret?wait=true');
  const body = JSON.parse(calls[0].body);
  assert.deepEqual(body.allowed_mentions, {parse: []});
  assert.equal(body.embeds[0].description, '@everyone it broke');
});
test('anything else never reaches Discord', async () => {
  for (const [body, status] of [
    ['nope', 400], ['null', 400], [{...good, text: '  '}, 400], [{...good, text: 'a'.repeat(2001)}, 400],
    [{...good, tool: '<@1>'}, 400], [{...good, title: 5}, 400], [{...good, text: 'a'.repeat(40000)}, 413],
  ]) {
    const result = await send(body);
    assert.deepEqual([result.status, result.calls.length], [status, 0]);
  }
  assert.equal((await relay.fetch(new Request('https://relay.test/'), env)).status, 405);
  for (const limited of [{...env, PERSON: deny}, {...env, EVERYONE: deny}]) {
    const result = await send(good, limited);
    assert.deepEqual([result.status, result.calls.length], [429, 0]);
  }
  assert.equal((await send(good, {...env, WEBHOOK: undefined})).status, 503);
});
test('failures say nothing about Discord', async () => {
  for (const options of [{status: 404}, {offline: true}]) {
    const {status, text} = await send(good, env, options);
    assert.deepEqual([status, text], [502, '']);
  }
});
