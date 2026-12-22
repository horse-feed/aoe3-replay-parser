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
const color = (player) => `var(--p${((player.slot_id - 1) % 8 + 8) % 8 + 1})`;
const plain = (text) => text.replace(/<[^<>]*>/g, '');
const key = (player) => el('span', { className: 'key', style: `background:${color(player)}` });
const heading = (player) => el('h3', {}, key(player), player.name || `Player ${player.slot_id}`);
const row = (tag, cells) => el('tr', {}, ...cells.map((c) => (c instanceof Node && c.nodeName === tag.toUpperCase() ? c : el(tag, {}, c))));
const num = (tag, text) => el(tag, { className: 'n' }, String(text));

let lookup;
/** The game's English name, else the internal one made readable. */
function english(kind, name) {
  return lookup[kind]?.[name] ?? String(name ?? '')
    .replace(/^(yp|de|xp)(?=[A-Z])/, '').replace(/^(DE|YP)?HC(XP)?(?=[A-Z])/, '')
    .replace(/([a-z])([A-Z0-9])/g, '$1 $2').replace(/_/g, ' ');
}

function section(title, note, ...children) {
  return el('section', {}, el('h2', {}, title), note && el('p', { className: 'note' }, note), ...children);
}

// ---- parts of the report ----------------------------------------------------

