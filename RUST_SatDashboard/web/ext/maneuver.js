// /maneuver 衛星軌道機動偵測（maneuver_app_2026December.py 工具模式的 Rust 版前端）
// 資料：/api/maneuver/{search,range,report,l1}；圖表：Plotly（/maneuver/plotly.js）
'use strict';
(() => {
const $ = id => document.getElementById(id);
const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;'}[c]));

// ── 介面文字（報表內文為中文，與 Python 版相同）─────────────────────────────
const I18N = {
  title: {zh: '🛰 衛星軌道機動偵測', ja: '🛰 衛星軌道マヌーバ検知', en: '🛰 Satellite Maneuver Detection'},
  subtitle: {zh: 'P1–P6 規則、CUSUM/BOCPD/SSA 統計層、NRLMSIS 阻力殘差、ML 與融合評分器', ja: 'P1–P6 ルール、CUSUM/BOCPD/SSA 統計層、NRLMSIS 抗力残差、ML と融合スコア', en: 'P1–P6 rules, CUSUM/BOCPD/SSA statistics, NRLMSIS drag residual, ML and fusion scorer'},
  nav_orbit: {zh: '📈 軌道歷史', ja: '📈 軌道履歴', en: '📈 Orbit history'},
  nav_globe: {zh: '← 3D 地球儀', ja: '← 3D 地球儀', en: '← 3D globe'},
  query_h: {zh: '查詢', ja: '検索', en: 'Query'},
  d0: {zh: '起日', ja: '開始日', en: 'Start date'},
  d1: {zh: '迄日', ja: '終了日', en: 'End date'},
  run: {zh: '分析', ja: '解析', en: 'Analyze'},
  thr_h: {zh: '互動式門檻', ja: '対話型しきい値', en: 'Interactive thresholds'},
  reset: {zh: '↺ 恢復預設門檻', ja: '↺ 既定値に戻す', en: '↺ Reset to defaults'},
  empty: {zh: '輸入 NORAD 編號或衛星名稱（可用 * ? 萬用字元）後按「分析」。', ja: 'NORAD 番号または衛星名（* ? ワイルドカード可）を入力して「解析」を押す。', en: 'Enter a NORAD ID or satellite name (wildcards * ? allowed) and press Analyze.'},
  sum_h: {zh: '結果摘要', ja: '結果サマリー', en: 'Result summary'},
  sma_h: {zh: '半長軸時序與候選事件', ja: '長半径の時系列と候補イベント', en: 'SMA time series and candidate events'},
  sma_cap: {zh: '淡色帶＝事件時段（顏色依證據等級）；上緣數字＝事件編號；圓點＝L1 規則候選點；青色橫條＝連續機動段。', ja: '淡色の帯＝イベント期間（色は証拠レベル）；上端の数字＝イベント番号；丸印＝L1 ルール候補点；青緑の横棒＝連続機動区間。', en: 'Shaded bands = event periods (colour by evidence grade); top numbers = event IDs; dots = L1 rule candidate points; teal bars = maneuver campaigns.'},
  alt_h: {zh: '遠地點／近地點高度歷史', ja: '遠地点／近地点高度の履歴', en: 'Apogee / perigee altitude history'},
  limits: {zh: '限制說明：未取得營運者公告或獨立精密星曆，所有事件皆為候選、非已確認推進機動，證據等級僅代表複核優先順序；各輔助通道可能共享資料與特徵，多通道一致觸發不代表獨立觀測驗證；依公開 TLE 分析，時間解析度受 TLE 更新頻率限制，TLE 相對真實軌道的誤差可達數百公尺以上。本節使用 R7.1 預設門檻（與 PDF 相同），不受側欄互動式門檻影響。',
           ja: '制限：運用者の公表や独立した精密軌道暦は得られておらず、すべてのイベントは候補であり確認済みの推進機動ではない。証拠レベルは確認の優先順位に過ぎない。補助チャネルはデータや特徴量を共有しうるため、複数チャネルの一致は独立観測による検証ではない。公開 TLE に基づくため時間分解能は更新頻度に制約され、TLE の誤差は数百メートル以上に達しうる。本節は R7.1 既定閾値（PDF と同じ）を使用し、サイドバーの影響を受けない。',
           en: 'Limitations: no operator announcements or independent precise ephemerides were obtained; all events are candidates, not confirmed propulsive maneuvers, and evidence grades indicate review priority only. Auxiliary channels may share data and features. Based on public TLEs, time resolution is limited by update frequency and TLE errors can exceed several hundred metres. This section uses the R7.1 defaults (same as the PDF) and ignores the sidebar thresholds.'},
  a_h: {zh: 'A　候選事件與規則候選點清單', ja: 'A　候補イベントとルール候補点の一覧', en: 'A  Candidate events and rule candidate points'},
  a_cap: {zh: '事件淨 Δa＝事件首個候選轉換前至末個候選轉換後的半長軸變化；候選點相隔 ≤ 48 小時連鎖合併為同一事件。', ja: 'イベントの正味 Δa＝最初の候補遷移の前から最後の候補遷移の後までの長半径変化。候補点は 48 時間以内なら同一イベントへ統合。', en: 'Event net Δa = SMA change from before the first to after the last candidate transition; candidate points ≤ 48 h apart are chained into one event.'},
  b_h: {zh: 'B　阻力模型殘差／融合評分器與候選事件', ja: 'B　抗力モデル残差／融合スコアと候補イベント', en: 'B  Drag-model residual / fusion score and candidate events'},
  c_h: {zh: 'C　計數口徑與判定流程', ja: 'C　カウントの定義と判定フロー', en: 'C  What each count means and how decisions are made'},
  p_h: {zh: 'P1–P6 策略觸發數', ja: 'P1–P6 戦略の発火数', en: 'P1–P6 strategy flags'},
  p_cap: {zh: '本節依側欄「互動式門檻」計算；結果摘要、A–C、F 節固定使用 R7.1 預設門檻。', ja: 'この節はサイドバーの対話型しきい値で計算。結果サマリー、A–C・F 節は R7.1 既定値を使用。', en: 'This section follows the sidebar thresholds; the summary and sections A–C/F use the R7.1 defaults.'},
  curve_h: {zh: '有效門檻曲線（側欄設定、本星族群與期間 F10.7）', ja: '有効閾値曲線（サイドバー設定・本衛星のグループ・期間 F10.7）', en: 'Effective-threshold curves (sidebar settings, family and period F10.7)'},
  curve_cap: {zh: '灰色虛線為 R7.1 預設（報表所用）；藍線為目前側欄設定。切換高度以上的折點為修約對應之高軌段上限。', ja: '灰色の破線は R7.1 既定（レポートで使用）、青線は現在の設定。切替高度以上の折れ点は高高度上限。', en: 'Grey dashed: R7.1 defaults (used by the report); blue: current settings. The knee above the switch altitude is the high-altitude cap.'},
  d_h: {zh: 'D　各層偵測器原始輸出', ja: 'D　各層検出器の生出力', en: 'D  Raw outputs of each detection layer'},
  d_cap: {zh: 'L2 統計通道（CUSUM／BOCPD／SSA／3σ-MAD）分數與事件、ML 逐窗機率、L3 融合評分器。紅色 × ＝依側欄門檻的 L1 候選點；綠色星號＝阻力殘差超過側欄門檻。', ja: 'L2 統計チャネル（CUSUM／BOCPD／SSA／3σ-MAD）のスコアとイベント、ML のウィンドウ確率、L3 融合スコア。赤の × ＝サイドバー閾値による L1 候補点；緑の星＝抗力残差がサイドバー閾値を超過。', en: 'L2 statistical channels (CUSUM / BOCPD / SSA / 3σ-MAD), ML window probability and the L3 fusion scorer. Red × = L1 candidates under the sidebar thresholds; green stars = drag residual above the sidebar threshold.'},
  ml_h: {zh: 'ML 逐窗偵測與 L3 融合評分器', ja: 'ML ウィンドウ検出と L3 融合スコア', en: 'ML window detection and L3 fusion scorer'},
  e_h: {zh: 'E　軌道根數連續變化與差值', ja: 'E　軌道要素の連続変化と差分', en: 'E  Orbital elements and their differences'},
  f_h: {zh: 'F　分析註記', ja: 'F　分析ノート', en: 'F  Analysis notes'},
  zh_note: {zh: '', ja: '※ レポート本文（表・説明文）は中国語のみ（PDF と同一の内容）。', en: '※ Report text (tables and narrative) is in Chinese only, identical to the PDF.'},
  busy: {zh: '計算中…', ja: '計算中…', en: 'Computing…'},
  changed: {zh: '已調整 {n} 項（預設＝報表 R7.1）。只影響 P1–P6 與 D、E 節。', ja: '変更 {n} 項目（既定＝レポート R7.1）。P1–P6 と D・E 節のみに反映。', en: '{n} setting(s) changed (defaults = report R7.1). Affects only P1–P6 and sections D–E.'},
  range: {zh: '本機資料：{a}～{b}，共 {n} 筆 TLE', ja: 'ローカルデータ：{a}～{b}、TLE {n} 件', en: 'Local data: {a} – {b}, {n} TLEs'},
  no_hit: {zh: '查無符合的衛星', ja: '該当する衛星なし', en: 'No matching satellite'},
  n_events: {zh: '共 {n} 次候選事件', ja: '候補イベント {n} 件', en: '{n} candidate events'},
  focus_h: {zh: '重點複核項目（{a} 項；候選事件共 {b} 次）', ja: '重点確認項目（{a} 件；候補イベント計 {b} 件）', en: 'Priority review items ({a}; {b} candidate events)'},
  all_ev: {zh: '完整候選事件清單（{n} 筆）', ja: '候補イベント全件（{n} 件）', en: 'All candidate events ({n})'},
  no_ev: {zh: '本期間無候選事件。', ja: 'この期間に候補イベントはない。', en: 'No candidate events in this period.'},
  low_conf: {zh: '本期間無候選事件。低置信複核項（未列為候選事件，{n} 筆）：', ja: 'この期間に候補イベントはない。低信頼の確認項目（{n} 件）：', en: 'No candidate events. Low-confidence review items (not candidate events, {n}):'},
  pts: {zh: '規則候選點（L1 標記之相鄰 TLE 轉換，{n} 筆）', ja: 'ルール候補点（L1 が検出した隣接 TLE 遷移、{n} 件）', en: 'Rule candidate points (adjacent-TLE transitions flagged by L1, {n})'},
  strategy: {zh: '策略', ja: '戦略', en: 'Strategy'}, n_flags: {zh: '觸發數', ja: '発火数', en: 'Flags'}, kind: {zh: '類型', ja: '種類', en: 'Kind'},
  k_sup: {zh: '抑制', ja: '抑制', en: 'suppress'}, k_det: {zh: '偵測', ja: '検出', en: 'detect'}, k_fin: {zh: '最終', ja: '最終', en: 'final'},
  combined: {zh: '合併（最終 L1）', ja: '統合（最終 L1）', en: 'Combined (final L1)'},
  cur: {zh: '目前設定', ja: '現在の設定', en: 'Current'}, def: {zh: 'R7.1 預設', ja: 'R7.1 既定', en: 'R7.1 default'},
  alt: {zh: '高度 (km)', ja: '高度 (km)', en: 'Altitude (km)'}, thr_m: {zh: '門檻 (m，對數)', ja: '閾値 (m、対数)', en: 'Threshold (m, log)'},
  this_sat: {zh: '本星', ja: '本衛星', en: 'This sat'},
  route_in: {zh: 'Starlink 領域：ML（Model 1）為主判，阻力殘差與融合評分器輔助。', ja: 'Starlink ドメイン：ML（Model 1）が主判定、抗力残差と融合スコアが補助。', en: 'Starlink domain: ML (Model 1) is primary; drag residual and fusion scorer assist.'},
  route_out: {zh: '非 Starlink（領域外）：ML 僅供參考，以 NRLMSIS 阻力殘差與 L1 規則為主。', ja: 'Starlink 以外（ドメイン外）：ML は参考のみ、NRLMSIS 抗力残差と L1 ルールが主。', en: 'Out of domain (not Starlink): ML is indicative only; NRLMSIS drag residual and L1 rules lead.'},
  reentry: {zh: '再入衰減型態：半長軸單調下降，候選事件需特別複核。', ja: '再突入減衰パターン：長半径が単調減少、候補イベントは特に要確認。', en: 'Re-entry decay pattern: SMA monotonically decreasing; review candidates carefully.'},
  m2_h: {zh: 'Model 2（NRLMSIS 物理殘差＋Isolation Forest，無監督）', ja: 'Model 2（NRLMSIS 物理残差＋Isolation Forest、教師なし）', en: 'Model 2 (NRLMSIS physical residuals + Isolation Forest, unsupervised)'},
  m2_note: {zh: '異常 {n} 點／{m} 個轉換（decision < 0 為異常）。通用任何軌道類別，對純衰減不誤報。', ja: '異常 {n} 点／遷移 {m} 件（decision < 0 で異常）。軌道クラスを問わず、純粋な減衰では誤報しない。', en: '{n} anomalies / {m} transitions (decision < 0 = anomaly). Regime-agnostic; no false alarms on pure decay.'},
  m2_na: {zh: 'Model 2：TLE 少於 8 筆或模型未載入。', ja: 'Model 2：TLE が 8 件未満、またはモデル未読込。', en: 'Model 2: fewer than 8 TLEs or model not loaded.'},
  unified_title: {zh: '🎯 統一偵測摘要（依軌域自動路由，全歷史）', ja: '🎯 統合検知サマリー（軌道領域による自動ルーティング、全履歴）', en: '🎯 Unified detection summary (auto-routed by orbit regime, full history)'},
  metric_regime_domain: {zh: '軌域 · 域', ja: '軌道クラス · 領域', en: 'Orbit class · domain'},
  metric_routed_primary: {zh: '路由主判', ja: 'ルーティング先の主判定', en: 'Routed primary detector'},
  metric_fusion_flags: {zh: '融合旗標', ja: '融合フラグ', en: 'Fusion flags'},
  metric_model2_anomaly: {zh: 'Model 2 異常', ja: 'Model 2 異常', en: 'Model 2 anomalies'},
  routed_to: {zh: '路由至 {p} — {v}', ja: '{p} へルーティング — {v}', en: 'Routed to {p} — {v}'},
  reentry_verdict: {zh: '⚠️ 偵測到自然再入衰減模式 → 判定「{v}」（機動 = 0，不套用機動模型）', ja: '⚠️ 自然再入・減衰パターンを検知 → 判定「{v}」（マヌーバ件数 = 0）', en: '⚠️ Natural re-entry decay detected → verdict "{v}" (maneuvers = 0; maneuver models not applied)'},
  layer2: {zh: 'Layer 2 統計事件：{n}。Starlink LEO→Model 1＋融合；非 Starlink／衰減軌道→Model 2＋NRLMSIS；再入→物理閘門抑制。', ja: 'Layer 2 統計イベント：{n}。Starlink LEO→Model 1＋融合；Starlink 以外／減衰軌道→Model 2＋NRLMSIS；再突入→物理ゲートで抑制。', en: 'Layer 2 statistical events: {n}. Starlink LEO → Model 1 + fusion; non-Starlink / decaying → Model 2 + NRLMSIS; re-entry → physics gate.'},
  unified_na: {zh: '統一偵測摘要無法計算：{e}', ja: '統合検知サマリーを計算できない：{e}', en: 'Unified summary unavailable: {e}'},
  fc_h: {zh: 'ML forecast（未來 1 天機動機率）', ja: 'ML forecast（今後 1 日のマヌーバ確率）', en: 'ML forecast (maneuver probability within 1 day)'},
  fc_p: {zh: '未來 1 天內出現 ≥5 km 機動之機率', ja: '今後 1 日以内に ≥5 km のマヌーバが発生する確率', en: 'Probability of a ≥5 km maneuver within 1 day'},
  fc_s: {zh: '以期間最後一筆 TLE（{t}）為起點；F10.7 {f} sfu；訓練於 Starlink MEME，領域外僅供參考。', ja: '期間最後の TLE（{t}）を起点；F10.7 {f} sfu；Starlink MEME で学習、ドメイン外は参考値。', en: 'From the last TLE in the period ({t}); F10.7 {f} sfu; trained on Starlink MEME, indicative only out of domain.'},
  s_h: {zh: 'SupGP 參考事件（營運者星曆）', ja: 'SupGP 参照イベント（運用者軌道暦）', en: 'SupGP reference events (operator ephemerides)'},
  s_cap: {zh: '營運者發布的 SupGP 連續擬合：相鄰 |Δa| ≥ 1 km 且 ≥ 5σ，或 24 小時內累積達同門檻，視為參考事件；方向相反且抵銷的跳變為擬合異常排除。命中＝事件前 24 小時至結束後 72 小時內 TLE L1 有候選點。SupGP 是營運者擬合產品，不是獨立量測。', ja: '運用者の SupGP 連続フィット：隣接 |Δa| ≥ 1 km かつ ≥ 5σ、または 24 時間以内の累積が同閾値なら参照イベント。逆向きで相殺する跳びはフィット異常として除外。命中＝開始 24 時間前〜終了 72 時間後に TLE L1 候補点あり。SupGP は運用者のフィット製品で独立観測ではない。', en: 'Operator SupGP fits: adjacent |Δa| ≥ 1 km and ≥ 5σ, or the same within 24 h cumulatively, form reference events; opposite cancelling jumps are fit artefacts. Hit = TLE L1 candidate from 24 h before to 72 h after the event. SupGP is an operator fit product, not an independent measurement.'},
  s_none: {zh: '本期間 SupGP 無參考事件（{n} 筆擬合，σ_Δa {s} km）。', ja: 'この期間 SupGP の参照イベントなし（フィット {n} 件、σ_Δa {s} km）。', en: 'No SupGP reference events in this period ({n} fits, σ_Δa {s} km).'},
  meta: {zh: '計算 {ms} ms｜資料庫 {db}｜F10.7：{f}｜Ap：{s}', ja: '計算 {ms} ms｜DB {db}｜F10.7：{f}｜Ap：{s}', en: 'Computed in {ms} ms | DB {db} | F10.7: {f} | Ap: {s}'},
};
let LANG = (new URLSearchParams(location.search).get('lang') || localStorage.getItem('man_lang') || 'zh');
if (!['zh', 'ja', 'en'].includes(LANG)) LANG = 'zh';
const t = (k, v) => { let s = (I18N[k] || {})[LANG] ?? (I18N[k] || {}).zh ?? k; for (const [a, b] of Object.entries(v || {})) s = s.replaceAll('{' + a + '}', b); return s; };
function applyLang() {
  document.documentElement.lang = {zh: 'zh-Hant', ja: 'ja', en: 'en'}[LANG];
  document.querySelectorAll('[data-i]').forEach(el => { const s = t(el.dataset.i); if (s) el.textContent = s; });
  $('lang').value = LANG;
  renderThr();
}

// ── 互動式門檻 ────────────────────────────────────────────────────────────────
const P6L = {p6_53deg: {zh: '53° 族群', ja: '53° グループ', en: '53° family'}, p6_sso: {zh: 'SSO（太陽同步）', ja: 'SSO（太陽同期）', en: 'SSO'},
             p6_mid: {zh: '中傾角', ja: '中傾斜角', en: 'Mid inclination'}, p6_other: {zh: '其他', ja: 'その他', en: 'Other'}};
const THR = [
  {g: {zh: 'P2 高度門檻拋物線', ja: 'P2 高度閾値の放物線', en: 'P2 altitude-threshold parabola'}, open: true, items: [
    ['p2_vertex', {zh: '頂點高度 (km)', ja: '頂点高度 (km)', en: 'Vertex altitude (km)'}, 400, 1000, 10],
    ['p2_floor', {zh: '下限 (km)', ja: '下限 (km)', en: 'Floor (km)'}, 0.1, 1.0, 0.05],
    ['p2_refy', {zh: '400 km 處門檻 (km)', ja: '400 km での閾値 (km)', en: 'Threshold at 400 km (km)'}, 0.5, 4.0, 0.1]]},
  {g: {zh: 'P5 太陽活動倍率', ja: 'P5 太陽活動倍率', en: 'P5 solar-activity multiplier'}, items: [
    ['p5_vertex', {zh: '頂點 F10.7 (sfu)', ja: '頂点 F10.7 (sfu)', en: 'Vertex F10.7 (sfu)'}, 50, 120, 5],
    ['p5_refy', {zh: '200 sfu 處倍率', ja: '200 sfu での倍率', en: 'Multiplier at 200 sfu'}, 1.0, 3.0, 0.1],
    ['p5_max', {zh: 'P5 倍率上限', ja: 'P5 倍率の上限', en: 'P5 multiplier cap'}, 1.0, 3.0, 0.1]]},
  {g: {zh: 'P6 傾角族群倍率', ja: 'P6 傾斜角グループ倍率', en: 'P6 inclination-family multipliers'}, items:
    ['p6_53deg', 'p6_sso', 'p6_mid', 'p6_other'].map(k => [k, P6L[k], 0.5, 2.0, 0.05])},
  {g: {zh: '高軌段門檻（R7.1，對應修約）', ja: '高高度しきい値（R7.1）', en: 'High-altitude cap (R7.1)'}, items: [
    ['hi_alt_km', {zh: '切換高度 (km)', ja: '切替高度 (km)', en: 'Switch altitude (km)'}, 500, 2000, 50],
    ['hi_alt_thr_m', {zh: '門檻上限 (m)', ja: '閾値上限 (m)', en: 'Threshold cap (m)'}, 20, 1000, 10]]},
  {g: {zh: '其他根數與阻力殘差', ja: 'その他の軌道要素と抗力残差', en: 'Other elements and drag residual'}, items: [
    ['thr_di', {zh: '|Δi| 門檻 (deg)', ja: '|Δi| 閾値 (deg)', en: '|Δi| threshold (deg)'}, 0.005, 0.10, 0.005],
    ['thr_de', {zh: '|Δe| 門檻', ja: '|Δe| 閾値', en: '|Δe| threshold'}, 0.0001, 0.01, 0.0001],
    ['drag_thr', {zh: 'NRLMSIS 阻力殘差門檻 (km)', ja: 'NRLMSIS 抗力残差閾値 (km)', en: 'NRLMSIS drag-residual threshold (km)'}, 0.05, 2.0, 0.05]]},
];
const DEF = {p2_vertex: 700, p2_floor: 0.4, p2_refx: 400, p2_refy: 2.0, p5_vertex: 70, p5_floor: 1.0, p5_refx: 200, p5_refy: 1.6, p5_max: 1.8,
             p6_53deg: 1.0, p6_sso: 1.2, p6_mid: 1.1, p6_other: 1.0, hi_alt_km: 800, hi_alt_thr_m: 100, thr_di: 0.02, thr_de: 0.001, drag_thr: 0.30};
const TH = Object.assign({}, DEF);
const dec = step => Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
function renderThr() {
  const box = $('thr');
  const open = [...box.querySelectorAll('details')].map(d => d.open);
  box.innerHTML = THR.map((g, gi) => `<details${(open.length ? open[gi] : g.open) ? ' open' : ''}><summary>${esc(g.g[LANG] || g.g.zh)}</summary>` +
    g.items.map(([k, lab, lo, hi, st]) => `<label>${esc(lab[LANG] || lab.zh)} <span class="val" id="v_${k}">${TH[k].toFixed(dec(st))}</span></label>
      <input type="range" min="${lo}" max="${hi}" step="${st}" value="${TH[k]}" data-k="${k}"/>`).join('') + '</details>').join('');
  box.querySelectorAll('input[type=range]').forEach(el => {
    el.oninput = () => { const k = el.dataset.k, st = +el.step; TH[k] = +el.value; $('v_' + k).textContent = TH[k].toFixed(dec(st)); thrNote(); };
    el.onchange = () => scheduleL1();
  });
  thrNote();
}
function nChanged() { return Object.keys(DEF).filter(k => Math.abs(TH[k] - DEF[k]) > 1e-9).length; }
function thrNote() { $('thr_note').textContent = t('changed', {n: nChanged()}); $('reset').disabled = nChanged() === 0; }
$('reset').onclick = () => { Object.assign(TH, DEF); renderThr(); scheduleL1(); };

// ── 查詢 ─────────────────────────────────────────────────────────────────────
let CUR = null;      // {norad, d0, d1, data, l1}
let hitTimer = 0;
const api = async (path, q) => {
  const r = await fetch(path + '?' + new URLSearchParams(q));
  const j = await r.json().catch(() => ({error: r.statusText}));
  if (!r.ok) throw new Error(j.error || r.statusText);
  return j;
};
function busy(on) { $('busy').style.display = on ? 'block' : 'none'; $('busy').textContent = t('busy'); $('run').disabled = on; }
$('q').addEventListener('input', () => { clearTimeout(hitTimer); hitTimer = setTimeout(searchHits, 300); });
$('q').addEventListener('keydown', e => { if (e.key === 'Enter') run(); });
async function searchHits() {
  const q = $('q').value.trim();
  if (!q || /^\d+$/.test(q)) { $('hits').innerHTML = ''; if (/^\d+$/.test(q)) loadRange(+q); return; }
  try {
    const j = await api('/api/maneuver/search', {q, limit: 60});
    $('hits').innerHTML = j.results.length ? j.results.map(h => `<span class="chip" data-n="${h.norad}">${h.norad} ${esc(h.name || '')}</span>`).join('') : `<span class="muted">${t('no_hit')}</span>`;
    $('hits').querySelectorAll('.chip').forEach(c => c.onclick = () => { $('q').value = c.dataset.n; $('hits').innerHTML = ''; loadRange(+c.dataset.n, true); });
  } catch (e) { $('hits').innerHTML = `<span class="msg bad">${esc(e.message)}</span>`; }
}
async function loadRange(norad, autorun) {
  try {
    const j = await api('/api/maneuver/range', {norad});
    if (!j.n) { $('rng').textContent = t('no_hit'); return; }
    $('rng').textContent = (j.name ? j.name + '｜' : '') + t('range', {a: j.first, b: j.last, n: j.n});
    $('d0').min = $('d1').min = j.first; $('d0').max = $('d1').max = j.last;
    if (!$('d1').value || $('d1').value > j.last || $('d1').value < j.first) $('d1').value = j.last;
    if (!$('d0').value || $('d0').value < j.first || $('d0').value > $('d1').value) {
      const d = new Date(j.last + 'T00:00:00Z'); d.setUTCDate(d.getUTCDate() - 30);
      const s = d.toISOString().slice(0, 10); $('d0').value = s < j.first ? j.first : s;
    }
    if (autorun) run();
  } catch (e) { $('rng').textContent = e.message; }
}
$('run').onclick = () => run();
$('lang').onchange = () => { LANG = $('lang').value; localStorage.setItem('man_lang', LANG); applyLang(); if (CUR) { renderAll(); renderSupgp(); renderUnified(); } };

async function run() {
  let q = $('q').value.trim();
  if (!q) return;
  $('msg').textContent = ''; $('msg').className = 'msg';
  try {
    if (!/^\d+$/.test(q)) {
      const j = await api('/api/maneuver/search', {q, limit: 1});
      if (!j.results.length) throw new Error(t('no_hit'));
      q = String(j.results[0].norad); $('q').value = q;
    }
    const norad = +q, d0 = $('d0').value, d1 = $('d1').value;
    busy(true);
    const data = await api('/api/maneuver/report', Object.assign({norad}, d0 ? {d0} : {}, d1 ? {d1} : {}));
    const rp = data.report;
    CUR = {norad, d0: rp.start_date, d1: rp.end_date, data, l1: null};
    $('sec_s').style.display = 'none';
    $('d0').value = rp.start_date; $('d1').value = rp.end_date;
    if (!$('rng').textContent) $('rng').textContent = t('range', {a: data.meta.first, b: data.meta.last, n: data.meta.n_total});
    const u = new URL(location); u.searchParams.set('norad', norad); u.searchParams.set('d0', CUR.d0); u.searchParams.set('d1', CUR.d1);
    history.replaceState(null, '', u);
    await fetchL1();
    $('empty').style.display = 'none'; $('result').style.display = '';
    renderAll();
    fetchSide(norad, CUR.d0, CUR.d1);
  } catch (e) { $('msg').textContent = e.message; $('msg').className = 'msg bad'; }
  finally { busy(false); }
}
// 次要資料（不阻塞主報表）：SupGP 參考事件、統一偵測摘要（全歷史）
async function fetchSide(norad, d0, d1) {
  api('/api/maneuver/supgp', {norad, d0, d1}).then(j => { if (CUR && CUR.norad === norad) { CUR.supgp = j; renderSupgp(); plotSma(CUR.data.report, CUR.data.series); } }).catch(() => {});
  $('d_unified').innerHTML = `<div class="muted">${t('busy')}</div>`;
  api('/api/maneuver/unified', {norad}).then(j => { if (CUR && CUR.norad === norad) { CUR.unified = j; renderUnified(); } })
    .catch(e => { $('d_unified').innerHTML = `<div class="muted">${esc(t('unified_na', {e: e.message}))}</div>`; });
}
function renderUnified() {
  const u = CUR.unified; if (!u) return;
  if (u.status !== 'ok') { $('d_unified').innerHTML = `<div class="muted">${esc(t('unified_na', {e: u.status}))}</div>`; return; }
  const k = (l, v, s) => `<div class="kpi"><div class="l">${esc(l)}</div><div class="v" style="font-size:17px">${esc(v)}</div>${s ? `<div class="s">${esc(s)}</div>` : ''}</div>`;
  $('d_unified').innerHTML = `<div style="color:var(--hi);font-weight:600">${t('unified_title')}</div><div class="kpis">` +
    k(t('metric_regime_domain'), `${u.orbit_class} · ${u.domain}`) + k(t('metric_routed_primary'), u.primary_short || u.routed_primary) +
    k(t('metric_fusion_flags'), u.fusion_flags ?? '—', u.fusion_max_prob != null ? `max_p=${u.fusion_max_prob}` : '') +
    k(t('metric_model2_anomaly'), u.model2_anomalies ?? '—') + '</div>' +
    `<div class="note muted">${esc(u.reentry ? t('reentry_verdict', {v: u.verdict}) : t('routed_to', {p: u.routed_primary, v: u.verdict}))}</div>` +
    `<div class="muted">${esc(t('layer2', {n: JSON.stringify(u.layer2_statistical_events)}))}</div>`;
}
function renderSupgp() {
  const g = CUR.supgp;
  const on = g && g.available && g.n_fits > 0;
  $('sec_s').style.display = on ? '' : 'none';
  if (!on) return;
  const L = LAYOUT();
  const shapes = (g.episodes || []).map(e => ({type: 'rect', xref: 'x', yref: 'paper', x0: iso(e.t_start), x1: iso(e.t_end), y0: 0, y1: 1,
    fillcolor: e.matched ? '#3fb950' : e.matched === false ? '#f85149' : '#8b949e', opacity: 0.18, line: {width: 0}}));
  const S = CUR.data.series;
  Object.assign(L, {height: 320, shapes, yaxis: Object.assign(L.yaxis, {title: 'SMA (km)'})});
  plot('p_sup', [{x: g.t.map(iso), y: g.sma_km, name: 'SupGP fit', mode: 'lines+markers', marker: {size: 3}, line: {color: '#f0883e', width: 1}},
                 {x: S.tle.t.map(iso), y: S.tle.sma_km, name: 'TLE', mode: 'markers', marker: {size: 3, color: '#58a6ff'}}], L);
  const sig = g.sigma_km != null ? (+g.sigma_km).toFixed(3) : '—';
  $('s_body').innerHTML = g.episodes.length ? tbl([['#', 'UTC', 'kind', 'severity', 'net Δa (km)', 'max Δa (km)', 'TLE L1', 'lag (h)'],
    g.episodes.map((e, i) => [i + 1, `${e.start} ～ ${e.end}`, e.kind, e.severity, (+e.net_da).toFixed(2), (+e.max_da).toFixed(2),
      e.matched == null ? '—' : e.matched ? '✓' : '✗', e.lag_h != null ? (+e.lag_h).toFixed(1) : '—'])]) +
    `<div class="muted">${g.n_fits} fits｜σ_Δa ${sig} km</div>` : `<div class="muted">${t('s_none', {n: g.n_fits, s: sig})}</div>`;
}
let l1Timer = 0;
function scheduleL1() { if (!CUR) return; clearTimeout(l1Timer); l1Timer = setTimeout(async () => { await fetchL1(); renderInteractive(); }, 250); }
async function fetchL1() {
  if (!CUR) return;
  if (nChanged() === 0 || (nChanged() === 1 && TH.drag_thr !== DEF.drag_thr)) { CUR.l1 = CUR.data.series.tr; return; }
  const q = {norad: CUR.norad, d0: CUR.d0, d1: CUR.d1};
  for (const k of Object.keys(DEF)) if (k !== 'drag_thr' && !k.endsWith('refx') && k !== 'p5_floor') q[k] = TH[k];
  try { CUR.l1 = (await api('/api/maneuver/l1', q)).tr; } catch (e) { $('msg').textContent = e.message; $('msg').className = 'msg bad'; }
}

// ── 共用繪圖 ─────────────────────────────────────────────────────────────────
const iso = ms => new Date(ms).toISOString();
const nsIso = v => v && v.__t != null ? iso(v.__t / 1e6) : null;
const GC = {E3: '#f85149', E2: '#d29922', E1: '#3fb950', D: '#a371f7'};
const LAYOUT = () => ({paper_bgcolor: '#161b22', plot_bgcolor: '#0d1117', font: {color: '#c9d1d9', size: 11},
  margin: {l: 60, r: 20, t: 30, b: 40}, legend: {orientation: 'h', y: -0.18}, hovermode: 'x unified',
  xaxis: {gridcolor: '#21262d', type: 'date'}, yaxis: {gridcolor: '#21262d', zerolinecolor: '#30363d'}});
const CFG = {responsive: true, displaylogo: false};
function eventShapes(rp, yref = 'paper', withLabels = true, axes = ['x']) {
  const shapes = [], ann = [];
  for (const e of rp.events || []) {
    const a = nsIso(e.t_start), b = nsIso(e.t_end);
    const col = GC[e.grade] || '#8b949e';
    for (const xr of axes) shapes.push({type: 'rect', xref: xr, yref, x0: a, x1: a === b ? iso(e.t_end.__t / 1e6 + 3600e3) : b, y0: 0, y1: 1, fillcolor: col, opacity: 0.16, line: {width: 0}, layer: 'below'});
    if (e.quality_note && String(e.quality_note).includes('回跳')) shapes.push({type: 'line', xref: 'x', yref, x0: a, x1: a, y0: 0, y1: 1, line: {color: '#a371f7', dash: 'dash', width: 1}});
    if (withLabels) ann.push({x: a, y: 1.02, xref: 'x', yref: 'paper', text: '#' + e.no, showarrow: false, font: {size: 10, color: col}});
  }
  return {shapes, ann};
}
const plot = (id, data, layout) => Plotly.react($(id), data, layout, CFG);

// ── 表格與 Markdown ──────────────────────────────────────────────────────────
function tbl(tb, maxH) {
  if (!tb) return '';
  const [cols, rows] = Array.isArray(tb) ? tb : [tb.cols, tb.rows];
  if (!rows || !rows.length) return '';
  return `<div class="tw" style="max-height:${maxH || 520}px"><table><thead><tr>${cols.map(c => `<th>${esc(c)}</th>`).join('')}</tr></thead><tbody>` +
    rows.map(r => `<tr>${r.map(c => `<td>${inl(c)}</td>`).join('')}</tr>`).join('') + '</tbody></table></div>';
}
const inl = s => esc(s).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`([^`]+)`/g, '<code>$1</code>');
function md(text) {
  const out = []; let list = false, tab = null;
  const flushTab = () => { if (tab) { out.push(tbl([tab[0], tab.slice(1)])); tab = null; } };
  for (const raw of String(text || '').split('\n')) {
    const l = raw.trimEnd();
    if (/^\s*\|.*\|\s*$/.test(l)) {
      const cells = l.trim().slice(1, -1).split('|').map(c => c.trim());
      if (cells.every(c => /^:?-{2,}:?$/.test(c))) continue;
      if (list) { out.push('</ul>'); list = false; }
      (tab = tab || []).push(cells); continue;
    }
    flushTab();
    const m = l.match(/^\s*[-*•]\s+(.*)$/);
    if (m) { if (!list) { out.push('<ul>'); list = true; } out.push(`<li>${inl(m[1])}</li>`); continue; }
    if (list) { out.push('</ul>'); list = false; }
    const h = l.match(/^#{1,6}\s+(.*)$/);
    if (h) out.push(`<h4>${inl(h[1])}</h4>`);
    else if (l.trim()) out.push(`<p>${inl(l)}</p>`);
  }
  flushTab(); if (list) out.push('</ul>');
  return out.join('');
}

// ── 各節 ─────────────────────────────────────────────────────────────────────
function renderAll() {
  const {report: rp, series: S, tables: T, meta} = CUR.data;
  const dq = rp.data_quality;
  const zn = t('zh_note');
  $('sum_head').innerHTML = (zn ? `<div class="muted">${esc(zn)}</div>` : '') +
    `<div style="font-size:14px;color:var(--hi);margin:4px 0"><b>NORAD ${rp.norad}｜${esc(rp.name || '—')}</b></div>
     <div class="muted">${rp.start_date}～${rp.end_date}｜${rp.orbit_class}｜${Math.round(rp.alt_km_avg)} km｜TLE ${dq.n_raw} → ${dq.n_tle} → ${dq.n_transitions}</div>`;
  $('kpis').innerHTML = T && T.kpis ? T.kpis.map(([l, v, s]) => `<div class="kpi"><div class="l">${esc(l)}</div><div class="v">${esc(v)}</div><div class="s">${esc(s)}</div></div>`).join('') :
    [['L1', rp.counts.l1_points], ['Events', rp.counts.events], ['E3/E2', `${rp.counts.grades.E3}/${rp.counts.grades.E2}`]]
      .map(([l, v]) => `<div class="kpi"><div class="l">${l}</div><div class="v">${v}</div></div>`).join('');
  $('sum_sent').innerHTML = T && T.sentences ? T.sentences.map(md).join('') : md(rp.narrative);
  plotSma(rp, S);
  plotAlt(rp, T);
  renderFocus(rp, T);
  renderA(rp, T);
  plotB(rp, S);
  $('c_body').innerHTML = T && T.method_text ? md(T.method_text) : '';
  $('f_body').innerHTML = md(rp.analysis_notes);
  $('meta').textContent = t('meta', {ms: meta.elapsed_ms ?? '—', db: meta.db || '—', f: meta.f107_src, s: meta.sw_src});
  renderInteractive();
}

function plotSma(rp, S) {
  const L = LAYOUT();
  const {shapes, ann} = eventShapes(rp);
  for (const s of rp.segments || []) shapes.push({type: 'rect', xref: 'x', yref: 'paper', x0: nsIso(s.t_start), x1: nsIso(s.t_end), y0: 0.965, y1: 0.99, fillcolor: '#39c5cf', opacity: 0.8, line: {width: 0}});
  const tr = S.tr, fl = tr.flags.combined;
  const lx = [], ly = [];
  fl.forEach((b, i) => { if (b) { lx.push(iso(tr.t[i])); ly.push(tr.sma_km[i]); } });
  const data = [{x: S.tle.t.map(iso), y: S.tle.sma_km, mode: 'lines+markers', marker: {size: 3}, line: {color: '#58a6ff', width: 1.2}, name: 'SMA (km)'},
                {x: lx, y: ly, mode: 'markers', marker: {size: 8, color: '#f85149', symbol: 'circle-open', line: {width: 2}}, name: 'L1'}];
  if (CUR.supgp && CUR.supgp.n_fits) data.push({x: CUR.supgp.t.map(iso), y: CUR.supgp.sma_km, mode: 'lines', name: 'SupGP fit', line: {color: '#f0883e', width: 1, dash: 'dot'}});
  Object.assign(L, {shapes, annotations: ann, height: 380, yaxis: Object.assign(L.yaxis, {title: 'SMA (km)'})});
  plot('p_sma', data, L);
}

function plotAlt(rp, T) {
  const ah = rp.alt_history;
  $('alt_wrap').style.display = ah ? '' : 'none';
  if (!ah) return;
  const c = ah.daily.columns, x = c.epoch_ns.map(v => iso(v / 1e6));
  const L = LAYOUT();
  const {shapes} = eventShapes(rp, 'paper', false);
  Object.assign(L, {shapes, height: 320, yaxis: Object.assign(L.yaxis, {title: 'km'})});
  plot('p_alt', [{x, y: c.apogee_km, name: 'Apogee', mode: 'lines', line: {color: '#f0883e'}},
                 {x, y: c.perigee_km, name: 'Perigee', mode: 'lines', line: {color: '#58a6ff'}}], L);
  $('alt_sum').textContent = T && T.alt_summary || '';
  $('alt_note').textContent = T && T.alt_note || '';
}

function renderFocus(rp, T) {
  const ev = rp.events || [];
  let h = '';
  if (ev.length && T) {
    h += `<h3>${t('focus_h', {a: T.focus_n ?? 0, b: ev.length})}</h3>` + (tbl(T.focus) || '');
    if (T.focus_over && T.focus_over.length) h += `<div class="muted">P2 +${T.focus_over.length}: ${esc(T.focus_over.join('、'))}</div>`;
    h += `<details><summary>${t('all_ev', {n: ev.length})}</summary>${tbl(T.events)}</details>`;
  } else if (!ev.length && rp.low_conf && rp.low_conf.length && T) {
    h += `<h3>${t('no_ev')}</h3><div class="muted">${t('low_conf', {n: rp.low_conf.length})}</div>${tbl(T.low_conf)}`;
  } else if (!ev.length) h += `<div class="muted" style="margin:8px 0">${t('no_ev')}</div>`;
  $('focus').innerHTML = h;
}

function renderA(rp, T) {
  let h = '';
  if (T) {
    if (T.events_full && T.events_full[1].length) h += `<h3>A-1</h3>${tbl(T.events_full)}<h3>A-2</h3>${tbl(T.assessment)}`;
    if (T.segments && T.segments[1].length) h += `<h3>A-3</h3>${tbl(T.segments)}`;
    if (T.station_keeping && T.station_keeping[1].length) h += `<h3>GEO SK</h3>${tbl(T.station_keeping)}`;
    if (T.catalog && T.catalog[1].length) h += `<h3>Catalog</h3>${tbl(T.catalog)}`;
  }
  const pts = rp.landing_events || [];
  h += `<details><summary>${t('pts', {n: pts.length})}</summary>${tbl([['UTC', 'Δa (km)', '#'],
        pts.map(p => [nsIso(p.epoch).slice(0, 16).replace('T', ' '), (+p.sma_delta).toFixed(3), p.event_no ? '#' + p.event_no : '—'])], 420)}</details>`;
  $('a_body').innerHTML = h;
}

function plotB(rp, S) {
  const L = LAYOUT();
  const {shapes, ann} = eventShapes(rp);
  const data = [];
  if (S.drag) data.push({x: S.drag.t.map(iso), y: S.drag.resid, name: 'NRLMSIS drag resid (km)', mode: 'lines+markers', marker: {size: 3}, line: {color: '#3fb950'}});
  if (S.fusion) data.push({x: S.fusion.t.map(iso), y: S.fusion.score, name: 'Fusion score', yaxis: 'y2', mode: 'lines', line: {color: '#d2a8ff'}});
  if (S.drag) shapes.push({type: 'line', xref: 'paper', x0: 0, x1: 1, y0: 0.3, y1: 0.3, line: {color: '#3fb950', dash: 'dot', width: 1}},
                          {type: 'line', xref: 'paper', x0: 0, x1: 1, y0: -0.3, y1: -0.3, line: {color: '#3fb950', dash: 'dot', width: 1}});
  if (S.fusion && S.fusion.thr != null) shapes.push({type: 'line', xref: 'paper', yref: 'y2', x0: 0, x1: 1, y0: S.fusion.thr, y1: S.fusion.thr, line: {color: '#d2a8ff', dash: 'dash', width: 1}});
  Object.assign(L, {shapes, annotations: ann, height: 360, yaxis: Object.assign(L.yaxis, {title: 'Δa resid (km)'}),
    yaxis2: {overlaying: 'y', side: 'right', range: [0, 1], title: 'fusion', gridcolor: 'rgba(0,0,0,0)'}});
  plot('p_b', data, L);
  $('b_note').textContent = t('n_events', {n: (rp.events || []).length}) + (S.drag && S.drag.reentry ? '　' + t('reentry') : '');
}

// 依側欄門檻：P1–P6 表、門檻曲線、D、E 節
function renderInteractive() {
  if (!CUR) return;
  const {report: rp, series: S} = CUR.data;
  const tr = CUR.l1 || S.tr;
  // P1–P6 表
  const DISP = {'other(di/de/dΩ)': 'other(Δi/Δe)', 'P3_suppress': 'P3_suppress (disabled)'};
  const rows = Object.entries(tr.flags).filter(([k]) => k !== 'combined').map(([k, v]) => [DISP[k] || k, v.filter(Boolean).length, k.includes('suppress') ? t('k_sup') : t('k_det')]);
  rows.push([t('combined'), tr.flags.combined.filter(Boolean).length, t('k_fin')]);
  $('p_tbl').innerHTML = tbl([[t('strategy'), t('n_flags'), t('kind')], rows]) +
    `<div class="muted">${esc(tr.orbit_class)}｜${esc(tr.fam)}｜P6×${(+tr.p6_mult).toFixed(2)}｜P5 median×${(+tr.median_mult).toFixed(3)}</div>`;
  plotCurve(tr);
  plotL2(rp, S, tr);
  plotMl(rp, S);
  plotElems(rp, S, tr);
}

function parab(vertex, floor, refx, refy, x) {
  const d = refx - vertex, k = Math.abs(d) > 1e-9 ? (refy - floor) / (d * d) : 0;
  const y = floor + k * (x - vertex) ** 2;
  const v = refx < vertex ? (x < vertex ? y : floor) : (x > vertex ? y : floor);
  return Math.max(v, floor);
}
function plotCurve(tr) {
  const med = a => { const v = a.filter(x => x != null && isFinite(x)).sort((p, q) => p - q); if (!v.length) return NaN; const m = v.length >> 1; return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2; };
  const fam = tr.fam, famKey = {'53deg': 'p6_53deg', 'SSO': 'p6_sso', 'mid-inc': 'p6_mid'}[fam] || 'p6_other';
  const f107 = isFinite(med(tr.f107)) ? med(tr.f107) : 70, altS = med(tr.alt_km);
  const eff = (P, alt) => { const m = Math.min(Math.max(parab(P.p5_vertex, P.p5_floor, P.p5_refx, P.p5_refy, f107), 1), P.p5_max);
    const th = parab(P.p2_vertex, P.p2_floor, P.p2_refx, P.p2_refy, alt) * m * P[famKey];
    return (alt >= P.hi_alt_km ? Math.min(th, P.hi_alt_thr_m / 1000) : th) * 1000; };
  const gx = Array.from({length: 241}, (_, i) => 300 + i * 5), fx = Array.from({length: 121}, (_, i) => 60 + i * 2);
  const P = Object.assign({}, DEF, TH);
  const p5 = (Q, f) => Math.min(Math.max(parab(Q.p5_vertex, Q.p5_floor, Q.p5_refx, Q.p5_refy, f), 1), Q.p5_max);
  const L = LAYOUT();
  Object.assign(L, {height: 320, hovermode: 'closest', grid: {rows: 1, columns: 2, pattern: 'independent'},
    xaxis: {title: t('alt'), gridcolor: '#21262d'}, yaxis: {title: t('thr_m'), type: 'log', gridcolor: '#21262d'},
    xaxis2: {title: 'F10.7 (sfu)', gridcolor: '#21262d'}, yaxis2: {title: 'P5 ×', gridcolor: '#21262d'},
    shapes: isFinite(altS) ? [{type: 'line', xref: 'x', yref: 'paper', x0: altS, x1: altS, y0: 0, y1: 1, line: {color: '#f0883e', dash: 'dot'}}] : [],
    annotations: [{xref: 'paper', yref: 'paper', x: 0, y: 1.1, showarrow: false, text: `${fam}, F10.7 ${f107.toFixed(0)} sfu｜${t('this_sat')} ${isFinite(altS) ? altS.toFixed(0) : '—'} km`}]});
  plot('p_curve', [
    {x: gx, y: gx.map(a => eff(DEF, a)), name: t('def'), line: {color: '#8b949e', dash: 'dash'}},
    {x: gx, y: gx.map(a => eff(P, a)), name: t('cur'), line: {color: '#58a6ff'}},
    {x: fx, y: fx.map(f => p5(DEF, f)), xaxis: 'x2', yaxis: 'y2', showlegend: false, line: {color: '#8b949e', dash: 'dash'}},
    {x: fx, y: fx.map(f => p5(P, f)), xaxis: 'x2', yaxis: 'y2', showlegend: false, line: {color: '#e3b341'}}], L);
}

function plotL2(rp, S, tr) {
  const x = S.tle.t.map(iso), K = ['cusum', 'bocpd', 'ssa', 'mad3sig'], col = ['#58a6ff', '#f0883e', '#3fb950', '#d2a8ff'];
  const data = [], L = LAYOUT();
  const n = K.length + 1, gap = 0.03, h = (1 - gap * (n - 1)) / n;
  const dom = i => [1 - (i + 1) * h - i * gap, 1 - i * h - i * gap];
  // 第 1 列：SMA＋依側欄門檻的 L1 候選點＋阻力殘差超門檻
  data.push({x, y: S.tle.sma_km, name: 'SMA', line: {color: '#8b949e', width: 1}, yaxis: 'y'});
  const fx = [], fy = [];
  tr.flags.combined.forEach((b, i) => { if (b) { fx.push(iso(tr.t[i])); fy.push(tr.sma_km[i]); } });
  data.push({x: fx, y: fy, mode: 'markers', name: 'L1', marker: {symbol: 'x', color: '#f85149', size: 9}, yaxis: 'y'});
  if (S.drag) {
    const dx = [], dy = [];
    const sma = new Map(S.tle.t.map((tt, i) => [tt, S.tle.sma_km[i]]));
    S.drag.resid.forEach((r, i) => { if (r != null && Math.abs(r) > TH.drag_thr) { dx.push(iso(S.drag.t[i])); dy.push(sma.get(S.drag.t[i]) ?? null); } });
    data.push({x: dx, y: dy, mode: 'markers', name: `|drag resid| > ${TH.drag_thr.toFixed(2)} km`, marker: {symbol: 'star', color: '#3fb950', size: 10}, yaxis: 'y'});
  }
  L.yaxis = {domain: dom(0), title: 'SMA', gridcolor: '#21262d'};
  K.forEach((k, i) => {
    const d = S.l2[k]; if (!d) return;
    const ya = 'y' + (i + 2);
    data.push({x, y: d.scores, name: k, line: {color: col[i], width: 1}, yaxis: ya});
    data.push({x: d.events.map(j => x[j]), y: d.events.map(j => d.scores[j]), mode: 'markers', showlegend: false, marker: {color: col[i], size: 7, symbol: 'diamond'}, yaxis: ya});
    L['yaxis' + (i + 2)] = {domain: dom(i + 1), title: k, gridcolor: '#21262d'};
  });
  const {shapes} = eventShapes(rp, 'paper', false);
  Object.assign(L, {height: 560, shapes, showlegend: true});
  plot('p_l2', data, L);
  $('d_route').innerHTML = `<div class="note muted">${t(rp.name && /^STARLINK/i.test(rp.name) ? 'route_in' : 'route_out')}${S.drag && S.drag.reentry ? '<br>' + t('reentry') : ''}</div>`;
}

function plotMl(rp, S) {
  const L = LAYOUT(), data = [];
  const {shapes, ann} = eventShapes(rp);
  if (S.ml) {
    data.push({x: S.ml.t.map(iso), y: S.ml.prob, name: 'ML p(maneuver)', mode: 'lines+markers', marker: {size: 3}, line: {color: '#f0883e'}});
    const fx = [], fy = []; S.ml.flag.forEach((b, i) => { if (b) { fx.push(iso(S.ml.t[i])); fy.push(S.ml.prob[i]); } });
    data.push({x: fx, y: fy, mode: 'markers', name: 'ML flag', marker: {color: '#f85149', size: 8}});
    shapes.push({type: 'line', xref: 'paper', x0: 0, x1: 1, y0: S.ml.thr, y1: S.ml.thr, line: {color: '#f0883e', dash: 'dash', width: 1}});
  }
  if (S.fusion) {
    data.push({x: S.fusion.t.map(iso), y: S.fusion.score, name: 'Fusion', mode: 'lines', line: {color: '#d2a8ff'}});
    if (S.fusion.thr != null) shapes.push({type: 'line', xref: 'paper', x0: 0, x1: 1, y0: S.fusion.thr, y1: S.fusion.thr, line: {color: '#d2a8ff', dash: 'dot', width: 1}});
  }
  Object.assign(L, {shapes, annotations: ann, height: 340, yaxis: Object.assign(L.yaxis, {range: [0, 1.05], title: 'p'})});
  plot('p_ml', data, L);
  plotM2(rp, CUR.data.meta.model2);
  const fc = CUR.data.meta.forecast;
  $('fc_wrap').innerHTML = fc ? `<h3>${t('fc_h')}</h3><div class="kpis"><div class="kpi"><div class="l">${t('fc_p')}</div><div class="v">${(fc.prob * 100).toFixed(1)}%</div>
    <div class="s">${esc(t('fc_s', {t: iso(fc.t_from).slice(0, 16).replace('T', ' '), f: isFinite(fc.f107) ? (+fc.f107).toFixed(0) : '—'}))}</div></div></div>` : '';
  const l3 = rp.l3;
  $('ml_note').textContent = `ML: ${l3.ml_available ? (l3.ml_n_flagged ?? 0) + ' flags' : 'n/a'}｜Fusion max p = ${l3.fusion_max_prob != null ? (+l3.fusion_max_prob).toFixed(3) : '—'}${l3.fusion_thr != null ? ' (thr ' + (+l3.fusion_thr).toFixed(3) + ')' : ''}`;
}

function plotM2(rp, m) {
  if (!m) { Plotly.purge($('p_m2')); $('p_m2').style.display = 'none'; $('m2_note').textContent = t('m2_na'); return; }
  $('p_m2').style.display = '';
  const x = m.t.map(iso), L = LAYOUT();
  const {shapes} = eventShapes(rp, 'paper', false);
  shapes.push({type: 'line', xref: 'paper', x0: 0, x1: 1, y0: 0, y1: 0, line: {color: '#f85149', dash: 'dash', width: 1}});
  const ax = [], ay = []; m.anomaly.forEach((b, i) => { if (b) { ax.push(x[i]); ay.push(m.decision[i]); } });
  Object.assign(L, {shapes, height: 300, yaxis: Object.assign(L.yaxis, {title: 'decision'})});
  plot('p_m2', [{x, y: m.decision, name: 'IForest decision', mode: 'lines', line: {color: '#8b949e', width: 1}},
                {x: ax, y: ay, name: 'anomaly', mode: 'markers', marker: {color: '#f85149', size: 8, symbol: 'diamond'}}], L);
  $('m2_note').textContent = t('m2_note', {n: ax.length, m: m.t.length});
}

function plotElems(rp, S, tr) {
  const x = S.tle.t.map(iso);
  const E = [['sma_km', 'a (km)'], ['inc_deg', 'i (deg)'], ['ecc', 'e'], ['raan_deg', 'Ω (deg)'], ['argp_deg', 'ω (deg)'], ['bstar', 'B*']];
  const L = LAYOUT(), data = [];
  const n = E.length, gap = 0.025, h = (1 - gap * (n - 1)) / n;
  E.forEach(([k, lab], i) => {
    const ya = i ? 'y' + (i + 1) : 'y';
    data.push({x, y: S.tle[k], name: lab, mode: 'lines+markers', marker: {size: 2.5}, line: {width: 1}, yaxis: ya, showlegend: false});
    L[i ? 'yaxis' + (i + 1) : 'yaxis'] = {domain: [1 - (i + 1) * h - i * gap, 1 - i * h - i * gap], title: lab, gridcolor: '#21262d'};
  });
  const {shapes} = eventShapes(rp, 'paper', false);
  Object.assign(L, {height: 660, shapes});
  plot('p_el', data, L);
  // 差值：Δa 與有效門檻、Δi、Δe
  const tx = tr.t.map(iso), L2 = LAYOUT(), d2 = [];
  const ddom = i => [1 - (i + 1) * 0.32 - i * 0.02, 1 - i * 0.32 - i * 0.02];
  d2.push({x: tx, y: tr.da_km, name: 'Δa (km)', mode: 'markers', marker: {size: 4, color: '#58a6ff'}});
  d2.push({x: tx, y: tr.thr_da, name: '+thr', line: {color: '#f85149', dash: 'dot', width: 1}});
  d2.push({x: tx, y: tr.thr_da.map(v => v == null ? null : -v), name: '−thr', line: {color: '#f85149', dash: 'dot', width: 1}, showlegend: false});
  const fx = [], fy = []; tr.flags.combined.forEach((b, i) => { if (b) { fx.push(tx[i]); fy.push(tr.da_km[i]); } });
  d2.push({x: fx, y: fy, mode: 'markers', name: 'L1', marker: {symbol: 'x', color: '#f85149', size: 9}});
  d2.push({x: tx, y: tr.di_deg, name: 'Δi (deg)', mode: 'markers', marker: {size: 4, color: '#3fb950'}, yaxis: 'y2'});
  d2.push({x: tx, y: tr.de, name: 'Δe', mode: 'markers', marker: {size: 4, color: '#d2a8ff'}, yaxis: 'y3'});
  const lines = (ya, v) => [{type: 'line', xref: 'paper', yref: ya, x0: 0, x1: 1, y0: v, y1: v, line: {color: '#e3b341', dash: 'dot', width: 1}},
                            {type: 'line', xref: 'paper', yref: ya, x0: 0, x1: 1, y0: -v, y1: -v, line: {color: '#e3b341', dash: 'dot', width: 1}}];
  Object.assign(L2, {height: 440, yaxis: {domain: ddom(0), title: 'Δa (km)', gridcolor: '#21262d'},
    yaxis2: {domain: ddom(1), title: 'Δi (deg)', gridcolor: '#21262d'}, yaxis3: {domain: ddom(2), title: 'Δe', gridcolor: '#21262d'},
    shapes: [...lines('y2', TH.thr_di), ...lines('y3', TH.thr_de)]});
  plot('p_dl', d2, L2);
}

// ── 啟動：深層連結 ?norad=&d0=&d1=&lang= ───────────────────────────────────────
applyLang();
const P0 = new URLSearchParams(location.search);
if (P0.get('d0')) $('d0').value = P0.get('d0');
if (P0.get('d1')) $('d1').value = P0.get('d1');
if (P0.get('norad') || P0.get('q')) { $('q').value = P0.get('norad') || P0.get('q'); if (P0.get('norad')) run(); else searchHits(); }
})();
