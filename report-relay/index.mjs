// Passes reports from Game Addons to Discord. The webhook address is the
// WEBHOOK secret of this Worker, so it never appears in the app or in Git.
const cut = (value, max) => [...value].slice(0, max).join('');
const reply = status => new Response(null, {status});

function message({tool, title, version, text}) {
  if (![tool, title, version, text].every(s => typeof s === 'string')) return;
  if (!/^[a-z0-9]{1,40}$/.test(tool) || !/^[0-9.]{1,20}$/.test(version)) return;
  text = text.trim();
  if (!text || [...text].length > 2000) return;
  return {
    username: 'Game Addons reports',
    // A report must never ping anyone.
    allowed_mentions: {parse: []},
    embeds: [{
      title: cut(title, 200),
      description: text,
      color: 0x6ec8ff,
      footer: {text: `Game Addons ${version}, ${tool}`},
    }],
  };
}
export default {
  async fetch(request, env) {
    if (request.method !== 'POST') return reply(405);
    const size = Number(request.headers.get('content-length'));
    if (!size || size > 32000) return reply(413);
    const person = request.headers.get('cf-connecting-ip') ?? 'unknown';
    if (!(await env.PERSON.limit({key: person})).success) return reply(429);
    let body;
    try {
      body = message(await request.json());
    } catch {
      return reply(400);
    }
    if (!body) return reply(400);
    if (!(await env.EVERYONE.limit({key: 'all'})).success) return reply(429);
    if (!env.WEBHOOK) return reply(503);
    try {
      const sent = await fetch(env.WEBHOOK.trim() + '?wait=true', {
        method: 'POST',
        headers: {'content-type': 'application/json'},
        body: JSON.stringify(body),
      });
      // Nothing from Discord's answer goes back, it could name the channel.
      return reply(sent.ok ? 204 : 502);
    } catch {
      return reply(502);
    }
  },
};
