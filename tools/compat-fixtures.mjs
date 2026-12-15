// Runs the web terminal's own JSONL, slug and frontmatter code over a corpus and writes what it
// produces to tests/fixtures/compat.json, which tests/compat.rs replays against LineLeaf:
//   node tools/compat-fixtures.mjs /path/to/web-terminal
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const webTerminal = process.argv[2];
if (!webTerminal) throw new Error('Usage: node tools/compat-fixtures.mjs <web-terminal>');
const load = (file) => import(path.resolve(webTerminal, file));
const doc = await load('public/js/jsonl-document.mjs');
const columns = await load('public/js/jsonl-columns.mjs');
const dates = await load('public/js/jsonl-dates.mjs');
const { default: GithubSlugger } = await load('node_modules/github-slugger/index.js');
const yaml = await load('node_modules/js-yaml/dist/js-yaml.cjs.js');

const corpus = [
  '{"name":"Hosting","status":"open","amount":120,"due":"2026-12-15","tags":["web","ops"]}\n'
    + '{"name":"Insurance","status":"Open","amount":99.5,"due":"2027-01-31","tags":[]}\n'
    + '{"name":"Rent","status":"paid","amount":"n/a","due":null,"tags":["home"]}\n'
    + '{"name":"Re-opened","status":"","amount":-5}\n'
    + '{"name":"Ärger","status":"paid","amount":1e3,"due":"2026-02-28","tags":["ops"]}\n'
    + '{"name":"zebra 10","status":"late","amount":0.125,"due":"2026-12-01"}\n'
    + '{"name":"Zebra 9","status":"open","amount":1789012345678901234}\n',
  '{ "id" : 1 , "note" : "x\\u00e9\\n" }\r\nnot json\r\n{"id":2,"note":"line\\ttab","id":3}\r\n\r\n[1,2]\r\n{"__proto__":{"a":[1,{"b":"}"}]},"done":true}\r\n',
  '{"a":"2026-12-31"}\n{"a":"2027-03-31"}\n{"a":"2027-01-05"}\n{"a":null}\n{"a":"later"}',
  '',
  '{"v":10}\n{"v":null}\n{"v":"b10"}\n{"v":9}\n{}\n{"v":"B2"}\n{"v":true}\n{"v":""}\n{"v":[1]}\n{"v":-0}\n{"v":0}\n',
  '﻿{"k":"BOM is part of the first line here"}\n{"k":"ok"}\n',
  '{"emoji":"😀","ctrl":"\\u0001\\u001f\\u007f","sep":"\\u2028","q":"\\"\\\\/"}\n',
];

const ops = [
  ['setCell', 0, 'name', 'Hosting Plus'],
  ['setCell', 0, 'amount', ' 1.50 '],
  ['setCell', 1, 'status', '12'],
  ['setCell', 2, 'tags', '[1, 2]'],
  ['setCell', 3, 'status', 'two\nlines'],
  ['setCell', 3, 'missing', 'true'],
  ['setCell', 0, 'tags', 'not json'],
  ['setCellSource', 0, 'due', '"2027-01-01"'],
  ['addRow', { before: 1 }],
  ['addRow', { after: 2 }],
  ['addRow', {}],
  ['duplicateRow', 0],
  ['deleteRow', 1],
  ['addColumn', 'new "col"', { before: 'status' }],
  ['addColumn', 'end', {}],
  ['renameColumn', 'status', 'state'],
  ['deleteColumn', 'amount'],
  ['setCell', 1, 'emoji', '{"x":\r\n[1,\n2]}'],
  ['setCell', 1, 'ctrl', 'a\u0001b'],
];

function snapshot(table) {
  return {
    text: doc.serializeDocument(table),
    columns: table.columns,
    skipped: table.skipped,
    rows: table.rows.map((row) => ({
      id: row.id,
      cells: [...row.cells].map(([key, cell]) => [key, cell.source, cell.type, cell.text]),
    })),
  };
}

// Only operations the table can offer: on rows and columns that exist.
function applicable(table, [name, ...args]) {
  const row = (id) => Boolean(table.lines.find((line) => line.id === id)?.cells);
  const column = (key) => table.columns.includes(key);
  const place = (where) => (where.before === undefined || row(where.before) || column(where.before))
    && (where.after === undefined || row(where.after) || column(where.after));
  switch (name) {
    case 'setCell': case 'setCellSource': case 'duplicateRow': case 'deleteRow': return row(args[0]);
    case 'addRow': return place(args[0]);
    case 'addColumn': return !column(args[0]) && place(args[1]);
    case 'renameColumn': return column(args[0]) && !column(args[1]);
    case 'deleteColumn': return column(args[0]);
    default: return false;
  }
}

function apply(table, [name, ...args]) {
  try {
    const next = doc[name](table, ...args);
    return { next, result: snapshot(next) };
  } catch (error) {
    return { next: table, result: { error: error.message } };
  }
}

