// Everything here runs in the visitor's browser. Text from a replay is untrusted
// (players choose names and chat), so it only ever enters the page as text nodes.

const $ = (id) => document.getElementById(id);

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === 'style' || key === 'colspan') node.setAttribute(key, value);
    else node[key] = value;
  }
  node.append(...children.filter((c) => c != null && c !== false && c !== ''));
  return node;
}

function svg(tag, attrs = {}, ...children) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  node.append(...children);
  return node;
}

// ---- the parser -------------------------------------------------------------

// The files must fit together, so the browser asks whether its copies are still current.
const load = (file) => fetch(file, { cache: 'no-cache' });
const wasm = WebAssembly.compileStreaming(load('aoe3_parser.wasm'))
  .catch(async () => WebAssembly.compile(await (await load('aoe3_parser.wasm')).arrayBuffer()));
wasm.catch(() => {}); // reported when a file is opened
const json = (file, empty) => load(file).then((r) => r.json()).catch(() => empty);
const names = Promise.all([json('names.json', { ages: [], units: {}, techs: {} }), json('cards.json', { cards: {}, civs: {} }), json('icons.json', {}), json('map.json', {}), json('messages.json', {}), json('timings.json', { games: 0, civs: {} })])
  .then(([texts, cards, icons, map, frames, timings]) => ({ ...texts, cards, icons, frames, timings, map: { ground: {}, water: {}, objects: {}, ...map } }));

/** A new instance per file, so that a crash or a large replay leaves nothing behind. */
async function open(bytes) {
  const { exports: x } = await WebAssembly.instantiate(await wasm, {});
  const result = () => new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.result_ptr(), x.result_len()));
  const at = x.alloc(bytes.length);
  new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
  if (!x.parse(at, bytes.length)) throw new Error(result());
  x.summary();
  return { summary: JSON.parse(result()), full: () => (x.full(), result()) };
}

// ---- small helpers ----------------------------------------------------------

