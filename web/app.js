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
const names = Promise.all([json('names.json', { ages: [], units: {}, techs: {} }), json('cards.json', { cards: {}, civs: {} }), json('icons.json', {})])
  .then(([texts, cards, icons]) => ({ ...texts, cards, icons }));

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
const announcements = (r) => r.chat.filter((m) => m.from_id === 0 && m.time > 0 && m.message).map((m) => ({ ...m, text: plain(m.message) }));

/** When each age was reached, as the game announced it in any of its languages, with the order that led to it. */
function agesReached(r, player) {
  const name = title(player).replaceAll('\u00a0', ' '), ages = [];
  for (const m of r.said) {
    const text = m.text.replaceAll('\u00a0', ' ').trim();
    const age = lookup.ages.findIndex((forms) => forms.some((form) => form.replace('%s', () => name) === text)) + 1;
    if (!age || ages.some((a) => a.age === age)) continue;
    const since = ages.at(-1)?.time ?? 0;
    ages.push({ age, time: m.time, order: player.summary.age_ups.filter((o) => o.time <= m.time && o.time >= since).at(-1) });
  }
  return ages;
}

/**
 * Marks orders that the game reported as done. It tells the owner "X improvement
 * complete." and, for some cards, "X Shipment has arrived."; other orders stay unmarked.
 */
function confirm(r, player, orders, ending) {
  const mine = r.said.filter((m) => m.to_id === player.slot_id && m.text.endsWith(ending));
  const used = new Set();
  for (const o of orders) {
    if (o.cancelled) continue;
    const done = mine.find((m) => !used.has(m) && m.time >= o.time && m.text === o.text + ending);
    if (done) { used.add(done); o.done = done.time; }
  }
  return orders;
}

