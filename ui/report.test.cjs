'use strict';
const assert = require('node:assert/strict');
const test = require('node:test');
const http = require('node:http');
const {spawn} = require('node:child_process');
const report = require('./report.cjs');
const input = {url: 'https://discord.com/api/webhooks/1/test', tool: 'capture', title: 'Recording', version: '1.0.0', text: ' @everyone it broke \n'};

test('report carries only the draft and pings nobody', async () => {
  let sent;
  await report(input, async (url, options) => { sent = {url, ...options}; return {ok: true}; });
  const body = JSON.parse(sent.body);
  assert.equal(sent.url, input.url + '?wait=true');
  assert.deepEqual(body.allowed_mentions, {parse: []});
  assert.equal(body.embeds[0].description, '@everyone it broke');
  assert.equal(body.embeds[0].footer.text, 'Game Addons 1.0.0, capture');
});
test('the relay gets the plain report', async () => {
  const {url, ...plain} = {...input, url: 'https://relay.test/'};
  await report({url, ...plain}, async (to, options) => {
    assert.equal(to, url);
    assert.deepEqual(JSON.parse(options.body), plain);
    return {ok: true};
  });
});
test('long text is cut, empty text and errors are refused', async () => {
  let body;
  await report({...input, text: '😀'.repeat(3000)}, async (_, o) => { body = JSON.parse(o.body); return {ok: true}; });
  assert.equal([...body.embeds[0].description].length, 2000);
  await assert.rejects(report({...input, text: '  '}, () => assert.fail('sent')), /input/);
  await assert.rejects(report(input, async () => ({ok: false, status: 429})), /HTTP 429/);
});
test('the script posts what it reads from stdin', async () => {
  for (const status of [200, 404]) {
    let got = '';
    const server = http.createServer((req, res) => {
      req.on('data', d => { got += d; }).on('end', () => { res.statusCode = status; res.end('{}'); });
    });
    await new Promise(done => server.listen(0, '127.0.0.1', done));
    // The app runs it the same way: node -e <source>
    const source = require('node:fs').readFileSync(__dirname + '/report.cjs', 'utf8');
    const child = spawn(process.execPath, ['-e', source]);
    let error = '';
    child.stderr.on('data', d => { error += d; });
    child.stdin.end(JSON.stringify({...input, url: `http://127.0.0.1:${server.address().port}/hook`}));
    const code = await new Promise(done => child.on('close', done));
    server.close();
    assert.equal(code, status === 200 ? 0 : 1);
    assert.equal(error, status === 200 ? '' : 'HTTP 404');
    assert.match(got, /it broke/);
  }
});