const clock = (ms) => {
  const s = Math.floor(ms / 1000), pad = (n) => String(n).padStart(2, '0');
  return s >= 3600 ? `${Math.floor(s / 3600)}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
};
const hue = (player) => player.hue ?? ((player.slot_id - 1) % 8 + 8) % 8 + 1;
const paint = (player) => `--bright:var(--p${hue(player)})`;
const plain = (text) => String(text ?? '').replace(/<[^<>]*>/g, '');
const title = (player) => plain(player.name) || `Player ${player.slot_id}`;
const key = (player) => el('span', { className: 'key', style: paint(player) });
const label = (player) => el('span', { className: 'who' }, key(player), title(player));
const total = (list) => list.reduce((sum, n) => sum + n, 0);

let lookup;
/** The game's English name, else the internal one made readable. */
function english(kind, name) {
  return lookup[kind]?.[name] ?? String(name || 'Unknown')
    .replace(/^(yp|de|xp)(?=[A-Z])/, '').replace(/^(DE|YP)?HC(XP)?(?=[A-Z])/, '')
    .replace(/([a-z])([A-Z0-9])/g, '$1 $2').replace(/_/g, ' ');
}

/** Only doubtful data is marked. */
const tag = () => withTip(el('span', { className: 'tag unverified', tabIndex: 0 }, 'Orders only'), 'Orders only', 'What the players told their units to do. The replay does not record whether it worked.');
/** A button that explains something when it is pointed at, focused or tapped. */
const info = (text, ...lines) => withTip(el('button', { className: 'info', type: 'button', onclick: (e) => e.currentTarget.onfocus() }, el('i', {}, 'i'), text), ...lines);

/** What the game calls villagers, as far as they can be trained. */
const VILLAGER = /^(Settler(Wagon|Native)?|Coureur(Cree)?|ypSettler(Asian|Indian|Japanese)|deSettlerAfrican)$/;

const panel = (heading, note, body, ...extra) => el('section', { className: 'panel' },
  el('header', {}, el('h2', {}, heading), note && el('p', {}, note), ...extra), ...[body].flat());
const body = (...children) => el('div', { className: 'body' }, ...children);

/** cells: text, a node, or [text, class]. */
const row = (cells, tag = 'td', className = '') => el('tr', { className }, ...cells.map((c) => {
  const [content, css] = Array.isArray(c) ? c : [c, ''];
  return el(tag, { className: css }, content);
}));
const table = (heads, rows, tall) => el('div', { className: tall ? 'scroll tall' : 'scroll', tabIndex: tall ? 0 : -1 },
  el('table', {}, el('thead', {}, row(heads, 'th')), el('tbody', {}, ...rows)));

function tip(x, y, ...lines) {
  const box = $('tip');
  box.replaceChildren(...lines.filter(Boolean).map((l) => el('div', {}, l)));
  box.hidden = false;
  box.style.left = `${Math.max(4, Math.min(x + 12, innerWidth - box.offsetWidth - 4))}px`;
  box.style.top = `${Math.max(4, Math.min(y + 14, innerHeight - box.offsetHeight - 4))}px`;
}
const untip = () => { $('tip').hidden = true; };

function withTip(node, first, ...rest) {
  const lines = () => [el('strong', {}, first), ...rest];
  node.onpointermove = (e) => tip(e.clientX, e.clientY, ...lines());
  node.onfocus = () => { const b = node.getBoundingClientRect(); tip(b.left, b.bottom, ...lines()); };
  node.onpointerleave = node.onblur = untip;
  return node;
}

// ---- from the parse to what the page shows ----------------------------------

const AGES = ['I', 'II', 'III', 'IV', 'V'];
const FLARE = /^(-?\d+\.\d{6} ){3}\d+$/; // a map flare is sent as a message with the place

/** Messages of the game itself. Those stamped 0 can be left over from the match before. */
const announcements = (r) => r.chat.filter((m) => m.from_id === 0 && m.time > 0 && m.message && !FLARE.test(m.message)).map((m) => ({ ...m, text: plain(m.message) }));

/** When each age was reached, as the game announced it in any of its languages, with the order that led to it. */
function agesReached(r, player) {
  const named = (p) => title(p).replaceAll('\u00a0', ' '), name = named(player), ages = [];
  // The game can write "Player 2" for a name; the number is the slot.
  const others = r.players.map(named), number = new RegExp(`^\\p{L}+ ${player.slot_id}$`, 'u'), numbered = (who) => who && number.test(who) && !others.includes(who);
  for (const m of r.said) {
    const text = m.text.replaceAll('\u00a0', ' ').trim();
    const says = (named) => lookup.ages.findIndex((forms) => forms.some(named)) + 1, order = (p, reached) => {
      const able = p.summary.age_ups.filter((o) => o.time <= m.time && o.ages.includes(reached + 1));
      return able.find((o) => same(o.done_ms, m.time)) ?? able.at(-1);
    };
    let age = says((form) => form.replace('%s', () => name) === text || numbered(inside(text, form.split('%s'))));
    if (!age) { // Some names cannot be printed. The game tells the other players, so it is about the only one of those who had ordered that age.
      const nameless = says((form) => form.replace('%s', '').trim() === text.replace(/#[# ]*/, '').trim()), able = r.players.filter((p) => p.slot_id !== m.to_id && order(p, nameless));
      if (nameless && able.length === 1 && able[0] === player) age = nameless;
    }
    if (!age || ages.some((a) => a.age === age)) continue;
    ages.push({ age, time: m.time, order: order(player, age) });
  }
  // The checksums tell the ages that no message in a known language does.
  for (const o of player.summary.age_ups) {
    if (o.done_ms && o.ages.length === 1 && !ages.some((a) => a.age === o.ages[0] - 1)) ages.push({ age: o.ages[0] - 1, time: o.done_ms, order: o });
  }
  return ages.sort((a, b) => a.time - b.time);
}

/** Whether a checksum and a message tell of the same completion. */
const same = (done, time) => Math.abs(done - time) <= 500;

/** The name in "X improvement complete." or "X Shipment has arrived.", given the text around it. */
const inside = (text, [before, after]) => (text.length > before.length + after.length && text.startsWith(before) && text.endsWith(after) ? text.slice(before.length, text.length - after.length) : null);
const spaced = (text) => text.replace(/\s+/g, ' ').trim();

/** The table of the game's messages in the language this game was recorded in, or null. */
async function spoken(r) {
  const texts = announcements(r).map((m) => spaced(m.text));
  const fits = Object.entries(lookup.frames).map(([language, f]) => [texts.filter((t) => inside(t, f.done) || inside(t, f.shipped)).length, language]);
  const [count, language] = fits.sort((a, b) => b[0] - a[0])[0] ?? [0];
  return count ? json(`messages/${language}.json`, null) : null;
}

/**
 * Marks research and shipments that the game reported as done, if the checksums did not prove it
 * already. The game tells their owner; research always, a shipment only if its card has a message,
 * normally 40 s after the order.
 */
function confirm(r, player, researches, shipments) {
  const t = lookup.messages;
  if (!t) return;
  const cards = [];
  for (const m of r.said) {
    if (m.to_id !== player.slot_id) continue;
    const text = spaced(m.text), research = t.research[inside(text, t.done)] ?? [], sent = [...t.cards[text] ?? [], ...t.shipments[inside(text, t.shipped)] ?? []];
    // Of several orders, the one that fits the usual time best; the others had no effect.
    if (researches.some((o) => same(o.done, m.time) && research.includes(o.name))) continue;
    const off = (o) => Math.abs(m.time - o.time - (o.takes ?? 30000)), done = researches.filter((o) => !o.done && o.time <= m.time && research.includes(o.name)).sort((a, b) => off(a) - off(b))[0];
    if (done) done.done = m.time; else if (sent.length && !shipments.some((o) => same(o.done, m.time) && sent.includes(o.card))) cards.push([m.time, sent]);
  }
  const open = shipments.filter((o) => !o.cancelled), exact = (o, time) => Math.abs(time - o.time - 40000) <= 300;
  const rest = cards.filter(([time, sent]) => {
    const fit = open.filter((o) => !o.done && o.time <= time && sent.includes(o.card)), o = fit.find((q) => exact(q, time)) ?? fit.at(-1);
    if (o) o.done = time;
    return !o;
  });
  // Without the game's data files in the replay, a card can have the wrong name. Then the message 40 s after the order is right.
  // With them, only a card of an unknown deck gets its name this way.
  for (const [time, sent] of rest) {
    const fit = open.filter((o) => !o.done && exact(o, time) && (!r.exact_cards || /^(federal )?card #/.test(o.card)));
    if (fit.length !== 1) continue;
    // Several civilizations can have a card of this name: take the one from this player's decks.
    const own = sent.filter((c) => c.toLowerCase() in player.card_facts), names = new Set((own.length ? own : sent).map((c) => english('techs', c)));
    if (names.has(fit[0].text)) fit[0].done = time;
    else if (names.size === 1) Object.assign(fit[0], { done: time, text: [...names][0], card: (own[0] ?? sent[0]) });
  }
}

const PICTURED = ['food', 'wood', 'coin', 'xp', 'influence'];

/** The one or two resources in a treasure, with the amounts. */
const resources = (t) => [[t.resource, t.amount], ...[lookup.map.treasures?.[t.name]?.also ?? []].filter((a) => a.length)];

/** What a treasure gives, in words. */
function contents(t) {
  const known = lookup.map.treasures?.[t.name];
  if (t.resource) return resources(t).map(([name, amount]) => `+${Math.round(amount)} ${name === 'xp' ? 'XP' : name}`).join(' ');
  if (known?.units?.length) {
    const count = (unit) => (known.units.length > 1 ? known.units.filter((u) => u === unit).length : Math.max(1, Math.round(t.amount)));
    return [...new Set(known.units)].map((u) => `+${count(u)} ${english('units', u)}`).join(', ');
  }
  const more = `+${Math.round((t.amount - 1) * 100)}%`;
  if (t.reward === 'hitpoints') return `${more} ${t.name === 'ypBuildingHP' ? 'building' : 'explorer'} hitpoints`;
  if (t.reward === 'speed') return `${more} explorer speed`;
  return known?.text ?? (/TradingPost|Capturable/.test(t.name) ? 'Trading Post' : 'Upgrade');
}

/** The same with the game's picture of the resource. */
function gain(t) {
  if (!resources(t).every(([name]) => PICTURED.includes(name))) return contents(t);
  return el('span', { className: 'gain' }, ...resources(t).flatMap(([name, amount], i) => [
    `${i ? ' ' : ''}+${Math.round(amount)}`, el('img', { src: `gui/${name}.webp`, alt: ` ${name === 'xp' ? 'XP' : name}`, title: name === 'xp' ? 'XP' : name })]));
}

/**
 * The parser sees a treasure disappear. A unit held captive stays when it is rescued, so there
 * the game's message tells, together with that player's order to go there.
 */
function rescues(r) {
  const frames = Object.entries(lookup.messages?.rescues ?? {}).map(([text, names]) => [text.split('%s'), names]);
  for (const m of r.said) {
    const text = spaced(m.text);
    for (const [around, names] of frames) {
      const p = r.players.find((q) => spaced(title(q)) === inside(text, around));
      const near = p && r.map.treasures.filter((t) => t.collected_ms === undefined && names.includes(t.name))
        .map((t) => [t, r.treasure_orders.filter((o) => o[2] === t.id && o[1] === p.slot_id && o[0] <= m.time && o[0] > m.time - 60000).at(-1)?.[0]])
        .filter(([, time]) => time !== undefined).sort((a, b) => b[1] - a[1])[0];
      if (near) { Object.assign(near[0], { collected_ms: m.time, collected_by: p.slot_id }); break; }
    }
  }
}

/** Orders about resources that fit nowhere else. */
const OTHER = {
  ransom_confirm: () => 'Ransom explorer', trade_monopoly: () => 'Start Trade Monopoly',
  set_trade_route_resource: (o) => `Trade route: ${o.resource === 'xp' ? 'XP' : /^[a-z]+$/.test(o.resource) ? o.resource : english('units', o.resource ?? 'unknown')}`,
  tribute: (o, r) => { const to = r.players.find((p) => p.slot_id === o.to); return `Tribute ${o.amount} ${o.resource}${to ? ` to ${title(to)}` : ''}`; }, lombard_deposit: (o) => `Deposit ${o.amount} ${o.resource} in Lombard`,
};

/** Why a building was not placed. */
const FAILED = { not_paid: 'not enough resources', blocked: 'site blocked', limit_reached: 'build limit reached', no_socket: 'no free site' };

/** Works out everything the views share, once per replay. */
function prepare(r) {
  r.said = announcements(r);
  r.end = r.duration_seconds * 1000;
  r.confirms = !!lookup.messages || r.players.some((p) => p.summary.researches.some((o) => o.done_ms));
  rescues(r);
  const colors = r.players.map((p) => p.color);
  if (new Set(colors).size === colors.length && colors.every((c) => c >= 1 && c <= 8)) for (const p of r.players) p.hue = p.color;
  r.players.sort((a, b) => a.team_id - b.team_id || a.slot_id - b.slot_id);
  for (const p of r.players) {
    const s = p.summary;
    // From the starting state, because a game resumed from a save starts in a later age than the settings say.
    p.firstAge = p.starting_age ? p.starting_age - 1 : r.resumed_at_ms ? null : Math.min(r.settings.starting_age_id ?? 0, 4);
    p.ages = agesReached(r, p).filter((a) => a.age > (p.firstAge ?? -1));
    p.units = p.build_order.filter((o) => o.action === 'train').map((o) => ({ time: o.time, name: o.name, text: english('units', o.name), count: o.count ?? 1 }));
    p.buildings = p.build_order.filter((o) => o.action === 'build').map((o) => ({ time: o.time, name: o.name, text: english('units', o.name), count: 1, placed: o.placed, cancelled: o.placed === false, failed: o.placed === false ? FAILED[o.build_result] ?? 'not placed' : null, done: o.finished_ms }));
    p.cards = s.shipments.map((o) => {
      const place = String(o.card).match(/^(federal )?card #(\d+)$/);
      return { time: o.time, card: o.card, text: place ? `Unknown ${place[1] ?? ''}card` : english('techs', o.card), cancelled: o.cancelled && !o.done_ms, done: o.done_ms };
    });
    const isAge = new Set(s.age_ups.map((a) => a.tech_name));
    p.ageOrders = s.age_ups.map((o) => ({ time: o.time, name: o.tech_name, text: english('techs', o.tech_name), done: p.ages.find((a) => a.order === o)?.time ?? o.done_ms }));
    const techs = new Map();
    for (const o of s.researches) {
      if (isAge.has(o.tech_name)) continue;
      const list = techs.get(o.tech_name) ?? [], last = list.at(-1);
      if (!list.length) techs.set(o.tech_name, list);
      if (last && o.time - last.until < 5000 && !(last.done && o.done_ms)) Object.assign(last, { until: o.time, done: last.done ?? o.done_ms });
      else list.push({ time: o.time, until: o.time, name: o.tech_name, text: english('techs', o.tech_name), takes: o.research_ms, done: o.done_ms });
    }
    p.techs = [...techs.values()].flat();
    // A revolution that leads to no age has its own message, as research has.
    confirm(r, p, [...p.techs, ...p.ageOrders.filter((o) => !o.done)], p.cards);
    // Orders that had no effect are left out if another was carried out; if none is known to be, the first counts.
    p.techs = [...techs.values()].flatMap((list) => (list.some((o) => o.done) ? list.filter((o) => o.done) : list.slice(0, 1)));
    p.trades = s.market_trades.map((o) => ({ time: o.time, text: `${o.action === 'buy' ? 'Buy' : 'Sell'} ${o.amount} ${o.resource}` }));
    p.trades.push(...s.livestock_sales.map((o) => ({ time: o.time, text: `Sell livestock for ${o.resource}`, livestock: true })));
    p.others = s.other_orders.map((o) => ({ time: o.time, text: OTHER[o.order]?.(o, r) ?? o.order, count: 1, sure: o.order === 'ransom_confirm' }));
    p.called = s.called_units.map((o) => ({ time: o.time, name: o.name, text: english('units', o.name), sure: true }));
    // Units that a checksum proves to have come out of a building. Many others are missing. Which order they belong to is not known.
    p.made = p.production.filter((o) => o.source !== 'shipment').map((o) => ({ time: o.time_ms, name: o.unit, text: english('units', o.unit), count: o.count, sure: true, source: o.source }));
    p.treasures = r.map.treasures.filter((t) => t.collected_by === p.slot_id).map((t) => ({
      time: t.collected_ms, text: contents(t), treasure: t, contested: t.contested,
    }));
    p.commandCount = total(Object.values(p.commands));
    p.controlGroups = p.commands.control_group ?? 0;
    p.steps = [
      ...p.units.map((o) => ({ ...o, kind: 'Unit' })), ...p.buildings.map((o) => ({ ...o, kind: 'Building' })),
      ...p.techs.map((o) => ({ ...o, kind: 'Research' })), ...p.cards.map((o) => ({ ...o, kind: 'Shipment' })),
      ...p.ageOrders.map((o) => ({ ...o, kind: 'Age-up' })), ...p.trades.map((o) => ({ ...o, kind: 'Market', count: 1 })),
      ...p.others.map((o) => ({ ...o, kind: 'Other' })), ...p.called.map((o) => ({ ...o, kind: 'Called up' })), ...p.made.map((o) => ({ ...o, kind: 'Trained' })), ...p.treasures.map((o) => ({ ...o, kind: 'Treasure' })),
    ].sort((a, b) => a.time - b.time);
  }
  r.events = events(r);
  return r;
}

function events(r) {
  const list = [], seen = new Set(), by = new Map(r.players.map((p) => [p.slot_id, p]));
  for (const p of r.players) {
    const merged = [];
    for (const o of p.steps) {
      const last = merged.at(-1);
      if (o.count && last?.kind === o.kind && last.text === o.text && last.placed === o.placed && last.failed === o.failed && last.source === o.source && !last.done && !o.done && o.time - last.until < 2000) { last.count += o.count; last.until = o.time; } else merged.push({ ...o, until: o.time });
    }
    for (const o of merged) list.push(o.kind === 'Treasure' ? { time: o.time, player: p, kind: o.kind, text: o.text, treasure: o.treasure, basis: o.contested ? 'Contested' : '' }
      : { time: o.time, player: p, kind: o.source === 'free' ? 'Free unit' : o.source === 'unclear' ? 'Trained or free' : o.sure && o.kind !== 'Other' ? o.kind : `${o.kind} order`, text: o.count > 1 ? `${o.text}, ${o.count}${o.sure ? '' : ' orders'}` : o.text, basis: o.sure ? '' : o.placed || (o.kind === 'Building' && o.done) ? `Placed${o.done ? `, finished ${clock(o.done)}` : ''}` : o.failed ? o.failed[0].toUpperCase() + o.failed.slice(1) : o.cancelled ? 'Cancelled' : o.done ? `${o.kind === 'Shipment' ? 'Arrived' : 'Done'} ${clock(o.done)}` : 'Order only' });
    if (p.resigned) list.push({ time: p.resign_time, player: p, kind: 'Resign', text: p.dropped_out ? 'Left the game' : 'Resigned', basis: '' });
  }
  for (const o of r.trade_income) list.push({ time: o.time_ms, player: by.get(o.player_slot_id), kind: 'Trade route', text: `+${Math.round(o.amount)} ${o.resource === 'xp' ? 'XP' : o.resource}`, basis: '' });
  for (const f of r.fights) list.push({ time: f.start, player: null, kind: 'Fight', text: `Until ${clock(f.end)}: ${f.sides.filter((s) => s.lost).map((s) => `${title(by.get(s.slot_id))} lost at least ${s.lost}`).join(', ')}`, basis: '' });
  for (const m of r.said) {
    const text = spaced(m.text), t = lookup.messages;
    const personal = /^Your? /.test(text) || (t && (inside(text, t.done) || inside(text, t.shipped) || t.cards[text])), id = `${m.time}|${m.text}|${personal ? m.to_id : ''}`;
    if (seen.has(id)) continue; // stored once per player who sees it
    seen.add(id);
    list.push({ time: m.time, player: personal ? by.get(m.to_id) : null, kind: 'Game message', text: m.text, basis: '' });
  }
  for (const m of r.chat) {
    const id = `${m.time}|${m.from_id}|${m.message}`;
    if (!m.from_id || !m.time || !m.message || seen.has(id)) continue;
    seen.add(id);
    const flare = FLARE.test(m.message);
    list.push({ time: m.time, player: by.get(m.from_id), kind: flare ? 'Map flare' : 'Chat', text: flare ? 'Flared the map' : plain(m.message), basis: '' });
  }
  return list.sort((a, b) => a.time - b.time);
}

// ---- overview ---------------------------------------------------------------

/** The English name, made from that of the map's file. The recorded name is in the host's language, or that of a list of maps. */
function mapName(s) {
  const file = s.map_file === 'unknown' || /-\d{6,}$/.test(s.map_file) ? '' : s.map_file, known = { euBalkans: 'Balkan Mountains', euKarelian: 'Karelian Lakes' }; // a number at the end: made by a player
  return known[file] ?? ((file || s.map_name || s.map_set.replace(/\.xs$/i, '')).replace(/^(eu|af)(?=[A-Z])/, '').replace(/Dry$/, '').replace(/([a-z])([A-Z])/g, '$1 $2').replace(/(^| )[a-z]/g, (c) => c.toUpperCase()) || 'Unknown');
}

function facts(r) {
  const s = r.settings, map = mapName(s);
  const list = [], fact = (name, value) => { if (value || value === 0) list.push([name, String(value)]); };
  const teams = new Map();
  for (const p of r.players) teams.set(p.team_id, (teams.get(p.team_id) ?? 0) + 1);
  const winners = r.players.filter((p) => won(r, p));
  list.push([winners.length > 1 ? 'Winners' : 'Winner', winners.length ? el('span', { className: 'winner' }, ...winners.map(label)) : 'Not recorded']);
  fact('Map', map);
  fact('Format', teams.size > 1 ? [...teams.values()].join('v') : `${r.players.length} players`);
  fact('Length', clock(r.end));
  fact('Game', plain(s.game_name));
  fact('Speed', s.game_speed);
  fact('Starting age', s.starting_age);
  if (s.ending_age_id !== 4) fact('Last age', s.ending_age);
  if (s.treaty_minutes) fact('Treaty', `${s.treaty_minutes} min`);
  if (r.players.some((p) => p.ai)) fact('AI difficulty', s.difficulty);
  if (r.resumed_at_ms) fact('Resumed from a save at', clock(r.resumed_at_ms));
  fact('Game build', r.build);
  return panel('Match', '', el('dl', { className: 'facts' }, ...list.map(([name, value]) => el('div', {}, el('dt', {}, name), el('dd', {}, value)))));
}

const won = (r, p) => Boolean(r.winner && (r.winner.slot_id === p.slot_id || (r.winner.team_id != null && r.winner.team_id === p.team_id)));

function result(r, p) {
  if (p.resigned) return `${p.dropped_out ? 'Left' : 'Resigned'} ${clock(p.resign_time)}`;
  return r.winner ? (won(r, p) ? 'Won' : 'Lost') : 'Not recorded';
}

function players(r) {
  const minutes = r.duration_seconds / 60, rate = (n) => (minutes ? (n / minutes).toFixed(0) : ''), teams = r.players.length > 2;
  const group = (text, span, css = 'edge') => el('th', { colSpan: span, className: css }, text);
  const heads = ['Player', ...(teams ? ['Team'] : []), 'Civilization', ...(teams ? [] : [['HC level', 'n']]), 'Result', ['II', 'n edge'], ['III', 'n'], ['IV', 'n'], ['V', 'n'], ...(r.confirms ? [['Research', 'n edge']] : []),
    [withTip(el('span', { tabIndex: 0 }, 'Commands/min'), 'Commands/min', 'Without control groups'), r.confirms ? 'n' : 'n edge'], ['Units lost', 'n']];
  const rows = r.players.map((p) => row([
    el('span', {}, label(p), p.clan ? el('span', { className: 'muted' }, ` [${plain(p.clan)}]`) : null, p.ai ? el('span', { className: 'muted' }, ' AI') : null),
    ...(teams ? [p.team_id > 0 ? String(p.team_id) : ''] : []), p.civ, ...(teams ? [] : [[p.home_city_level && p.home_city_level < 1000 ? String(p.home_city_level) : '', 'n']]), won(r, p) ? el('span', { className: 'won' }, 'Won') : result(r, p),
    ...[1, 2, 3, 4].map((age) => { const a = p.ages.find((x) => x.age === age); return [a ? clock(a.time) : '–', age === 1 ? 'n edge' : 'n']; }),
    ...(r.confirms ? [[String(p.techs.filter((t) => t.done).length), 'n edge']] : []), [rate(p.commandCount - p.controlGroups), r.confirms ? 'n' : 'n edge'], [r.lost[p.slot_id] ? `≥ ${r.lost[p.slot_id]}` : '–', 'n'],
  ]));
  return panel('Players', '', el('div', { className: 'scroll wide' }, el('table', {},
    el('thead', {}, el('tr', { className: 'group' }, group('', 4, ''), group('Age reached', 4), group('Activity', r.confirms ? 3 : 2)), row(heads, 'th')),
    el('tbody', {}, ...rows))));
}

const MILITARY = new Set('Barracks Stable ArtilleryDepot Blockhouse FortFrontier WarHut Corral NoblesHut ypCaravanserai ypStableJapanese ypWarAcademy ypBarracksJapanese YPBarracksIndian ypCastle deKallanka deIncaStronghold deWarCamp deCommandery dePalace deHospital'.split(' '));

/** Whether the game can be compared with others: 1v1 under the usual rules. */
function comparable(r) {
  const s = r.settings, [a, b] = r.players;
  return r.players.length === 2 && a.team_id !== b.team_id && !r.resumed_at_ms && !s.treaty_minutes && s.ending_age_id === 4 && s.game_speed_id === 1 && !s.game_type
    && s.map_resources === 1 && !s.koth && !s.allow_cheats && +r.build >= 208935 && r.players.every((p) => !p.ai && p.firstAge === 0 && p.usual_start);
}

/** Each player's times next to the middle half of other games with that civilization (timings.json, in seconds). */
function timings(r) {
  const { games, civs } = lookup.timings;
  if (!comparable(r) || !r.players.some((p) => civs[p.civ])) return null;
  const reached = (p, age) => p.ages.find((a) => a.age === age)?.time, first = (p) => p.buildings.find((o) => MILITARY.has(o.name) && !o.cancelled);
  const pair = (time, usual) => {
    const [from, , to] = usual ?? [], ms = time && Math.floor(time / 1000);
    const range = !from ? '–' : to ? `${clock(from * 1000)} – ${clock(to * 1000)}` : `after ${clock(from * 1000)}`;
    return [[time ? el('span', {}, clock(time), from && ms < from ? el('span', { className: 'muted' }, ' early') : to && ms > to ? el('span', { className: 'muted' }, ' late') : null) : '–', 'n edge'], [el('span', { className: 'muted' }, range), 'n']];
  };
  const rows = r.players.map((p) => {
    const b = first(p), usual = civs[p.civ];
    return row([label(p), p.civ, ...pair(reached(p, 1), usual?.II), ...pair(reached(p, 2), usual?.III), ...pair(b?.placed ? b.time : null, usual?.military)]);
  });
  const group = (text) => el('th', { colSpan: 2, className: 'edge' }, text);
  return panel('Timings', '', el('div', { className: 'scroll wide' }, el('table', {},
    el('thead', {}, el('tr', { className: 'group' }, el('th', { colSpan: 2 }), group('Age II'), group('Age III'), group('First military building')),
      row(['Player', 'Civilization', ...[0, 1, 2].flatMap(() => [['Time', 'n edge'], ['Usual', 'n']])], 'th')), el('tbody', {}, ...rows))),
  info('Comparison', `The usual times are those of the middle half of players with the same civilization, in ${games} standard 1v1 games shared on ESO Community.`,
    'Those games were played between November 2023 and April 2026, so later patches may differ.', 'Players who never reached an age count as later than everyone who did.', 'In these games, being early did not clearly go together with winning.',
    'A military building counts from when it was placed.'));
}

function timeline(r) {
  const at = (ms) => `${(ms / r.end) * 100}%`;
  const lanes = r.players.map((p) => {
    const starts = [{ time: 0, age: p.firstAge }, ...p.ages];
    return el('div', { className: 'lane', style: paint(p) }, el('h3', {}, key(p), title(p)), el('div', { className: 'track' },
      ...starts.map((s, i) => {
        const age = s.age == null ? 'Age not known' : AGES[s.age], next = starts[i + 1]?.time ?? r.end;
        const seg = el('div', { className: 'seg', style: `left:${at(s.time)};width:${at(next - s.time)};background:color-mix(in srgb,var(--bright) ${10 + 9 * i}%,#fff)` }, age, i ? el('span', {}, ` ${clock(s.time)}`) : null);
        return withTip(seg, s.age == null ? age : `Age ${age}`, i ? `Reached ${clock(s.time)}` : 'From the start', ...(s.order ? [`${english('techs', s.order.tech_name)}, ordered ${clock(s.order.time)}`] : []));
      }),
      ...p.ages.filter((a) => a.order).map((a) => withTip(el('div', { className: 'wait', style: `left:${at(a.order.time)};width:${at(a.time - a.order.time)}` }),
        `Advancing to ${AGES[a.age]}`, `${english('techs', a.order.tech_name)}`, `Ordered ${clock(a.order.time)}, reached ${clock(a.time)}`)),
      ...p.cards.map((c) => withTip(el('button', { className: `card ${c.cancelled ? 'gone' : c.done ? 'done' : ''}`, style: `left:${at(c.time)}`, ariaLabel: `${c.text}, ${clock(c.time)}` }),
        c.text, `Ordered ${clock(c.time)}`, c.cancelled ? 'Cancelled' : c.done ? `Arrived ${clock(c.done)}` : 'The replay does not show whether it arrived'))));
  });
  const minutes = r.end / 60000, step = [1, 2, 5, 10, 20, 30, 60].find((n) => minutes / n <= (innerWidth < 700 ? 6 : 16)) ?? 120;
  const axis = el('div', { className: 'axis' });
  for (let m = 0; m < minutes; m += step) axis.append(el('span', { style: `left:${at(m * 60000)}` }, `${m}:00`));
  const mark = (css, text) => el('span', {}, el('i', { className: css }), text);
  return panel('Ages and shipments', '', body(...lanes, el('div', { className: 'lane', style: 'margin:0' }, el('span', {}), axis)),
    el('div', { className: 'legend' }, mark('done', 'Shipment arrived'), mark('', 'Shipment ordered'), mark('gone', 'Shipment cancelled'), mark('hatch', 'Advancing to the next age')));
}