/** Works out everything the views share, once per replay. */
function prepare(r) {
  r.said = announcements(r);
  r.end = r.duration_seconds * 1000;
  // Research and shipments are matched by their English names.
  r.english = r.said.some((m) => / (AGE!|improvement complete\.|Shipment has arrived\.)$/.test(m.text));
  r.players.sort((a, b) => a.team_id - b.team_id || a.slot_id - b.slot_id);
  const first = Math.min(Math.max(r.settings.starting_age_id ?? 0, 0), 4);
  for (const p of r.players) {
    const s = p.summary;
    p.ages = agesReached(r, p).filter((a) => a.age > first);
    // A game resumed from a save starts in a later age than the settings say.
    p.firstAge = p.ages.length ? p.ages[0].age - 1 : r.resumed_at_ms ? null : first;
    p.units = p.build_order.filter((o) => o.action === 'train').map((o) => ({ time: o.time, name: o.name, text: english('units', o.name), count: o.count ?? 1 }));
    p.buildings = p.build_order.filter((o) => o.action === 'build').map((o) => ({ time: o.time, name: o.name, text: english('units', o.name), count: 1 }));
    p.cards = confirm(r, p, s.shipments.map((o) => {
      const place = String(o.card).match(/^(federal )?card #(\d+)$/);
      return { time: o.time, card: o.card, text: place ? `Unknown ${place[1] ?? ''}card` : english('techs', o.card), cancelled: o.cancelled };
    }), ' Shipment has arrived.');
    const isAge = new Set(s.age_ups.map((a) => a.tech_name));
    const techs = new Map();
    for (const o of s.researches) {
      if (isAge.has(o.tech_name)) continue;
      const known = techs.get(o.tech_name);
      if (known) known.orders += 1; else techs.set(o.tech_name, { time: o.time, name: o.tech_name, text: english('techs', o.tech_name), orders: 1 });
    }
    p.techs = confirm(r, p, [...techs.values()], ' improvement complete.');
    p.ageOrders = s.age_ups.map((o) => ({ time: o.time, name: o.tech_name, text: english('techs', o.tech_name), done: p.ages.find((a) => a.order === o)?.time }));
    p.trades = s.market_trades.map((o) => ({ time: o.time, text: `${o.action === 'buy' ? 'Buy' : 'Sell'} ${o.amount} ${o.resource}` }));
    p.commandCount = total(Object.values(p.commands));
    p.controlGroups = p.commands.control_group ?? 0;
    p.steps = [
      ...p.units.map((o) => ({ ...o, kind: 'Unit' })), ...p.buildings.map((o) => ({ ...o, kind: 'Building' })),
      ...p.techs.map((o) => ({ ...o, kind: 'Research' })), ...p.cards.map((o) => ({ ...o, kind: 'Shipment' })),
      ...p.ageOrders.map((o) => ({ ...o, kind: 'Age-up' })), ...p.trades.map((o) => ({ ...o, kind: 'Market', count: 1 })),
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
      if (o.count && last?.kind === o.kind && last.text === o.text && o.time - last.until < 2000) { last.count += o.count; last.until = o.time; } else merged.push({ ...o, until: o.time });
    }
    for (const o of merged) list.push({ time: o.time, player: p, kind: `${o.kind} order`, text: o.count > 1 ? `${o.text}, ${o.count} orders` : o.text, basis: o.cancelled ? 'Cancelled' : 'Order only' });
    if (p.resigned) list.push({ time: p.resign_time, player: p, kind: 'Resign', text: 'Resigned', basis: '' });
  }
  for (const m of r.said) {
    const personal = /^Your? |( improvement complete| Shipment has arrived)\.$/.test(m.text), id = `${m.time}|${m.text}|${personal ? m.to_id : ''}`;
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

function facts(r) {
  const s = r.settings, map = s.map_name || s.map_set.replace(/\.xs$/i, '') || 'Unknown';
  const list = [], fact = (name, value) => { if (value || value === 0) list.push([name, String(value)]); };
  const teams = new Map();
  for (const p of r.players) teams.set(p.team_id, (teams.get(p.team_id) ?? 0) + 1);
  fact('Map', map);
  fact('Format', teams.size > 1 ? [...teams.values()].join('v') : `${r.players.length} players`);
  fact('Length', clock(r.end));
  fact('Game', plain(s.game_name));
  fact('Speed', s.game_speed);
  fact('Starting age', s.starting_age);
  if (r.players.some((p) => p.ai)) fact('AI difficulty', s.difficulty);
  if (r.resumed_at_ms) fact('Resumed from a save at', clock(r.resumed_at_ms));
  fact('Game build', r.build);
  return panel('Match', '', el('div', { className: 'scroll wide' }, table(list.map(([name]) => name), [row(list.map(([, value]) => value))])));
}

const won = (r, p) => Boolean(r.winner && (r.winner.slot_id === p.slot_id || (r.winner.team_id != null && r.winner.team_id === p.team_id)));

function result(r, p) {
  if (p.resigned) return `Resigned ${clock(p.resign_time)}`;
  return r.winner ? (won(r, p) ? 'Won' : 'Lost') : 'Not recorded';
}

function players(r) {
  const minutes = r.duration_seconds / 60, rate = (n) => (minutes ? (n / minutes).toFixed(0) : '');
  const group = (text, span, css = 'edge') => el('th', { colSpan: span, className: css }, text);
  const heads = ['Player', 'Team', 'Civilization', ['HC level', 'n'], 'Result', ['II', 'n edge'], ['III', 'n'], ['IV', 'n'], ['V', 'n'], ...(r.english ? [['Research done', 'n edge']] : []),
    ['Commands/min', r.english ? 'n' : 'n edge'], ['Without control groups', 'n']];
  const rows = r.players.map((p) => row([
    el('span', {}, label(p), p.clan ? el('span', { className: 'muted' }, ` [${plain(p.clan)}]`) : null, p.ai ? el('span', { className: 'muted' }, ' AI') : null),
    p.team_id > 0 ? String(p.team_id) : '', p.civ, [p.home_city_level && p.home_city_level < 1000 ? String(p.home_city_level) : '', 'n'], result(r, p),
    ...[1, 2, 3, 4].map((age) => { const a = p.ages.find((x) => x.age === age); return [a ? clock(a.time) : '–', age === 1 ? 'n edge' : 'n']; }),
    ...(r.english ? [[String(p.techs.filter((t) => t.done).length), 'n edge']] : []), [rate(p.commandCount), r.english ? 'n' : 'n edge'], [rate(p.commandCount - p.controlGroups), 'n'],
  ]));
  return panel('Players', 'Results come from resignations.', el('div', { className: 'scroll wide' }, el('table', {},
    el('thead', {}, el('tr', { className: 'group' }, group('', 5, ''), group('Age reached', 4), group('Activity', r.english ? 3 : 2)), row(heads, 'th')),
    el('tbody', {}, ...rows))));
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
        c.text, `Ordered ${clock(c.time)}`, c.cancelled ? 'Cancelled' : c.done ? `Arrived ${clock(c.done)}` : 'The game did not announce its arrival'))));
  });
  const minutes = r.end / 60000, step = [1, 2, 5, 10, 20, 30, 60].find((n) => minutes / n <= (innerWidth < 700 ? 6 : 16)) ?? 120;
  const axis = el('div', { className: 'axis' });
  for (let m = 0; m < minutes; m += step) axis.append(el('span', { style: `left:${at(m * 60000)}` }, `${m}:00`));
  const mark = (css, text) => el('span', {}, el('i', { className: css }), text);
  return panel('Ages and shipments', '', body(...lanes, el('div', { className: 'lane', style: 'margin:0' }, el('span', {}), axis)),
    el('div', { className: 'legend' }, mark('done', 'Shipment arrived'), mark('', 'Shipment ordered'), mark('gone', 'Shipment cancelled'), mark('hatch', 'Advancing to the next age')));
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
  return panel(heading, note, body(plot));
}

