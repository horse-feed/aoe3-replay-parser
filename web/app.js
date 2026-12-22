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

const wasm = WebAssembly.compileStreaming(fetch('aoe3_parser.wasm'))
  .catch(async () => WebAssembly.compile(await (await fetch('aoe3_parser.wasm')).arrayBuffer()));
wasm.catch(() => {}); // reported when a file is opened
const names = fetch('names.json').then((r) => r.json()).catch(() => ({ units: {}, techs: {} }));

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
const hue = (player) => ((player.slot_id - 1) % 8 + 8) % 8 + 1;
const color = (player) => `var(--p${hue(player)})`;
const paint = (player) => `--bright:var(--p${hue(player)});--deep:var(--d${hue(player)})`;
const plain = (text) => text.replace(/<[^<>]*>/g, '');
const title = (player) => plain(player.name) || `Player ${player.slot_id}`;
const key = (player) => el('span', { className: 'key', style: paint(player) });

let lookup;
/** The game's English name, else the internal one made readable. */
function english(kind, name) {
  return lookup[kind]?.[name] ?? String(name ?? '')
    .replace(/^(yp|de|xp)(?=[A-Z])/, '').replace(/^(DE|YP)?HC(XP)?(?=[A-Z])/, '')
    .replace(/([a-z])([A-Z0-9])/g, '$1 $2').replace(/_/g, ' ');
}

/** Four players go two by two. */
const cols = (r) => (r.players.length === 4 ? 'cols four' : 'cols');

const head = (text, note, extra) => el('div', { className: 'head' }, el('h2', {}, text), extra, note && el('p', {}, note));

function tip(x, y, ...content) {
  const box = $('tip');
  box.replaceChildren(...content);
  box.hidden = false;
  box.style.left = `${Math.max(8, Math.min(x + 14, innerWidth - box.offsetWidth - 8))}px`;
  box.style.top = `${Math.max(8, Math.min(y + 16, innerHeight - box.offsetHeight - 8))}px`;
}
const untip = () => { $('tip').hidden = true; };

function withTip(node, ...content) {
  const lines = () => content.map((c, i) => el('div', {}, i ? c : el('strong', {}, c)));
  node.onpointermove = (e) => tip(e.clientX, e.clientY, ...lines());
  node.onfocus = () => { const b = node.getBoundingClientRect(); tip(b.left, b.bottom, ...lines()); };
  node.onpointerleave = node.onblur = untip;
  return node;
}

// ---- parts of the report ----------------------------------------------------

