// The page owns persistence and routing; cryptography lives in the wasm module
// and, for storage, in the browser's own WebCrypto. Payloads ride in the
// fragment, which browsers never transmit, so moving between the three steps
// is the transport.

import init, {
  axis,
  openRound,
  inviteFor,
  inspectInvite,
  closeRound,
  roundSummary,
  upgradeRound,
  answerInvite,
  readReply,
  legOf,
} from './pkg/bracket_wasm.js';

import * as vault from './vault.js';
import { fileAnswer, fileInvite, recordAnswer } from './filing.js';
import { settle } from './interval.js';

const VAULT_KEY = 'bracket/vault/v1';

let AXIS = null;
let VAULT = null;
let STORE = { rounds: [], pending: [], myName: '' };

/* ---------- the six relations ------------------------------------------- */
//
// `group` collapses them to the only question being asked. `box` is where the
// other range sits in the diagram, on the same axis as yours. Those
// coordinates are schematic: the protocol never says where their range is or
// how far away, so drawing to scale would invent a distance nobody revealed.

const YOURS = [95, 150];

const RELATIONS = {
  above:        { group: 'higher', icon: '⬆️', label: 'Above',           box: [165, 200], says: 'puts you above your whole range' },
  covers_upper: { group: 'higher', icon: '↗️', label: 'Leans high',      box: [125, 190], says: 'overlaps your range and reaches higher' },
  brackets:     { group: 'agree',  icon: '🤝', label: 'Agrees, wider',   box: [75, 175],  says: 'covers your whole range, and more' },
  inside:       { group: 'agree',  icon: '🎯', label: 'Agrees, tighter', box: [108, 138], says: 'falls inside your range' },
  covers_lower: { group: 'lower',  icon: '↘️', label: 'Leans low',       box: [55, 120],  says: 'overlaps your range and reaches lower' },
  below:        { group: 'lower',  icon: '⬇️', label: 'Below',           box: [36, 80],   says: 'puts you below your whole range' },
};

const GROUPS = { higher: '📈', agree: '🤝', lower: '📉' };
const toneClass = (relation) => `tone-${RELATIONS[relation]?.group ?? 'agree'}`;

/* ---------- storage ----------------------------------------------------- */

async function flush() {
  if (!VAULT) return false;
  try {
    localStorage.setItem(VAULT_KEY, JSON.stringify(await vault.seal(VAULT, STORE)));
    return true;
  } catch {
    return false;
  }
}

/* ---------- helpers ----------------------------------------------------- */

const $ = (id) => document.getElementById(id);

/* Bind a handler to an element that a given copy of the page may not have.

   The entry page is the one file whose URL cannot carry a build tag, so a
   browser can pair a cached page with this script: the tag stops a new page
   reaching old assets, and nothing stops an old page reaching new ones,
   because each file expires on its own timer. Binding directly would throw
   while this module loads, on an element added after that page was written,
   and the result is not a stale page but a blank one. */
const on = (id, event, handler) => {
  const node = $(id);
  if (node) node.addEventListener(event, handler);
};

/* ---------- currency ---------------------------------------------------- */
//
// The crate decides which currencies exist, because the axis bounds have to be
// plausible salaries in each of them. Only the flag is held here: there is no
// locale data for flags, while the symbol can be asked for rather than listed,
// which is one fewer table to drift.

const FLAGS = {
  GBP: '\u{1F1EC}\u{1F1E7}',
  USD: '\u{1F1FA}\u{1F1F8}',
  EUR: '\u{1F1EA}\u{1F1FA}',
  CHF: '\u{1F1E8}\u{1F1ED}',
  CAD: '\u{1F1E8}\u{1F1E6}',
  AUD: '\u{1F1E6}\u{1F1FA}',
  NZD: '\u{1F1F3}\u{1F1FF}',
  SGD: '\u{1F1F8}\u{1F1EC}',
};

const money = (value, currency) =>
  new Intl.NumberFormat(navigator.language || 'en-GB', {
    style: 'currency',
    currency,
    maximumFractionDigits: 0,
  }).format(value);

/** The symbol the reader's own locale uses for a currency. */
const symbolOf = (currency) =>
  new Intl.NumberFormat(navigator.language || 'en-GB', { style: 'currency', currency })
    .formatToParts(0)
    .find((part) => part.type === 'currency')?.value ?? currency;

/** A chooser over the currencies the crate offers. */
function currencyChooser(selected) {
  const select = document.createElement('select');
  select.id = 'currency';
  for (const code of AXIS.currencies) {
    const option = document.createElement('option');
    option.value = code;
    option.textContent = `${FLAGS[code] ?? ''} ${symbolOf(code)}  ${code}`.trim();
    option.selected = code === selected;
    select.append(option);
  }
  const label = element('label', null, 'Currency');
  label.setAttribute('for', select.id);
  return { label, select, value: () => select.value };
}

const when = (stamp) =>
  new Date(stamp).toLocaleDateString(navigator.language || 'en-GB', {
    day: 'numeric',
    month: 'short',
  });