function matchHeader(r, file, parsed) {
  const s = r.settings;
  const map = s.map_name || s.map_set.replace(/\.xs$/i, '') || 'Unknown map';
  const facts = [
    `${clock(r.duration_seconds * 1000)} long`,
    s.game_speed && s.num_players ? `${s.game_speed} speed` : null,
    r.resumed_at_ms ? `resumed from a save at ${clock(r.resumed_at_ms)}` : null,
    `game build ${r.build}`,
  ].filter(Boolean).join(' · ');
  const save = el('button', {}, 'Download everything as JSON');
  save.onclick = () => {
    const url = URL.createObjectURL(new Blob([parsed.full()], { type: 'application/json' }));
    el('a', { href: url, download: file.name.replace(/\.[^.]*$/, '') + '.json' }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  };
  return el('section', { className: 'title' }, el('div', {}, el('h2', {}, map), el('span', { className: 'muted' }, facts)), save);
}

function outcome(r, player) {
  const w = r.winner;
  if (w && (w.slot_id === player.slot_id || (w.team_id != null && w.team_id === player.team_id))) return 'Won';
  if (player.resigned) return `Resigned at ${clock(player.resign_time)}`;
  return w ? 'Lost' : 'Not known';
}

function playerTable(r) {
  const teams = new Set(r.players.map((p) => p.team_id)).size < r.players.length && r.players.length > 2;
  return section('Players', r.winner ? null : 'The replay does not show who won. That can only be told when a side resigns.',
    el('div', { className: 'scroll' }, el('table', {},
      row('th', ['Player', 'Civ', teams && 'Team', 'Result', num('th', 'Home city level'), num('th', 'Actions per minute')].filter(Boolean)),
      ...r.players.map((p) => row('td', [
        el('td', {}, key(p), p.name || `Player ${p.slot_id}`, p.clan && el('span', { className: 'kind' }, p.clan), p.ai && el('span', { className: 'kind' }, 'AI')),
        p.civ, teams && String(p.team_id), outcome(r, p), num('td', p.home_city_level && p.home_city_level < 1000 ? p.home_city_level : '–'), num('td', Math.round(p.summary.apm)),
      ].filter((c) => c !== false))))));
}

function activityChart(r) {
  // The last minute is cut short, so it would look like a drop.
  const minutes = Math.max(1, Math.floor(r.duration_seconds / 60));
  const series = r.players.map((p) => ({ player: p, values: p.actions_per_minute.slice(0, minutes) }));
  const W = Math.min(1000, Math.max(340, innerWidth - 70)), H = 260, left = 40, bottom = 26, top = 8, right = 8;
  const max = Math.max(10, ...series.flatMap((s) => s.values));
  const step = [10, 20, 50, 100, 200, 500, 1000].find((s) => max / s <= 5) ?? 2000;
  const high = Math.ceil(max / step) * step;
  const x = (i) => left + (minutes === 1 ? 0 : (i / (minutes - 1)) * (W - left - right));
  const y = (v) => top + (1 - v / high) * (H - top - bottom);
  const chart = svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', tabindex: 0, 'aria-label': 'Actions per minute of each player over the game. The table below has the same numbers.' });
  for (let v = 0; v <= high; v += step) {
    chart.append(svg('line', { class: 'grid', x1: left, x2: W - right, y1: y(v), y2: y(v) }), svg('text', { x: left - 8, y: y(v) + 4, 'text-anchor': 'end' }, String(v)));
  }
  const every = [1, 2, 5, 10, 20, 30, 60].find((n) => minutes / n <= W / 80) ?? 120;
  for (let i = 0; i < minutes; i += every) chart.append(svg('text', { x: x(i), y: H - 6, 'text-anchor': 'middle' }, String(i)));
  for (const s of series) {
    chart.append(svg('polyline', { class: 'series', style: `stroke:${color(s.player)}`, points: s.values.map((v, i) => `${x(i)},${y(v)}`).join(' ') }));
  }
  const hair = svg('line', { class: 'grid', y1: top, y2: H - bottom, visibility: 'hidden', style: 'stroke:var(--muted)' });
  chart.append(hair);

  const tip = $('tip');
  let at = 0;
  const show = (i, px, py) => {
    at = Math.min(minutes - 1, Math.max(0, i));
    hair.setAttribute('x1', x(at)); hair.setAttribute('x2', x(at)); hair.setAttribute('visibility', 'visible');
    tip.replaceChildren(el('div', { className: 'muted' }, `Minute ${at}`), ...series.map((s) => el('div', {},
      el('i', { style: `background:${color(s.player)}` }), el('strong', {}, String(s.values[at] ?? 0)), ` ${s.player.name}`)));
    tip.hidden = false;
    tip.style.left = `${Math.min(px + 14, innerWidth - tip.offsetWidth - 8)}px`;
    tip.style.top = `${Math.min(py + 14, innerHeight - tip.offsetHeight - 8)}px`;
  };
  const hide = () => { tip.hidden = true; hair.setAttribute('visibility', 'hidden'); };
  chart.onpointermove = (e) => {
    const box = chart.getBoundingClientRect();
    const px = ((e.clientX - box.left) / box.width) * W;
    show(Math.round(((px - left) / (W - left - right)) * (minutes - 1)), e.clientX, e.clientY);
  };
  chart.onpointerleave = chart.onblur = hide;
  chart.onkeydown = (e) => {
    const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!move) return;
    e.preventDefault();
    const box = chart.getBoundingClientRect();
    const next = Math.min(minutes - 1, Math.max(0, tip.hidden ? 0 : at + move));
    show(next, box.left + (x(next) / W) * box.width, box.top + 20);
  };

  return section('Actions per minute', 'Orders given in each minute of the game.',
    r.players.length > 1 ? el('div', { className: 'legend' }, ...r.players.map((p) => el('span', {}, key(p), p.name))) : null, chart,
    el('details', {}, el('summary', {}, 'Show as a table'), el('div', { className: 'scroll list' }, el('table', {},
      row('th', ['Minute', ...r.players.map((p) => num('th', p.name))]),
      ...Array.from({ length: minutes }, (_, i) => row('td', [String(i), ...series.map((s) => num('td', s.values[i] ?? 0))]))))));
}