function matchHeader(r, file, parsed) {
  const s = r.settings;
  const map = s.map_name || s.map_set.replace(/\.xs$/i, '') || 'Unknown map';
  const fact = (big, small) => el('div', {}, el('b', {}, big), el('span', {}, small));
  const save = el('button', { className: 'plain' }, 'Download JSON');
  save.onclick = () => {
    const url = URL.createObjectURL(new Blob([parsed.full()], { type: 'application/json' }));
    el('a', { href: url, download: file.name.replace(/\.[^.]*$/, '') + '.json' }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  };
  return el('div', { className: 'match' }, el('h2', {}, map.replace(/(^|\s)\p{Ll}/gu, (c) => c.toUpperCase())),
    el('div', { className: 'facts' }, fact(clock(r.duration_seconds * 1000), 'game time'), fact(String(r.players.length), 'players'),
      r.resumed_at_ms ? fact(clock(r.resumed_at_ms), 'resumed from a save at') : null, fact(r.build, 'game build'), save));
}

const won = (r, p) => Boolean(r.winner && (r.winner.slot_id === p.slot_id || (r.winner.team_id != null && r.winner.team_id === p.team_id)));

function versus(r) {
  const teams = new Map();
  for (const p of r.players) teams.set(p.team_id, [...(teams.get(p.team_id) ?? []), p]);
  const sides = teams.size > 1 ? [...teams.values()] : r.players.map((p) => [p]);
  const level = (p) => (p.home_city_level && p.home_city_level < 1000 ? `Home city level ${p.home_city_level} · ` : '');
  const panel = (p) => el('div', { className: won(r, p) ? 'player won' : 'player', style: paint(p) },
    el('span', { className: 'tag' }, won(r, p) ? '★ Victory' : p.resigned ? `Resigned at ${clock(p.resign_time)}` : r.winner ? 'Defeat' : 'Result not recorded'),
    el('div', { className: 'civ' }, p.civ), el('div', { className: 'who' }, title(p), p.clan ? ` [${plain(p.clan)}]` : '', p.ai ? ' (AI)' : ''),
    el('div', { className: 'nums' }, `${level(p)}${Math.round(p.summary.apm)} actions per minute`));
  const two = sides.length === 2;
  return el('div', { className: `versus ${two ? (r.players.length === 2 ? 'duel' : '') : 'many'}`, style: two && r.players.length > 2 ? 'gap:10px' : '' },
    ...sides.map((side) => el('div', { className: 'side' }, ...side.map(panel))), two ? el('div', { className: 'vs' }, 'VS') : null);
}

const AGES = ['I', 'II', 'III', 'IV', 'V'];

/** When each age was reached, as the game announced it, with the order that led to it. */
function agesReached(r, player) {
  const names = ['COMMERCE', 'FORTRESS', 'INDUSTRIAL', 'IMPERIAL'], ages = [];
  for (const m of r.chat) {
    const found = m.from_id === 0 && m.time > 0 && plain(m.message).match(/^(.*) has reached the (\w+) AGE!$/);
    const age = found && found[1] === title(player) ? names.indexOf(found[2]) + 1 : 0;
    if (!age || ages.some((a) => a.age === age)) continue;
    const since = ages.at(-1)?.time ?? 0;
    ages.push({ age, time: m.time, order: player.summary.age_ups.filter((o) => o.time <= m.time && o.time >= since).at(-1) });
  }
  return ages;
}

/** For replays recorded in another language, whose announcements are not understood: the orders alone. */
function agesOrdered(r, player) {
  const first = Math.min(r.settings.starting_age_id ?? 0, 4), picks = new Map();
  for (const o of player.summary.age_ups) if (!picks.has(o.tech_name)) picks.set(o.tech_name, o);
  // Two different picks within a minute: the player changed their mind.
  const kept = [...picks.values()].filter((o, i, all) => !all[i + 1] || all[i + 1].time - o.time > 60000);
  return kept.slice(0, 4 - first).map((o, i) => ({ age: first + 1 + i, time: o.time, order: o, guess: true }));
}

function race(r) {
  const announced = r.players.some((p) => agesReached(r, p).length);
  const ages = announced ? agesReached : agesOrdered;
  const end = r.duration_seconds * 1000, at = (ms) => `${(ms / end) * 100}%`;
  const lanes = r.players.map((p) => {
    const first = Math.min(Math.max(r.settings.starting_age_id ?? 0, 0), 4);
    const reached = ages(r, p).filter((a) => a.age > first);
    // A game resumed from a save starts in a later age.
    const starts = [{ time: 0, age: reached.length ? reached[0].age - 1 : first }, ...reached];
    return el('div', { className: 'lane', style: paint(p) }, el('h3', {}, key(p), title(p)), el('div', { className: 'track' },
      ...starts.map((s, i) => {
        const strength = 22 + 26 * Math.min(i, 3), age = AGES[s.age];
        const seg = el('div', { className: 'seg', style: `left:${at(s.time)};width:${at((starts[i + 1]?.time ?? end) - s.time)};background:color-mix(in srgb,var(--deep) ${strength}%,#fff);color:${i > 1 ? '#fff' : 'var(--ink)'}` }, age, i ? el('span', {}, `\u00a0· ${clock(s.time)}`) : null);
        return withTip(seg, `Age ${age}`, s.guess ? 'Time of the order' : i ? `Reached at ${clock(s.time)}` : 'From the start', ...(s.order ? [`${english('techs', s.order.tech_name)}, ordered at ${clock(s.order.time)}`] : []));
      }),
      ...p.summary.shipments.map((c) => withTip(el('button', { className: c.cancelled ? 'card off' : 'card', style: `left:${at(c.time)}`, ariaLabel: `Shipment ${c.card ? english('techs', c.card) : 'unknown'} at ${clock(c.time)}` }),
        c.card ? english('techs', c.card) : 'Unknown card', `Shipment ${c.cancelled ? 'cancelled, ordered' : 'sent'} at ${clock(c.time)}`))));
  });
  const minutes = end / 60000, step = [1, 2, 5, 10, 20, 30, 60].find((n) => minutes / n <= (innerWidth < 700 ? 5 : 12)) ?? 120;
  const axis = el('div', { className: 'axis' });
  for (let m = 0; m < minutes; m += step) axis.append(el('span', { style: `left:${at(m * 60000)}` }, m ? `${m}:00` : '0'));
  return el('section', {}, head('Race through the ages', `Bars change when the ${announced ? 'game announced the new age' : 'age-up was ordered'}. Each card above a bar is a home city shipment.`), ...lanes, axis);
}

function battleMap(r) {
  const { size_x: sx, size_z: sz, terrain: t, objects, treasures, trade_routes: routes } = r.map;
  if (!sx || !sz || !objects.length) return null;
  const css = getComputedStyle(document.documentElement), ink = (name) => css.getPropertyValue(`--${name}`).trim();
  const N = 1100, end = r.duration_seconds * 1000, big = Math.max(sx, sz), unit = big / 420;
  // Turned by 45 degrees, as the game's camera is. Most maps are round.
  const round = !objects.some((o) => (o.owner > 0 || /tree/i.test(o.name)) && Math.hypot(o.x - sx / 2, o.z - sz / 2) > big / 2 + 4);
  const scale = (N - 24) / big / (round ? 1 : Math.SQRT2);
  const layer = () => {
    const canvas = el('canvas', { width: N, height: N }), g = canvas.getContext('2d');
    g.translate(N / 2, N / 2); g.rotate(-Math.PI / 4); g.scale(scale, -scale); g.translate(-sx / 2, -sz / 2);
    return [canvas, g];
  };
  const dot = (g, x, z, size, fill, ring) => {
    g.beginPath(); g.arc(x, z, size * unit, 0, 7);
    if (ring) { g.strokeStyle = '#fff'; g.lineWidth = 2.6 * unit; g.stroke(); }
    g.fillStyle = fill; g.fill();
  };

  const [ground, b] = layer();
  const edge = () => { b.beginPath(); if (round) b.arc(sx / 2, sz / 2, big / 2, 0, 7); else b.rect(0, 0, sx, sz); };
  edge(); b.fillStyle = ink('land'); b.fill();
  b.save(); b.clip();
  if (t) {
    b.fillStyle = ink('water');
    for (let x = 0; x < t.tiles_x; x++) for (let z = 0; z < t.tiles_z; z++) {
      if (t.water[x * t.tiles_z + z] >= 0) b.fillRect(x * t.tile_size, z * t.tile_size, t.tile_size * 1.1, t.tile_size * 1.1);
    }
  }
  b.strokeStyle = '#e5352b'; b.lineWidth = 1.8 * unit; b.lineCap = 'round'; b.setLineDash([0.5 * unit, 5 * unit]);
  for (const route of routes) { b.beginPath(); route.points.forEach((p, i) => (i ? b.lineTo(...p) : b.moveTo(...p))); b.stroke(); }
  b.setLineDash([]);
  b.restore();
  edge(); b.strokeStyle = '#c79a45'; b.lineWidth = 2.4 * unit; b.stroke();
  for (const o of objects) if (/tree/i.test(o.name)) dot(b, o.x, o.z, 1.9, ink('tree'));
  for (const o of objects) if (/^(yp|de)?Mine/i.test(o.name)) dot(b, o.x, o.z, 3, ink('mine'));
  for (const o of objects) if (/^(Native)?Socket/i.test(o.name)) dot(b, o.x, o.z, 4, ink('site'), true);
  for (const o of treasures) dot(b, o.x, o.z, 2.6, ink('gold'), true);

  const [canvas, g] = layer();
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Map with the orders of each player at the chosen time');
  const shade = new Map(r.players.map((p) => [p.slot_id, [ink(`p${hue(p)}`), ink(`d${hue(p)}`)]]));
  const orders = r.orders.filter((o) => shade.has(o[1])), built = orders.filter((o) => o[4] === 2);
  const home = objects.filter((o) => shade.has(o.owner) && !/^crate/i.test(o.name));
  const sizeOf = (o) => (/town|TC$|wagon/i.test(o.name) ? 8 : 2.4);
  let now = end;
  const FADE = 9000; // game time for which an order stays visible
  const draw = () => {
    g.save(); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N); g.drawImage(ground, 0, 0); g.restore();
    // All the white rims first, so that units standing together do not cover each other.
    for (const o of home) dot(g, o.x, o.z, sizeOf(o) + 1.3, '#fff');
    for (const o of home) dot(g, o.x, o.z, sizeOf(o), shade.get(o.owner)[1]);
    for (const o of built) {
      if (o[0] > now) break;
      const s = 3.6 * unit;
      g.fillStyle = '#fff'; g.fillRect(o[2] - s - unit, o[3] - s - unit, 2 * (s + unit), 2 * (s + unit));
      g.fillStyle = shade.get(o[1])[1]; g.fillRect(o[2] - s, o[3] - s, 2 * s, 2 * s);
    }
    let low = 0, high = orders.length;
    while (low < high) { const mid = (low + high) >> 1; if (orders[mid][0] < now - FADE) low = mid + 1; else high = mid; }
    for (let i = low; i < orders.length && orders[i][0] <= now; i++) {
      const [time, slot, x, z, kind] = orders[i], age = (now - time) / FADE;
      if (kind === 2) continue;
      g.globalAlpha = 1 - age; g.strokeStyle = shade.get(slot)[0]; g.lineWidth = (kind ? 3 : 1.7) * unit;
      g.beginPath(); g.arc(x, z, (2 + age * (kind ? 15 : 8)) * unit, 0, 7); g.stroke();
    }
    g.globalAlpha = 1;
  };

  const slider = el('input', { type: 'range', min: 0, max: Math.round(end), step: 1000, ariaLabel: 'Game time' });
  slider.value = end;
  const out = el('output', {}, clock(end)), button = el('button', { className: 'play' });
  let running = 0;
  const icon = () => {
    button.ariaLabel = running ? 'Pause' : 'Play the game';
    button.replaceChildren(svg('svg', { viewBox: '0 0 24 24' }, svg('path', { d: running ? 'M5 3h5v18H5zM14 3h5v18h-5z' : 'M6 2 22 12 6 22z' })));
  };
  const show = () => { slider.value = now; out.textContent = clock(now); draw(); };
  const speed = Math.max(20, end / 60000); // a game takes about a minute
  const frame = (last) => (tick) => {
    if (!running || !canvas.isConnected) return;
    now = Math.min(end, now + Math.min(100, tick - last) * speed);
    show();
    if (now >= end) { running = 0; icon(); } else requestAnimationFrame(frame(tick));
  };
  button.onclick = () => {
    running = running ? 0 : 1;
    if (running) { if (now >= end) now = 0; requestAnimationFrame(frame(performance.now())); }
    icon();
  };
  slider.oninput = () => { now = Number(slider.value); show(); };
  icon(); draw();

  const swatch = (c, text) => el('span', {}, el('span', { className: 'key', style: `--c:var(--${c})` }), text);
  return el('div', {}, canvas, el('div', { className: 'player-bar' }, button, slider, out),
    el('div', { className: 'legend', style: 'margin-top:14px' }, ...r.players.map((p) => el('span', {}, key(p), title(p))),
      swatch('gold', 'treasure'), swatch('mine', 'mine'), swatch('site', 'trading post site')));
}