function clear(node) {
  while (node.firstChild) node.removeChild(node.firstChild);
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** Emoji say nothing to a screen reader, so the text beside them carries it. */
function icon(glyph) {
  const node = element('span', null, glyph);
  node.setAttribute('aria-hidden', 'true');
  return node;
}

// A name is limited by its length in bytes, not in characters, so there is no
// maxLength on the inputs that take one: a cap in UTF-16 units would be wrong
// for every name that is not plain ASCII, promising room the limit does not
// have. The crate refuses an over-long one and says how many bytes it was.
const message = (error) => String((error && error.message) || error);
const linkFor = (fragment) => `${location.href.split('#')[0]}#${fragment}`;

function show(panel) {
  for (const section of document.querySelectorAll('main > section')) {
    section.hidden = section.id !== panel;
  }
  $('lock-now').hidden = VAULT === null;
}

function fail(text) {
  $('error-text').textContent = text;
  show('panel-error');
}

/* ---------- diagram ----------------------------------------------------- */

const SVG = 'http://www.w3.org/2000/svg';

function svgNode(tag, attributes) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) {
    node.setAttribute(key, String(value));
  }
  return node;
}

/**
 * Two bars on one axis, under a dimension line carrying a question mark where
 * the measurement would go.
 *
 * The bars show which way the two ranges sit. The question mark is the honest
 * part: the protocol discloses the relation and never the distance, so the
 * axis has no scale and there is no number to write on it.
 */
function diagram(relation) {
  const shape = RELATIONS[relation];
  if (!shape) return null;

  const svg = svgNode('svg', {
    class: 'diagram',
    viewBox: '0 0 210 66',
    role: 'img',
    'aria-label': `Their salary range ${shape.says}. How far apart is never disclosed.`,
  });

  svg.append(svgNode('rect', { class: 'axis', x: 30, y: 23, width: 176, height: 1 }));

  for (const [text, y] of [['you', 15], ['them', 41]]) {
    const node = svgNode('text', { x: 0, y });
    node.textContent = text;
    svg.append(node);
  }

  const bar = (className, [from, to], y) =>
    svgNode('rect', { class: className, x: from, y, width: to - from, height: 10, rx: 5 });

  svg.append(bar('mine', YOURS, 6));
  svg.append(bar('theirs', shape.box, 32));

  // Dimension line: witness ticks at each end, the rule broken for the mark.
  const RULE = 57;
  for (const x of [30, 206]) {
    svg.append(svgNode('path', { class: 'dim', d: `M${x} 51 V63` }));
  }
  svg.append(svgNode('path', { class: 'dim', d: `M30 ${RULE} H94` }));
  svg.append(svgNode('path', { class: 'dim', d: `M116 ${RULE} H206` }));
  // Arrowheads, pointing outward to the witness lines.
  svg.append(svgNode('path', { class: 'dim', d: `M30 ${RULE} l6 -3 M30 ${RULE} l6 3` }));
  svg.append(svgNode('path', { class: 'dim', d: `M206 ${RULE} l-6 -3 M206 ${RULE} l-6 3` }));

  const unknown = svgNode('text', {
    class: 'unknown',
    x: 105,
    y: RULE + 4,
    'text-anchor': 'middle',
  });
  unknown.textContent = '?';
  svg.append(unknown);

  return svg;
}

function diagramBlock(relation) {
  const wrap = element('div', toneClass(relation));
  const picture = diagram(relation);
  if (picture) wrap.append(picture);
  wrap.append(element('p', 'diagram-note', 'Not to scale'));
  return wrap;
}

/* ---------- verdicts ----------------------------------------------------- */

function verdictLine(relation, text) {
  const shape = RELATIONS[relation];
  const box = element('p', `verdict ${toneClass(relation)}`);
  box.append(icon(shape?.icon ?? '•'), document.createTextNode(` ${text}`));
  return box;
}

function tallyOf(friends) {
  const counts = { higher: 0, agree: 0, lower: 0 };
  for (const friend of friends) {
    const group = RELATIONS[friend.answered?.relation]?.group;
    if (group) counts[group] += 1;
  }
  counts.total = counts.higher + counts.agree + counts.lower;
  return counts;
}

function renderOutcome(card, friends) {
  const counts = tallyOf(friends);
  if (counts.total === 0) return;

  let tone = 'agree';
  let glyph = '🤝';
  let text = 'They broadly agree with you.';
  if (counts.higher > counts.lower && counts.higher >= counts.agree) {
    tone = 'higher';
    glyph = '📈';
    text = 'Most put you higher than you put yourself.';
  } else if (counts.lower > counts.higher && counts.lower >= counts.agree) {
    tone = 'lower';
    glyph = '📉';
    text = 'Most put you lower than you put yourself.';
  }

  const box = element('p', `verdict tone-${tone}`);
  box.append(icon(glyph), document.createTextNode(` ${text}`));
  box.append(element('span', 'sub', `${counts.total} of ${friends.length} answered.`));
  card.append(box);

  const bar = element('div', 'bar');
  bar.setAttribute('role', 'presentation');
  for (const group of ['higher', 'agree', 'lower']) {
    if (counts[group] === 0) continue;
    const segment = element('span', `seg-${group}`);
    segment.style.flex = String(counts[group]);
    bar.append(segment);
  }
  card.append(bar);

  const tally = element('p', 'tally');
  for (const group of ['higher', 'agree', 'lower']) {
    const item = element('span');
    item.append(icon(GROUPS[group]));
    item.append(element('strong', `count-${group}`, ` ${counts[group]}`));
    item.append(document.createTextNode(` ${group}`));
    tally.append(item);
  }
  card.append(tally);
}

