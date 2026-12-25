'use strict';
// Saves the GIF behind a link: a Tenor or Giphy page, a direct .gif address or
// any page that names a GIF as its preview image. Usage: gif.cjs <url> <folder>
const LIMIT = 100 * 1024 * 1024;
const headers = {'user-agent': 'Mozilla/5.0'};
function secure(value, base) {
  const url = new URL(value, base);
  if (url.protocol === 'http:') url.protocol = 'https:';
  if (url.protocol !== 'https:') throw Error('gif-missing');
  return url;
}
function direct(url) {
  // A Giphy address ends with the id: /gifs/some-words-ID
  if (/^(www\.)?giphy\.com$/.test(url.hostname)) {
    const id = url.pathname.match(/^\/(?:gifs|stickers|embed)\/(?:.*-)?([A-Za-z0-9]+)\/?$/)?.[1];
    if (id) return new URL(`https://i.giphy.com/${id}.gif`);
  }
  return url;
}
function preview(html, base) {
  const found = {};
  for (const [tag] of html.matchAll(/<meta\b[^>]*>/gi)) {
    const key = tag.match(/\b(?:name|property)\s*=\s*["']([^"']+)/i)?.[1];
    const value = tag.match(/\bcontent\s*=\s*["']([^"']+)/i)?.[1]?.replaceAll('&amp;', '&');
    if (!value || !URL.canParse(value, base)) continue;
    if (/\.gif$/i.test(new URL(value, base).pathname)) found[key] ??= value;
  }
  // Tenor names the full size on the Twitter card and a smaller one for Open Graph.
  return found['twitter:image'] ?? found['og:image'] ?? found['og:image:url'];
}
async function read(response) {
  const parts = [];
  let size = 0;
  for await (const part of response.body) {
    size += part.length;
    if (size > LIMIT) throw Error('gif-large');
    parts.push(part);
  }
  return Buffer.concat(parts);
}
const isGif = data => /^GIF8[79]a/.test(data.subarray(0, 6).toString('latin1'));
function fileName(source) {
  const parts = source.pathname.split('/').filter(Boolean).map(s => {
    try { return decodeURIComponent(s); } catch { return s; }
  });
  const name = (parts.pop() ?? '').replace(/\.gifv?$/i, '')
    .replace(/[^\p{L}\p{N} _-]+/gu, ' ').trim().slice(0, 80).trim();
  // Windows reserves names such as CON and NUL.
  return !name || /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(name) ? 'GIF' : name;
}
async function gif(link, request = fetch) {
  const source = secure(link);
  const get = async url => {
    const response = await request(url.href, {headers, signal: AbortSignal.timeout(60000)});
    if (!response.ok) throw Error(response.status === 404 ? 'gif-missing' : 'gif-failed');
    return read(response);
  };
  let data = await get(direct(source));
  if (!isGif(data)) {
    const next = preview(data.toString('utf8'), source);
    if (!next) throw Error('gif-missing');
    data = await get(secure(next, source));
  }
  if (!isGif(data)) throw Error('gif-missing');
  return {name: fileName(source) + '.gif', data};
}
module.exports = gif;
if (!module.parent) {
  const [url, folder] = process.argv.slice(-2);
  gif(url).then(({name, data}) => {
    require('node:fs').writeFileSync(require('node:path').join(folder, name), data, {flag: 'wx'});
  }).catch(e => {
    process.stderr.write(/^gif-\w+$/.test(e.message) ? e.message : 'gif-failed');
    process.exitCode = 1;
  });
}
