'use strict';
const assert = require('node:assert/strict');
const test = require('node:test');
const gif = require('./gif.cjs');
const image = Buffer.from('GIF89a-picture');
const web = pages => async url => {
  const body = pages[url];
  return body === undefined ? {ok: false, status: 404} : {ok: true, status: 200, body: [Buffer.from(body)]};
};
test('Tenor pages give the full size', async () => {
  const page = '<meta property="og:image" content="https://media1.tenor.com/m/xAAAAd/cat.gif"><meta class="dynamic" name="twitter:image" content="https://media1.tenor.com/m/xAAAAC/cat.gif">';
  const result = await gif('http://tenor.com/view/cat-gif-123', web({
    'https://tenor.com/view/cat-gif-123': page, 'https://media1.tenor.com/m/xAAAAC/cat.gif': image}));
  assert.equal(result.name, 'cat-gif-123.gif');
  assert.deepEqual(result.data, image);
});
test('Giphy pages and direct links skip the page', async () => {
  for (const [link, file, name] of [
    ['https://giphy.com/gifs/cat-kitten-3oriO0', 'https://i.giphy.com/3oriO0.gif', 'cat-kitten-3oriO0.gif'],
    ['https://giphy.com/gifs/3oriO0', 'https://i.giphy.com/3oriO0.gif', '3oriO0.gif'],
    ['https://example.test/a/fun%20cat.gif?x=1', 'https://example.test/a/fun%20cat.gif?x=1', 'fun cat.gif'],
    ['https://example.test/..%2F..%5Cevil.gif', 'https://example.test/..%2F..%5Cevil.gif', 'evil.gif'],
    ['https://example.test/con.gif', 'https://example.test/con.gif', 'GIF.gif'],
  ]) assert.equal((await gif(link, web({[file]: image}))).name, name);
});
test('anything else is refused', async () => {
  const site = 'https://example.test/';
  await assert.rejects(gif(site, web({[site]: '<p>no picture</p>'})), /gif-missing/);
  await assert.rejects(gif(site, web({})), /gif-missing/);
  await assert.rejects(gif('file:///C:/x.gif', web({})), /gif-missing/);
  await assert.rejects(gif(site, web({[site]: '<meta property="og:image" content="/a.gif">', [site + 'a.gif']: 'not a gif'})), /gif-missing/);
  await assert.rejects(gif(site, web({[site]: '<meta property="og:image" content="file:///a.gif">'})), /gif-missing/);
  await assert.rejects(gif(site, async () => ({ok: false, status: 500})), /gif-failed/);
});