/* ---------- links to send ------------------------------------------------ */

function copyButton(text, label) {
  const button = element('button', 'quiet small', label);
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = '✓ Copied';
    } catch {
      button.textContent = 'Copy failed';
    }
    setTimeout(() => {
      button.textContent = label;
    }, 1600);
  });
  return button;
}

/** A copy button, with the long link tucked behind a disclosure. */
function sendable(parent, fragment, label) {
  const link = linkFor(fragment);
  const row = element('div', 'sendable');
  row.append(copyButton(link, label));
  parent.append(row);

  const reveal = element('details');
  reveal.append(element('summary', null, `Show link (${link.length.toLocaleString()} chars)`));
  const box = element('div', 'link-out', link);
  box.tabIndex = 0;
  reveal.append(box);
  parent.append(reveal);
}

/* ---------- band picker --------------------------------------------------- */

function buildPicker(host, legend, currency) {
  clear(host);
  host.append($('tpl-picker').content.cloneNode(true));
  const root = host.querySelector('fieldset');
  root.querySelector('.picker-legend').textContent = legend;

  const lo = root.querySelector('.band-lo');
  const hi = root.querySelector('.band-hi');
  const loOut = root.querySelector('.band-lo-out');
  const hiOut = root.querySelector('.band-hi-out');
  const jawLo = root.querySelector('.jaw-lo');
  const jawHi = root.querySelector('.jaw-hi');
  const labels = root.querySelectorAll('.band-label');

  lo.id = `${host.id}-lo`;
  hi.id = `${host.id}-hi`;
  labels[0].setAttribute('for', lo.id);
  labels[1].setAttribute('for', hi.id);
  for (const slider of [lo, hi]) slider.max = String(AXIS.bands);

  // Open on a span comfortably inside the cap, stated as a width and then
  // placed, rather than as a reach either side of the middle: the latter is
  // off by one and opened on a range the cap already refused.
  const middle = Math.round(AXIS.bands / 2);
  const opening = Math.max(1, Math.round(AXIS.maxWidth / 2));
  const start = Math.max(1, middle - Math.floor(opening / 2));
  lo.value = String(start);
  hi.value = String(Math.min(AXIS.bands, start + opening - 1));

  const band = (index) => AXIS.table[index - 1];

  /** Where a band index sits along the rail, as a fraction of its length. */
  function along(value) {
    const first = Number(lo.min);
    const last = Number(lo.max);
    return last === first ? 0 : (value - first) / (last - first);
  }

  /**
   * Where a native slider puts its thumb: inset by half a thumb at each end,
   * so a fraction of nought sits half a thumb in rather than off the edge.
   * The glyphs are placed by the same rule, which is what keeps them over the
   * handle they stand for instead of drifting towards the middle.
   */
  const at = (fraction) => `calc(${fraction} * (100% - var(--grab)) + var(--grab) / 2)`;

  function placeJaws() {
    jawLo.style.setProperty('--at-lo', at(along(Number(lo.value))));
    jawHi.style.setProperty('--at-hi', at(along(Number(hi.value))));
  }

  function refresh(moved) {
    // The handle being held keeps its value and the other gives way, so a
    // range wider than the cap is never shown rather than being refused after
    // the fact.
    const { lo: bottom, hi: top } = settle(
      Number(lo.value),
      Number(hi.value),
      moved === hi ? 'hi' : 'lo',
      AXIS,
    );
    lo.value = String(bottom);
    hi.value = String(top);

    const low = band(bottom);
    const high = band(top);
    loOut.textContent = money(low.lo, currency);
    hiOut.textContent = money(high.hi, currency);
    lo.setAttribute('aria-valuetext', `from ${money(low.lo, currency)}`);
    hi.setAttribute('aria-valuetext', `up to ${money(high.hi, currency)}`);

    // Dragging fires `input` per step. The text is kept current silently and
    // spoken once the movement settles, so it does not bury the slider's own
    // value report.
    placeJaws();

    // With both handles on one rail they can land on the same band, and the
    // one underneath can no longer be grabbed. Whichever was moved last is
    // put on top, so the next drag picks up the one the reader just used.
    lo.style.zIndex = moved === lo ? '2' : '1';
    hi.style.zIndex = moved === hi ? '2' : '1';
  }

  for (const slider of [lo, hi]) {
    slider.addEventListener('input', () => refresh(slider));
  }

  /** Move one end by whole bands, keeping the pair in order and on the axis. */
  function nudge(end, by) {
    const slider = end === 'lo' ? lo : hi;
    const next = Number(slider.value) + by;
    if (next < Number(slider.min) || next > Number(slider.max)) return;
    slider.value = String(next);
    // refresh() moves the other end if this one has run away from it.
    refresh(slider);
    slider.focus();
  }

  for (const button of root.querySelectorAll('.nudge')) {
    const end = button.dataset.end;
    const by = Number(button.dataset.by);
    const which = end === 'lo' ? 'bottom' : 'top';
    button.setAttribute(
      'aria-label',
      `${by > 0 ? 'Raise' : 'Lower'} the ${which} of your range by one band`,
    );
    button.addEventListener('click', () => nudge(end, by));
  }

  refresh(lo);

  return {
    valid: () => Number(hi.value) - Number(lo.value) + 1 <= AXIS.maxWidth,
    get: () => [Number(lo.value), Number(hi.value)],
  };
}