function chat(r) {
  // A line is stored once per player who sees it.
  const seen = new Set(), lines = [];
  for (const m of r.chat) {
    if (m.time === 0) continue; // may be left over from the match before
    const id = `${m.time}|${m.from_id}|${m.message}`;
    if (!seen.has(id) && m.message) { seen.add(id); lines.push(m); }
  }
  const by = new Map(r.players.map((p) => [p.slot_id, p]));
  const flare = /^(-?\d+\.\d{6} ){3}\d+$/; // a map flare is sent as a message with the place
  const list = (from) => el('div', { className: 'log' }, ...from.map((m) => {
    const p = by.get(m.from_id);
    if (p && flare.test(m.message)) return el('p', { className: 'muted' }, el('time', {}, clock(m.time)), key(p), `${title(p)} flared the map`);
    return el('p', {}, el('time', {}, clock(m.time)), p && key(p), p && el('strong', {}, `${title(p)}: `), plain(m.message));
  }));
  const said = lines.filter((m) => m.from_id !== 0), game = lines.filter((m) => m.from_id === 0);
  if (!said.length && game.length) return el('div', {}, el('h3', {}, 'Messages from the game'), list(game));
  return el('div', {}, el('h3', {}, 'Chat'), said.length ? list(said) : el('p', { className: 'muted' }, 'Nobody said anything.'),
    game.length ? el('details', {}, el('summary', {}, `Messages from the game (${game.length})`), list(game)) : null);
}

