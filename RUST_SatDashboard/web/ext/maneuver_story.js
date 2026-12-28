// StoryMap 重播器：讀 /api/maneuver/story 的節點樹（export_storymap.py 錄自 Streamlit 版），依序畫出。
// 節點格式見 scripts/storymap_export/fake_streamlit.py。
'use strict';
const $ = id => document.getElementById(id);
const P = new URLSearchParams(location.search);
let LANG = P.get('lang') || localStorage.getItem('man_lang') || 'zh';
if (!['zh', 'ja', 'en'].includes(LANG)) LANG = 'zh';
let CASE = parseCase(P.get('case'));
let INDEX = null;

function parseCase(s) {
  if (!s) return null;
  const m = String(s).match(/(\d+)/);
  if (!m) return null;
  const n = +m[1];
  return n >= 1 && n <= 41 ? n : null;
}

const UI = {
  title: { zh: '📖 StoryMap 案例', ja: '📖 StoryMap 事例', en: '📖 StoryMap case studies' },
  back: { zh: '← 案例總覽', ja: '← 事例一覧', en: '← All cases' },
  tool: { zh: '🛰 機動偵測工具', ja: '🛰 マヌーバ検出ツール', en: '🛰 Maneuver tool' },
  globe: { zh: '← 3D 地球儀', ja: '← 3D 地球儀', en: '← 3D globe' },
  caseno: { zh: '案例 {n}', ja: '事例 {n}', en: 'Case {n}' },
  enter: { zh: '進入案例 →', ja: '事例へ →', en: 'Open case →' },
  partial: { zh: '部分內容未能匯出', ja: '一部未エクスポート', en: 'partially exported' },
  snap: {
    zh: '本頁為 Streamlit 版 StoryMap 的靜態快照（匯出日 {d}）：圖表、表格與數字凍結在匯出當日的資料；互動控制項（滑桿、輸入框、按鈕）只顯示預設值，不能操作。需要即時計算請用機動偵測工具頁。',
    ja: '本ページは Streamlit 版 StoryMap の静的スナップショット（エクスポート日 {d}）である。図表・数値はエクスポート当日のデータで固定され、対話式の操作部品（スライダー、入力欄、ボタン）は既定値のみ表示し操作できない。リアルタイム計算はマヌーバ検出ツールのページを使う。',
    en: 'This page is a static snapshot of the Streamlit StoryMap (exported {d}): charts, tables and numbers are frozen at the export date, and interactive controls (sliders, inputs, buttons) show only their default values. Use the maneuver tool page for live computation.',
  },
  widget: { zh: '互動控制項（快照中固定為預設值）', ja: '対話式の操作部品（スナップショットでは既定値に固定）', en: 'Interactive control (fixed at its default in this snapshot)' },
  button: { zh: '按鈕（快照中未執行）', ja: 'ボタン（スナップショットでは未実行）', en: 'Button (not run in this snapshot)' },
  xerr: { zh: '⚠ 匯出時此段無法產生', ja: '⚠ エクスポート時にこの部分を生成できなかった', en: '⚠ This part could not be generated at export time' },
  rows: { zh: '共 {n} 列，只顯示前 {m} 列', ja: '全 {n} 行のうち先頭 {m} 行のみ表示', en: '{n} rows in total; first {m} shown' },
  prev: { zh: '← 上一個案例', ja: '← 前の事例', en: '← Previous case' },
  next: { zh: '下一個案例 →', ja: '次の事例 →', en: 'Next case →' },
  loading: { zh: '載入中…', ja: '読み込み中…', en: 'Loading…' },
  fail: { zh: '載入失敗：', ja: '読み込み失敗：', en: 'Failed to load: ' },
  localvid: { zh: '（影片檔僅在本機版提供）', ja: '（動画ファイルはローカル版のみ）', en: '(video file available in the local version only)' },
};
const u = (k, o) => { let s = (UI[k] || {})[LANG] || (UI[k] || {}).zh || k; if (o) for (const [a, b] of Object.entries(o)) s = s.replaceAll('{' + a + '}', b); return s; };