/** Orders of one player in time order, with repeats of the same unit in a row put together. */
function orders(player) {
  const s = player.summary;
  const list = [
    ...player.build_order.filter((o) => o.action === 'train' || o.action === 'build')
      .map((o) => ({ time: o.time, text: english('units', o.name), kind: o.action, count: o.count ?? 1 })),
    ...s.researches.map((o) => ({ time: o.time, text: english('techs', o.tech_name), kind: s.age_ups.some((a) => a.time === o.time && a.age === o.tech_name) ? 'age up' : 'research' })),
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

function buildOrders(r) {
  const limit = el('select', { ariaLabel: 'Part of the game' }, el('option', { value: 5 }, 'First 5 minutes'),
    el('option', { value: 10, selected: true }, 'First 10 minutes'), el('option', { value: 1e9 }, 'Whole game'));
  const kinds = ['train', 'build', 'research', 'shipment', 'age up'];
  const boxes = kinds.map((k) => el('input', { type: 'checkbox', checked: true, value: k }));
  const all = r.players.map((p) => ({ player: p, list: orders(p) }));
  const body = el('div', { className: 'players' });
  const draw = () => {
    const on = new Set(boxes.filter((b) => b.checked).map((b) => b.value));
    body.replaceChildren(...all.map(({ player, list }) => {
      const shown = list.filter((o) => o.time <= limit.value * 60000 && on.has(o.kind));
      return el('div', {}, heading(player), el('div', { className: 'list' }, shown.length ? el('table', {}, ...shown.map((o) => row('td', [clock(o.time),
        el('td', { className: o.cancelled ? 'cancelled' : '' }, o.count > 1 ? `${o.count} × ${o.text}` : o.text, el('span', { className: 'kind' }, o.kind + (o.cancelled ? ', cancelled' : ''))),
      ]))) : el('p', { className: 'muted' }, 'Nothing in this part of the game.')));
    }));
  };
  limit.onchange = draw;
  boxes.forEach((b) => { b.onchange = draw; });
  draw();
  return section('Build orders', 'When each order was given. A replay stores orders, not results: some fail, for example when resources run short, and get repeated.',
    el('div', { className: 'filter' }, limit, ...boxes.map((b) => el('label', {}, b, ` ${b.value}`))), body);
}

function totals(r) {
  const table = (counts) => {
    const sums = new Map(); // several internal types can share a name, such as wall pieces
    for (const [name, n] of Object.entries(counts)) sums.set(english('units', name), (sums.get(english('units', name)) ?? 0) + n);
    const list = [...sums].sort((a, b) => b[1] - a[1]);
    return list.length ? el('table', {}, ...list.map(([name, n]) => row('td', [el('td', {}, name), num('td', n)]))) : el('p', { className: 'muted' }, 'None');
  };
  const block = (title, field) => section(title, null, el('div', { className: 'players' }, ...r.players.map((p) => el('div', {}, heading(p), table(p.summary[field])))));
  return [block('Units ordered', 'trained'), block('Buildings placed', 'built')];
}

function startingMap(r) {
  const { size_x: sx, size_z: sz, terrain: t, objects, treasures, trade_routes: routes } = r.map;
  if (!sx || !sz || !objects.length) return null;
  const css = getComputedStyle(document.documentElement), ink = (name) => css.getPropertyValue(`--${name}`).trim();
  const N = 840, canvas = el('canvas', { width: N, height: N });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Map at the start of the game');
  const g = canvas.getContext('2d');
  // Turned by 45 degrees, as the game's camera is. Most maps are round.
  const round = !objects.some((o) => (o.owner > 0 || /tree/i.test(o.name)) && Math.hypot(o.x - sx / 2, o.z - sz / 2) > Math.max(sx, sz) / 2 + 4);
  const scale = N / Math.max(sx, sz) / (round ? 1 : Math.SQRT2);
  g.translate(N / 2, N / 2); g.rotate(-Math.PI / 4); g.scale(scale, -scale); g.translate(-sx / 2, -sz / 2);
  g.beginPath();
  if (round) g.arc(sx / 2, sz / 2, Math.max(sx, sz) / 2, 0, 7);
  else g.rect(0, 0, sx, sz);
  g.fillStyle = ink('land'); g.fill();
  g.save(); g.clip();
  if (t) {
    g.fillStyle = ink('water');
    for (let x = 0; x < t.tiles_x; x++) for (let z = 0; z < t.tiles_z; z++) {
      if (t.water[x * t.tiles_z + z] >= 0) g.fillRect(x * t.tile_size, z * t.tile_size, t.tile_size * 1.1, t.tile_size * 1.1);
    }
  }
  g.strokeStyle = ink('muted'); g.lineWidth = 2; g.setLineDash([5, 4]);
  for (const route of routes) {
    g.beginPath();
    route.points.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p)));
    g.stroke();
  }
  g.setLineDash([]);
  g.restore();
  const dot = (o, size, fill, ring) => {
    g.beginPath(); g.arc(o.x, o.z, size, 0, 7);
    if (ring) { g.strokeStyle = ink('card'); g.lineWidth = 2; g.stroke(); }
    g.fillStyle = fill; g.fill();
  };
  const unit = Math.max(sx, sz) / 420;
  for (const o of objects) if (/tree/i.test(o.name)) dot(o, 1.7 * unit, ink('tree'));
  for (const o of objects) if (/^(yp|de)?Mine/i.test(o.name)) dot(o, 3 * unit, ink('mine'));
  for (const o of objects) if (/^(Native)?Socket/i.test(o.name)) dot(o, 4 * unit, ink('muted'), true);
  for (const o of treasures) dot(o, 2.6 * unit, ink('ink'), true);
  for (const p of r.players) for (const o of objects) if (o.owner === p.slot_id) dot(o, (/town|TC$|wagon/i.test(o.name) ? 7 : 2.6) * unit, ink(`p${(p.slot_id - 1) % 8 + 1}`), true);
  const swatch = (name, text) => el('span', {}, el('span', { className: 'key', style: `background:var(--${name})` }), text);
  return section('Map at the start', null, canvas, el('div', { className: 'legend', style: 'margin:12px 0 0' },
    ...r.players.map((p) => el('span', {}, key(p), p.name)), swatch('mine', 'mine'), swatch('muted', 'trading post site'), swatch('ink', 'treasure'), swatch('tree', 'trees')));
}