function charts(r) {
  const minutes = Math.max(1, Math.floor(r.duration_seconds / 60));
  const make = (values) => r.players.map((player) => ({ player, values: values(player) }));
  const commands = make((p) => p.commands_per_minute.slice(0, minutes));
  const research = make((p) => Array.from({ length: minutes + 1 }, (_, i) => p.techs.filter((t) => t.done && t.done < i * 60000).length));
  const group = (text) => el('th', { colSpan: r.players.length, className: 'edge' }, text);
  const cells = (series, i) => series.map((s, n) => [i < s.values.length ? String(s.values[i]) : '', n ? 'n' : 'n edge']);
  return [
    el('div', { className: r.english ? 'two' : '' },
      chart('Commands per minute', 'Without control groups', commands, (i) => `${i}:00 to ${i + 1}:00`, innerWidth < 700 ? 360 : r.english ? 580 : 1190),
      r.english ? chart('Research completed', 'Running total, without age-ups', research, (i) => `By ${i}:00`, innerWidth < 700 ? 360 : 580) : null),
    el('section', { className: 'panel' }, el('details', {}, el('summary', {}, 'Chart values by minute'), el('div', { className: 'scroll tall' }, el('table', {},
      el('thead', {}, el('tr', { className: 'group' }, el('th', {}), group('Commands'), r.english ? group('Research completed') : null),
        row(['Minute', ...(r.english ? [0, 1] : [0]).flatMap(() => r.players.map((p, n) => [label(p), n ? 'n' : 'n edge']))], 'th')),
      el('tbody', {}, ...Array.from({ length: minutes + 1 }, (_, i) => row([String(i), ...cells(commands, i), ...(r.english ? cells(research, i) : [])]))))))),
  ];
}

const COMMANDS = {
  move: 'Move or target', control_group: 'Control group', train: 'Train or ship', train_build: 'Place building', research: 'Research', set_gather_point: 'Set gather point',
  ai_chat: 'AI chat or request to an AI', pay_foundation: 'Pay for foundation', toggle_garrison_mode: 'Garrison mode on or off', lombard_deposit: 'Lombard deposit', trade_monopoly: 'Start Trade Monopoly',
  set_stance: 'Set stance', market_trade: 'Market trade', cancel: 'Cancel or eject', production_queue: 'Production queue', ability: 'Use ability', garrison: 'Garrison', delete: 'Delete', stop: 'Stop',
};