const LOSSES = ['Limitations', 'A unit counts as lost when the game removes it from its control group, or when it is missing from its group’s next order, and it never appears again.',
  'The numbers are minimums, because units without a control group often leave no trace.', 'In a test with 296 games, about 1 in 150 units counted as lost was still alive.'];

function fights(r) {
  if (!r.fights.length) return null;
  if (r.players.length > 3) { // a column per player would be too wide
    const by = new Map(r.players.map((p) => [p.slot_id, p]));
    const rows = r.fights.map((f) => row([[`${clock(f.start)} – ${clock(f.end)}`, 'n t'],
      [el('div', { className: 'sides' }, ...f.sides.filter((s) => s.lost && by.has(s.slot_id)).map((s) => el('span', {}, label(by.get(s.slot_id)), ` ≥ ${s.lost}`))), 'edge'],
      [el('button', { className: 'link', onclick: () => r.showMap(f.start) }, 'Show on map'), 'edge n']]));
    return panel('Fights', '', el('div', { className: 'scroll tall', tabIndex: 0 }, el('table', {}, el('thead', {}, row([['Time', 'n'], ['Units lost', 'edge'], ['', 'edge']], 'th')), el('tbody', {}, ...rows))), info(...LOSSES));
  }
  const rows = r.fights.map((f) => row([[`${clock(f.start)} – ${clock(f.end)}`, 'n t'],
    ...r.players.map((p) => {
      const side = f.sides.find((s) => s.slot_id === p.slot_id);
      return [side?.lost ? el('span', {}, `≥ ${side.lost}`, side.lost_villagers ? el('span', { className: 'muted' }, `, including ${side.lost_villagers} ${side.lost_villagers === 1 ? 'villager' : 'villagers'}`) : null) : '–', 'edge'];
    }), [el('button', { className: 'link', onclick: () => r.showMap(f.start) }, 'Show on map'), 'edge']]));
  return panel('Fights', '', el('div', { className: 'scroll tall wide', tabIndex: 0 }, el('table', {},
    el('thead', {}, el('tr', { className: 'group' }, el('th', {}), el('th', { colSpan: r.players.length, className: 'edge' }, 'Units lost'), el('th', { className: 'edge' })),
      row([['Time', 'n'], ...r.players.map((p) => [label(p), 'edge']), ['', 'edge']], 'th')), el('tbody', {}, ...rows))), info(...LOSSES));
}