function chat(r) {
  // A line is stored once per player who sees it.
  const seen = new Set(), lines = [];
  for (const m of r.chat) {
    const id = `${m.time}|${m.from_id}|${m.message}`;
    if (!seen.has(id) && m.message) { seen.add(id); lines.push(m); }
  }
  const by = new Map(r.players.map((p) => [p.slot_id, p]));
  const said = lines.filter((m) => m.from_id !== 0), game = lines.filter((m) => m.from_id === 0 && m.time > 0);
  const flare = /^(-?\d+\.\d{6} ){3}\d+$/; // a map flare is sent as a message with the place
  const table = (list) => el('div', { className: 'list' }, el('table', {}, ...list.map((m) => {
    const p = by.get(m.from_id);
    if (p && flare.test(m.message)) return row('td', [clock(m.time), el('td', { className: 'muted' }, key(p), `${p.name} flared the map`)]);
    return row('td', [clock(m.time), el('td', {}, p && key(p), p && el('strong', {}, `${p.name}: `), plain(m.message))]);
  })));
  return section('Chat', null, said.length ? table(said) : el('p', { className: 'muted' }, 'Nobody said anything.'),
    game.length ? el('details', {}, el('summary', {}, `Messages from the game (${game.length})`), table(game)) : null);
}

function report(parsed, file) {
  const r = parsed.summary, map = startingMap(r);
  return [
    matchHeader(r, file, parsed),
    r.warnings.length ? el('section', { className: 'warn' }, el('h2', {}, 'This replay may not be read correctly'), ...r.warnings.map((w) => el('p', {}, w))) : null,
    playerTable(r), activityChart(r), buildOrders(r), ...totals(r),
    map ? el('div', { className: 'two' }, chat(r), map) : chat(r),
  ].filter(Boolean);
}

// ---- opening a file ---------------------------------------------------------

async function read(file) {
  const status = $('status'), out = $('report');
  out.hidden = $('tip').hidden = true;
  status.textContent = `Reading ${file.name}…`;
  await new Promise((done) => setTimeout(done, 30)); // let the line above appear
  try {
    lookup = await names;
    const parsed = await open(new Uint8Array(await file.arrayBuffer()));
    out.replaceChildren(...report(parsed, file));
    out.hidden = false;
    status.textContent = '';
  } catch (e) {
    console.error(e);
    status.textContent = `Could not read ${file.name}. Is it an Age of Empires III: Definitive Edition replay? (${e.message})`;
  }
}

$('file').onchange = (e) => { if (e.target.files[0]) read(e.target.files[0]); e.target.value = ''; };
addEventListener('scroll', () => { $('tip').hidden = true; });
addEventListener('dragover', (e) => { e.preventDefault(); $('drop').classList.add('over'); });
addEventListener('dragleave', (e) => { if (!e.relatedTarget) $('drop').classList.remove('over'); });
addEventListener('drop', (e) => {
  e.preventDefault();
  $('drop').classList.remove('over');
  if (e.dataTransfer.files[0]) read(e.dataTransfer.files[0]);
});