/* ---------- the activity list --------------------------------------------- */

function friendTable(card, roundIndex, open) {
  const friends = STORE.rounds[roundIndex].friends || [];
  if (friends.length === 0) return;

  const table = element('table', 'outcome');
  table.append(
    element(
      'caption',
      'visually-hidden',
      'Each friend, how their range sits against yours, and when they answered',
    ),
  );
  const body = element('tbody');

  friends.forEach((friend, position) => {
    const row = element('tr');
    // The name is the subject of the row, so it labels the cells beside it
    // instead of being a third unlabelled one.
    const who = element('th', 'name', friend.name);
    who.setAttribute('scope', 'row');
    row.append(who);

    const verdict = element('td');
    if (friend.answered) {
      const shape = RELATIONS[friend.answered.relation];
      const badge = element('span', `badge ${toneClass(friend.answered.relation)}`);
      badge.append(icon(shape?.icon ?? '•'), document.createTextNode(` ${shape?.label ?? '—'}`));
      verdict.append(badge);
      verdict.classList.add(toneClass(friend.answered.relation));
      const picture = diagram(friend.answered.relation);
      if (picture) verdict.append(picture);
    } else {
      verdict.className = 'waiting';
      verdict.textContent = 'waiting';
    }
    row.append(verdict);

    const last = element('td');
    if (friend.answered) {
      last.append(element('span', 'meta', when(friend.answered.at)));
    } else if (open && friend.link) {
      last.append(copyButton(linkFor(friend.link), 'Copy link'));
    }
    row.append(last);
    body.append(row);
  });

  table.append(body);
  card.append(table);
}

/* A question this page cannot read, shown rather than skipped.

   The round is still in storage, and so is the key that reads its replies.
   Dropping the card would leave the home screen saying nobody had been asked
   while the figure below it counted the rounds that exist. */
function unreadableCard(entry, error) {
  const card = element('div', 'card closed');
  const head = element('div', 'card-head');
  head.append(element('h3', null, 'A question this page cannot open'));
  const chip = element('span', 'chip');
  chip.append(icon('⚠️'));
  chip.append(document.createTextNode(' Unreadable'));
  head.append(chip);
  card.append(head);
  card.append(element('p', 'meta', message(error)));
  card.append(
    element('p', 'meta', `Saved ${when(entry.opened)}. Nothing has been deleted.`),
  );
  return card;
}

function askedCard(entry, index) {
  let summary;
  try {
    summary = JSON.parse(roundSummary(entry.state));
  } catch (error) {
    return unreadableCard(entry, error);
  }

  const card = element('div', summary.open ? 'card' : 'card closed');
  const head = element('div', 'card-head');
  const span = `${money(summary.payLo, summary.currency)} – ${money(summary.payHi, summary.currency)}`;
  head.append(element('h3', null, span));
  const chip = element('span', 'chip');
  chip.append(icon(summary.open ? '🟢' : '⚫'));
  chip.append(document.createTextNode(summary.open ? ' Open' : ' Closed'));
  head.append(chip);
  card.append(head);
  card.append(element('p', 'meta', `You asked, as ${summary.me} · ${when(entry.opened)}`));

  renderOutcome(card, entry.friends || []);
  friendTable(card, index, summary.open);

  if (summary.open) {
    const field = element('p', 'field inline');
    const input = document.createElement('input');
    input.type = 'text';
    input.id = `invite-${index}`;
    input.placeholder = 'Name a friend';
    const label = element('label', 'visually-hidden', 'Name a friend');
    label.setAttribute('for', input.id);
    const add = element('button', null, 'Add');
    field.append(label, input, add);
    const out = element('div');

    const invite = async () => {
      clear(out);
      const name = input.value.trim();
      const friends = STORE.rounds[index].friends || [];
      if (friends.some((f) => f.name === name)) {
        out.append(element('p', 'error', `${name} is already here.`));
        return;
      }
      let link;
      try {
        link = inviteFor(STORE.rounds[index].state, name);
      } catch (error) {
        out.append(element('p', 'error', message(error)));
        return;
      }
      STORE.rounds[index].friends = [...friends, { name, link, answered: null }];
      if (!(await flush())) {
        out.append(element('p', 'error', 'Storage refused. Copy this now.'));
        sendable(out, link, 'Copy link');
        return;
      }
      input.value = '';
      renderActivity();
    };
    add.addEventListener('click', invite);
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') invite();
    });
    card.append(field, out);
  }

  const manage = element('details');
  manage.append(element('summary', null, 'Manage'));
  const row = element('p', 'actions');
  if (summary.open) {
    const closeIt = element('button', 'danger small', 'Close this question');
    closeIt.addEventListener('click', async () => {
      if (!confirm('Stops it for good. Answers that arrive afterwards can never be read, including by you.')) return;
      STORE.rounds[index].state = closeRound(STORE.rounds[index].state);
      await flush();
      renderActivity();
    });
    row.append(closeIt);
  }
  const forget = element('button', 'quiet small', 'Forget');
  forget.addEventListener('click', async () => {
    if (!confirm('Remove this question and the answers to it?')) return;
    STORE.rounds.splice(index, 1);
    await flush();
    renderActivity();
  });
  row.append(forget);
  manage.append(row);
  card.append(manage);
  return card;
}

