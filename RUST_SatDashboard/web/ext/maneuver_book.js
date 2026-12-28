// /maneuver/book 專書線上版（book_reader.py 的 Rust 版前端）
// 資料：/api/maneuver/book?ch=&lang=（伺服器端已把 Markdown 轉成 HTML；數學式以 KaTeX 繪製）
// 深連結：?ch=05&lang=en（章號兩位數；延伸篇 S1–S3；附錄 A1、A2；不帶 ch 為封面與目錄）
'use strict';
(() => {
const $ = id => document.getElementById(id);
const UI = {
  cover: {zh: '封面與目錄', en: 'Cover and contents', ja: '表紙と目次'},
  toc: {zh: '目錄', en: 'Contents', ja: '目次'},
  author: {zh: '作者', en: 'Author', ja: '著者'},
  version: {zh: '版本', en: 'Version', ja: '版'},
  date: {zh: '日期', en: 'Date', ja: '日付'},
  license: {zh: '授權', en: 'License', ja: '利用許諾'},
  license_v: {zh: '請來信洽詢', en: 'please contact the author', ja: '著者にお問い合わせください'},
  footer: {zh: '線上版取自書稿 {v}（{d}）。', en: 'Online edition based on the manuscript {v} ({d}).', ja: 'オンライン版は原稿 {v}（{d}）に基づく。'},
  fallback: {zh: '', en: 'This chapter has not been translated yet; the Traditional Chinese original is shown.',
             ja: 'この章はまだ翻訳されていないため、繁体字中国語の原文を表示している。'},
  share: {zh: '本章連結（點選開新分頁；或複製下方網址分享）', en: 'Link to this chapter (opens in a new tab; or copy the URL below to share)',
          ja: 'この章へのリンク（新しいタブで開く。下のURLをコピーして共有もできる）'},
  ai_note: {zh: '', en: 'English edition: AI-assisted translation; the Traditional Chinese original prevails.',
            ja: '日本語版：AI支援による翻訳。中国語の原文が優先する。'},
  tool: {zh: '🛰 機動偵測工具', en: '🛰 Maneuver tool', ja: '🛰 マヌーバ検出ツール'},
  err: {zh: '載入失敗：', en: 'Failed to load: ', ja: '読み込み失敗：'},
};
const P = new URLSearchParams(location.search);
let LANG = ['zh', 'ja', 'en'].includes(P.get('lang')) ? P.get('lang') : (localStorage.getItem('man_lang') || window.SITE_LANG_DEFAULT || 'zh');
if (!['zh', 'ja', 'en'].includes(LANG)) LANG = 'zh';
let CH = P.get('ch') || 'cover';
const u = (k, kw) => { let s = UI[k][LANG] || UI[k].zh; if (kw) for (const [a, b] of Object.entries(kw)) s = s.replace('{' + a + '}', b); return s; };
const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;'}[c]));
const href = ch => '/maneuver/book?' + new URLSearchParams(Object.assign(ch && ch !== 'cover' ? {ch} : {}, LANG !== 'zh' ? {lang: LANG} : {}));

async function load() {
  $('loading').style.display = ''; $('doc').innerHTML = '';
  document.documentElement.lang = {zh: 'zh-Hant', ja: 'ja', en: 'en'}[LANG];
  $('lang').value = LANG; $('b_tool').textContent = u('tool');
  try {
    const q = {lang: LANG}; if (CH !== 'cover') q.ch = CH;
    const r = await fetch('/api/maneuver/book?' + new URLSearchParams(q));
    const j = await r.json();
    if (!r.ok) throw new Error(j.error || r.statusText);
    render(j);
  } catch (e) { $('doc').innerHTML = `<div class="info">${esc(u('err'))}${esc(e.message)}</div>`; }
  finally { $('loading').style.display = 'none'; }
}

function render(j) {
  $('h_title').textContent = '📚 ' + j.title;
  const ids = ['cover', ...j.chapters.map(c => c.id)];
  const names = Object.fromEntries([['cover', u('cover')], ...j.chapters.map(c => [c.id, c.name])]);
  $('ch').innerHTML = ids.map(id => `<option value="${id}">${esc(names[id])}</option>`).join('');
  const cur = j.chapter ? j.chapter.id : 'cover';
  CH = cur; $('ch').value = cur;
  if (!j.chapter) {
    document.title = j.title;
    $('doc').innerHTML = `<h1>${esc(j.title)}</h1><div class="sub">${esc(j.subtitle)}</div>` +
      `<figure><img src="/maneuver/book/img/cover.jpg" alt=""><figcaption>${esc(j.cover_credit)}</figcaption></figure>` +
      `<div class="metaline"><b>${u('author')}</b>：${esc(j.author)}　｜　<b>${u('version')}</b>：${esc(j.version)}　｜　<b>${u('date')}</b>：${esc(j.date)}　｜　${esc(j.copyright)}　｜　<b>${u('license')}</b>：${u('license_v')}</div>` +
      (u('ai_note') ? `<div class="muted">${esc(u('ai_note'))}</div>` : '') +
      `<h3>${u('toc')}</h3><div class="toc">${j.chapters.map(c => `<a href="${href(c.id)}" data-ch="${c.id}">${esc(c.name)}</a>`).join('')}</div>`;
  } else {
    const c = j.chapter;
    document.title = `${c.title} — ${j.title}`;
    const url = location.origin + href(c.id);
    const k = ids.indexOf(cur);
    const nav = (id, txt, cls) => id ? `<a class="btn ${cls || ''}" href="${href(id)}" data-ch="${id}">${esc(txt)}</a>` : '<span></span>';
    $('doc').innerHTML = `<h1>${esc(c.title)}</h1>` +
      `<div class="share">🔗 <a href="${esc(url)}" target="_blank" rel="noopener">${esc(u('share'))}</a><code>${esc(url)}</code></div>` +
      (LANG !== 'zh' && !c.translated ? `<div class="info">${esc(u('fallback'))}</div>` : '') +
      `<div class="md">${c.html}</div>` +
      `<div class="nav2">${k > 1 ? nav(ids[k - 1], '← ' + names[ids[k - 1]]) : '<span></span>'}${nav('cover', u('cover'))}${k + 1 < ids.length ? nav(ids[k + 1], names[ids[k + 1]] + ' →', 'n') : '<span></span>'}</div>` +
      `<div class="muted">${esc(u('footer', {v: j.version, d: j.date}))}${esc(j.copyright)}</div>`;
  }
  // 數學式（KaTeX 未載入時保留原始 TeX 文字）
  if (window.katex) for (const el of document.querySelectorAll('.math-i,.math-d')) {
    try { katex.render(el.dataset.tex, el, {displayMode: el.classList.contains('math-d'), throwOnError: false}); } catch (_) {}
  }
  // 直式照片不撐滿版面
  for (const im of document.querySelectorAll('figure img')) {
    const f = () => { if (im.naturalHeight > im.naturalWidth) im.classList.add('portrait'); };
    im.complete ? f() : im.addEventListener('load', f);
  }
  // 站內換章不重新整理整頁
  for (const a of document.querySelectorAll('a[data-ch]')) a.onclick = ev => { ev.preventDefault(); go(a.dataset.ch); };
}

function go(ch) {
  CH = ch || 'cover';
  history.pushState(null, '', href(CH));
  load().then(() => window.scrollTo(0, 0));
}
$('ch').onchange = () => go($('ch').value);
$('lang').onchange = () => { LANG = $('lang').value; localStorage.setItem('man_lang', LANG); history.replaceState(null, '', href(CH)); load(); };
window.addEventListener('popstate', () => {
  const p = new URLSearchParams(location.search);
  CH = p.get('ch') || 'cover'; if (['zh', 'ja', 'en'].includes(p.get('lang'))) LANG = p.get('lang'); else LANG = 'zh';
  load();
});
load();
})();