const queries = [
  ['', {}], ['open', {}], ['ä', {}], ['', { status: 'open' }], ['', { status: '=open' }],
  ['', { status: '!=open' }], ['', { amount: '>=99.5' }], ['', { amount: '<100' }], ['', { amount: '=' }],
  ['', { amount: '!=' }], ['', { name: '>m' }], ['', { name: '<=zebra 9' }], ['', { due: '2027' }],
  ['', { due: '<=01.2027' }], ['', { due: '>31.1' }], ['', { due: '31.' }], ['', { a: '>2026-12-31' }],
  ['', { a: '=1.2027' }], ['', { v: '>9' }], ['', { v: '=0' }], ['31.03', {}], ['', { tags: 'ops' }],
];

const tables = corpus.map((text) => {
  let table = doc.parseDocument(text);
  const describe = (current) => {
    const kinds = new Map(current.columns.map((column) => [column, columns.columnKind(current.rows.map((row) => row.cells.get(column)))]));
    const perColumn = current.columns.map((column) => {
      const cells = current.rows.map((row) => row.cells.get(column));
      return {
        column,
        kind: kinds.get(column),
        textColumn: doc.columnIsText(current, column),
        counts: [...columns.valueCounts(cells)],
        hues: [...columns.choiceHues(columns.valueCounts(cells).keys())].sort(),
        places: columns.decimalPlaces(cells),
        stats: columns.columnStats(cells),
        shown: cells.map((cell) => dates.shownText(cell, kinds.get(column))),
        lists: cells.map((cell) => columns.listText(cell)),
      };
    });
    const selections = queries.map(([search, filters]) => ({
      search, filters: Object.entries(filters),
      ids: doc.selectRows(current, { search, filters: new Map(Object.entries(filters)), kinds }).map((row) => row.id),
    }));
    const sorts = current.columns.flatMap((column) => ['ascending', 'descending'].map((direction) => ({
      column, direction,
      ids: doc.selectRows(current, { sort: { column, direction }, kinds }).map((row) => row.id),
    })));
    return { perColumn, selections, sorts };
  };
  const steps = [];
  for (const op of ops) {
    if (!applicable(table, op)) continue;
    const { next, result } = apply(table, op);
    steps.push({ op, result });
    table = next;
  }
  return { text, start: { ...snapshot(doc.parseDocument(text)), ...describe(doc.parseDocument(text)) }, steps, end: describe(table) };
});

const headings = ['Hello, World!', 'Hello World', 'hello-world-1', 'Ünïcödé & ‘quotes’', '😄 emoji', '',
  'C++ / C# — notes', 'Größe & ΣΑΣ', '  spaced  out  ', 'İstanbul', 'Ａ全角', '日本語の見出し', 'a_b-c.d', 'Tab\there', 'Hello World'];
const slugger = new GithubSlugger();
const slugs = headings.map((heading) => [heading, slugger.slug(heading)]);

// The web terminal's frontmatter table, as data instead of HTML.
const MAX_FRONTMATTER_VALUES = 1000;
function frontmatter(source) {
  if (!source?.trim()) return null;
  try {
    const data = yaml.load(source);
    if (data && typeof data === 'object' && !Array.isArray(data)) {
      let budget = MAX_FRONTMATTER_VALUES;
      const cell = (value) => {
        if (--budget < 0) throw new RangeError('Frontmatter is too large.');
        if (value === null || value === undefined) return { text: '' };
        if (Array.isArray(value)) return { list: value.map(cell) };
        if (typeof value === 'object') return { map: Object.entries(value).map(([key, item]) => [key, cell(item)]) };
        return { text: String(value) };
      };
      return { table: Object.entries(data).map(([key, value]) => [key, cell(value)]) };
    }
  } catch { /* Shown as source. */ }
  return { source };
}
const yamlSources = [
  'title: Notes\ncount: 0x1F\nratio: 1.50\nbig: 1e21\non: yes\nnone: ~\ndate: 2026-12-15\n2024: year\ntags: [a, 1, true]\nmeta:\n  a: 1\n  b: [x]',
  'a: 1\na: 2', '- a\n- b', 'a: [', 'plain', '"quoted": \'single\'\nnum: +12\noct: 0o17\nneg: -0\nflt: .5\ninf: -.inf\nnan: .NaN',
  'block: |\n  line one\n  line two\nfolded: >\n  a\n  b\n', 'anchor: &x {k: v}\ncopy: *x\nlist: [*x, *x]',
  'key with spaces: value with: colon', '"1": one\n0: zero\n10: ten\nb: 2\n"01": lead\n', 'empty:\nnull: null\nbool: TRUE\nstr: !!str 123',
  'nested:\n  deeper:\n    deepest: [1, [2, 3]]\n', '  ', 'a: &a [x, x, x, x, x, x, x, x, x, x]\nb: &b [*a, *a, *a, *a, *a, *a, *a, *a, *a, *a]\nc: [*b, *b, *b, *b, *b, *b, *b, *b, *b, *b, *b]',
];
const frontmatters = yamlSources.map((source) => [source, frontmatter(source)]);

const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'tests', 'fixtures', 'compat.json');
writeFileSync(out, `${JSON.stringify({ tables, slugs, frontmatters }, null, 1)}\n`);
console.log(`wrote ${out}`);