function questionCard(entry, index) {
  const answered = Boolean(entry.reply);
  const card = element('div', answered ? 'card' : 'card waiting-card');
  const head = element('div', 'card-head');
  head.append(element('h3', null, entry.asker));
  const chip = element('span', 'chip');
  chip.append(icon(answered ? '✅' : '✉️'));
  chip.append(document.createTextNode(answered ? ' Answered' : ' Waiting'));
  head.append(chip);
  card.append(head);

  if (answered) {
    card.append(element('p', 'meta', `You answered on ${when(entry.answeredAt)}.`));
    sendable(card, entry.reply, 'Copy answer again');
  } else {
    card.append(
      element('p', 'meta', `They asked on ${when(entry.seenAt)}. Nothing has been sent.`),
    );
    const row = element('p', 'actions');
    const open = element('button', null, `Answer ${entry.asker}`);
    open.addEventListener('click', () => showAnswer(entry.invite));
    row.append(open);
    card.append(row);
  }

  const manage = element('details');
  manage.append(element('summary', null, 'Manage'));
  const row = element('p', 'actions');
  const forget = element('button', 'quiet small', 'Forget');
  forget.addEventListener('click', async () => {
    if (!confirm('Remove this question and the answer you gave?')) return;
    STORE.pending.splice(index, 1);
    await flush();
    renderActivity();
  });
  row.append(forget);
  manage.append(row);
  card.append(manage);
  return card;
}

function renderActivity() {
  const host = $('activity');
  clear(host);

  const cards = [
    ...STORE.rounds.map((entry, index) => ({ at: entry.opened, node: askedCard(entry, index) })),
    ...STORE.pending.map((entry, index) => ({
      at: entry.answeredAt ?? entry.seenAt,
      node: questionCard(entry, index),
    })),
  ]
    .filter((item) => item.node)
    .sort((a, b) => b.at - a.at);

  if (cards.length === 0) {
    const empty = element('div', 'card empty');
    empty.append(
      element('p', null, "You haven't asked anyone yet."),
      element(
        'p',
        'meta',
        'Pick the salary range you think you should be on, then send each friend '
        + 'their own link. They answer without seeing your figure.',
      ),
    );
    host.append(empty);
  }
  for (const card of cards) host.append(card.node);
  renderData();
}

/* ---------- starting a round ---------------------------------------------- */

function renderStarter() {
  const host = $('starter');
  clear(host);
  host.hidden = false;
  $('start-round').hidden = true;

  const box = element('div', 'card');
  const input = document.createElement('input');
  input.type = 'text';
  input.id = 'my-name';
  input.placeholder = 'Your name';
  input.value = STORE.myName || '';
  const label = element('label', null, 'Your name, as friends will see it');
  label.setAttribute('for', input.id);

  const chooser = currencyChooser(STORE.currency || AXIS.currencies[0]);

  // Two columns over two rows: both labels, then both controls. Grid places
  // them in document order, so the pairs line up without being nested.
  const fields = element('div', 'field-row');
  fields.append(label, chooser.label, input, chooser.select);
  box.append(fields);

  const pickerHost = element('div', 'picker');
  pickerHost.id = 'picker-mine';
  box.append(pickerHost);
  host.append(box);
  let picker = buildPicker(pickerHost, 'The salary you think you should be on', chooser.value());
  // The figures beside the rail are in whichever currency is chosen, so the
  // picker is rebuilt rather than left reading in the wrong one.
  chooser.select.addEventListener('change', () => {
    picker = buildPicker(pickerHost, 'The salary you think you should be on', chooser.value());
  });

  const out = element('div');
  const row = element('p', 'actions');
  const open = element('button', null, 'Save my range');
  const cancel = element('button', 'quiet', 'Cancel');
  open.addEventListener('click', async () => {
    clear(out);
    if (!picker.valid()) {
      out.append(element('p', 'error', 'Pick a narrower salary range first.'));
      return;
    }
    const [lo, hi] = picker.get();
    let made;
    try {
      made = JSON.parse(openRound(lo, hi, input.value.trim(), chooser.value()));
    } catch (error) {
      out.append(element('p', 'error', message(error)));
      return;
    }
    STORE.myName = made.me;
    // Remembered so the next round opens on the same currency.
    STORE.currency = made.currency;
    STORE.rounds.unshift({ state: made.state, me: made.me, opened: Date.now(), friends: [] });
    await flush();
    hideStarter();
    renderActivity();
  });
  cancel.addEventListener('click', hideStarter);
  row.append(open, cancel);
  box.append(row, out);
}