function stage(r) {
  const map = battleMap(r);
  return el('section', {}, head(map ? 'Watch the game unfold' : 'Chat', map && 'Squares are buildings as they are placed. Rings are orders; wide ones are attack-moves. A replay stores orders, so battles and losses are not shown.'),
    map ? el('div', { className: 'stage' }, map, chat(r)) : chat(r));
}

/** Orders of one player in time order, with repeats of the same unit in a row put together. */
function orders(player) {
  const s = player.summary;
  const list = [
    ...player.build_order.filter((o) => o.action === 'train' || o.action === 'build')
      .map((o) => ({ time: o.time, text: english('units', o.name), kind: o.action, count: o.count ?? 1 })),
    ...s.researches.map((o) => ({ time: o.time, text: english('techs', o.tech_name), kind: s.age_ups.some((a) => a.time === o.time && a.tech_name === o.tech_name) ? 'age' : 'research' })),
    ...s.shipments.map((o) => ({ time: o.time, text: o.card ? english('techs', o.card) : 'Unknown card', kind: 'shipment', cancelled: o.cancelled })),
  ].sort((a, b) => a.time - b.time);
  const merged = [];
  for (const o of list) {
    const last = merged.at(-1);
    if (last && last.kind === o.kind && last.text === o.text && (o.kind === 'train' || o.kind === 'build')) last.count += o.count;
    else merged.push({ ...o });
  }
  return merged;
}