/** series: [{ player, values }], one value per minute mark. */
function chart(heading, note, series, when, W = 580) {
  const count = Math.max(...series.map((s) => s.values.length)), H = 210, left = 36, right = 10, top = 10, bottom = 24;
  const max = Math.max(5, ...series.flatMap((s) => s.values));
  const step = [1, 2, 5, 10, 20, 25, 50, 100, 200, 500, 1000].find((s) => max / s <= 5) ?? 2000, high = Math.ceil(max / step) * step;
  const x = (i) => left + (count < 2 ? 0 : (i / (count - 1)) * (W - left - right)), y = (v) => top + (1 - v / high) * (H - top - bottom);
  const plot = svg('svg', { class: 'chart', viewBox: `0 0 ${W} ${H}`, role: 'img', tabindex: 0, 'aria-label': `${heading}. The values are in the table below the charts.` });
  for (let v = 0; v <= high; v += step) plot.append(svg('line', { class: 'grid', x1: left, x2: W - right, y1: y(v), y2: y(v) }), svg('text', { x: left - 6, y: y(v) + 4, 'text-anchor': 'end' }, String(v)));
  const every = [1, 2, 5, 10, 20, 30, 60].find((n) => count / n <= W / 44) ?? 120;
  for (let i = 0; i < count; i += every) plot.append(svg('text', { x: x(i), y: H - 4, 'text-anchor': 'middle' }, String(i)));
  for (const s of series) plot.append(svg('polyline', { class: 'series', style: `stroke:var(--p${hue(s.player)})`, points: s.values.map((v, i) => `${x(i)},${y(v)}`).join(' ') }));
  const hair = svg('line', { y1: top, y2: H - bottom, visibility: 'hidden', style: 'stroke:var(--muted)' });
  plot.append(hair);
  let at = 0;
  const show = (i, px, py) => {
    at = Math.min(count - 1, Math.max(0, i));
    hair.setAttribute('x1', x(at)); hair.setAttribute('x2', x(at)); hair.setAttribute('visibility', 'visible');
    tip(px, py, el('span', { className: 'muted' }, when(at)), ...series.map((s) => el('span', {}, key(s.player), el('b', {}, String(s.values[at] ?? 0)), ` ${title(s.player)}`)));
  };
  plot.onpointermove = (e) => {
    const box = plot.getBoundingClientRect();
    show(Math.round((((e.clientX - box.left) / box.width) * W - left) / (W - left - right) * (count - 1)), e.clientX, e.clientY);
  };
  plot.onpointerleave = plot.onblur = () => { untip(); hair.setAttribute('visibility', 'hidden'); };
  plot.onkeydown = (e) => {
    const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!move) return;
    e.preventDefault();
    const box = plot.getBoundingClientRect(), next = Math.min(count - 1, Math.max(0, $('tip').hidden ? 0 : at + move));
    show(next, box.left + (x(next) / W) * box.width, box.top + 10);
  };
  return panel(heading, note, body(plot), series.length > 2 && el('div', { className: 'legend' }, ...series.map((s) => label(s.player))));
}

function charts(r) {
  const minutes = Math.max(1, Math.floor(r.duration_seconds / 60));
  const make = (values) => r.players.map((player) => ({ player, values: values(player) }));
  const commands = make((p) => p.commands_per_minute.slice(0, minutes));
  const research = make((p) => Array.from({ length: minutes + 1 }, (_, i) => p.techs.filter((t) => t.done && t.done < i * 60000).length));
  const group = (text) => el('th', { colSpan: r.players.length, className: 'edge' }, text);
  const cells = (series, i) => series.map((s, n) => [i < s.values.length ? String(s.values[i]) : '', n ? 'n' : 'n edge']);
  return [
    el('div', { className: r.confirms ? 'two' : '' },
      chart('Commands per minute', 'Without control groups', commands, (i) => `${i}:00 to ${i + 1}:00`, innerWidth < 700 ? 360 : r.confirms ? 580 : 1190),
      r.confirms ? chart('Research completed', 'Running total, without age-ups', research, (i) => `By ${i}:00`, innerWidth < 700 ? 360 : 580) : null),
    el('section', { className: 'panel' }, el('details', {}, el('summary', {}, 'Chart values by minute'), el('div', { className: 'scroll tall' }, el('table', {},
      el('thead', {}, el('tr', { className: 'group' }, el('th', {}), group('Commands'), r.confirms ? group('Research completed') : null),
        row(['Minute', ...(r.confirms ? [0, 1] : [0]).flatMap(() => r.players.map((p, n) => [label(p), n ? 'n' : 'n edge']))], 'th')),
      el('tbody', {}, ...Array.from({ length: minutes + 1 }, (_, i) => row([String(i), ...cells(commands, i), ...(r.confirms ? cells(research, i) : [])]))))))),
  ];
}

const COMMANDS = {
  move: 'Move or target', control_group: 'Control group', train: 'Train or ship', train_build: 'Place building', research: 'Research', set_gather_point: 'Set gather point',
  ai_chat: 'AI chat or request to an AI', pay_foundation: 'Pay for foundation', toggle_garrison_mode: 'Garrison mode on or off', lombard_deposit: 'Lombard deposit', trade_monopoly: 'Start Trade Monopoly',
  set_stance: 'Set stance', market_trade: 'Market trade', cancel: 'Cancel or eject', production_queue: 'Production queue', ability: 'Use ability', garrison: 'Garrison', delete: 'Delete', stop: 'Stop', build_tp_socket: 'Build Trading Post at a site', chaos_ability_tokens: 'Chaos ability', triggered_spawn: 'Deploy unit',
};