function hideStarter() {
  $('starter').hidden = true;
  clear($('starter'));
  $('start-round').hidden = false;
}

/* ---------- stored data ---------------------------------------------------- */

function renderData() {
  const host = $('data-summary');
  clear(host);
  const answered = STORE.rounds.reduce(
    (n, r) => n + (r.friends || []).filter((f) => f.answered).length,
    0,
  );
  const stored = localStorage.getItem(VAULT_KEY) || '';
  host.append(
    element(
      'p',
      'meta',
      `${STORE.rounds.length} asked · ${answered} answers in · ${STORE.pending.length} asked of you · ${stored.length.toLocaleString()} bytes, encrypted`,
    ),
  );
  $('data-dump').value = JSON.stringify(STORE, null, 2);
}

/* ---------- routing --------------------------------------------------------- */

/**
 * The format number a link announces, read without the module.
 *
 * It is the first byte, so four characters of base64 are enough. Doing it
 * here rather than asking the crate means it still works when the page is the
 * thing that is out of date, which is exactly when it is needed.
 */
function announcedFormat(fragment) {
  const head = fragment.slice(0, 4).replace(/-/g, '+').replace(/_/g, '/');
  try {
    return atob(head.padEnd(4, 'A')).charCodeAt(0);
  } catch {
    return null;
  }
}

/**
 * A link from a newer version means this page is behind, not that the link is
 * bad: a host that caches the page for ten minutes and cannot be told not to
 * will serve an old one to somebody who already has a new link.
 *
 * So fetch the page again, past the cache. Once only: the marker left in the
 * address is what stops a genuinely newer link reloading for ever.
 */
function refetchIfBehind(fragment) {
  const theirs = announcedFormat(fragment);
  if (theirs === null || !AXIS || theirs <= AXIS.format) return false;
  if (new URLSearchParams(location.search).has('fresh')) return false;
  location.replace(`${location.pathname}?fresh=1${location.hash}`);
  return true;
}

async function handleFragment(fragment) {
  // Reached from enter(), and directly from the paste box, so the wait lives
  // at both doors rather than in whichever one somebody remembers.
  if (!(await usable())) return;
  if (refetchIfBehind(fragment)) return;

  let leg;
  try {
    leg = legOf(fragment);
  } catch (error) {
    fail(message(error));
    return;
  }
  if (leg === 'invite') return showAnswer(fragment);
  if (leg === 'response') return showReply(fragment);
  fail('Unknown link type.');
}

async function showAnswer(fragment) {
  let seen;
  try {
    seen = JSON.parse(inspectInvite(fragment));
  } catch (error) {
    fail(message(error));
    return;
  }

  // Queue it before anything else, so closing the tab without answering does
  // not lose the question along with the link it arrived in.
  const queued = fileInvite(STORE.pending, seen.round, seen.asker, fragment, Date.now());
  let queuedForLater = true;
  if (queued.state === 'new') {
    STORE.pending = queued.inbox;
    queuedForLater = await flush();
  }

  show('panel-answer');
  clear($('answer-out'));
  if (!queuedForLater) {
    $('answer-out').append(
      element('p', 'error', 'Storage refused, so this question will not be waiting for you later.'),
    );
  }
  $('answer-heading').textContent = `What salary should ${seen.asker} be on?`;
  $('answer-sub').textContent =
    queued.state === 'answered'
      ? `${seen.asker} asked, and you have answered already. Answering again replaces what you said.`
      : `${seen.asker} asked. They will see how your range compares with theirs, never the figures.`;

  const picker = buildPicker($('picker-theirs'), 'The salary you would put them on', seen.currency);

  $('send-answer').onclick = async () => {
    clear($('answer-out'));
    if (!picker.valid()) {
      $('answer-out').append(element('p', 'error', 'Pick a narrower salary range first.'));
      return;
    }
    const [lo, hi] = picker.get();
    let out;
    try {
      out = JSON.parse(answerInvite(fragment, lo, hi));
    } catch (error) {
      $('answer-out').append(element('p', 'error', message(error)));
      return;
    }

    STORE.pending = recordAnswer(
      STORE.pending,
      seen.round,
      out.asker,
      out.reply,
      Date.now(),
    );
    const saved = await flush();

    const card = element('div', 'card');
    const box = element('p', 'verdict tone-agree');
    box.append(icon('✅'), document.createTextNode(` Answer ready for ${out.asker}`));
    box.append(element('span', 'sub', 'Carries no figure of yours.'));
    card.append(box);
    sendable(card, out.reply, 'Copy answer');
    card.append(
      element('p', 'meta', `Paste it to ${out.asker} however you normally talk.`),
    );
    if (!saved) {
      card.append(element('p', 'error', 'Storage refused, so this will not be in your list.'));
    }
    $('answer-out').append(card);
  };
}