const KINDS = {
  train: ['Units', 'M12 2a5 5 0 1 1 0 10 5 5 0 0 1 0-10ZM3 22c0-5 4-8 9-8s9 3 9 8Z'],
  build: ['Buildings', 'M12 2 1 12h3v10h6v-6h4v6h6V12h3Z'],
  research: ['Research', 'M8 2h8v2h-1v5l6 10c1 2 0 3-2 3H5c-2 0-3-1-2-3L9 9V4H8Z'],
  shipment: ['Shipments', 'M2 15h20l-4 7H6ZM11 1v12H4ZM13 3l7 10h-7Z'],
  age: ['Age-ups', 'm12 1 3.2 7.2 7.8.8-5.9 5.2L18.800 22 12 18l-6.800 4 1.700-7.800L1 9l7.800-.8Z'],
};

function chip(type, name, value, label, checked, change) {
  return el('label', { className: 'chip' }, el('input', { type, name, value, checked, onchange: change }), el('span', {}, label));
}

function buildOrders(r) {
  const all = r.players.map((p) => ({ player: p, list: orders(p) })), body = el('div', { className: cols(r) });
  const on = new Set(Object.keys(KINDS));
  let limit = 10;
  const draw = () => body.replaceChildren(...all.map(({ player, list }) => {
    const shown = list.filter((o) => o.time <= limit * 60000 && on.has(o.kind));
    return el('div', { style: paint(player) }, el('h3', {}, title(player)), shown.length ? el('ol', { className: 'steps', tabIndex: 0 }, ...shown.map((o) => {
      const glyph = svg('svg', { viewBox: '0 0 24 24', role: 'img', 'aria-label': KINDS[o.kind][0] }, svg('path', { d: KINDS[o.kind][1] }));
      return el('li', { className: o.kind === 'age' ? 'age' : '' }, el('time', {}, clock(o.time)), glyph,
        el('span', { className: o.cancelled ? 'off' : '' }, o.count > 1 ? `${o.count} × ${o.text}` : o.text));
    })) : el('p', { className: 'muted' }, 'Nothing in this part of the game.'));
  }));
  const spans = el('div', { className: 'filter' }, ...[[5, 'First 5 min'], [10, 'First 10 min'], [1e9, 'Whole game']]
    .map(([n, label]) => chip('radio', 'span', n, label, n === limit, () => { limit = n; draw(); })));
  const kinds = el('div', { className: 'filter', style: 'margin-bottom:22px' }, ...Object.entries(KINDS)
    .map(([k, [label]]) => chip('checkbox', 'kind', k, label, true, (e) => { if (e.target.checked) on.add(k); else on.delete(k); draw(); })));
  draw();
  return el('section', {}, head('Build orders', 'When each order was given. Some orders fail, for example when resources run short, and get repeated.', spans), kinds, body);
}