function commandTable(r) {
  const kinds = [...new Set(r.players.flatMap((p) => Object.keys(p.commands)))].sort((a, b) => total(r.players.map((p) => p.commands[b] ?? 0)) - total(r.players.map((p) => p.commands[a] ?? 0)));
  const readable = (k) => COMMANDS[k] ?? (k[0].toUpperCase() + k.slice(1)).replace(/_/g, ' ');
  return el('section', { className: 'panel' }, el('details', {}, el('summary', {}, 'Commands by type'), table(['Command', ...r.players.map((p) => [label(p), 'n'])],
    [...kinds.map((k) => row([readable(k), ...r.players.map((p) => [String(p.commands[k] ?? 0), 'n'])])), row(['Total', ...r.players.map((p) => [String(p.commandCount), 'n'])], 'td', 'agerow')])));
}

/** The start of the build orders, next to the match on wide screens. With more than two players there is room for one at a time. */
function preview(r) {
  const holder = el('div', { className: 'scroll tall', tabIndex: 0 });
  const show = (shown) => { holder.replaceChildren(orderTable(r, shown, 5, () => true)); holder.scrollTop = 0; };
  const who = r.players.length > 2 && el('select', { ariaLabel: 'Player', onchange: (e) => show([r.players[e.target.value]]) }, ...r.players.map((p, i) => el('option', { value: i }, title(p))));
  show(who ? [r.players[0]] : r.players);
  const box = panel('Build orders', '', holder, el('span', { className: 'muted' }, 'First 5 minutes'), who || null, el('button', { className: 'link', type: 'button', onclick: r.showOrders }, 'Full build orders'));
  box.classList.add('preview');
  return box;
}

const overview = (r) => [el('div', { className: 'first' }, facts(r), preview(r)), players(r), timings(r), timeline(r), fights(r), ...charts(r), commandTable(r)].filter(Boolean);

// ---- build orders -----------------------------------------------------------

/** [image address, age, amount, limit] of a card. The numbers are those of the build the game was played on. */
function cardOf(p, card) {
  const key = card.toLowerCase(), [image] = lookup.cards.civs[p.civ]?.[key] ?? lookup.cards.cards[key] ?? [], small = lookup.icons.techs?.[card], facts = p.card_facts[key];
  return [image ? `cards/${image}.webp` : small ? `icons/${small}.webp` : '', facts?.age, facts?.amount, facts?.limit];
}

/** A player's decks as the home city shows them: by age, with the real card art. The deck of this game comes first, with the orders on it. */
function decks(p) {
  const sent = p.cards.filter((c) => !c.cancelled), sequence = [...new Set(sent.map((c) => c.card))];
  const tile = (card, used) => {
    const [image, age, amount, limit] = cardOf(p, card), text = english('techs', card);
    const orders = used ? sent.filter((c) => c.card === card) : [], times = orders.map((c) => clock(c.time)).join(', '), place = sequence.indexOf(card) + 1;
    const node = el('div', { className: used && !orders.length ? 'tile unsent' : 'tile', tabIndex: 0, role: 'img', ariaLabel: used ? `${text}, ${times ? `card ${place}, ordered ${times}` : 'not ordered'}` : text },
      el('div', { className: 'art' }, image ? el('img', { src: image, alt: '', loading: 'lazy', width: 56, height: 56 }) : el('span', {}, text), amount ? el('b', {}, String(amount)) : null, limit === -1 ? el('i', {}, '∞') : limit > 1 ? el('i', {}, `${limit}×`) : null,
        orders.length ? el('em', {}, String(place)) : null),
      orders.length ? el('span', {}, clock(orders[0].time) + (orders.length > 1 ? ` +${orders.length - 1}` : '')) : null);
    return { age, node: withTip(node, text, limit === -1 ? 'Can be sent without limit' : limit > 1 ? `Can be sent ${limit} times` : null, used ? (times ? `Card ${place}, ordered ${times}` : 'Not ordered') : null, ...orders.filter((c) => c.done).map((c) => `Arrived ${clock(c.done)}`)) };
  };
  const line = (name, list) => (list.length ? el('div', { className: 'deckrow' }, el('span', { className: 'muted' }, name), el('div', {}, ...list.map((c) => c.node))) : null);
  const list = p.decks.filter((d) => d.cards.length).sort((a, b) => b.used - a.used), used = list[0]?.used ? list[0] : null;
  const note = el('p', {}), holder = body();
  const show = (d) => {
    const own = d === used, cards = (d?.cards ?? []).map((c) => tile(c, own && d)), known = new Set(d?.cards);
    const others = own ? sequence.filter((c) => !known.has(c)).map((c) => tile(c, true)) : [];
    note.textContent = !d ? (menu ? '' : 'Deck') : own ? `${cards.length - cards.filter((c) => c.node.classList.contains('unsent')).length} of ${cards.length} cards ordered` : `${cards.length} cards${used ? ', not used in this game' : ''}`;
    holder.replaceChildren(...[d ? null : el('p', { className: 'muted' }, 'This replay does not show which deck was used.'),
      ...AGES.map((name, age) => line(name, cards.filter((c) => c.age === age))), line('?', cards.filter((c) => c.age == null)), line(d ? 'Added' : 'Sent', others)].filter(Boolean));
  };
  const options = used ? list : [null, ...list];
  const menu = options.length > 1 ? el('select', { ariaLabel: `Decks of ${title(p)}`, onchange: (e) => show(options[e.target.value]) },
    ...options.map((d, i) => el('option', { value: i }, !d ? 'Deck not known' : `${plain(d.name) || `Deck ${i + 1}`}${d === used ? ' (used)' : ''}`))) : null;
  show(options[0]);
  return el('section', { className: 'panel' }, el('header', {}, el('h2', {}, label(p)), menu ?? (used ? el('span', {}, plain(used.name)) : null), note), holder);
}

/** The picture of what was ordered, or an empty cell. Trades have none. */
function icon(p, o) {
  if (o.kind === 'Treasure') return el('img', { src: 'gui/treasure.webp', alt: '', width: 26, height: 26 });
  const card = o.card && cardOf(p, o.card)[0], small = lookup.icons[o.kind === 'Unit' || o.kind === 'Building' || o.kind === 'Called up' || o.kind === 'Trained' ? 'units' : 'techs']?.[o.name];
  return card || small ? el('img', { src: card || `icons/${small}.webp`, alt: '', loading: 'lazy', width: 26, height: 26 }) : el('span', {});
}

/** What a player already had when a saved game was resumed. */
function owned(r, p) {
  const list = new Map();
  for (const o of r.map.objects) {
    if (o.owner !== p.slot_id || o.name === 'HomeCityWaterSpawnFlag' || !lookup.icons.units?.[o.name]) continue;
    const text = english('units', o.name), known = list.get(text);
    if (known) known.count += 1; else list.set(text, { kind: 'Unit', name: o.name, text, count: 1 });
  }
  return [...list.values()].sort((a, b) => b.count - a.count).map((o) => el('div', { className: 'line' }, el('span', { className: 't' }), icon(p, o),
    el('span', {}, o.text, o.count > 1 ? el('span', { className: 'muted' }, `, ${o.count}x`) : null)));
}

/** Units that were not, or not certainly, trained. */
const MADE = { free: 'free', unclear: 'trained or free' };

/** Build orders side by side, by minute, up to minute `limit`. `wanted` picks the kinds of entries. */
function orderTable(r, shown, limit, wanted) {
  const group = (o) => (o.kind === 'Unit' || o.kind === 'Trained' ? (VILLAGER.test(o.name) ? 'Villager' : 'Unit') : o.kind);
  const line = (p) => (o) => (o.reached ? el('div', { className: 'line agerow reached' }, el('span', {}, clock(o.time)), el('span', {}), el('span', {}, `${o.text} reached`)) : order(p, o));
  /** Whether it is known that this happened, and by whom. */
  const certain = (o) => Boolean(o.sure || o.placed || o.done || o.cancelled || (o.treasure && !o.contested));
  const doubt = { Unit: 'whether the unit was trained', Building: 'whether the building was placed', Research: 'whether it was finished', 'Age-up': 'whether it was finished', Shipment: 'whether it arrived', Market: 'whether the trade went through', Other: 'whether it succeeded' }, sale = 'whether the animal was sold';
  const name = (o) => {
    const node = el('span', { className: o.cancelled ? 'off' : certain(o) ? '' : 'doubt' }, o.treasure ? gain(o.treasure) : o.text);
    if (certain(o)) return node;
    withTip(node, o.contested ? 'Contested' : 'Not certain', o.contested ? (r.players.length > 2 ? 'Several players went for this treasure within 5 seconds of each other. Another of them may have collected it.' : 'Both players went for this treasure within 5 seconds of each other. The other one may have collected it.') : `The replay records the order, but not ${o.livestock ? sale : doubt[o.kind]}.`);
    node.onclick = node.onfocus;
    return node;
  };
  const order = (p, o) => el('div', { className: `line${o.kind === 'Age-up' ? ' agerow' : ''}` }, el('span', { className: 't' }, clock(o.time)), icon(p, o),
    el('span', {}, name(o), o.count > 1 && o.kind !== 'Trained' ? el('span', { className: 'muted' }, `, ${o.count}x`) : null,
      o.cancelled ? el('span', { className: 'muted' }, ` ${o.failed ?? 'cancelled'}`) : null, ' ', o.done ? el('span', { className: 'finish' }, `${{ Shipment: 'arrived', Building: 'finished' }[o.kind] ?? 'done'} ${clock(o.done)}`) : null,
      o.kind === 'Trained' ? el('span', { className: 'finish' }, `${o.count} ${MADE[o.source] ?? 'trained'}`) : null,
      o.contested ? el('span', { className: 'muted' }, ', contested') : null, ' ',
      o.kind === 'Unit' || o.kind === 'Building' || o.kind === 'Trained' ? null : el('span', { className: 'kind' }, o.kind)));
  const minutes = Math.min(limit, Math.ceil(r.end / 60000)), rows = [];
  const cells = shown.map((p) => {
    const byMinute = Array.from({ length: minutes }, () => []);
    const reached = p.ages.map((a) => ({ time: a.time, kind: 'Age-up', text: `Age ${AGES[a.age]}`, reached: true }));
    for (const o of [...p.steps, ...reached].sort((a, b) => a.time - b.time)) {
      const slot = byMinute[Math.floor(o.time / 60000)], last = slot?.findLast((e) => e.kind !== 'Trained');
      if (!slot || !wanted(group(o))) continue;
      const out = o.kind === 'Trained' && slot.find((e) => e.kind === o.kind && e.text === o.text && e.source === o.source);
      if (out) out.count += o.count;
      else if (last && last.kind === o.kind && last.text === o.text && last.placed === o.placed && last.failed === o.failed && !last.done && !o.done && o.count && o.kind !== 'Trained') last.count += o.count; else slot.push({ ...o });
    }
    return byMinute;
  });
  if (r.resumed_at_ms) rows.push(row([['Start', 't'], ...shown.map((p) => el('div', {}, ...owned(r, p)))]));
  for (let m = 0; m < minutes; m++) if (cells.some((c) => c[m].length)) rows.push(row([[`${m}:00`, 't'], ...cells.map((c, i) => el('div', {}, ...c[m].map(line(shown[i]))))]));
  return el('table', { className: 'minutes' },
    el('thead', {}, row(['Minute', ...shown.map((p) => [label(p), 'edge'])], 'th')), el('tbody', {}, ...rows));
}