/** A short, stable fingerprint of a payload, so the same one is recognisable. */
async function fingerprint(text) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest).slice(0, 8))
    .map((byte) => byte.toString(16).padStart(2, '0'))
    .join('');
}

/**
 * Reads a reply, files it against the friend it came from, and says so.
 *
 * The filing decision is in `filing.js`, where it can be tested: a reply put
 * against the wrong person looks exactly like one put against the right one.
 */
async function showReply(fragment) {
  for (let index = 0; index < STORE.rounds.length; index += 1) {
    let out;
    try {
      out = JSON.parse(readReply(STORE.rounds[index].state, fragment));
    } catch {
      continue;
    }

    const mark = await fingerprint(fragment);
    const { state, friends } = fileAnswer(
      STORE.rounds[index].friends,
      out.responder,
      out.relation,
      mark,
      Date.now(),
    );
    if (state !== 'duplicate') {
      STORE.rounds[index].friends = friends;
      await flush();
    }

    goHome();
    openOutcome(state, out);
    return;
  }

  fail(
    STORE.rounds.length === 0
      ? 'No questions here. Open this in the browser you asked from.'
      : 'No question here can read that answer. You may have closed it.',
  );
}

const OUTCOME_TITLES = {
  filed: 'Answer filed',
  replaced: 'Answer updated',
  duplicate: 'Already filed',
};

/** A reply is read and filed, so it is a moment rather than a destination. */
function openOutcome(state, out) {
  const dialog = $('outcome');
  $('outcome-title').textContent = OUTCOME_TITLES[state];

  const body = $('outcome-body');
  clear(body);
  body.append(
    verdictLine(out.relation, `${out.responder} ${RELATIONS[out.relation]?.says ?? ''}.`),
  );
  body.append(diagramBlock(out.relation));
  if (state === 'duplicate') {
    body.append(
      element('p', 'meta', 'You have opened this link before. Nothing was added.'),
    );
  } else if (state === 'replaced') {
    body.append(
      element('p', 'meta', `${out.responder} answered again. The newer answer replaces the earlier one.`),
    );
  }

  if (typeof dialog.showModal === 'function') dialog.showModal();
  else dialog.setAttribute('open', '');   // very old browsers get it inline
  $('outcome-done').focus();
}

/* ---------- unlocking --------------------------------------------------------- */