function commandTable(r) {
  const kinds = [...new Set(r.players.flatMap((p) => Object.keys(p.commands)))].sort((a, b) => total(r.players.map((p) => p.commands[b] ?? 0)) - total(r.players.map((p) => p.commands[a] ?? 0)));
  const readable = (k) => COMMANDS[k] ?? (k[0].toUpperCase() + k.slice(1)).replace(/_/g, ' ');
  return el('section', { className: 'panel' }, el('details', {}, el('summary', {}, 'Commands by type'), table(['Command', ...r.players.map((p) => [label(p), 'n'])],
    [...kinds.map((k) => row([readable(k), ...r.players.map((p) => [String(p.commands[k] ?? 0), 'n'])])), row(['Total', ...r.players.map((p) => [String(p.commandCount), 'n'])], 'td', 'agerow')])));
}

const overview = (r) => [facts(r), players(r), timeline(r), ...charts(r), commandTable(r)];

// ---- build orders -----------------------------------------------------------

/** [image, age, amount, limit] of a card for this player's civilization. */
const cardOf = (p, card) => lookup.cards.civs[p.civ]?.[card.toLowerCase()] ?? lookup.cards.cards[card.toLowerCase()] ?? [];

/** A player's decks as the home city shows them: by age, with the real card art. The deck of this game comes first, with the orders on it. */
function decks(p) {
  const sent = p.cards.filter((c) => !c.cancelled), sequence = [...new Set(sent.map((c) => c.card))];
  const tile = (card, used) => {
    const [image, age, amount, limit] = cardOf(p, card), text = english('techs', card);
    const orders = used ? sent.filter((c) => c.card === card) : [], times = orders.map((c) => clock(c.time)).join(', '), place = sequence.indexOf(card) + 1;
    const node = el('div', { className: used && !orders.length ? 'tile unsent' : 'tile', tabIndex: 0, role: 'img', ariaLabel: used ? `${text}, ${times ? `card ${place}, ordered ${times}` : 'not ordered'}` : text },
      el('div', { className: 'art' }, image ? el('img', { src: `cards/${image}.webp`, alt: '', loading: 'lazy', width: 56, height: 56 }) : el('span', {}, text), amount ? el('b', {}, String(amount)) : null, limit === -1 ? el('i', {}, '∞') : limit > 1 ? el('i', {}, `${limit}×`) : null,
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
    holder.replaceChildren(...[d ? null : el('p', { className: 'muted' }, 'This replay does not show which deck was used. That is always so for AI players.'),
      ...AGES.map((name, age) => line(name, cards.filter((c) => c.age === age))), line('?', cards.filter((c) => c.age == null)), line(d ? 'Other' : 'Sent', others)].filter(Boolean));
  };
  const options = used ? list : [null, ...list];
  const menu = options.length > 1 ? el('select', { ariaLabel: `Decks of ${title(p)}`, onchange: (e) => show(options[e.target.value]) },
    ...options.map((d, i) => el('option', { value: i }, !d ? 'Deck not known' : `${plain(d.name) || `Deck ${i + 1}`}${d === used ? ' (used)' : ''}`))) : null;
  show(options[0]);
  return el('section', { className: 'panel' }, el('header', {}, el('h2', {}, label(p)), menu ?? (used ? el('span', {}, plain(used.name)) : null), note), holder);
}

/** The picture of what was ordered, or an empty cell. Trades have none. */
function icon(p, o) {
  const card = o.card && cardOf(p, o.card)[0], small = lookup.icons[o.kind === 'Unit' || o.kind === 'Building' ? 'units' : 'techs']?.[o.name];
  return card || small ? el('img', { src: card ? `cards/${card}.webp` : `icons/${small}.webp`, alt: '', loading: 'lazy', width: 26, height: 26 }) : el('span', {});
}

function buildOrders(r) {
  const kinds = { Villager: 'Villagers', Unit: 'Other units', Building: 'Buildings', Research: 'Research', Shipment: 'Shipments', 'Age-up': 'Age-ups', Market: 'Market' }, names = Object.keys(kinds), on = new Set(names), holder = el('div', {});
  let limit = 10;
  const group = (o) => (o.kind === 'Unit' && VILLAGER.test(o.name) ? 'Villager' : o.kind);
  const line = (p) => (o) => (o.reached ? el('div', { className: 'line agerow reached' }, el('span', {}, clock(o.time)), el('span', {}), el('span', {}, `✓ ${o.text} reached`)) : order(p, o));
  const order = (p, o) => el('div', { className: o.kind === 'Age-up' ? 'line agerow' : 'line' }, el('span', { className: 't' }, clock(o.time)), icon(p, o),
    el('span', {}, el('span', { className: o.cancelled ? 'off' : '' }, o.text), o.count > 1 ? el('span', { className: 'muted' }, `, ${o.count}x`) : null,
      o.cancelled ? el('span', { className: 'muted' }, ' cancelled') : null, o.done ? ' ' : null, o.done ? el('span', { className: 'ok' }, `✓ ${clock(o.done)}`) : null,
      o.kind === 'Unit' || o.kind === 'Building' ? null : el('span', { className: 'kind' }, o.kind)));
  const draw = () => {
    const minutes = Math.min(limit, Math.ceil(r.end / 60000)), rows = [];
    const cells = r.players.map((p) => {
      const byMinute = Array.from({ length: minutes }, () => []);
      const reached = p.ages.map((a) => ({ time: a.time, kind: 'Age-up', text: `Age ${AGES[a.age]}`, reached: true }));
      for (const o of [...p.steps, ...reached].sort((a, b) => a.time - b.time)) {
        const slot = byMinute[Math.floor(o.time / 60000)], last = slot?.at(-1);
        if (!slot || !on.has(group(o))) continue;
        if (last && last.kind === o.kind && last.text === o.text && o.count) last.count += o.count; else slot.push({ ...o });
      }
      return byMinute;
    });
    for (let m = 0; m < minutes; m++) if (cells.some((c) => c[m].length)) rows.push(row([[`${m}:00`, 't'], ...cells.map((c, i) => el('div', {}, ...c[m].map(line(r.players[i]))))]));
    holder.replaceChildren(el('div', { className: 'scroll' }, el('table', { className: 'minutes', style: `min-width:${84 + 250 * r.players.length}px` },
      el('thead', {}, row(['Minute', ...r.players.map((p) => [label(p), 'edge'])], 'th')), el('tbody', {}, ...rows))));
  };
  const range = el('select', { ariaLabel: 'Part of the game', onchange: (e) => { limit = Number(e.target.value); draw(); } },
    ...[[5, 'First 5 minutes'], [10, 'First 10 minutes'], [15, 'First 15 minutes'], [1e9, 'Whole game']].map(([v, text]) => el('option', { value: v, selected: v === limit }, text)));
  const boxes = names.map((k) => el('input', { type: 'checkbox', checked: true, onchange: (e) => { if (e.target.checked) on.add(k); else on.delete(k); draw(); } }));
  const all = (checked) => el('button', { className: 'button', onclick: () => { boxes.forEach((b, i) => { b.checked = checked; if (checked) on.add(names[i]); else on.delete(names[i]); }); draw(); } }, checked ? 'All' : 'None');
  draw();
  return [panel('Build orders', '', holder,
    info('How sure is this?', 'A replay records what players tried, not what worked.',
      'If someone clicks Settler without enough food, it looks the same in the file as a click that worked. So for most lines we know when it was ordered, but not whether it happened.',
      '“5x” counts all the tries in that minute. People often click again when nothing happens, so the real number can be lower.',
      '✓ 4:28 means the game itself announced that it was finished at 4:28. Those lines are certain.'),
    el('div', { className: 'controls full' }, range, ...names.map((k, i) => el('label', {}, boxes[i], kinds[k])), all(true), all(false))),
  el('div', { className: 'section' }, el('h2', {}, 'Decks'), el('p', {}, 'Faded cards were not ordered. The blue number is the order in which cards were first ordered, with the time below.')),
  el('div', { className: 'cols' }, ...r.players.map(decks))];
}

// ---- map --------------------------------------------------------------------

function mapView(r) {
  const { size_x: sx, size_z: sz, terrain: t, objects, treasures, trade_routes: routes } = r.map;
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
  b.strokeStyle = ink('muted'); b.lineWidth = 1.1 * unit; b.setLineDash([3 * unit, 3 * unit]);
  for (const route of routes) { b.beginPath(); route.points.forEach((p, i) => (i ? b.lineTo(...p) : b.moveTo(...p))); b.stroke(); }
  b.setLineDash([]);
  b.restore();
  edge(); b.strokeStyle = '#aeb7c3'; b.lineWidth = unit; b.stroke();
  for (const o of objects) if (/tree/i.test(o.name)) dot(b, o.x, o.z, 1.7, ink('tree'));
  for (const o of objects) if (/^(yp|de)?Mine/i.test(o.name)) dot(b, o.x, o.z, 2.8, ink('mine'));
  for (const o of objects) if (/^(Native)?Socket/i.test(o.name)) dot(b, o.x, o.z, 3.6, ink('site'));
  for (const o of treasures) dot(b, o.x, o.z, 2.4, ink('treasure'));

  const [canvas, g] = layer();
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Map with the orders of each player at the chosen time');
  const shade = new Map(r.players.map((p) => [p.slot_id, ink(`p${hue(p)}`)]));
  const orders = r.orders.filter((o) => shade.has(o[1])), built = orders.filter((o) => o[4] === 2);
  const start = objects.filter((o) => shade.has(o.owner) && !/^crate/i.test(o.name));
  const sizeOf = (o) => (/town|TC$|wagon/i.test(o.name) ? 6.5 : 2);
  const layers = { 'Starting units': true, 'Buildings placed': true, Moves: true, 'Attack-moves': true };
  const FADE = 8000; // game time for which an order stays visible
  let now = r.end, speed = 30, running = false;
  const draw = () => {
    g.save(); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N); g.drawImage(ground, 0, 0); g.restore();
    if (layers['Starting units']) {
      for (const o of start) dot(g, o.x, o.z, sizeOf(o) + 1, '#fff');
      for (const o of start) dot(g, o.x, o.z, sizeOf(o), shade.get(o.owner));
    }
    if (layers['Buildings placed']) for (const o of built) {
      if (o[0] > now) break;
      const s = 2.9 * unit;
      g.fillStyle = '#fff'; g.fillRect(o[2] - s - unit, o[3] - s - unit, 2 * (s + unit), 2 * (s + unit));
      g.fillStyle = shade.get(o[1]); g.fillRect(o[2] - s, o[3] - s, 2 * s, 2 * s);
    }
    let low = 0, high = orders.length;
    while (low < high) { const mid = (low + high) >> 1; if (orders[mid][0] < now - FADE) low = mid + 1; else high = mid; }
    for (let i = low; i < orders.length && orders[i][0] <= now; i++) {
      const [time, slot, x, z, kind] = orders[i], s = 4 * unit;
      if (kind === 2 || !layers[kind ? 'Attack-moves' : 'Moves']) continue;
      g.globalAlpha = 1 - (now - time) / FADE; g.strokeStyle = shade.get(slot); g.lineWidth = 1.5 * unit;
      g.beginPath();
      if (kind) { g.moveTo(x - s, z); g.lineTo(x + s, z); g.moveTo(x, z - s); g.lineTo(x, z + s); } else g.arc(x, z, 3 * unit, 0, 7);
      g.stroke();
    }
    g.globalAlpha = 1;
  };

  const feed = el('tbody', {}), main = r.events.filter((e) => e.kind !== 'Market order');
  let shown = -1;
  const list = () => {
    let count = 0;
    while (count < main.length && main[count].time <= now) count++;
    if (count === shown) return;
    shown = count;
    feed.replaceChildren(...main.slice(Math.max(0, count - 40), count).reverse().map((e) => row([[clock(e.time), 'n t'], e.player ? label(e.player) : '', el('span', {}, el('span', { className: 'muted' }, `${e.kind}: `), e.text)])));
  };
  const slider = el('input', { type: 'range', min: 0, max: Math.round(r.end), step: 1000, ariaLabel: 'Game time' });
  const out = el('output', {}), button = el('button', { className: 'button' }, 'Play');
  const show = () => { slider.value = now; out.textContent = clock(now); draw(); list(); };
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
  const swatch = (name, text) => el('span', {}, el('span', { className: 'key', style: `--bright:var(--${name})` }), text);
  return [el('div', { className: 'stage' },
    panel('Map', 'Orders only: squares are buildings as placed, circles are moves, crosses are attack-moves. Unit positions, battles and losses are not recorded.', body(el('div', { className: 'play' }, button, pace, slider, out),
      el('div', { className: 'controls', style: 'margin-top:8px' }, ...Object.keys(layers).map((name) => el('label', {}, el('input', { type: 'checkbox', checked: true, onchange: (e) => { layers[name] = e.target.checked; draw(); } }), name))), canvas,
      el('div', { className: 'legend', style: 'margin-top:8px' }, ...r.players.map(label), swatch('treasure', 'Treasure'), swatch('mine', 'Mine'), swatch('site', 'Trading post site'))), tag()),
    panel('Events up to this time', 'Newest first', el('div', { className: 'scroll feed', style: 'max-height:720px', tabIndex: 0 }, el('table', {}, el('thead', {}, row([['Time', 'n'], 'Player', 'Event'], 'th')), feed))))];
}

// ---- event log --------------------------------------------------------------

function save(name, type, text) {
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
    holder.replaceChildren(table([['Time', 'n'], 'Player', 'Type', 'Event', ''], found.slice(0, LIMIT).map((e) => row([[clock(e.time), 'n t'], e.player ? label(e.player) : '', [e.kind, 'muted'], e.text, [e.basis, 'muted']]))));
  };
  const pick = (name, options, change) => el('select', { ariaLabel: name, onchange: (e) => { change(e.target.value); draw(); } }, ...options.map(([value, label]) => el('option', { value }, label)));
  const csv = () => {
    // A leading quote keeps spreadsheets from running player text as a formula.
    const cell = (v) => `"${String(v).replace(/^[=+\-@\t]/, "'$&").replace(/"/g, '""')}"`;
    save(`${file.name.replace(/\.[^.]*$/, '')}-events.csv`, 'text/csv', '\ufeff' + [['time_ms', 'time', 'player', 'type', 'event', 'note'], ...found.map((e) => [e.time, clock(e.time), e.player ? title(e.player) : '', e.kind, e.text, e.basis])].map((x) => x.map(cell).join(',')).join('\r\n'));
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
  const views = [['Overview', overview], ['Build orders', buildOrders], ['Map', mapView], ['Event log', eventLog]];
  const page = el('div', { className: 'page', role: 'tabpanel' });
  const tabs = views.map(([name, make]) => {
    const tab = el('button', { role: 'tab' }, name);
    tab.onclick = () => {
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
  $('actions').replaceChildren(el('button', { className: 'button', onclick: () => save(`${file.name.replace(/\.[^.]*$/, '')}.json`, 'application/json', parsed.full()) }, 'Export JSON'));
  tabs[0].click();
  const warnings = [...r.warnings];
  if (!r.english && (r.end > 600000 || r.players.some((p) => p.ages.length))) {
    warnings.push('No messages in English were found, so the game probably ran in another language. Ages reached can still be confirmed, but completed research and arrived shipments cannot.');
  }
  return [...warnings.map((w) => el('div', { className: 'warn' }, w)), bar, page];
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
    $('intro').hidden = true;
    scrollTo(0, 0);
    status.textContent = file.name;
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