function buildOrders(r) {
  const kinds = { Villager: 'Villagers', Unit: 'Other units', Building: 'Buildings', Research: 'Research', Shipment: 'Shipments', 'Age-up': 'Age-ups', Market: 'Market', Treasure: 'Treasures', 'Called up': 'Called up', Other: 'Other' }, names = Object.keys(kinds), on = new Set(names), holder = el('div', {});
  let limit = 10;
  let shown = r.players;
  const draw = () => {
    const list = orderTable(r, shown, limit, (group) => on.has(group));
    list.style.minWidth = `${84 + 250 * shown.length}px`;
    holder.replaceChildren(el('div', { className: shown.length > 3 ? 'scroll many' : 'scroll', tabIndex: shown.length > 3 ? 0 : -1 }, list));
  };
  const range = el('select', { ariaLabel: 'Part of the game', onchange: (e) => { limit = Number(e.target.value); draw(); } },
    ...[[5, 'First 5 minutes'], [10, 'First 10 minutes'], [15, 'First 15 minutes'], [1e9, 'Whole game']].map(([v, text]) => el('option', { value: v, selected: v === limit }, text)));
  const teams = [...new Set(r.players.map((p) => p.team_id))], groups = [['All players', r.players],
    ...(teams.length > 1 && teams.length < r.players.length ? teams.map((t) => [`Team ${t}`, r.players.filter((p) => p.team_id === t)]) : []), ...r.players.map((p) => [title(p), [p]])];
  const who = r.players.length > 2 && el('select', { ariaLabel: 'Players', onchange: (e) => { shown = groups[e.target.value][1]; draw(); } }, ...groups.map(([text], i) => el('option', { value: i }, text)));
  const boxes = names.map((k) => el('input', { type: 'checkbox', checked: on.has(k), onchange: (e) => { if (e.target.checked) on.add(k); else on.delete(k); draw(); } }));
  const all = (checked) => el('button', { className: 'button', onclick: () => { boxes.forEach((b, i) => { b.checked = checked; if (checked) on.add(names[i]); else on.delete(names[i]); }); draw(); } }, checked ? 'All' : 'None');
  draw();
  return [panel('Build orders', '', holder,
    info('Limitations', 'For most actions, replays only record attempts, and not whether the action succeeded.',
      'For example, if a player tries to train a Musketeer without enough food, a “Train Musketeer” action is recorded, with no way of distinguishing whether it was successful.',
      '“5x” counts every attempt in that minute, so the real number can be lower.',
      'Entries with a dotted underline are not certain. For all others, we can be certain that they occurred.',
      'For a building, this means that it was placed. If no finish time is shown, it is not known whether it was finished.',
      '“3 trained” counts units that were certainly trained in that minute, the first of them at the time shown. The replay does not show which order they belong to. Others are missing, more of them the later it gets.',
      'A treasure is contested if two players went for it within 5 seconds of each other. It was collected at that time, but possibly by the other one.'),
    el('div', { className: 'controls full' }, range, who || null, ...names.map((k, i) => el('label', {}, boxes[i], kinds[k])), all(true), all(false))),
  el('div', { className: 'section' }, el('h2', {}, 'Decks'), el('p', {}, 'Faded cards were not ordered. The blue number is the order in which cards were first ordered, with the time below.')),
  el('div', { className: 'cols' }, ...r.players.map(decks))];
}

// ---- map --------------------------------------------------------------------