// ── 迷你 Markdown ───────────────────────────────────────────────────────────
const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const COLORS = { red: '#ff7b72', orange: '#ffa657', green: '#56d364', blue: '#79c0ff', violet: '#d2a8ff', gray: '#8b949e', grey: '#8b949e', rainbow: '#f0883e', primary: '#ff7b72' };

function fixHref(h) {
  // Streamlit 版內部深連結 ?mode=storymap&case=caseN → 本頁
  if (/^\?/.test(h) || /mode=storymap/.test(h)) {
    const q = new URLSearchParams(h.replace(/^[^?]*\?/, ''));
    if (q.get('mode') === 'storymap' || q.get('case')) {
      const n = parseCase(q.get('case'));
      return '/maneuver/story?' + (n ? 'case=' + n + '&' : '') + 'lang=' + LANG;
    }
    if (q.get('mode') === 'tool') return '/maneuver?' + h.replace(/^[^?]*\?/, '');
  }
  return h;
}

function inline(s, html) {
  // 先保護行內 code
  const codes = [];
  s = s.replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return '\u0000' + (codes.length - 1) + '\u0000'; });
  if (!html) s = esc(s);
  s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_, a, h) => `<img alt="${a}" src="${h}" style="max-width:100%">`);
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g, (_, t, h) => {
    const hh = fixHref(h.replace(/&amp;/g, '&'));
    const ext = /^https?:/.test(hh);
    return `<a href="${esc(hh)}"${ext ? ' target="_blank" rel="noopener"' : ''}>${t}</a>`;
  });
  s = s.replace(/(^|[\s(（])(https?:\/\/[^\s<)）]+)/g, (_, p, h) => `${p}<a href="${h}" target="_blank" rel="noopener">${h}</a>`);
  s = s.replace(/:(red|orange|green|blue|violet|gray|grey|rainbow|primary)\[([^\]]+)\]/g, (_, c, t) => `<span style="color:${COLORS[c]}">${t}</span>`);
  s = s.replace(/:(red|orange|green|blue|violet|gray|grey|primary)-background\[([^\]]+)\]/g, (_, c, t) => `<span style="background:${COLORS[c]}33;padding:0 3px;border-radius:3px">${t}</span>`);
  s = s.replace(/:material\/[a-z_]+:/g, '');
  s = s.replace(/\*\*\*([^*]+)\*\*\*/g, '<b><i>$1</i></b>');
  s = s.replace(/\*\*([\s\S]+?)\*\*/g, '<b>$1</b>');
  s = s.replace(/__([^_]+)__/g, '<b>$1</b>');
  s = s.replace(/(^|[^*\w])\*(?!\s)([^*\n]+?)\*(?!\w)/g, '$1<i>$2</i>');
  s = s.replace(/(^|[^\w])_(?!\s)([^_\n]+?)_(?!\w)/g, '$1<i>$2</i>');
  s = s.replace(/~~([^~]+)~~/g, '<s>$1</s>');
  s = s.replace(/ {2,}\n/g, '<br>');
  s = s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${esc(codes[+i])}</code>`);
  return s;
}

function splitRow(l) {
  return l.trim().replace(/^\|/, '').replace(/\|$/, '').split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, '|'));
}

function md(src, html) {
  const lines = String(src).replace(/\r/g, '').split('\n');
  const out = [];
  let i = 0;
  let para = [];
  const flush = () => { if (para.length) { out.push('<p>' + inline(para.join('\n'), html) + '</p>'); para = []; } };
  while (i < lines.length) {
    const l = lines[i];
    const t = l.trim();
    if (!t) { flush(); i++; continue; }
    if (/^```/.test(t)) {
      flush();
      const buf = []; i++;
      while (i < lines.length && !/^```/.test(lines[i].trim())) buf.push(lines[i++]);
      i++;
      out.push('<pre><code>' + esc(buf.join('\n')) + '</code></pre>');
      continue;
    }
    if (/^\$\$/.test(t)) {
      flush();
      const buf = [t.replace(/^\$\$/, '')]; i++;
      if (!/\$\$$/.test(t.slice(2)) || t === '$$') { while (i < lines.length && !/\$\$$/.test(lines[i].trim())) buf.push(lines[i++]); buf.push((lines[i++] || '').replace(/\$\$$/, '')); }
      out.push('<pre><code>' + esc(buf.join('\n').replace(/\$\$$/, '')) + '</code></pre>');
      continue;
    }
    let m;
    if ((m = t.match(/^(#{1,6})\s+(.*)$/))) { flush(); const n = Math.min(6, m[1].length + 1); out.push(`<h${n}>${inline(m[2], html)}</h${n}>`); i++; continue; }
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(t)) { flush(); out.push('<hr>'); i++; continue; }
    if (t.startsWith('|') && i + 1 < lines.length && /^\|?\s*:?-{2,}/.test(lines[i + 1].trim())) {
      flush();
      const head = splitRow(t);
      const al = splitRow(lines[i + 1]).map(c => /^:-+:$/.test(c) ? 'center' : /-:$/.test(c) ? 'right' : '');
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].trim().startsWith('|')) rows.push(splitRow(lines[i++]));
      out.push('<div style="overflow:auto"><table><thead><tr>' + head.map((c, j) => `<th style="text-align:${al[j] || 'left'}">${inline(c, html)}</th>`).join('') +
        '</tr></thead><tbody>' + rows.map(r => '<tr>' + r.map((c, j) => `<td style="text-align:${al[j] || 'left'}">${inline(c, html)}</td>`).join('') + '</tr>').join('') + '</tbody></table></div>');
      continue;
    }
    if (/^>/.test(t)) {
      flush();
      const buf = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) buf.push(lines[i++].replace(/^\s*>\s?/, ''));
      out.push('<blockquote>' + md(buf.join('\n'), html) + '</blockquote>');
      continue;
    }
    if (/^([-*+]|\d+[.)])\s+/.test(t)) {
      flush();
      const r = listBlock(lines, i, html);
      out.push(r.html); i = r.next;
      continue;
    }
    if (html && /^<\/?[a-zA-Z][^>]*>/.test(t)) {
      // 原始 HTML 區塊：收集到空行為止
      flush();
      const buf = [];
      while (i < lines.length && lines[i].trim()) buf.push(lines[i++]);
      out.push(buf.join('\n'));
      continue;
    }
    para.push(l.replace(/^\s+/, ''));
    i++;
  }
  flush();
  return out.join('');
}

function listBlock(lines, i, html) {
  const ind = lines[i].match(/^\s*/)[0].length;
  const ordered = /^\s*\d+[.)]/.test(lines[i]);
  const items = [];
  while (i < lines.length) {
    const l = lines[i];
    if (!l.trim()) {
      // 空行後若仍是同層清單則繼續
      if (i + 1 < lines.length && /^\s*([-*+]|\d+[.)])\s+/.test(lines[i + 1]) && lines[i + 1].match(/^\s*/)[0].length >= ind) { i++; continue; }
      break;
    }
    const li = l.match(/^\s*/)[0].length;
    const mm = l.match(/^\s*([-*+]|\d+[.)])\s+(.*)$/);
    if (mm && li === ind) { items.push({ text: [mm[2]], sub: [] }); i++; continue; }
    if (li > ind && items.length) {
      if (mm) { const r = listBlock(lines, i, html); items[items.length - 1].sub.push(r.html); i = r.next; continue; }
      items[items.length - 1].text.push(l.trim()); i++; continue;
    }
    if (li < ind || mm) break;
    if (items.length) { items[items.length - 1].text.push(l.trim()); i++; continue; }
    break;
  }
  const tag = ordered ? 'ol' : 'ul';
  return { html: `<${tag}>` + items.map(it => '<li>' + inline(it.text.join('\n'), html) + it.sub.join('') + '</li>').join('') + `</${tag}>`, next: i };
}

// ── 節點重播 ────────────────────────────────────────────────────────────────
const el = (tag, cls, htmlStr) => { const e = document.createElement(tag); if (cls) e.className = cls; if (htmlStr != null) e.innerHTML = htmlStr; return e; };
const PLOTS = [];

function darkLayout(lay) {
  lay = lay || {};
  const transparent = c => !c || c === 'white' || c === '#fff' || c === '#ffffff' || c === 'rgb(255,255,255)' || c === '#FFFFFF';
  if (transparent(lay.paper_bgcolor)) lay.paper_bgcolor = '#161b22';
  if (transparent(lay.plot_bgcolor)) lay.plot_bgcolor = '#0d1117';
  lay.font = Object.assign({ color: '#c9d1d9', family: "'Segoe UI','Microsoft JhengHei',sans-serif" }, lay.font || {});
  if (lay.font.color === 'black' || lay.font.color === '#000' || lay.font.color === '#000000') lay.font.color = '#c9d1d9';
  for (const k of Object.keys(lay)) {
    if (/^[xy]axis\d*$/.test(k) || k === 'zaxis') {
      const ax = lay[k];
      if (!ax.gridcolor) ax.gridcolor = '#283039';
      if (!ax.zerolinecolor) ax.zerolinecolor = '#3a434e';
      if (!ax.linecolor) ax.linecolor = '#3a434e';
      if (ax.automargin === undefined) ax.automargin = true;  // Streamlit 主題會自動留邊；原圖 margin 常設很小
    }
  }
  if (!lay.xaxis) lay.xaxis = { gridcolor: '#283039', zerolinecolor: '#3a434e', automargin: true };
  if (!lay.yaxis) lay.yaxis = { gridcolor: '#283039', zerolinecolor: '#3a434e', automargin: true };
  if (lay.title && lay.title.text && lay.margin && lay.margin.t !== undefined && lay.margin.t < 40) lay.margin.t = 40;
  if (lay.legend && transparent(lay.legend.bgcolor)) lay.legend.bgcolor = 'rgba(0,0,0,0)';
  if (lay.scene) for (const a of ['xaxis', 'yaxis', 'zaxis']) { lay.scene[a] = Object.assign({ gridcolor: '#283039', backgroundcolor: '#0d1117' }, lay.scene[a] || {}); }
  if (lay.polar) { lay.polar.bgcolor = lay.polar.bgcolor || '#0d1117'; }
  if (lay.geo) { if (transparent(lay.geo.bgcolor)) lay.geo.bgcolor = '#0d1117'; }
  for (const a of lay.annotations || []) if (a.font && (a.font.color === 'black' || a.font.color === '#000')) a.font.color = '#c9d1d9';
  lay.autosize = true;
  delete lay.width;
  return lay;
}

function cellHtml(v) {
  if (v === null || v === undefined) return ['<span style="color:#6e7681">None</span>', ''];
  if (typeof v === 'boolean') return [v ? '✔' : '✘', 'num'];
  if (typeof v === 'number') return [String(v), 'num'];
  const s = String(v);
  return [esc(s), /^-?[\d,]+(\.\d+)?(e[+-]?\d+)?%?$/i.test(s) ? 'num' : ''];
}

function renderNodes(nodes, parent) {
  for (const n of nodes || []) {
    try { renderNode(n, parent); } catch (e) { parent.appendChild(el('div', 'xerr', esc(String(e)))); }
  }
}

function renderNode(n, parent) {
  switch (n.t) {
    case 'title': parent.appendChild(el('h1', null, inline(n.s, n.html))); break;
    case 'header': parent.appendChild(el('h2', null, inline(n.s, n.html))); break;
    case 'subheader': parent.appendChild(el('h3', null, inline(n.s, n.html))); break;
    case 'markdown': parent.appendChild(el('div', 'md', md(n.s, n.html))); break;
    case 'caption': parent.appendChild(el('div', 'cap md', md(n.s, n.html))); break;
    case 'text': { const p = el('pre', 'code'); p.textContent = n.s; parent.appendChild(p); break; }
    case 'code': case 'latex': { const p = el('pre', 'code'); p.textContent = n.s; parent.appendChild(p); break; }
    case 'divider': parent.appendChild(el('hr', 'div')); break;
    case 'alert': parent.appendChild(el('div', 'alert md a-' + n.kind, md(n.s, false))); break;
    case 'metric': {
      const d = el('div', 'kpi');
      d.appendChild(el('div', 'l', inline(String(n.label), false)));
      d.appendChild(el('div', 'v', esc(n.value == null ? '—' : n.value)));
      if (n.delta != null && n.delta !== '') {
        const neg = /^\s*[-−]/.test(n.delta);
        let cls = neg ? 'down' : 'up';
        if (n.delta_color === 'inverse') cls = neg ? 'up' : 'down';
        if (n.delta_color === 'off') cls = '';
        d.appendChild(el('div', 'd ' + cls, (neg ? '↓ ' : '↑ ') + esc(n.delta)));
      }
      parent.appendChild(d); break;
    }
    case 'table': {
      const w = el('div', 'tw' + (n.static ? ' static' : ''));
      const t = el('table', 'df');
      let h = '<thead><tr>' + n.cols.map(c => `<th>${esc(c)}</th>`).join('') + '</tr></thead><tbody>';
      n.rows.forEach((r, i) => {
        h += '<tr>' + r.map((v, j) => {
          const [s, cls] = cellHtml(v);
          const st = n.styles && n.styles[i] && n.styles[i][j] ? n.styles[i][j] : '';
          // 淺色背景（Styler 標示）→ 字改深色才看得清楚
          const st2 = st && /background(-color)?:\s*#?[a-f0-9]{3,6}|background(-color)?:\s*[a-z]+/i.test(st) && !/color:(?!.*background)/.test(st.replace(/background-color/g, '')) ? st + ';color:#111' : st;
          return `<td class="${cls}"${st2 ? ` style="${esc(st2)}"` : ''}>${s}</td>`;
        }).join('') + '</tr>';
      });
      t.innerHTML = h + '</tbody>';
      w.appendChild(t); parent.appendChild(w);
      if (n.n_total > n.rows.length) parent.appendChild(el('div', 'tnote', u('rows', { n: n.n_total.toLocaleString(), m: n.rows.length })));
      break;
    }
    case 'plotly': {
      const d = el('div', 'plot');
      const lay = darkLayout(n.fig.layout);
      if (lay.height) d.style.height = lay.height + 'px';
      parent.appendChild(d);
      PLOTS.push([d, n.fig.data || [], lay]);
      break;
    }
    case 'image': {
      const f = el('figure', 'img');
      f.style.margin = '10px 0';
      const im = el('img'); im.src = n.src; im.loading = 'lazy'; if (n.width) im.style.width = n.width + 'px';
      f.appendChild(im);
      if (n.caption) f.appendChild(el('figcaption', 'cap', inline(String(n.caption), false)));
      parent.appendChild(f); break;
    }
    case 'video': {
      const yt = (n.src || '').match(/(?:youtu\.be\/|youtube\.com\/watch\?v=|youtube\.com\/embed\/)([A-Za-z0-9_-]{6,})/);
      if (yt) {
        const v = el('div', 'vid');
        v.innerHTML = `<iframe src="https://www.youtube-nocookie.com/embed/${yt[1]}" allow="accelerometer; encrypted-media; gyroscope; picture-in-picture; fullscreen" allowfullscreen loading="lazy" referrerpolicy="strict-origin-when-cross-origin"></iframe>`;
        parent.appendChild(v);
      } else if (n.local) {
        parent.appendChild(el('div', 'wdg', '🎬 ' + esc(n.src) + ' ' + u('localvid')));
      } else {
        const v = el('div', 'vid'); v.innerHTML = `<video controls preload="metadata" src="${esc(n.src)}"></video>`; parent.appendChild(v);
      }
      break;
    }
    case 'columns': {
      const g = el('div', 'cols');
      g.style.gridTemplateColumns = n.spec.map(w => w + 'fr').join(' ');
      for (const c of n.cols) { const d = el('div'); renderNodes(c, d); g.appendChild(d); }
      parent.appendChild(g); break;
    }
    case 'container': {
      const d = el('div', n.border ? 'box' : null);
      renderNodes(n.c, d); parent.appendChild(d); break;
    }
    case 'expander': {
      const d = el('details', 'exp');
      if (n.expanded) d.open = true;
      d.appendChild(el('summary', null, inline(n.label, false)));
      const body = el('div');
      d.appendChild(body);
      renderNodes(n.c, body);
      // 收合中的 Plotly 圖：展開時再重排尺寸
      d.addEventListener('toggle', () => { if (d.open) d.querySelectorAll('.js-plotly-plot').forEach(p => Plotly.Plots.resize(p)); });
      parent.appendChild(d); break;
    }
    case 'tabs': {
      const bar = el('div', 'tabbar');
      const panes = [];
      n.labels.forEach((lb, i) => {
        const b = el('button', i === 0 ? 'on' : null, inline(lb, false));
        const p = el('div', 'tabpane'); if (i) p.style.display = 'none';
        renderNodes(n.tabs[i], p);
        b.onclick = () => {
          bar.querySelectorAll('button').forEach(x => x.classList.remove('on')); b.classList.add('on');
          panes.forEach((x, j) => { x.style.display = j === i ? '' : 'none'; });
          p.querySelectorAll('.js-plotly-plot').forEach(x => Plotly.Plots.resize(x));
        };
        bar.appendChild(b); panes.push(p);
      });
      parent.appendChild(bar); panes.forEach(p => parent.appendChild(p)); break;
    }
    case 'widget': {
      let s;
      if (n.kind === 'button') s = `▶ <b>${inline(n.label, false)}</b> — ${u('button')}`;
      else if (n.kind === 'download') s = `⬇ <b>${inline(n.label, false)}</b>`;
      else s = `🎛 ${inline(n.label, false)}：<b>${esc(n.value == null ? '' : String(n.value))}</b> — ${u('widget')}`;
      parent.appendChild(el('div', 'wdg', s)); break;
    }
    case 'json': { const p = el('pre', 'code'); p.textContent = JSON.stringify(n.v, null, 2); parent.appendChild(p); break; }
    case 'export_error': parent.appendChild(el('div', 'xerr', `${u('xerr')}${n.where ? '（' + esc(n.where) + '）' : ''}<br><code>${esc(n.msg || '')}</code>`)); break;
    default: break;
  }
}

function drawPlots() {
  // 逐一延後繪製，避免一次大量 Plotly.newPlot 卡住畫面
  const cfg = { responsive: true, displaylogo: false };
  const io = 'IntersectionObserver' in window ? new IntersectionObserver(es => {
    for (const e of es) if (e.isIntersecting) { io.unobserve(e.target); const it = e.target._plot; if (it) Plotly.newPlot(it[0], it[1], it[2], cfg); }
  }, { rootMargin: '600px' }) : null;
  for (const it of PLOTS) {
    if (io && !navigator.webdriver && !/HeadlessChrome/.test(navigator.userAgent)) { it[0]._plot = it; io.observe(it[0]); } else Plotly.newPlot(it[0], it[1], it[2], cfg);
  }
}

// ── 頁面 ────────────────────────────────────────────────────────────────────
async function getJSON(q) {
  const r = await fetch('/api/maneuver/story?' + new URLSearchParams(q));
  if (!r.ok) throw new Error(r.status + ' ' + (await r.text()));
  return r.json();
}

function applyUi() {
  document.documentElement.lang = { zh: 'zh-Hant', ja: 'ja', en: 'en' }[LANG];
  $('lang').value = LANG;
  $('h_title').textContent = u('title');
  $('b_back').textContent = u('back');
  $('b_back').href = '/maneuver/story?lang=' + LANG;
  $('b_back').style.display = CASE ? '' : 'none';
  $('b_tool').textContent = u('tool');
  $('b_tool').href = '/maneuver?lang=' + LANG;
  $('b_globe').textContent = u('globe');
}

function setUrl() {
  const q = new URLSearchParams();
  if (CASE) q.set('case', CASE);
  q.set('lang', LANG);
  history.replaceState(null, '', '/maneuver/story?' + q);
}

async function render() {
  applyUi();
  setUrl();
  const doc = $('doc');
  PLOTS.length = 0;
  doc.querySelectorAll('.js-plotly-plot').forEach(p => { try { Plotly.purge(p); } catch (e) { /* 忽略 */ } });
  doc.innerHTML = '';
  $('loading').style.display = '';
  $('loading').textContent = u('loading');
  try {
    if (!INDEX) INDEX = await getJSON({ case: 'index' });
    if (!CASE) renderLanding(doc);
    else {
      const d = await getJSON({ case: CASE, lang: LANG });
      const ent = INDEX.cases.find(c => c.case === CASE);
      document.title = (ent ? ent.title[LANG] : 'Case ' + CASE) + ' — StoryMap';
      doc.appendChild(el('div', 'snap', u('snap', { d: d.exported || INDEX.exported })));
      renderNodes(d.nodes, doc);
      const nav = el('div', 'nav2');
      const mk = (n, k) => { const a = el('a', 'btn', u(k)); a.href = `/maneuver/story?case=${n}&lang=${LANG}`; a.onclick = e => { e.preventDefault(); go(n); }; return a; };
      nav.appendChild(CASE > 1 ? mk(CASE - 1, 'prev') : el('span'));
      const back = el('a', 'btn', u('back')); back.href = '/maneuver/story?lang=' + LANG; back.onclick = e => { e.preventDefault(); go(null); };
      nav.appendChild(back);
      nav.appendChild(CASE < 41 ? mk(CASE + 1, 'next') : el('span'));
      doc.appendChild(nav);
    }
    $('loading').style.display = 'none';
    drawPlots();
  } catch (e) {
    $('loading').textContent = u('fail') + e.message;
  }
}

function renderLanding(doc) {
  const land = INDEX.cases.find(c => c.case === 0);
  document.title = u('title') + ' — SatDashboard';
  doc.appendChild(el('h1', null, inline(land ? land.title[LANG] : 'StoryMap', false)));
  if (land && land.subtitle[LANG]) doc.appendChild(el('div', 'cap md', md(land.subtitle[LANG], false)));
  doc.appendChild(el('div', 'snap', u('snap', { d: INDEX.exported })));
  const g = el('div', 'grid');
  for (const c of INDEX.cases) {
    if (!c.case) continue;
    const a = el('a', 'ccard');
    a.href = `/maneuver/story?case=${c.case}&lang=${LANG}`;
    a.onclick = e => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); go(c.case); };
    const st = (c.langs && c.langs[LANG]) || {};
    a.innerHTML = `<div class="no">${esc(u('caseno', { n: c.case }))}${st.status === 'partial' ? `<span class="badge">${esc(u('partial'))}</span>` : ''}</div>` +
      `<h3>${inline(c.title[LANG] || '', false)}</h3><p>${inline((c.subtitle[LANG] || '').replace(/\n+/g, ' '), false)}</p>`;
    g.appendChild(a);
  }
  doc.appendChild(g);
}

function go(n) {
  CASE = n;
  window.scrollTo(0, 0);
  render();
}

$('lang').onchange = () => { LANG = $('lang').value; localStorage.setItem('man_lang', LANG); INDEX && render(); };
render();