function storedVault() {
  const raw = localStorage.getItem(VAULT_KEY);
  if (!raw) return null;
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

/* Move saved rounds to the current state layout.

   Reading handles every layout this build knows, so nothing depends on this
   running. What it buys is that writing only ever produces the current layout:
   migrate each round once and the readers for older ones stop carrying
   anything saved from here on, which is what makes retiring one of them a
   decision rather than a guess about who still has old data.

   A round this build cannot read at all is left exactly as found, to be shown
   as unreadable rather than rewritten or dropped. */
async function migrateRounds() {
  let moved = 0;
  for (const round of STORE.rounds) {
    try {
      const current = upgradeRound(round.state);
      if (current !== round.state) {
        round.state = current;
        moved += 1;
      }
    } catch {
      continue;
    }
  }
  // The write is worth reporting: a migration that silently failed to persist
  // would run again on every unlock and look like it had worked.
  return moved === 0 || (await flush());
}

/* The way out of saved data this page cannot open.

   Offers the stored record for copying and then for erasing. The record is
   still ciphertext and the build that wrote it can still read it, so losing it
   is avoidable and the copy comes first. */
function showStuck(note) {
  if (!$('lock-stuck')) return;
  $('lock-stuck-note').textContent = note;
  $('lock-stuck-dump').value = localStorage.getItem(VAULT_KEY) || '';
  $('lock-stuck').hidden = false;
}

function showLock() {
  const existing = storedVault();
  const creating = existing === null;
  const stuck = $('lock-stuck');
  if (stuck) stuck.hidden = true;

  show('panel-lock');
  $('lock-heading').textContent = creating ? 'Choose a passphrase' : 'Unlock';
  $('lock-blurb').textContent = creating
    ? 'Everything this browser keeps is encrypted with it.'
    : '';
  $('confirm-field').hidden = !creating;
  $('unlock').textContent = creating ? 'Create' : 'Unlock';
  $('lock-error').hidden = true;
  $('lock-note').textContent = creating
    ? 'There is no recovery. Lose it and the record is gone.'
    : '';
  $('passphrase').value = '';
  $('passphrase-again').value = '';
  $('passphrase').setAttribute(
    'autocomplete',
    creating ? 'new-password' : 'current-password',
  );
  $('passphrase').focus();

  $('lock-form').onsubmit = async (event) => {
    event.preventDefault();
    const phrase = $('passphrase').value;
    const error = $('lock-error');
    error.hidden = true;

    if (creating) {
      if (phrase.length < 8) {
        error.textContent = 'At least 8 characters.';
        error.hidden = false;
        return;
      }
      if (phrase !== $('passphrase-again').value) {
        error.textContent = 'The two do not match.';
        error.hidden = false;
        return;
      }
      VAULT = await vault.create(phrase);
      STORE = { rounds: [], pending: [], myName: '' };
      await flush();
    } else {
      try {
        const opened = await vault.unlock(phrase, existing);
        VAULT = opened.vault;
        STORE = { rounds: [], pending: [], myName: '', ...opened.contents };
        if (!(await migrateRounds())) {
          error.textContent =
            'Your questions opened, but this browser would not save them in the '
            + 'current format. They still work; storage may be full.';
          error.hidden = false;
        }
      } catch (problem) {
        error.textContent = message(problem);
        error.hidden = false;
        // A version the page cannot read is the one failure a passphrase
        // cannot get past, so it is the one that needs a way out offered.
        if (problem instanceof vault.VaultVersionError) showStuck(message(problem));
        return;
      }
    }
    enter();
  };
}

function lock() {
  VAULT = null;
  STORE = { rounds: [], pending: [], myName: '' };
  location.hash = '';
  showLock();
}

/* ---------- start ------------------------------------------------------------- */

function goHome() {
  if (location.hash) {
    location.hash = '';
    return; // hashchange re-enters
  }
  show('panel-home');
  hideStarter();
  renderActivity();
}

/** Called once unlocked, and on every hash change thereafter. */
async function enter() {
  if (!(await usable())) return;

  const fragment = location.hash.replace(/^#/, '');
  if (fragment) {
    handleFragment(fragment);
    return;
  }
  goHome();
}

on('start-round', 'click', renderStarter);
on('lock-now', 'click', lock);
on('outcome-done', 'click', () => {
  const dialog = $('outcome');
  if (typeof dialog.close === 'function') dialog.close();
  else dialog.removeAttribute('open');
});

on('error-home', 'click', goHome);

on('paste-go', 'click', () => {
  const text = $('paste-box').value.trim();
  if (text) handleFragment(text);
});

on('data-copy', 'click', async () => {
  try {
    await navigator.clipboard.writeText($('data-dump').value);
    $('data-copy').textContent = '✓ Copied';
  } catch {
    $('data-dump').select();
  }
  setTimeout(() => {
    $('data-copy').textContent = 'Copy';
  }, 1600);
});

on('lock-stuck-copy', 'click', async () => {
  const button = $('lock-stuck-copy');
  try {
    await navigator.clipboard.writeText($('lock-stuck-dump').value);
    button.textContent = '✓ Copied';
  } catch {
    $('lock-stuck-dump').select();
  }
  setTimeout(() => {
    button.textContent = 'Copy saved data';
  }, 1600);
});

on('lock-stuck-erase', 'click', () => {
  if (!confirm('Erase the saved data this page cannot read? This cannot be undone.')) return;
  localStorage.removeItem(VAULT_KEY);
  showLock();
});

on('data-clear', 'click', async () => {
  if (!confirm('Erase everything in this browser? Answers still in flight are lost.')) return;
  localStorage.removeItem(VAULT_KEY);
  lock();
});

window.addEventListener('hashchange', () => {
  if (VAULT === null) return; // still locked; the fragment waits
  enter();
});

/* Repair a page served from a cache that predates build tagging.

   Every reference a deployed page makes carries a build tag, so this module is
   always reached through a tagged URL. Arriving without one means the page
   that loaded it was written before tagging existed and is coming from a
   browser's own cache, where a plain reload will not shift it: the browser
   treats its copy as fresh and sends no request. Reloading past the cache is
   the only thing that helps, and it can only be asked for from here, by the
   one piece of current code such a page does load.

   The address marker is the one a newer link already uses, so this can fire at
   most once. A local origin is left alone, because the files served there are
   the repository's own and carry no tags by design. */
function repairIfUntagged() {
  const local = ['localhost', '127.0.0.1', '[::1]', ''].includes(location.hostname);
  if (local || import.meta.url.includes('?v=')) return false;
  if (new URLSearchParams(location.search).has('fresh')) return false;
  location.replace(`${location.pathname}?fresh=1${location.hash}`);
  return true;
}

// Fetched now, waited for later. Unlocking needs WebCrypto and local storage
// only; the module is needed for everything past the lock, so making the lock
// form wait for it bought nothing and delayed the first paint.
const ready = init().then(() => {
  AXIS = JSON.parse(axis());
});

/** Whether the module is loaded, reporting it on the error panel if it is not. */
async function usable() {
  try {
    await ready;
    return true;
  } catch (error) {
    show('panel-error');
    $('error-text').textContent = `Could not load the cryptography module: ${error}`;
    return false;
  }
}

// Before anything is drawn, because the page about to be drawn may be the
// wrong one, and a repair that happens after the paint is a flash of the
// version the visitor was trying to leave.
if (!repairIfUntagged()) showLock();