function mapView(r) {
  const { size_x: sx, size_z: sz, terrain: t, treasures, trade_routes: routes } = r.map, objects = r.map.objects.filter((o) => !/^proto_/.test(o.name));
  if (!sx || !sz || !objects.length) return [panel('Map', '', body('This replay has no readable map.'))];
  const css = getComputedStyle(document.documentElement), ink = (name) => css.getPropertyValue(`--${name}`).trim();
  const N = 1240, big = Math.max(sx, sz), unit = big / 480;
  // Turned by 45 degrees, as the game's camera is. Most maps are round.
  const round = !objects.some((o) => (o.owner > 0 || /tree/i.test(o.name)) && Math.hypot(o.x - sx / 2, o.z - sz / 2) > big / 2 + 4);
  const scale = (N - 8) / big / (round ? 1 : Math.SQRT2);
  const layer = () => {
    const canvas = el('canvas', { width: N, height: N }), g = canvas.getContext('2d');
    g.translate(N / 2, N / 2); g.rotate(-Math.PI / 4); g.scale(scale, -scale); g.translate(-sx / 2, -sz / 2);
    return [canvas, g];
  };
  const dot = (g, x, z, size, fill) => { g.beginPath(); g.arc(x, z, size * unit, 0, 7); g.fillStyle = fill; g.fill(); };
  /** Runs `paint` with the map's position (x, z) as the origin, upright, in units of `unit`. */
  const upright = (g, x, z, paint) => { g.save(); g.translate(x, z); g.scale(unit, -unit); g.rotate(Math.PI / 4); paint(); g.restore(); };
  const pictures = new Map();
  /** The picture if it has arrived; the map is drawn again when it does. */
  const picture = (file, then) => {
    let img = pictures.get(file);
    if (!img) {
      pictures.set(file, img = new Image());
      img.onload = then;
      img.src = file;
    }
    return img.complete && img.naturalWidth ? img : null;
  };
  const iconOf = (name) => lookup.icons.units?.[name] && `icons/${lookup.icons.units[name]}.webp`;
  /** A small picture in a frame: round for things of the map, square for the players' buildings. */
  const badge = (g, x, z, size, file, frame, square) => upright(g, x, z, () => {
    const shape = (s) => { g.beginPath(); if (square) g.roundRect(-s, -s, 2 * s, 2 * s, s / 4); else g.arc(0, 0, s, 0, 7); };
    shape(size + 1.4); g.fillStyle = '#fff'; g.fill();
    shape(size + 0.9); g.fillStyle = frame; g.fill();
    const img = file && picture(file, redraw);
    if (img) { shape(size - (square ? 0.3 : 0)); g.clip(); g.drawImage(img, -size, -size, 2 * size, 2 * size); }
  });

  const kindOf = lookup.map.objects, spots = []; // what the pointer can ask about: {x, z, size, lines, from}
  /** Herds and groups of mines or bushes, each as one spot. */
  const groups = [];
  for (const o of objects) {
    const kind = o.owner > 0 ? null : kindOf[o.name] ?? (/^(yp|de)?(Native)?Socket/i.test(o.name) ? 'site' : null);
    if (!kind || kind === 'tree') continue;
    const near = kind !== 'site' && groups.find((s) => s.name === o.name && Math.hypot(s.x - o.x, s.z - o.z) < 14 * unit);
    if (near) near.n++; else groups.push({ name: o.name, kind, x: o.x, z: o.z, n: 1 });
  }
  for (const s of groups) {
    s.icon = iconOf(s.kind === 'site' ? (s.name === 'SocketTradeRoute' ? 'TradingPost' : s.name) : s.name) ?? (s.kind === 'site' ? iconOf('TradingPost') : null);
    const text = s.name === 'SocketTradeRoute' ? 'Trade route site' : english('units', s.name);
    spots.push({ x: s.x, z: s.z, size: 7, from: 0, lines: [s.n > 1 ? `${text}, ${s.n}` : text] });
  }
  for (const s of treasures) {
    spots.push({ x: s.x, z: s.z, size: 7, from: 0, until: s.collected_ms, lines: ['Treasure', contents(s), ...(s.guardians?.length ? [`Guardians: ${s.guardians.length}`] : [])] });
  }

  const [ground, b] = layer();
  const edge = () => { b.beginPath(); if (round) b.arc(sx / 2, sz / 2, big / 2, 0, 7); else b.rect(0, 0, sx, sz); };
  /** Fills the tiles that `on` picks, with soft borders unless `hard`. */
  const cover = (fill, on, hard) => {
    const mask = el('canvas', { width: t.tiles_x, height: t.tiles_z }), m = mask.getContext('2d'), bits = m.createImageData(t.tiles_x, t.tiles_z);
    for (let x = 0; x < t.tiles_x; x++) for (let z = 0; z < t.tiles_z; z++) if (on(x * t.tiles_z + z)) bits.data[4 * (z * t.tiles_x + x) + 3] = 255;
    m.putImageData(bits, 0, 0);
    const [sheet, c] = layer();
    c.imageSmoothingEnabled = !hard;
    c.drawImage(mask, 0, 0, sx, sz);
    c.globalCompositeOperation = 'source-in';
    c.fillStyle = fill;
    c.fillRect(-big, -big, 3 * big, 3 * big);
    b.save(); b.setTransform(1, 0, 0, 1, 0, 0); b.drawImage(sheet, 0, 0); b.restore();
  };
  const paintGround = () => {
    b.save(); b.setTransform(1, 0, 0, 1, 0, 0); b.clearRect(0, 0, N, N); b.restore();
    b.save(); edge(); b.fillStyle = ink('land'); b.fill(); b.clip();
    if (t) {
      const used = new Map();
      for (const i of t.terrain) used.set(i, (used.get(i) ?? 0) + 1);
      const kinds = [...used].sort((p, q) => q[1] - p[1]).map(([i]) => i);
      const fills = new Map(kinds.map((i) => {
        const file = lookup.map.ground[t.terrain_names[i].replaceAll('\\', '/').toLowerCase()], img = file && picture(`ground/${file}.webp`, regroundSoon);
        if (!img) return [i, ink('land')];
        const pattern = b.createPattern(img, 'repeat');
        pattern.setTransform(new DOMMatrix().scale(36 / img.width));
        return [i, pattern];
      }));
      for (const hard of [true, false]) for (const i of kinds) cover(fills.get(i), (n) => t.terrain[n] === i, hard);
      // Light from the upper left, from the height of the ground.
      const relief = el('canvas', { width: t.tiles_x, height: t.tiles_z }), m = relief.getContext('2d'), bits = m.createImageData(t.tiles_x, t.tiles_z);
      const height = (x, z) => t.heights[x * (t.tiles_z + 1) + z] ?? 0;
      for (let x = 0; x < t.tiles_x; x++) for (let z = 0; z < t.tiles_z; z++) {
        const slope = (height(x + 1, z) - height(x, z)) / t.tile_size, at = 4 * (z * t.tiles_x + x);
        bits.data.fill(slope > 0 ? 255 : 0, at, at + 3);
        bits.data[at + 3] = Math.min(110, Math.abs(slope) * 90);
      }
      m.putImageData(bits, 0, 0);
      b.drawImage(relief, 0, 0, sx, sz);
      b.fillStyle = 'rgb(255 255 255 / .16)'; b.fillRect(0, 0, sx, sz);
      for (const w of new Set(t.water)) if (w >= 0) {
        cover('rgb(255 255 255 / .55)', (n) => t.water[n] === w);
        cover(`color-mix(in srgb, ${lookup.map.water[t.water_names[w]] ?? ink('water')} 35%, ${ink('water')})`, (n) => t.water[n] === w);
      }
    }
    b.lineJoin = 'round';
    for (const [width, color, dash] of [[4.4, 'rgb(255 255 255 / .75)', []], [2, '#7a5a36', [5, 3]]]) {
      b.lineWidth = width * unit; b.strokeStyle = color; b.setLineDash(dash.map((d) => d * unit));
      for (const route of routes) { b.beginPath(); route.points.forEach((p, i) => (i ? b.lineTo(...p) : b.moveTo(...p))); b.stroke(); }
    }
    b.setLineDash([]);
    const trees = objects.filter((o) => kindOf[o.name] === 'tree' || /tree/i.test(o.name));
    for (const o of trees) upright(b, o.x, o.z, () => { b.beginPath(); b.ellipse(0.7, 0.9, 2.5, 2.1, 0, 0, 7); b.fillStyle = 'rgb(20 30 15 / .35)'; b.fill(); });
    for (const o of trees) dot(b, o.x, o.z, 2.1, ink('tree'));
    for (const o of trees) upright(b, o.x, o.z, () => { b.beginPath(); b.arc(-0.6, -0.7, 0.9, 0, 7); b.fillStyle = 'rgb(255 255 255 / .28)'; b.fill(); });
    b.restore();
    edge(); b.strokeStyle = '#8d97a5'; b.lineWidth = 1.2 * unit; b.stroke();
  };

  const [canvas, g] = layer();
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Map with the orders of each player at the chosen time');
  const shade = new Map(r.players.map((p) => [p.slot_id, ink(`p${hue(p)}`)])), who = new Map(r.players.map((p) => [p.slot_id, title(p)]));
  const orders = r.orders.filter((o) => shade.has(o[1]));
  const built = [];
  for (const o of orders) if (o[4] === 2) {
    // The same building clicked again at the same place is one building.
    if (built.some((q) => q[1] === o[1] && q[5] === o[5] && Math.hypot(q[2] - o[2], q[3] - o[3]) < 2)) continue;
    built.push(o);
    spots.push({ x: o[2], z: o[3], size: 7, from: o[0], layer: 'Buildings placed', lines: [o[5] ? english('units', o[5]) : 'Building', `Placed ${clock(o[0])} by ${who.get(o[1])}`] });
  }
  const start = objects.filter((o) => shade.has(o.owner) && !/^crate/i.test(o.name)), isBase = (o) => /town|TC$|wagon/i.test(o.name);
  for (const o of start) spots.push({ x: o.x, z: o.z, size: isBase(o) ? 9 : 3, from: 0, layer: 'Starting units', lines: [english('units', o.name), `${who.get(o.owner)}, at the start`] });
  const FRAME = { mine: '#e0a81c', hunt: '#a8542a', herd: '#a8542a', berries: '#a03a78', fish: '#1d6f9c', site: '#3f4a59' };
  const layers = { Resources: true, Treasures: true, 'Starting units': true, 'Buildings placed': true, Moves: true, 'Attack-moves': true, Fights: true };
  const FADE = 8000; // game time for which an order stays visible
  let now = r.mapTime ?? r.end, speed = 30, running = false, waiting = 0;
  const draw = () => {
    g.save(); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N); g.drawImage(ground, 0, 0); g.restore();
    if (layers.Resources) for (const s of groups) badge(g, s.x, s.z, s.kind === 'site' ? 7 : 6, s.icon, FRAME[s.kind]);
    if (layers.Treasures) for (const s of treasures) upright(g, s.x, s.z, () => {
      const since = now - (s.collected_ms ?? Infinity);
      if (since > FADE) return;
      if (since >= 0) { // collected: what it gave, rising and fading
        g.globalAlpha = Math.min(1, 2 - (2 * since) / FADE); g.font = '600 10px system-ui, "Segoe UI", sans-serif'; g.textAlign = 'center'; g.lineJoin = 'round';
        const given = resources(s).every(([name]) => PICTURED.includes(name)) ? resources(s) : [[null]];
        given.forEach(([name, amount], i) => {
          const img = name && picture(`gui/${name}.webp`, redraw), text = name ? `+${Math.round(amount)}` : contents(s), y = -6 - 10 * (since / FADE) - 14 * (given.length - 1 - i);
          g.strokeStyle = '#fff'; g.lineWidth = 3.5; g.strokeText(text, 0, y); g.fillStyle = shade.get(s.collected_by) ?? '#7a5600'; g.fillText(text, 0, y);
          if (img) { const h = 13, w = (h * img.width) / img.height; g.drawImage(img, g.measureText(text).width / 2 + 2, y - h + 2.5, w, h); }
        });
        g.globalAlpha = 1;
        return;
      }
      const img = picture('gui/treasure.webp', redraw);
      g.beginPath(); g.roundRect(-8, -8, 16, 16, 3); g.fillStyle = '#fff'; g.fill();
      if (img) g.drawImage(img, -7, -7, 14, 14);
    });
    if (layers['Starting units']) {
      for (const o of start) if (!isBase(o)) { dot(g, o.x, o.z, 3, '#fff'); dot(g, o.x, o.z, 2.1, shade.get(o.owner)); }
      for (const o of start) if (isBase(o)) badge(g, o.x, o.z, 9, iconOf(o.name), shade.get(o.owner), true);
    }
    if (layers['Buildings placed']) for (const o of built) {
      if (o[0] > now) break;
      const fresh = Math.max(0, 1 - (now - o[0]) / 6000); // new ones start larger
      badge(g, o[2], o[3], 5.6 + 4 * fresh, iconOf(o[5]), shade.get(o[1]), true);
    }
    let low = 0, high = orders.length;
    while (low < high) { const mid = (low + high) >> 1; if (orders[mid][0] < now - FADE) low = mid + 1; else high = mid; }
    g.lineCap = 'round';
    for (let i = low; i < orders.length && orders[i][0] <= now; i++) {
      const [time, slot, x, z, kind, units, fx, fz] = orders[i];
      if (kind === 2 || !layers[kind ? 'Attack-moves' : 'Moves']) continue;
      const far = fx === undefined ? 0 : Math.hypot(x - fx, z - fz), color = shade.get(slot), thick = Math.min(4, 1.5 + Math.sqrt(units) / 3);
      g.globalAlpha = (1 - (now - time) / FADE) * 0.9;
      if (far > 6 * unit) {
        const ux = (x - fx) / far, uz = (z - fz) / far, h = (3 + 1.4 * thick) * unit;
        for (const [extra, stroke] of [[1.4, 'rgb(255 255 255 / .8)'], [0, color]]) {
          g.beginPath(); g.moveTo(fx, fz); g.lineTo(x - ux * h * 0.6, z - uz * h * 0.6);
          g.lineWidth = (thick + extra) * unit; g.strokeStyle = stroke; g.stroke();
        }
        g.beginPath(); g.moveTo(x, z); g.lineTo(x - ux * h - uz * h * 0.6, z - uz * h + ux * h * 0.6); g.lineTo(x - ux * h + uz * h * 0.6, z - uz * h - ux * h * 0.6); g.closePath();
        g.fillStyle = color; g.fill();
      } else { dot(g, x, z, thick + 1.7, '#fff'); dot(g, x, z, thick + 0.8, color); }
      if (kind) upright(g, x, z, () => { // crossed lines for an attack-move
        for (const [w, stroke] of [[3, '#fff'], [1.6, color]]) { g.beginPath(); g.moveTo(-4, -4); g.lineTo(4, 4); g.moveTo(4, -4); g.lineTo(-4, 4); g.lineWidth = w; g.strokeStyle = stroke; g.stroke(); }
      });
    }
    g.globalAlpha = 1;
    if (layers.Fights) for (const f of r.fights) {
      if (now < f.start || now > f.end + FADE) continue;
      upright(g, f.x, f.z, () => {
        g.beginPath(); g.arc(0, 0, 26, 0, 7); g.strokeStyle = '#fff'; g.lineWidth = 4; g.stroke(); g.strokeStyle = '#b3261e'; g.lineWidth = 2; g.stroke();
        const lines = f.sides.filter((s) => s.lost && now >= f.end).map((s) => [`≥ ${s.lost} lost`, shade.get(s.slot_id)]);
        g.font = '600 9px system-ui, "Segoe UI", sans-serif'; g.textAlign = 'center'; g.lineJoin = 'round';
        lines.forEach(([text, color], i) => { const y = -30 - 11 * (lines.length - 1 - i); g.strokeStyle = '#fff'; g.lineWidth = 3; g.strokeText(text, 0, y); g.fillStyle = color; g.fillText(text, 0, y); });
      });
    }
  };
  /** Pictures arrive one by one: draw once for all that came in the same moment. */
  let groundWaits = false;
  const later = () => { waiting ||= setTimeout(() => { waiting = 0; if (groundWaits) { groundWaits = false; paintGround(); } draw(); }, 80); };
  function redraw() { later(); }
  function regroundSoon() { groundWaits = true; later(); }
  paintGround();
  canvas.onpointermove = canvas.onpointerdown = (e) => {
    const box = canvas.getBoundingClientRect(), u = ((e.clientX - box.left) / box.width - 0.5) * N / scale, v = -((e.clientY - box.top) / box.height - 0.5) * N / scale;
    const x = (u + v) * Math.SQRT1_2 + sx / 2, z = (v - u) * Math.SQRT1_2 + sz / 2; // turned back by 45 degrees
    let best = null, near = Infinity;
    for (const s of spots) {
      const d = Math.hypot(s.x - x, s.z - z) / (s.size * unit);
      if (d < 1.2 && d <= near && s.from <= now && now < (s.until ?? Infinity) && layers[s.layer ?? (s.lines[0] === 'Treasure' ? 'Treasures' : 'Resources')]) { near = d; best = s; }
    }
    if (best) tip(e.clientX, e.clientY, ...best.lines); else untip();
  };
  canvas.onpointerleave = untip;

  const feed = el('tbody', {}), main = r.events.filter((e) => e.kind !== 'Market order' && e.kind !== 'Trade route');
  let shown = -1;
  const list = () => {
    let count = 0;
    while (count < main.length && main[count].time <= now) count++;
    if (count === shown) return;
    shown = count;
    feed.replaceChildren(...main.slice(Math.max(0, count - 40), count).reverse().map((e) => row([[clock(e.time), 'n t'], e.player ? label(e.player) : '', el('span', {}, el('span', { className: 'muted' }, `${e.kind}: `), e.treasure ? gain(e.treasure) : e.text)])));
  };
  const slider = el('input', { type: 'range', min: 0, max: Math.round(r.end), step: 1000, ariaLabel: 'Game time' });
  const out = el('output', {}), button = el('button', { className: 'button' }, 'Play');
  const show = () => { slider.value = r.mapTime = now; out.textContent = clock(now); draw(); list(); };
  const stop = () => { running = false; button.textContent = 'Play'; };
  const frame = (last) => (tick) => {
    if (!running) return;
    if (!canvas.isConnected) { stop(); return; }
    now = Math.min(r.end, now + Math.min(100, tick - last) * speed);
    show();
    if (now >= r.end) stop(); else requestAnimationFrame(frame(tick));
  };
  button.onclick = () => {
    if (running) { stop(); return; }
    running = true;
    button.textContent = 'Pause';
    if (now >= r.end) now = 0;
    requestAnimationFrame(frame(performance.now()));
  };
  slider.oninput = () => { now = Number(slider.value); show(); };
  const pace = el('select', { ariaLabel: 'Playback speed', onchange: (e) => { speed = Number(e.target.value); } }, ...[1, 5, 10, 30, 60].map((n) => el('option', { value: n, selected: n === speed }, `${n}×`)));
  show();
  return [el('div', { className: 'stage' },
    panel('Map', '', body(el('div', { className: 'play' }, button, pace, slider, out),
      el('div', { className: 'controls', style: 'margin-top:8px' }, ...Object.keys(layers).map((name) => el('label', {}, el('input', { type: 'checkbox', checked: true, onchange: (e) => { layers[name] = e.target.checked; draw(); } }), name))), canvas,
      el('div', { className: 'legend', style: 'margin-top:8px' }, ...r.players.map(label), ...[['mine', 'Mine'], ['hunt', 'Animals'], ['berries', 'Berries'], ['fish', 'Fish'], ['site', 'Trading post site']].filter(([k]) => groups.some((s) => s.kind === k)).map(([k, text]) => el('span', {}, el('span', { className: 'key round', style: `--bright:${FRAME[k]}` }), text)))),
      info('Limitations', 'The map shows orders, not the real positions of units.', 'An arrow goes from where the same units were last sent to where they are sent now. A cross is an attack-move. They fade after 8 seconds.', 'Buildings appear when they are placed. Some may never have been finished, and destroyed ones stay on the map.', 'A red ring is a fight. Its losses are minimums.')),
    panel('Events up to this time', '', el('div', { className: 'scroll feed', style: 'max-height:720px', tabIndex: 0 }, el('table', {}, el('thead', {}, row([['Time', 'n'], 'Player', 'Event'], 'th')), feed))))];
}