function totals(r) {
  const sum = (counts) => {
    const sums = new Map(); // several internal types can share a name, such as wall pieces
    for (const [name, n] of Object.entries(counts)) sums.set(english('units', name), (sums.get(english('units', name)) ?? 0) + n);
    return [...sums].sort((a, b) => b[1] - a[1]);
  };
  const all = r.players.map((p) => [p, sum(p.summary.trained), sum(p.summary.built)]);
  const bars = (list, max) => (list.length ? el('div', { className: 'bars' }, ...list.map(([name, n]) => el('div', { className: 'bar' },
    el('span', {}, name), el('i', { style: `width:${(n / max) * 100}%` }), el('b', {}, String(n))))) : el('p', { className: 'muted' }, 'None'));
  const top = (i) => Math.max(1, ...all.flatMap((a) => a[i].map((x) => x[1])));
  return el('section', {}, head('Armies and towns', 'How many of each were ordered.'), el('div', { className: cols(r) }, ...all.map(([p, units, buildings]) => el('div', { style: paint(p) },
    el('h3', {}, title(p)), el('h4', {}, 'Units'), bars(units, top(1)), el('h4', {}, 'Buildings'), bars(buildings, top(2))))));
}

function activity(r) {
  // The last minute is cut short, so it would look like a drop.
  const minutes = Math.max(1, Math.floor(r.duration_seconds / 60));
  const series = r.players.map((p) => ({ player: p, values: p.actions_per_minute.slice(0, minutes) }));
  const W = Math.min(1180, Math.max(320, innerWidth - 90)), H = 300, left = 44, bottom = 28, top = 10, right = 10;
  const max = Math.max(10, ...series.flatMap((s) => s.values));
  const step = [10, 20, 50, 100, 200, 500, 1000].find((s) => max / s <= 5) ?? 2000;
  const high = Math.ceil(max / step) * step;
  const x = (i) => left + (minutes === 1 ? 0 : (i / (minutes - 1)) * (W - left - right));
  const y = (v) => top + (1 - v / high) * (H - top - bottom);
  const chart = svg('svg', { class: 'chart', viewBox: `0 0 ${W} ${H}`, role: 'img', tabindex: 0, 'aria-label': 'Actions per minute of each player over the game. The table below has the same numbers.' });
  for (let v = 0; v <= high; v += step) {
    chart.append(svg('line', { class: 'grid', x1: left, x2: W - right, y1: y(v), y2: y(v) }), svg('text', { x: left - 9, y: y(v) + 4, 'text-anchor': 'end' }, String(v)));
  }
  const every = [1, 2, 5, 10, 20, 30, 60].find((n) => minutes / n <= W / 80) ?? 120;
  for (let i = 0; i < minutes; i += every) chart.append(svg('text', { x: x(i), y: H - 6, 'text-anchor': 'middle' }, String(i)));
  for (const s of series) {
    const line = s.values.map((v, i) => `${x(i)},${y(v)}`).join(' ');
    chart.append(svg('polyline', { class: 'series', style: `stroke:${color(s.player)}`, points: line }));
  }
  const hair = svg('line', { class: 'grid', y1: top, y2: H - bottom, visibility: 'hidden', style: 'stroke:var(--ink)' });
  chart.append(hair);
  let at = 0;
  const show = (i, px, py) => {
    at = Math.min(minutes - 1, Math.max(0, i));
    hair.setAttribute('x1', x(at)); hair.setAttribute('x2', x(at)); hair.setAttribute('visibility', 'visible');
    tip(px, py, el('div', { className: 'muted' }, `Minute ${at}`), ...series.map((s) => el('div', {},
      el('i', { style: `background:${color(s.player)}` }), el('strong', {}, String(s.values[at] ?? 0)), ` ${title(s.player)}`)));
  };
  chart.onpointermove = (e) => {
    const box = chart.getBoundingClientRect();
    show(Math.round((((e.clientX - box.left) / box.width) * W - left) / (W - left - right) * (minutes - 1)), e.clientX, e.clientY);
  };
  chart.onpointerleave = chart.onblur = () => { untip(); hair.setAttribute('visibility', 'hidden'); };
  chart.onkeydown = (e) => {
    const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!move) return;
    e.preventDefault();
    const box = chart.getBoundingClientRect(), next = Math.min(minutes - 1, Math.max(0, $('tip').hidden ? 0 : at + move));
    show(next, box.left + (x(next) / W) * box.width, box.top + 20);
  };
  return el('section', {}, head('Actions per minute', 'Orders given in each minute of the game. Control group selections count too, and some players send them in long bursts.', r.players.length > 1 ? el('div', { className: 'legend' }, ...r.players.map((p) => el('span', {}, key(p), title(p)))) : null), chart,
    el('details', {}, el('summary', {}, 'Show as a table'), el('div', { className: 'scroll' }, el('table', {},
      el('tr', {}, el('th', {}, 'Minute'), ...r.players.map((p) => el('th', {}, title(p)))),
      ...Array.from({ length: minutes }, (_, i) => el('tr', {}, el('td', {}, String(i)), ...series.map((s) => el('td', {}, String(s.values[i] ?? 0)))))))));
}

function report(parsed, file) {
  const r = parsed.summary;
  return [
    matchHeader(r, file, parsed), versus(r),
    r.warnings.length ? el('section', { className: 'warn' }, el('h3', {}, 'This replay may not be read correctly'), ...r.warnings.map((w) => el('p', {}, w))) : null,
    race(r), stage(r), buildOrders(r), totals(r), activity(r),
  ].filter(Boolean);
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
    out.replaceChildren(...report(parsed, file));
    out.hidden = false;
    document.body.classList.add('loaded');
    scrollTo(0, 0);
    status.textContent = '';
  } catch (e) {
    console.error(e);
    status.textContent = `Could not read ${file.name}. Is it an Age of Empires III: Definitive Edition replay? (${e.message})`;
  }
}

$('file').onchange = (e) => { if (e.target.files[0]) read(e.target.files[0]); e.target.value = ''; };
addEventListener('scroll', untip);
addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('over'); });
addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('over'); });
addEventListener('drop', (e) => {
  e.preventDefault();
  document.body.classList.remove('over');
  if (e.dataTransfer.files[0]) read(e.dataTransfer.files[0]);
});