// ---- event log --------------------------------------------------------------

function download(name, type, text) {
  const url = URL.createObjectURL(new Blob([text], { type }));
  el('a', { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

function eventLog(r, file) {
  const LIMIT = 1500, holder = el('div', {}), count = el('span', { className: 'muted' });
  let who = '', kind = '', text = '', found = [];
  const draw = () => {
    found = r.events.filter((e) => (!who || String(e.player?.slot_id) === who) && (!kind || e.kind === kind) && (!text || e.text.toLowerCase().includes(text)));
    count.textContent = found.length > LIMIT ? `First ${LIMIT} of ${found.length} events` : `${found.length} events`;
    holder.replaceChildren(table([['Time', 'n'], 'Player', 'Type', 'Event', ''], found.slice(0, LIMIT).map((e) => row([[clock(e.time), 'n t'], e.player ? label(e.player) : '', [e.kind, 'muted'], e.treasure ? gain(e.treasure) : e.text, [e.basis, 'muted']]))));
  };
  const pick = (name, options, change) => el('select', { ariaLabel: name, onchange: (e) => { change(e.target.value); draw(); } }, ...options.map(([value, label]) => el('option', { value }, label)));
  const csv = () => {
    // A leading quote keeps spreadsheets from running player text as a formula.
    const cell = (v) => `"${String(v).replace(/^[=+\-@\t]/, "'$&").replace(/"/g, '""')}"`;
    download(`${file.name.replace(/\.[^.]*$/, '')}-events.csv`, 'text/csv', '\ufeff' + [['time_ms', 'time', 'player', 'type', 'event', 'note'], ...found.map((e) => [e.time, clock(e.time), e.player ? title(e.player) : '', e.kind, e.text, e.basis])].map((x) => x.map(cell).join(',')).join('\r\n'));
  };
  draw();
  return [panel('Event log', '', holder, el('div', { className: 'controls' },
    pick('Player', [['', 'All players'], ...r.players.map((p) => [String(p.slot_id), title(p)])], (v) => { who = v; }),
    pick('Type', [['', 'All types'], ...[...new Set(r.events.map((e) => e.kind))].sort().map((k) => [k, k])], (v) => { kind = v; }),
    el('input', { type: 'search', placeholder: 'Search events', ariaLabel: 'Search events', oninput: (e) => { text = e.target.value.trim().toLowerCase(); draw(); } }),
    count, el('button', { className: 'button', onclick: csv }, 'Export CSV')))];
}

// ---- the report -------------------------------------------------------------

function report(parsed, file) {
  const r = prepare(parsed.summary);
  r.showOrders = () => { tabs[1].click(); scrollTo(0, 0); tabs[1].focus(); };
  r.showMap = (time) => { r.mapTime = time; tabs[2].click(); scrollTo(0, 0); };
  const views = [['Overview', overview], ['Build orders', buildOrders], ['Map', mapView], ['Event log', eventLog]];
  const page = el('div', { className: 'page', role: 'tabpanel' });
  const tabs = views.map(([name, make]) => {
    const tab = el('button', { role: 'tab' }, name);
    tab.onclick = () => {
      untip();
      for (const other of tabs) { other.setAttribute('aria-selected', other === tab); other.tabIndex = other === tab ? 0 : -1; }
      page.setAttribute('aria-label', name);
      page.replaceChildren(...make(r, file));
    };
    return tab;
  });
  const bar = el('div', { className: 'tabs', role: 'tablist' }, ...tabs);
  bar.onkeydown = (e) => {
    const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!move) return;
    const next = tabs[(tabs.indexOf(document.activeElement) + move + tabs.length) % tabs.length];
    next.click(); next.focus();
  };
  const save = () => download(`${file.name.replace(/\.[^.]*$/, '')}.json`, 'application/json', parsed.full());
  const top = el('div', { className: 'top' }, bar, el('span', { className: 'file', title: file.name }, file.name),
    el('button', { className: 'button', onclick: save }, 'Export JSON'), el('button', { className: 'button', onclick: () => $('file').click() }, 'Open replay'));
  tabs[0].click();
  const resumed = r.resumed_at_ms ? [`This game was resumed from a save at ${clock(r.resumed_at_ms)}. The replay starts there: all times count from that moment, and earlier events are not recorded.`] : [];
  return [...[...resumed, ...r.warnings].map((w) => el('div', { className: 'warn' }, w)), top, page];
}

// ---- opening a file ---------------------------------------------------------

async function read(file) {
  const status = $('status'), out = $('report');
  untip();
  status.textContent = `Reading ${file.name}…`;
  await new Promise((done) => setTimeout(done, 30)); // let the line above appear
  try {
    lookup = await names;
    const parsed = await open(new Uint8Array(await file.arrayBuffer()));
    lookup = { ...lookup, messages: await spoken(parsed.summary) };
    out.replaceChildren(...report(parsed, file));
    out.hidden = false;
    $('intro').hidden = true;
    scrollTo(0, 0);
    status.textContent = '';
  } catch (e) {
    console.error(e);
    scrollTo(0, 0);
    status.textContent = `Could not read ${file.name}. Is it an Age of Empires III: Definitive Edition replay?`;
  }
}

$('sample').onclick = async () => {
  const name = 'Kaiserklein vs Optimus - Florida.age3yrec', button = $('sample');
  button.disabled = true;
  $('status').textContent = 'Loading the sample replay…';
  try {
    const answer = await fetch('sample.age3yrec');
    if (!answer.ok) throw new Error(`status ${answer.status}`);
    await read(new File([await answer.blob()], name));
  } catch (e) {
    $('status').textContent = `Could not load the sample replay. (${e.message})`;
  }
  button.disabled = false;
};
$('file').onchange = (e) => { if (e.target.files[0]) read(e.target.files[0]); e.target.value = ''; };
addEventListener('scroll', untip);
addEventListener('keydown', (e) => { if (e.key === 'Escape') untip(); });
addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('over'); });
addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('over'); });
addEventListener('drop', (e) => {
  e.preventDefault();
  document.body.classList.remove('over');
  if (e.dataTransfer.files[0]) read(e.dataTransfer.files[0]);
});
