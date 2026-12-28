// /maneuver 衛星軌道機動偵測（maneuver_app_2026December.py 工具模式的 Rust 版前端）
// 資料：/api/maneuver/{search,range,report,l1}；圖表：Plotly（/maneuver/plotly.js）
'use strict';
// StoryMap 已移到 /maneuver/story：相容 Streamlit 版深連結 ?mode=storymap&case=caseN&lang=xx
(() => {
  const q = new URLSearchParams(location.search);
  if (q.get('mode') === 'storymap') {
    const n = (q.get('case') || '').match(/\d+/);
    const p = new URLSearchParams();
    if (n) p.set('case', n[0]);
    if (q.get('lang')) p.set('lang', q.get('lang'));
    location.replace('/maneuver/story' + (p.toString() ? '?' + p : ''));
  } else if (q.get('mode') === 'book') {
    // 專書線上版：?mode=book&ch=05&lang=en → /maneuver/book?ch=05&lang=en
    const p = new URLSearchParams();
    if (q.get('ch')) p.set('ch', q.get('ch'));
    if (q.get('lang')) p.set('lang', q.get('lang'));
    location.replace('/maneuver/book' + (p.toString() ? '?' + p : ''));
  }
})();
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
Object.assign(I18N, {"kpi_monthly_maneuvers": {"zh": "近 30 天機動事件數", "ja": "直近30日のマヌーバ件数", "en": "Maneuver events (last 30 days)"}, "kpi_monthly_maneuvers_caption": {"zh": "medium/large，{n} 顆有事件", "ja": "medium/large、{n} 機で検出", "en": "medium/large, {n} satellites"}, "kpi_monthly_maneuvers_stale": {"zh": "MEME 真值最新至 {d}，非近 30 天（真值資料有滯後）", "ja": "MEME真値の最新日は{d}、直近30日分ではない（真値データに遅延あり）", "en": "MEME ground truth latest as of {d} (older than 30 days — truth data lags)"}, "kpi_quality_good_pct": {"zh": "資料品質 good 比例", "ja": "データ品質 good 比率", "en": "Data quality: good %"}, "kpi_quality_good_caption": {"zh": "近 30 天 {n} 筆 TLE 稽核", "ja": "直近30日 {n} 件のTLEを監査", "en": "{n} TLEs audited (last 30 days)"}, "kpi_deorbiting": {"zh": "疑似離軌顆數（da_monotonic_decay）", "ja": "離軌疑いの機数（da_monotonic_decay）", "en": "Suspected deorbiting (da_monotonic_decay)"}, "kpi_deorbiting_caption": {"zh": "近 7 天窗，全艦隊 {n} 顆", "ja": "直近7日窓、艦隊全 {n} 機中", "en": "7-day window, fleet of {n}"}, "kpi_no_data": {"zh": "－", "ja": "－", "en": "–"}, "sec6_title": {"zh": "資料品質稽核（quality_flag：good / suspect / rejected）", "ja": "データ品質監査（quality_flag：good / suspect / rejected）", "en": "Data quality audit (quality_flag: good / suspect / rejected)"}, "metric_q_good": {"zh": "良好 good", "ja": "良好 good", "en": "Good"}, "metric_q_suspect": {"zh": "存疑 suspect", "ja": "要確認 suspect", "en": "Suspect"}, "metric_q_rejected": {"zh": "剔除 rejected", "ja": "除外 rejected", "en": "Rejected"}, "metric_q_dup": {"zh": "重複移除 (≤60s)", "ja": "重複除去 (≤60s)", "en": "Duplicates removed (≤60 s)"}, "metric_q_topreason": {"zh": "主因", "ja": "主な要因", "en": "Top reasons"}, "plot_q_title": {"zh": "半長軸時序（依 quality_flag 著色）", "ja": "軌道長半径の時系列（quality_flag で色分け）", "en": "Semi-major axis time series (colored by quality_flag)"}, "caption_bad_count": {"zh": "非 good 共 {n} 筆（可下載複核）：", "ja": "good 以外は計 {n} 件（ダウンロードして再確認できます）：", "en": "{n} TLE records are not classified as “good” (downloadable for review):"}, "caption_all_good": {"zh": "此日期範圍內 TLE 全部判定為 good。", "ja": "この期間の TLE はすべて good と判定されました。", "en": "All TLEs in this date range are classified as good."}, "caption_q_rules": {"zh": "規則：**rejected**＝e∉[0,1)／sma≤R⊕／inc∉[0,180]／checksum 錯；**suspect**＝TLE 缺口>48h（J2 外推誤差，見 NORAD 44349 案例）／單步 Δi>3°／|B\\*|>1；重複 epoch（≤60s）已移除另計，不影響品質判定。全庫稽核：`python data_quality_audit.py`。", "ja": "ルール：**rejected**＝e∉[0,1)／sma≤R⊕／inc∉[0,180]／チェックサム誤り。**suspect**＝TLE 欠測>48h（J2 外挿誤差、NORAD 44349 の事例を参照）／1 ステップの Δi>3°／|B\\*|>1。重複 epoch（≤60s）は別途除去済みで、品質判定には影響しません。全データベース監査：`python data_quality_audit.py`。", "en": "Rules: **rejected** = e ∉ [0,1) / sma ≤ R⊕ / inc ∉ [0,180] / bad checksum; **suspect** = TLE gap > 48 h (J2 propagation error, see the NORAD 44349 case) / single-step Δi > 3° / |B\\*| > 1. Duplicate epochs (≤60 s) are removed and counted separately and do not affect the quality verdict. Full-database audit: `python data_quality_audit.py`."}, "sec7_title": {"zh": "星系級異常分析（軌道面 Δi std／批量機動／陣型誤差）", "ja": "コンステレーション規模の異常解析（軌道面 Δi std／一斉マヌーバ／編隊誤差）", "en": "Constellation-level anomaly analysis (per-plane Δi std / batch maneuvers / formation error)"}, "caption_not_constellation": {"zh": "「{sat}」不屬於已知星系清單，略過。已知：{known}", "ja": "「{sat}」は既知のコンステレーション一覧に含まれないためスキップします。既知：{known}", "en": "“{sat}” is not in the known constellation list; skipping. Known: {known}"}, "slider_analysis_window": {"zh": "分析窗（天）", "ja": "解析ウィンドウ（日）", "en": "Analysis window (days)"}, "btn_run_constellation": {"zh": "▶ 執行 {cn} 星系級分析（大型星系需 10–20 秒）", "ja": "▶ {cn} のコンステレーション解析を実行（大規模な場合 10–20 秒）", "en": "▶ Run {cn} constellation-level analysis (10–20 s for large constellations)"}, "spinner_constellation": {"zh": "{cn} 星系級分析中…", "ja": "{cn} のコンステレーション解析中…", "en": "Running {cn} constellation-level analysis…"}, "warn_constellation_insufficient": {"zh": "星系資料不足。", "ja": "コンステレーションのデータが不足しています。", "en": "Insufficient constellation data."}, "caption_constellation_scope": {"zh": "{cn}：**{n}** 顆，窗 {d0} ~ {d1}", "ja": "{cn}：**{n}** 機、期間 {d0} ~ {d1}", "en": "{cn}: **{n}** satellites, window {d0} – {d1}"}, "metric_c1": {"zh": "① 異常軌道面", "ja": "① 異常な軌道面", "en": "① Incoherent orbital planes"}, "metric_c1_delta": {"zh": "{n} 面", "ja": "{n} 面", "en": "{n} planes"}, "metric_c2": {"zh": "② 批量事件日", "ja": "② 一斉マヌーバイベント日", "en": "② Batch event days"}, "metric_c3": {"zh": "③ 相位離群衛星", "ja": "③ 位相外れ衛星", "en": "③ Phase-outlier satellites"}, "exp_c1": {"zh": "① 軌道面一致性（同 RAAN 面 Δi 標準差，降冪）", "ja": "① 軌道面の整合性（同一 RAAN 面の Δi 標準偏差、降順）", "en": "① Plane coherence (Δi standard deviation within each RAAN plane, descending)"}, "exp_c2": {"zh": "② 批量機動識別（同天顯著 |Δa|>2km 機動衛星數）", "ja": "② 一斉マヌーバの識別（同日に |Δa|>2km の顕著なマヌーバを行った衛星数）", "en": "② Batch maneuver identification (number of satellites with a significant |Δa| > 2 km on the same day)"}, "exp_c3": {"zh": "③ 陣型誤差（同面緯度幅角相位殘差 std，降冪）", "ja": "③ 編隊誤差（同一面内の緯度引数における位相残差 std、降順）", "en": "③ Formation error (std of argument-of-latitude phase residuals within a plane, descending)"}, "caption_constellation_note": {"zh": "① Δi std 過高＝協同傾角機動/星系重組；② 同天機動數 > mean+3σ＝批量部署/重組；③ 緯度幅角偏離均勻間隔＝相位保持失效/戰術移相。對應事件分類：批量部署／星系重組／戰術機動。", "ja": "① Δi std が過大＝協調的な傾斜角マヌーバ／コンステレーション再編。② 同日のマヌーバ件数 > mean+3σ＝一斉配備／再編。③ 緯度引数が均等間隔から外れる＝位相保持の失敗／戦術的な位相変更。対応するイベント分類：一斉配備／コンステレーション再編／戦術的マヌーバ。", "en": "① Excessive Δi std = coordinated inclination maneuvers / constellation restructuring; ② same-day maneuver count > mean + 3σ = batch deployment / restructuring; ③ argument of latitude departing from uniform spacing = loss of phase keeping / tactical phasing. Corresponding event classes: batch deployment / constellation restructuring / tactical maneuver."}, "sec10_title": {"zh": "合成 TLE 批次生成", "ja": "合成TLEの一括生成", "en": "Batch synthetic TLE generation"}, "exp_synth": {"zh": "展開合成資料生成器（依條件批次產生）", "ja": "合成データ生成器を開く（条件を指定して一括生成）", "en": "Open the synthetic data generator (batch generation by criteria)"}, "num_n_sat": {"zh": "衛星數", "ja": "衛星数", "en": "Number of satellites"}, "num_n_days": {"zh": "天數", "ja": "日数", "en": "Number of days"}, "num_cadence": {"zh": "TLE 間隔 (h)", "ja": "TLE 間隔 (h)", "en": "TLE cadence (h)"}, "slider_man_frac": {"zh": "含機動比例", "ja": "マヌーバを含む割合", "en": "Fraction containing maneuvers"}, "slider_alt_range": {"zh": "高度範圍 (km)", "ja": "高度範囲 (km)", "en": "Altitude range (km)"}, "slider_inc_range": {"zh": "傾角範圍 (deg)", "ja": "軌道傾斜角範囲 (deg)", "en": "Inclination range (deg)"}, "slider_dv_range": {"zh": "ΔV 範圍 (m/s)", "ja": "ΔV 範囲 (m/s)", "en": "ΔV range (m/s)"}, "sel_noise": {"zh": "雜訊等級", "ja": "ノイズレベル", "en": "Noise level"}, "num_seed": {"zh": "亂數種子", "ja": "乱数シード", "en": "Random seed"}, "btn_gen_synth": {"zh": "生成並下載 synthetic.tle", "ja": "synthetic.tle を生成してダウンロード", "en": "Generate and download synthetic.tle"}, "succ_synth_done": {"zh": "完成：{n_sat} 顆（含機動 {n_man} 顆），每顆 ~{n_tles} 筆 TLE。", "ja": "完了：{n_sat} 機（うちマヌーバあり {n_man} 機）、1 機あたり約 {n_tles} 件の TLE。", "en": "Done: {n_sat} satellites ({n_man} with maneuvers), about {n_tles} TLEs each."}, "btn_download_synth": {"zh": "下載 synthetic.tle", "ja": "synthetic.tle をダウンロード", "en": "Download synthetic.tle"}, "tools_h": {"zh": "其他分析工具", "ja": "その他の分析ツール", "en": "Other analysis tools"}, "kpi_h": {"zh": "艦隊概況（url_registry 艦隊，近 30 天）", "ja": "フリート概況（url_registry、直近 30 日）", "en": "Fleet overview (url_registry fleet, last 30 days)"}});
Object.assign(I18N, {"rag_offline_page": {"zh": "⚠️ SSA-RAG 服務未上線（{url}）。啟動：於 F:\\GitHub\\SSA-RAG 執行 `uvicorn app.main:app`。", "ja": "⚠️ SSA-RAG サービスが起動していません（{url}）。起動：F:\\GitHub\\SSA-RAG で `uvicorn app.main:app` を実行。", "en": "⚠️ The SSA-RAG service is offline ({url}). To start it, run `uvicorn app.main:app` in F:\\GitHub\\SSA-RAG."}, "rag_online": {"zh": "✅ SSA-RAG 服務正常（{url}）", "ja": "✅ SSA-RAG サービスは正常です（{url}）", "en": "✅ The SSA-RAG service is up ({url})"}, "sel_topic": {"zh": "主題篩選", "ja": "トピック絞り込み", "en": "Topic filter"}, "opt_all": {"zh": "(全部)", "ja": "(すべて)", "en": "(All)"}, "sel_example_q": {"zh": "範例問題（可略過，直接自訂輸入）", "ja": "質問例（スキップして自由入力も可）", "en": "Example questions (optional — you can type your own)"}, "sec8_title": {"zh": "SSA-RAG 知識問答（太空態勢感知知識庫）", "ja": "SSA-RAG ナレッジ Q&A（宇宙状況把握ナレッジベース）", "en": "SSA-RAG knowledge Q&A (space situational awareness knowledge base)"}, "exp_rag_qa": {"zh": "展開互動問答（需 SSA-RAG 服務上線）", "ja": "対話型 Q&A を開く（SSA-RAG サービスの起動が必要）", "en": "Open interactive Q&A (requires the SSA-RAG service to be running)"}, "rag_q": {"zh": "問題", "ja": "質問", "en": "Question"}, "rag_send": {"zh": "送出", "ja": "送信", "en": "Submit"}, "rag_custom": {"zh": "(自訂輸入)", "ja": "(自由入力)", "en": "(Custom input)"}, "rag_answer": {"zh": "回答", "ja": "回答", "en": "Answer"}, "rag_conf": {"zh": "信心度：{c}", "ja": "信頼度：{c}", "en": "Confidence: {c}"}, "rag_insuf": {"zh": "資料不足，無法根據現有文件確認此問題。", "ja": "資料不足のため、既存の文書ではこの質問を確認できない。", "en": "Insufficient evidence in the indexed documents to answer this."}, "rag_sources": {"zh": "來源文件（{n} 筆）", "ja": "出典文書（{n} 件）", "en": "Source documents ({n})"}, "rag_url": {"zh": "SSA-RAG 服務網址（僅限本機）", "ja": "SSA-RAG サービス URL（ローカルのみ）", "en": "SSA-RAG service URL (local only)"}, "rag_wait": {"zh": "查詢中… 首次呼叫需載入模型，約 10–30 秒", "ja": "照会中… 初回はモデル読込のため 10〜30 秒", "en": "Querying… the first call loads the model (10–30 s)"}});
Object.assign(I18N, {"pdf_h": {"zh": "📄 產出 PDF 報告", "ja": "📄 PDF レポート出力", "en": "📄 Export PDF report"}, "pdf_cap": {"zh": "以目前選定的衛星（NORAD {n}）與日期區間 {a} ～ {b} 產出機動偵測報告。F1 摘要版＝一頁結果摘要（適合主管、業主與簡報）；F2 技術完整版＝摘要＋附錄（完整事件清單、阻力殘差圖、計數口徑、各層原始輸出、根數圖、分析註記，適合分析與稽核）。報告固定使用預設門檻。", "ja": "現在選択中の衛星（NORAD {n}）と期間 {a} ～ {b} でマヌーバ検出レポートを出力します。F1＝1ページの結果サマリー、F2＝サマリー＋技術付録。レポートは既定の閾値を使用します。", "en": "Generates a maneuver-detection report for the selected satellite (NORAD {n}), {a} – {b}. F1 = one-page summary (candidate events + SMA chart); F2 = summary + technical appendices. Reports always use the default thresholds."}, "pdf_f1": {"zh": "F1 摘要版", "ja": "F1 サマリー版", "en": "F1 Summary"}, "pdf_f2": {"zh": "F2 技術完整版", "ja": "F2 技術完全版", "en": "F2 Technical"}, "pdf_go": {"zh": "產生 PDF", "ja": "PDF を生成", "en": "Generate PDF"}, "pdf_csv": {"zh": "⬇️ 下載 CSV（事件與評估明細）", "ja": "⬇️ CSV をダウンロード（イベントと評価の明細）", "en": "⬇️ Download CSV (events & assessment)"}, "pdf_md": {"zh": "⬇️ 下載 Markdown（.md 報告文字版）", "ja": "⬇️ Markdown をダウンロード（.md）", "en": "⬇️ Download Markdown (.md)"}, "pdf_busy": {"zh": "產製報告中…", "ja": "レポート生成中…", "en": "Generating report…"}, "pdf_done": {"zh": "PDF 已產製完成並開始下載。", "ja": "PDF の生成が完了し、ダウンロードを開始しました。", "en": "The PDF is ready and downloading."}, "pdf_fail": {"zh": "PDF 產製失敗：{e}", "ja": "PDF 生成失敗：{e}", "en": "PDF generation failed: {e}"}});
Object.assign(I18N, {"nav_book": {"zh": "📚 專書", "ja": "📚 書籍", "en": "📚 Book"}, "nav_story": {"zh": "📖 StoryMap 案例", "ja": "📖 StoryMap 事例", "en": "📖 StoryMap cases"}});
Object.assign(I18N, {"sec5_title": {"zh": "MEME vs TLE（僅 72h 模型，不做長時程外推）", "ja": "MEME vs TLE（72h モデルのみ、長期外挿は行わない）", "en": "MEME vs TLE (72 h model only; no long-term extrapolation)"}, "xaxis_meme_age": {"zh": "MEME 外推齡 (h, 0–72)", "ja": "MEME 外挿経過時間 (h, 0–72)", "en": "MEME propagation age (h, 0–72)"}, "yaxis_tle_meme_err": {"zh": "TLE-vs-MEME 位置誤差 (km)", "ja": "TLE-vs-MEME 位置誤差 (km)", "en": "TLE-vs-MEME position error (km)"}, "caption_meme_err": {"zh": "72h 內位置誤差中位 {med} km、P95 {p95} km", "ja": "72h 以内の位置誤差 中央値 {med} km、P95 {p95} km", "en": "Position error within 72 h: median {med} km, P95 {p95} km"}, "caption_no_meme": {"zh": "無 {sat} 的 MEME 星曆（data/raw/）。", "ja": "{sat} の MEME 暦（data/raw/）がありません。", "en": "No MEME ephemeris for {sat} (data/raw/)."}, "caption_meme_unavailable": {"zh": "MEME 比較不可得：{e}", "ja": "MEME 比較は利用できません：{e}", "en": "MEME comparison unavailable: {e}"}});
Object.assign(I18N, {"rag_offline_auto": {"zh": "⚠️ SSA-RAG 服務未上線（{url}），略過自動解說。啟動方式：於 F:\\GitHub\\SSA-RAG 目錄執行 `uvicorn app.main:app`。", "ja": "⚠️ SSA-RAG サービスが起動していません（{url}）。自動解説をスキップします。起動方法：F:\\GitHub\\SSA-RAG ディレクトリで `uvicorn app.main:app` を実行。", "en": "⚠️ The SSA-RAG service is offline ({url}); skipping the automatic explanation. To start it, run `uvicorn app.main:app` in F:\\GitHub\\SSA-RAG."}, "rag_auto_title": {"zh": "🤖 SSA-RAG 自動解說", "ja": "🤖 SSA-RAG 自動解説", "en": "🤖 SSA-RAG automatic explanation"}, "rag_show_narrative": {"zh": "查看送出的偵測結果描述", "ja": "送信した検知結果の記述を表示", "en": "View the detection summary that was sent"}, "rag_spinner_auto": {"zh": "SSA-RAG 解說產生中…（首次呼叫需載入模型，約 10–30 秒）", "ja": "SSA-RAG の解説を生成中…（初回はモデル読み込みのため約 10–30 秒）", "en": "Generating the SSA-RAG explanation… (the first call loads the model, about 10–30 s)"}, "rag_query_failed": {"zh": "SSA-RAG 查詢失敗：{e}", "ja": "SSA-RAG のクエリに失敗しました：{e}", "en": "SSA-RAG query failed: {e}"}, "rag_confidence_line": {"zh": "{icon} 信心度：{conf}", "ja": "{icon} 信頼度：{conf}", "en": "{icon} Confidence: {conf}"}, "dlg_expander": {"zh": "💬 App 對話（↔ SSA-RAG Server）", "ja": "💬 アプリ対話（↔ SSA-RAG サーバー）", "en": "💬 App conversation (↔ SSA-RAG server)"}, "dlg_empty": {"zh": "（信箱尚無訊息）", "ja": "（メッセージはまだありません）", "en": "(No messages yet)"}, "dlg_recent": {"zh": "（僅顯示最近 {n} 則，共 {total} 則）", "ja": "（直近 {n} 件のみ表示、全 {total} 件）", "en": "(Showing the latest {n} of {total} messages)"}, "dlg_ack": {"zh": "（送達確認）", "ja": "（受信確認）", "en": "(delivery ack)"}, "dlg_end": {"zh": "（對話結束）", "ja": "（対話終了）", "en": "(end of dialogue)"}, "btn_refresh": {"zh": "🔄 重新整理", "ja": "🔄 再読み込み", "en": "🔄 Refresh"}, "input_message": {"zh": "訊息", "ja": "メッセージ", "en": "Message"}, "ph_message": {"zh": "例：可以傳送 SSA-RAG 測試了嗎?", "ja": "例：SSA-RAG のテストを送信してもよいですか？", "en": "e.g. Can I send the SSA-RAG test now?"}, "btn_send": {"zh": "送出", "ja": "送信", "en": "Send"}, "chk_rag_auto": {"zh": "執行後自動送 RAG 解說（③ 偵測結果）", "ja": "実行後に自動で RAG 解説を送信（③ 検知結果）", "en": "Auto-send RAG explanation after run (③ detection results)"}, "help_rag_auto": {"zh": "將 P1–P6／ML 偵測結果轉自然語言自動送 SSA-RAG；服務離線僅留提示", "ja": "P1–P6／ML の検知結果を自然言語に変換して SSA-RAG へ自動送信します。サービスが停止中の場合は通知のみ表示します", "en": "Converts P1–P6 / ML detection results into natural language and automatically sends them to SSA-RAG; only a notice is shown when the service is offline"}, "sidebar_rag_header": {"zh": "🤖 SSA-RAG 知識庫", "ja": "🤖 SSA-RAG ナレッジベース", "en": "🤖 SSA-RAG knowledge base"}, "llm_badge": {"zh": "僅撰寫解說文字，不參與機動判定", "ja": "説明文のみ作成、判定には関与しない", "en": "Writes text only; not used for decisions"}});
Object.assign(I18N, {"satinfo_h": {"zh": "衛星基本資料（N2YO／KeepTrack 自動查詢）", "ja": "衛星基本情報（N2YO／KeepTrack 自動取得）", "en": "Satellite info (auto-fetched from N2YO / KeepTrack)"}, "satinfo_f": {"zh": "欄位", "ja": "項目", "en": "Field"}, "satinfo_v": {"zh": "值", "ja": "値", "en": "Value"}, "satinfo_s": {"zh": "來源", "ja": "出典", "en": "Source"}, "satinfo_none": {"zh": "未取得外部基本資料。", "ja": "外部の基本情報は取得できなかった。", "en": "No external satellite information was retrieved."}, "satinfo_status": {"zh": "查詢狀態（{d}）：", "ja": "取得状況（{d}）：", "en": "Lookup status ({d}): "}, "satinfo_tail": {"zh": "。外部資料僅供識別參考，與本報表 TLE 分析結果無關。", "ja": "。外部データは識別の参考に過ぎず、本レポートの TLE 解析結果とは無関係。", "en": ". External data are for identification only and unrelated to this report's TLE analysis."}, "satinfo_off": {"zh": "單機版預設不連外查詢；設定環境變數 SATDASH_SAT_INFO=1 後重新啟動即可自動查詢（結果快取於 data/cache/sat_info，7 天）。", "ja": "単機版は既定で外部照会しない。環境変数 SATDASH_SAT_INFO=1 を設定して再起動すると自動取得する（結果は data/cache/sat_info に 7 日間キャッシュ）。", "en": "The desktop edition does not query external sites by default; set SATDASH_SAT_INFO=1 and restart to enable lookups (cached in data/cache/sat_info for 7 days)."}});
Object.assign(I18N, {"rag_local_on": {"zh": "✅ 本機 LLM（內建 RAG）已就緒：{n} 段知識庫，模型由 llama-server 提供（{llm}）", "ja": "✅ ローカル LLM（内蔵 RAG）準備完了：知識ベース {n} 段落、モデルは llama-server（{llm}）", "en": "✅ Local LLM (built-in RAG) ready: {n} knowledge chunks, model served by llama-server ({llm})"}, "rag_local_off": {"zh": "⚠️ 內建 RAG 尚未就緒：索引 {ix}、生成模型 {c}、向量模型 {e}。請啟動 llama-server（見 docs/local_llm.md）或執行 `SatDashboard rag-index` 建索引。", "ja": "⚠️ 内蔵 RAG は未準備：索引 {ix}、生成モデル {c}、埋め込みモデル {e}。llama-server を起動するか（docs/local_llm.md）、`SatDashboard rag-index` で索引を作成してください。", "en": "⚠️ Built-in RAG not ready: index {ix}, generation model {c}, embedding model {e}. Start llama-server (see docs/local_llm.md) or build the index with `SatDashboard rag-index`."}, "rag_url_hint": {"zh": "留空＝自動（有本機索引就用內建 RAG）；local＝強制內建；http://127.0.0.1:8000＝Python SSA-RAG", "ja": "空欄＝自動（ローカル索引があれば内蔵 RAG）、local＝内蔵を強制、http://127.0.0.1:8000＝Python SSA-RAG", "en": "Empty = auto (built-in RAG when a local index exists); local = force built-in; http://127.0.0.1:8000 = Python SSA-RAG"}});
Object.assign(I18N, {"pair_title": {"zh": "兩星相對運動重建（TLE＋SGP4）", "ja": "2 機の相対運動再構成（TLE＋SGP4）", "en": "Two-object relative motion (TLE + SGP4)"}, "pair_exp": {"zh": "展開：任選主星與副星，重建距離、RTN 相對位置與高度序列", "ja": "開く：主衛星と副衛星を選び、距離・RTN 相対位置・高度系列を再構成", "en": "Open: pick a primary and a secondary to reconstruct range, RTN position and altitude"}, "pair_p": {"zh": "主星 NORAD", "ja": "主衛星 NORAD", "en": "Primary NORAD"}, "pair_s": {"zh": "副星 NORAD", "ja": "副衛星 NORAD", "en": "Secondary NORAD"}, "pair_d0": {"zh": "起日（空白＝重疊窗）", "ja": "開始日（空欄＝重複期間）", "en": "Start (blank = overlap)"}, "pair_d1": {"zh": "迄日（空白＝重疊窗）", "ja": "終了日（空欄＝重複期間）", "en": "End (blank = overlap)"}, "pair_go": {"zh": "▶ 重建相對運動", "ja": "▶ 相対運動を再構成", "en": "▶ Reconstruct"}, "pair_busy": {"zh": "計算中…（雙星 TLE 逐點 SGP4，約 1 秒）", "ja": "計算中…（2 機の TLE を逐次 SGP4、約 1 秒）", "en": "Computing… (SGP4 on both TLE sets, ~1 s)"}, "pair_need": {"zh": "請輸入主星與副星 NORAD 編號。", "ja": "主衛星と副衛星の NORAD 番号を入力してください。", "en": "Enter both primary and secondary NORAD IDs."}, "pair_dmin": {"zh": "最近距離", "ja": "最接近距離", "en": "Closest approach"}, "pair_dfirst": {"zh": "窗首距離", "ja": "期間開始時の距離", "en": "Range at start"}, "pair_dlast": {"zh": "窗尾距離", "ja": "期間終了時の距離", "en": "Range at end"}, "pair_step": {"zh": "取樣", "ja": "サンプリング", "en": "Sampling"}, "pair_step_v": {"zh": "{n} 點 @ {m} 分", "ja": "{n} 点 @ {m} 分", "en": "{n} pts @ {m} min"}, "pair_dist": {"zh": "① 相對距離（對數軸；虛線＝事件）", "ja": "① 相対距離（対数軸、破線＝イベント）", "en": "① Range vs time (log axis; dashed = events)"}, "pair_rtn": {"zh": "② 副星在主星 RTN 座標系的位置（R 徑向／T 沿軌／N 法向）", "ja": "② 主衛星 RTN 座標系における副衛星の位置（R 動径／T 軌道方向／N 法線）", "en": "② Secondary in the primary's RTN frame (R radial / T along-track / N cross-track)"}, "pair_3d": {"zh": "③ 主星視角 3D 相對軌跡（顏色＝時間先後）", "ja": "③ 主衛星視点の 3D 相対軌跡（色＝時間）", "en": "③ 3D relative trajectory seen from the primary (colour = time)"}, "pair_alt": {"zh": "④ 雙星平均高度（a−R⊕）", "ja": "④ 2 機の平均高度（a−R⊕）", "en": "④ Mean altitude of both objects (a−R⊕)"}, "pair_timeline": {"zh": "事件時間軸（預設案例）", "ja": "イベント時系列（既定事例）", "en": "Event timeline (preset case)"}, "pair_cap": {"zh": "方法：兩星各以最近一筆 TLE 用 SGP4 傳播到同一時刻；相對位置投影到主星 RTN 座標系；range-rate＝d̂·Δv；高度＝a−R⊕。TLE／SGP4 位置不確定度約 1–5 km（沿軌最大），次公里距離落在雜訊內，屬幾何重建，不是作業用碰撞機率。", "ja": "方法：両機をそれぞれ最寄りの TLE から SGP4 で同一時刻へ伝播し、相対位置を主衛星の RTN 座標系へ投影。range-rate＝d̂·Δv、高度＝a−R⊕。TLE／SGP4 の位置不確かさは約 1–5 km（軌道方向が最大）で、1 km 未満の距離はノイズ内。幾何学的再構成であり、運用上の衝突確率ではない。", "en": "Method: each object is propagated with SGP4 from its nearest elset to a common clock; relative position is projected onto the primary's RTN frame; range-rate = d̂·Δv; altitude = a−R⊕. TLE/SGP4 positions carry ~1–5 km uncertainty (largest along-track), so sub-km ranges sit within the noise — a geometry reconstruction, not an operational Pc."}});
const RAG_PROMPTS = {"sda": ["什麼是 Space Object Catalog（太空物件目錄），常由哪些機構維護？", "SSA 和 SDA 有什麼差別？SDA 比 SSA 多涵蓋哪些維度？", "為什麼大型 LEO 星座對 SSA 系統構成挑戰？"], "cdm": ["CDM 中哪個欄位代表碰撞機率（Pc）？", "Foster-1992 方法如何計算 Pc？", "COVARIANCE_METHOD = DEFAULT 為什麼需要特別小心？"], "cola": ["COLA 機動的最晚截止時間（Hard Deadline）通常是 TCA 前多少小時？", "為什麼 along-track 方向的避碰機動比 radial 或 out-of-plane 更常用？", "主星若不可機動，COLA 流程應該如何處理？"], "tle": ["BSTAR 代表什麼物理意義？它對 LEO 衛星有何重要性？", "SGP4 和 SDP4 的分界條件是什麼？", "TLE 資料齡對接近事件分析有什麼影響？"], "orbit": ["Walker Delta 和 Walker Star 有什麼差別？分別適合哪種任務？", "什麼是墓地軌道？GEO 衛星為什麼需要它？", "太陽同步軌道（SSO）是如何利用地球扁率效應的？"], "od": ["批次最小平方法和卡曼濾波在 OD 應用上各有什麼優缺點？", "追蹤弧段長度對軌道決定品質有什麼影響？", "為什麼碎片物件的 OD 品質通常比主衛星差？"], "debris": ["Kessler Syndrome 的觸發條件是什麼？哪個高度帶最危險？", "IADC 的 25 年規則是如何推導出來的？", "鈍化（Passivation）包含哪些具體操作？為什麼它很重要？"], "space_weather": ["F10.7 指數代表什麼？它如何影響 LEO 衛星的大氣阻力？", "地磁暴期間為什麼 CDM 的可信度可能下降？", "為什麼 SGP4 在強地磁暴後精度特別差？"], "maneuver": ["TLE Jump 是什麼？如何從連續兩版 TLE 判斷是否發生機動？", "如何從 TLE 跳變估算 Δv 的大小？", "為什麼衛星機動後 TLE 會失效？這對 conjunction screening 有什麼影響？"], "constellation": ["Walker 星座的 T/P/F 記法各代表什麼？", "大型 LEO 星座為什麼對 SSA 的 conjunction screening 能力構成挑戰？", "為什麼 500–600 km 是 LEO 通訊星座的常見甜蜜點？"], "general": ["什麼是 conjunction screening？它的輸出是什麼？", "衛星機動對 TLE 和接近事件分析有什麼影響？"]};
let LANG = (new URLSearchParams(location.search).get('lang') || localStorage.getItem('man_lang') || window.SITE_LANG_DEFAULT || 'zh');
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
$('lang').onchange = () => { LANG = $('lang').value; localStorage.setItem('man_lang', LANG); applyLang(); renderKpi(); renderSynth(); if ($('rag_body').innerHTML) ragInit(); if (CUR) { renderAll(); renderPdf(); renderRagAuto(); renderSupgp(); renderUnified(); renderMeme(); renderQuality(); renderC7(); } renderPairForm(); renderPair(); };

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
    renderPdf();
    CUR.ragAuto = null; $('rag_auto_box').innerHTML = ''; if (RAG_LOCAL && $('rag_auto').checked) ragAuto();
    if (PDF_AUTO) { const f = PDF_AUTO; PDF_AUTO = null; document.querySelector(`input[name=pdf_fmt][value=${f}]`).checked = true; $('pdf_box').open = true; pdfGo(); }
    fetchSide(norad, CUR.d0, CUR.d1);
    fetchTools(norad, CUR.d0, CUR.d1);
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
// ── 其他分析工具：⑥ 資料品質、⑦ 星系異常、⑩ 合成 TLE；頁首艦隊 KPI ─────────────
const kpiTile = (l, v, s) => `<div class="kpi"><div class="l">${esc(l)}</div><div class="v">${esc(v)}</div>${s ? `<div class="s">${esc(s)}</div>` : ''}</div>`;
async function fleetKpi() {
  try {
    const k = await api('/api/maneuver/kpi', {});
    if (!k.registry) { $('fleet_kpi').innerHTML = ''; return; }
    CUR_KPI = k; renderKpi();
  } catch (e) { $('fleet_kpi').innerHTML = ''; }
}
let CUR_KPI = null;
function renderKpi() {
  const k = CUR_KPI; if (!k) return;
  const noData = t('kpi_no_data');
  const c1 = (k.truth_stale || k.truth_empty || !k.truth) ? kpiTile(t('kpi_monthly_maneuvers'), noData, k.truth_stale ? t('kpi_monthly_maneuvers_stale', {d: k.latest_truth}) : '')
           : kpiTile(t('kpi_monthly_maneuvers'), k.n_events, t('kpi_monthly_maneuvers_caption', {n: k.n_sats_with_events}));
  const c2 = kpiTile(t('kpi_quality_good_pct'), k.n_audited ? (k.good_pct * 100).toFixed(1) + '%' : noData, k.n_audited ? t('kpi_quality_good_caption', {n: k.n_audited}) : '');
  const c3 = kpiTile(t('kpi_deorbiting'), k.n_checked ? k.n_deorbit : noData, k.n_checked ? t('kpi_deorbiting_caption', {n: k.n_checked}) : '');
  $('fleet_kpi').innerHTML = c1 + c2 + c3;
}
async function fetchTools(norad, d0, d1) {
  CUR.meme = null; $('m5_body').textContent = t('busy');
  api('/api/maneuver/meme', {norad, d0, d1}).then(j => { if (CUR && CUR.norad === norad) { CUR.meme = j; renderMeme(); } })
    .catch(e => { $('m5_body').textContent = t('caption_meme_unavailable', {e: e.message}); });
  $('q_kpi').innerHTML = ''; $('q_body').innerHTML = `<div class="muted">${t('busy')}</div>`;
  try { CUR.quality = await api('/api/maneuver/quality', {norad, d0, d1}); renderQuality(); }
  catch (e) { $('q_body').innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; }
  CUR.c7 = null; renderC7();
  PAIR.p = String(norad); if ($('pair_p')) $('pair_p').value = PAIR.p;
}
// ⑤ MEME vs TLE（72 小時；星曆檔只在本機 data/raw）
function renderMeme() {
  const m = CUR.meme; if (!m) return;
  if (m.status !== 'ok') { Plotly.purge('p_m5'); $('p_m5').style.display = 'none'; $('m5_body').textContent = t('caption_no_meme', {sat: m.sat}); return; }
  $('p_m5').style.display = '';
  const L = LAYOUT(); Object.assign(L, {height: 300, xaxis: Object.assign(L.xaxis, {title: t('xaxis_meme_age'), type: 'linear'}), yaxis: Object.assign(L.yaxis, {title: t('yaxis_tle_meme_err')})});
  plot('p_m5', [{x: m.age_h, y: m.err_km, mode: 'lines', line: {color: '#0072B2'}, hovertemplate: '%{x:.1f} h<br>%{y:.2f} km<extra></extra>'}], L);
  $('m5_body').textContent = t('caption_meme_err', {med: m.median.toFixed(2), p95: m.p95.toFixed(2)});
}
function renderQuality() {
  const Q = CUR.quality; if (!Q) return;
  const s = Q.summary;
  $('q_kpi').innerHTML = kpiTile(t('metric_q_good'), s.good, isFinite(s.frac_good) ? (s.frac_good * 100).toFixed(1) + '%' : '') + kpiTile(t('metric_q_suspect'), s.suspect) +
    kpiTile(t('metric_q_rejected'), s.rejected) + kpiTile(t('metric_q_dup'), s.n_dup) +
    kpiTile(t('metric_q_topreason'), s.top_reason.map(([k, v]) => `${k}:${v}`).join('、') || '—');
  const col = {good: '#3fb950', suspect: '#e3b341', rejected: '#f85149'};
  const data = Object.entries(Q.points).filter(([, p]) => p.t.length).map(([f, p]) => ({x: p.t.map(iso), y: p.sma_km, text: p.reason, mode: 'markers', name: f,
    marker: {size: 5, color: col[f]}, hovertemplate: '%{x}<br>sma=%{y:.3f} km<br>%{text}<extra>' + f + '</extra>'}));
  const L = LAYOUT(); Object.assign(L, {height: 300, hovermode: 'closest', title: {text: t('plot_q_title'), font: {size: 12}}, yaxis: Object.assign(L.yaxis, {title: 'sma (km)'})});
  plot('p_q', data, L);
  const nb = Q.bad[1].length;
  $('q_body').innerHTML = nb ? `<div class="muted">${esc(t('caption_bad_count', {n: nb}))}</div>${tbl(Q.bad, 300)}` : `<div class="muted">${esc(t('caption_all_good'))}</div>`;
  $('q_rules').innerHTML = md(t('caption_q_rules'));
}
function renderC7() {
  const box = $('c7_body'), c = CUR.c7;
  const days = +(localStorage.getItem('man_c7_days') || 30);
  let h = `<div class="row"><label class="muted">${esc(t('slider_analysis_window'))}</label><input type="range" id="c7_days" min="7" max="60" value="${days}"/><span id="c7_dv">${days}</span>
    <button id="c7_go">${esc(t('btn_run_constellation', {cn: c && c.constellation ? c.constellation : '…'}))}</button></div>`;
  if (c && c.constellation === null) h = `<div class="muted">${esc(t('caption_not_constellation', {sat: c.name || CUR.data.report.name || '', known: c.known.join('、')}))}</div>`;
  else if (c && c.insufficient) h += `<div class="note muted">${esc(t('warn_constellation_insufficient'))}</div>`;
  else if (c && c.planes) {
    h += `<div class="muted">${esc(t('caption_constellation_scope', {cn: c.constellation, n: c.nsat, d0: c.d0, d1: c.d1}))}</div><div class="kpis">` +
      kpiTile(t('metric_c1'), c.n_incoherent, t('metric_c1_delta', {n: c.n_planes})) + kpiTile(t('metric_c2'), c.n_batch, `K=${Math.round(c.k)}`) + kpiTile(t('metric_c3'), c.n_outliers) + '</div>' +
      `<details><summary>${esc(t('exp_c1'))}</summary>${tbl(c.planes)}</details><details><summary>${esc(t('exp_c2'))}</summary>${tbl(c.batch)}</details>` +
      `<details><summary>${esc(t('exp_c3'))}</summary>${tbl(c.formation)}</details><div class="muted md">${md(t('caption_constellation_note'))}</div>`;
  }
  box.innerHTML = h;
  const sl = $('c7_days'); if (!sl) return;
  sl.oninput = () => { $('c7_dv').textContent = sl.value; localStorage.setItem('man_c7_days', sl.value); };
  $('c7_go').onclick = async () => {
    $('c7_go').disabled = true; $('c7_go').textContent = t('spinner_constellation', {cn: c && c.constellation || ''});
    try { CUR.c7 = await api('/api/maneuver/constellation', {norad: CUR.norad, days: sl.value}); } catch (e) { CUR.c7 = null; alert(e.message); }
    renderC7();
  };
}
const SYN = [['n_sat', 'num_n_sat', 1, 500, 1, 10], ['n_days', 'num_n_days', 3, 120, 1, 26], ['cadence_h', 'num_cadence', 1, 24, 1, 8], ['man_frac', 'slider_man_frac', 0, 1, 0.1, 0.5],
             ['alt_lo', 'slider_alt_range', 300, 1200, 10, 500], ['alt_hi', 'slider_alt_range', 300, 1200, 10, 600], ['inc_lo', 'slider_inc_range', 0, 100, 1, 52], ['inc_hi', 'slider_inc_range', 0, 100, 1, 55],
             ['dv_lo', 'slider_dv_range', 0.1, 50, 0.1, 0.5], ['dv_hi', 'slider_dv_range', 0.1, 50, 0.1, 5], ['seed', 'num_seed', 0, 99999, 1, 42]];
function renderSynth() {
  const cur = {}; document.querySelectorAll('#syn_form [data-s]').forEach(el => cur[el.dataset.s] = el.value);
  $('syn_form').innerHTML = '<div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:8px;margin:8px 0">' +
    SYN.map(([k, lab, lo, hi, st, dv]) => `<label class="muted">${esc(t(lab))}${k.endsWith('_lo') ? ' ↓' : k.endsWith('_hi') ? ' ↑' : ''}<br><input type="number" data-s="${k}" min="${lo}" max="${hi}" step="${st}" value="${cur[k] ?? dv}" style="width:100%"/></label>`).join('') +
    `<label class="muted">${esc(t('sel_noise'))}<br><select data-s="noise" style="width:100%">${['LOW', 'MEDIUM', 'HIGH'].map(n => `<option${(cur.noise || 'MEDIUM') === n ? ' selected' : ''}>${n}</option>`).join('')}</select></label></div>` +
    `<button class="pri" id="syn_go">${esc(t('btn_gen_synth'))}</button>`;
  $('syn_go').onclick = async () => {
    const q = {}; document.querySelectorAll('#syn_form [data-s]').forEach(el => q[el.dataset.s] = el.value);
    $('syn_msg').textContent = t('busy');
    try {
      const r = await fetch('/api/maneuver/synth?' + new URLSearchParams(q));
      if (!r.ok) throw new Error(r.statusText);
      const txt = await r.text();
      const url = URL.createObjectURL(new Blob([txt], {type: 'text/plain'}));
      $('syn_msg').innerHTML = `${esc(t('succ_synth_done', {n_sat: q.n_sat, n_man: r.headers.get('x-synth-n-man'), n_tles: r.headers.get('x-synth-n-tles')}))} <a class="btn" download="synthetic.tle" href="${url}">${esc(t('btn_download_synth'))}</a>`;
    } catch (e) { $('syn_msg').innerHTML = `<span class="msg bad">${esc(e.message)}</span>`; }
  };
}
// ── 兩星相對運動重建（conjunction_viz.compute_pair_series；/api/maneuver/pair）──────────
const PAIR = {p: '', s: '', d0: '', d1: '', data: null, err: ''};
const PAIR_COL = {'--crit': '#f85149', '--sec': '#58a6ff', '--prim': '#e3b341', '--ok': '#3fb950'};
function renderPairForm() {
  const inp = (k, type, w) => `<label class="muted">${esc(t('pair_' + k))}<br><input id="pair_${k}" type="${type}" value="${esc(PAIR[k])}" style="width:${w}"/></label>`;
  $('pair_form').innerHTML = `<div class="row" style="align-items:flex-end;margin-top:8px">${inp('p', 'text', '110px')}${inp('s', 'text', '110px')}${inp('d0', 'date', '150px')}${inp('d1', 'date', '150px')}
    <button class="pri" id="pair_go">${esc(t('pair_go'))}</button></div>`;
  for (const k of ['p', 's', 'd0', 'd1']) $('pair_' + k).oninput = e => { PAIR[k] = e.target.value.trim(); };
  $('pair_s').onkeydown = e => { if (e.key === 'Enter') pairGo(); };
  $('pair_go').onclick = pairGo;
}
async function pairGo() {
  if (!/^\d+$/.test(PAIR.p) || !/^\d+$/.test(PAIR.s)) { PAIR.data = null; PAIR.err = t('pair_need'); renderPair(); return; }
  const q = {p: PAIR.p, s: PAIR.s}; if (PAIR.d0) q.d0 = PAIR.d0; if (PAIR.d1) q.d1 = PAIR.d1;
  $('pair_go').disabled = true; $('pair_out').innerHTML = `<div class="muted">${esc(t('pair_busy'))}</div>`;
  try { PAIR.data = await api('/api/maneuver/pair', q); PAIR.err = ''; } catch (e) { PAIR.data = null; PAIR.err = e.message; }
  $('pair_go').disabled = false;
  renderPair();
}
function renderPair() {
  const box = $('pair_out');
  if (PAIR.err) { box.innerHTML = `<div class="msg bad">${esc(PAIR.err)}</div>`; return; }
  const D = PAIR.data; if (!D) { box.innerHTML = ''; return; }
  const m = D.meta, s = D.summary, R = D.rel;
  const km = v => v == null ? '—' : (v < 10 ? (+v).toFixed(3) : (+v).toFixed(1)) + ' km';
  const tm = x => String(x).slice(0, 16).replace('T', ' ') + 'Z';
  box.innerHTML = `<div style="color:var(--hi);margin:10px 0 2px"><b>${esc(m.title)}</b></div><div class="muted">${esc(m.subtitle)}</div>
    <div class="muted">${m.primId} ${esc(m.primName)} × ${m.secId} ${esc(m.secName)}｜${tm(m.window[0])} → ${tm(m.window[1])}</div>
    <div class="kpis">${kpiTile(t('pair_dmin'), km(s.d_min), tm(s.d_min_t))}${kpiTile(t('pair_dfirst'), km(s.d_first))}${kpiTile(t('pair_dlast'), km(s.d_last))}${kpiTile(t('pair_step'), t('pair_step_v', {n: s.n, m: s.step_min}))}</div>
    <h3>${esc(t('pair_dist'))}</h3><div id="p_pair_d" class="plot" style="min-height:300px"></div>
    <h3>${esc(t('pair_rtn'))}</h3><div id="p_pair_rtn" class="plot" style="min-height:280px"></div>
    <h3>${esc(t('pair_3d'))}</h3><div id="p_pair_3d" class="plot" style="min-height:440px"></div>
    <h3>${esc(t('pair_alt'))}</h3><div id="p_pair_alt" class="plot" style="min-height:280px"></div>` +
    ((m.timeline || []).length ? `<details><summary>${esc(t('pair_timeline'))}</summary>${m.timeline.map(r => `<div class="muted" style="margin:4px 0"><b style="color:${PAIR_COL['--' + r.c] || 'var(--hi)'}">${esc(r.d)}</b>　${r.t}</div>`).join('')}</details>` : '') +
    `<div class="muted" style="margin-top:8px">${esc(t('pair_cap'))}</div>`;
  const x = R.map(p => p.t);
  const ev = (m.events || []).map(e => ({x: iso(Date.parse(e.t)), c: PAIR_COL[e.color] || '#8b949e', l: e.label}));
  const L1 = LAYOUT();
  Object.assign(L1, {height: 300, margin: Object.assign(L1.margin, {t: 52}), yaxis: Object.assign(L1.yaxis, {title: 'km', type: 'log'}),
    shapes: ev.map(e => ({type: 'line', xref: 'x', yref: 'paper', x0: e.x, x1: e.x, y0: 0, y1: 1, line: {color: e.c, dash: 'dash', width: 1}})),
    annotations: ev.map((e, i) => ({x: e.x, y: 1, xref: 'x', yref: 'paper', yanchor: 'bottom', yshift: (i % 3) * 12, text: esc(e.l), showarrow: false, font: {size: 10, color: e.c}}))});
  plot('p_pair_d', [{x, y: R.map(p => Math.max(p.d, 1e-3)), customdata: R.map(p => p.rr), mode: 'lines', name: 'range', line: {color: '#e3b341', width: 1.6},
    hovertemplate: '%{y:.3f} km<br>ṙ %{customdata:.4f} km/s<extra></extra>'}], L1);
  const L2 = LAYOUT(); Object.assign(L2, {height: 280, yaxis: Object.assign(L2.yaxis, {title: 'km'})});
  plot('p_pair_rtn', [['R', '#f85149'], ['T', '#58a6ff'], ['N', '#3fb950']].map(([k, c]) => ({x, y: R.map(p => p[k]), mode: 'lines', name: k, line: {color: c, width: 1.3}})), L2);
  const L3 = LAYOUT(); delete L3.xaxis; delete L3.yaxis;
  const ax = text => ({title: {text}, gridcolor: '#30363d', zerolinecolor: '#8b949e', backgroundcolor: '#0d1117', showbackground: true});
  Object.assign(L3, {height: 440, hovermode: 'closest', margin: {l: 0, r: 0, t: 10, b: 0}, showlegend: false,
    scene: {xaxis: ax('T (km)'), yaxis: ax('N (km)'), zaxis: ax('R (km)'), aspectmode: 'cube'}});
  plot('p_pair_3d', [
    {type: 'scatter3d', mode: 'lines+markers', x: R.map(p => p.T), y: R.map(p => p.N), z: R.map(p => p.R), text: x,
     marker: {size: 2, color: R.map((p, i) => i), colorscale: 'Viridis'}, line: {color: '#30363d', width: 1},
     hovertemplate: '%{text}<br>R %{z:.3f} · T %{x:.3f} · N %{y:.3f} km<extra></extra>'},
    {type: 'scatter3d', mode: 'markers', x: [0], y: [0], z: [0], marker: {size: 5, color: '#f85149', symbol: 'diamond'}, hovertemplate: m.primName + '<extra></extra>'}], L3);
  const L4 = LAYOUT(); Object.assign(L4, {height: 280, yaxis: Object.assign(L4.yaxis, {title: 'km'})});
  plot('p_pair_alt', [[D.altP, m.primName, '#e3b341'], [D.altS, m.secName, '#58a6ff']].map(([a, n, c]) => ({x: a.map(p => p.t), y: a.map(p => p.a), mode: 'lines+markers', name: n,
    line: {color: c, width: 1.2}, marker: {size: 3, color: c}})), L4);
}
// ── ⑧ SSA-RAG 知識問答（僅單機版；公開網站模式 API 被封鎖時整節隱藏）─────────────
async function ragInit() {
  const url = localStorage.getItem('man_rag_url') || '';
  let h;
  try { h = await api('/api/maneuver/rag/health', {url}); } catch (e) { $('rag_body').innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; return; }
  if (h.ok === undefined) { $('sec_rag').style.display = 'none'; return; }
  const urlBox = `<div class="row"><label class="muted">${esc(t('rag_url'))}</label><input id="rag_url" value="${esc(url)}" placeholder="auto" style="width:260px"/><button id="rag_re">↻</button></div><div class="muted" style="font-size:11.5px">${esc(t('rag_url_hint'))}</div>`;
  const yn = b => b ? '✓' : '✗';
  if (!h.ok) { $('rag_body').innerHTML = urlBox + `<div class="note muted">${md(h.engine === 'local' ? t('rag_local_off', {ix: yn(h.index), c: yn(h.llm_up), e: yn(h.embed_up)}) : t('rag_offline_page', {url: h.url}))}</div>`; bindRagUrl(); return; }
  $('rag_body').innerHTML = urlBox + `<div class="muted" style="color:var(--ok)">${esc(h.engine === 'local' ? t('rag_local_on', {n: h.index.n_chunks, llm: h.llm_url}) : t('rag_online', {url: h.url}))}</div>
    <div class="row"><label class="muted">${esc(t('sel_topic'))}</label><select id="rag_topic"><option value="">${esc(t('opt_all'))}</option>${h.topics.map(x => `<option>${x}</option>`).join('')}</select>
    <label class="muted">${esc(t('sel_example_q'))}</label><select id="rag_prompt" style="max-width:520px"></select></div>
    <div class="row"><input id="rag_q" style="flex:1;min-width:300px" placeholder="${esc(t('rag_q'))}"/><button class="pri" id="rag_go">${esc(t('rag_send'))}</button></div><div id="rag_out"></div>`;
  bindRagUrl();
  const fillPrompts = () => { const tp = $('rag_topic').value; const ps = tp ? (RAG_PROMPTS[tp] || []) : [];
    $('rag_prompt').innerHTML = `<option value="">${esc(t('rag_custom'))}</option>` + ps.map(p => `<option>${esc(p)}</option>`).join(''); };
  $('rag_topic').onchange = fillPrompts; fillPrompts();
  $('rag_prompt').onchange = () => { if ($('rag_prompt').value) $('rag_q').value = $('rag_prompt').value; };
  $('rag_go').onclick = async () => {
    const question = $('rag_q').value.trim(); if (!question) return;
    $('rag_out').innerHTML = `<div class="muted">${esc(t('rag_wait'))}</div>`;
    try {
      const r = await fetch('/api/maneuver/rag/ask', {method: 'POST', headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({url: $('rag_url').value, question, topic: $('rag_topic').value})});
      const j = await r.json(); if (!r.ok) throw new Error(j.error || r.statusText);
      const dot = {high: '🟢', medium: '🟡', low: '🔴'}[j.confidence] || '⚪';
      const insuf = !(j.sources || []).length && String(j.answer || '').includes('資料不足');
      $('rag_out').innerHTML = `<h3>${esc(t('rag_answer'))}</h3><div class="md">${md(j.answer)}</div><div class="muted">${dot} ${esc(t('rag_conf', {c: j.confidence}))}</div>` +
        (insuf ? `<div class="note muted">${esc(t('rag_insuf'))}</div>` : (j.sources || []).length ? `<details><summary>${esc(t('rag_sources', {n: j.sources.length}))}</summary>` +
          j.sources.map(s => `<div class="muted"><b>${esc(s.file_name || '?')}</b>（chunk ${esc(s.chunk_index ?? '?')}，score ${(+(s.score || 0)).toFixed(3)}）</div>`).join('') + '</details>' : '');
    } catch (e) { $('rag_out').innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; }
  };
}
function bindRagUrl() { $('rag_re').onclick = () => { localStorage.setItem('man_rag_url', $('rag_url').value.trim()); ragInit(); }; }
$('rag_det').addEventListener('toggle', () => { if ($('rag_det').open && !$('rag_body').innerHTML) ragInit(); });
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
  renderSatInfo(rp, CUR && CUR.data && CUR.data.meta || {});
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

// 衛星基本資料（N2YO／KeepTrack；伺服器端快取或 SATDASH_SAT_INFO=1 時查詢；公開站不提供）
function renderSatInfo(rp, meta) {
  const box = $('satinfo_wrap'); if (!box) return;
  const info = rp.sat_info, order = ['名稱', '別名', '國際編目號', '物件類型', '狀態', '國家', '來源國', '營運者', '製造商', '衛星平台', '任務',
    '用途', '星系', '發射日期', '發射場', '運載火箭', '發射質量 (kg)', '乾質量 (kg)', '設計壽命', '雷達截面積 RCS',
    '雷達截面積 RCS (m²)', '外形', '展開尺寸 (m)', '推進', '再入日期', '高度變化摘要'];
  const rows = [], seen = {};
  if (info && info.sources) for (const s of ['KeepTrack', 'N2YO']) {
    const f = (info.sources[s] || {}).fields || {};
    for (const [k, v] of Object.entries(f)) {
      if (k === 'TLE' || k === 'NORAD' || seen[k] === String(v)) continue;
      if (!(k in seen)) seen[k] = String(v);
      rows.push([k, String(v), s]);
    }
  }
  const rk = k => { const i = order.indexOf(k); return i < 0 ? 99 : i; };
  rows.sort((a, b) => rk(a[0]) - rk(b[0]) || (a[2] < b[2] ? -1 : a[2] > b[2] ? 1 : 0));
  let h = `<details><summary>${esc(t('satinfo_h'))}</summary>`;
  if (rows.length) {
    h += `<table class="tbl"><thead><tr><th>${esc(t('satinfo_f'))}</th><th>${esc(t('satinfo_v'))}</th><th>${esc(t('satinfo_s'))}</th></tr></thead><tbody>` +
      rows.map(r => `<tr>${r.map(c => `<td>${esc(c)}</td>`).join('')}</tr>`).join('') + '</tbody></table>';
  } else h += `<div class="muted">${esc(t('satinfo_none'))}</div>`;
  if (info && info.sources) {
    h += `<div class="muted" style="font-size:12px">${esc(t('satinfo_status', {d: info.fetched_at || ''}))}` +
      Object.entries(info.sources).map(([k, v]) => `<a href="${esc(v.url || '')}" target="_blank" rel="noopener">${esc(k)}</a> ${esc(v.status || '')}`).join('；') +
      esc(t('satinfo_tail')) + '</div>';
  } else if (!meta.public && !meta.sat_info_online) h += `<div class="muted" style="font-size:12px">${esc(t('satinfo_off'))}</div>`;
  box.innerHTML = h + '</details>';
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

// ── SSA-RAG 自動解說（F 節；把偵測結果描述 narrative 送 /api/maneuver/rag/ask，topic=maneuver）──────────
let RAG_LOCAL = false;
$('rag_auto').checked = localStorage.getItem('man_rag_auto') !== '0';
$('rag_auto').onchange = () => { localStorage.setItem('man_rag_auto', $('rag_auto').checked ? '1' : '0');
  if (!$('rag_auto').checked) $('rag_auto_box').innerHTML = ''; else if (CUR && !CUR.ragAuto) ragAuto(); };
async function ragAuto() {
  if (!CUR) return;
  const norad = CUR.norad, narrative = CUR.data.report.narrative;
  const url = localStorage.getItem('man_rag_url') || '';
  CUR.ragAuto = {state: 'wait', narrative, url}; renderRagAuto();
  let st;
  try {
    const h = await api('/api/maneuver/rag/health', {url});
    if (!h.ok) st = {state: 'offline', narrative, url: h.url || url, h};
    else {
      const r = await fetch('/api/maneuver/rag/ask', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({url, question: narrative, topic: 'maneuver', mode: 'explain'})});
      const j = await r.json(); if (!r.ok) throw new Error(j.error || r.statusText);
      st = {state: 'ok', narrative, url, res: j};
    }
  } catch (e) { st = {state: 'err', narrative, url, e: e.message}; }
  if (CUR && CUR.norad === norad && CUR.data.report.narrative === narrative) { CUR.ragAuto = st; renderRagAuto(); }
}
function renderRagAuto() {
  const a = CUR && CUR.ragAuto, box = $('rag_auto_box');
  if (!a || !$('rag_auto').checked) { box.innerHTML = ''; return; }
  if (a.state === 'offline') { box.innerHTML = `<div class="note muted">${md(a.h && a.h.engine === 'local' ? t('rag_local_off', {ix: a.h.index ? '✓' : '✗', c: a.h.llm_up ? '✓' : '✗', e: a.h.embed_up ? '✓' : '✗'}) : t('rag_offline_auto', {url: a.url || 'http://127.0.0.1:8000'}))}</div>`; return; }
  let h = `<h3>🤖 ${esc(t('rag_auto_title'))} <span class="muted" style="font-weight:400;font-size:11.5px">LLM — ${esc(t('llm_badge'))}</span></h3>` +
    `<details><summary class="muted">${esc(t('rag_show_narrative'))}</summary><pre style="white-space:pre-wrap;font-size:12px">${esc(a.narrative)}</pre></details>`;
  if (a.state === 'wait') h += `<div class="muted">${esc(t('rag_spinner_auto'))}</div>`;
  else if (a.state === 'err') h += `<div class="msg bad">${esc(t('rag_query_failed', {e: a.e}))}</div>`;
  else {
    const j = a.res, dot = {high: '🟢', medium: '🟡', low: '🔴'}[j.confidence] || '⚪';
    h += `<div class="note md">${md(j.answer || '')}</div><div class="muted">${esc(t('rag_confidence_line', {icon: dot, conf: j.confidence}))}</div>` +
      ((j.sources || []).length ? `<details><summary class="muted">${esc(t('rag_sources', {n: j.sources.length}))}</summary>` +
        j.sources.map(s => `<div class="muted"><b>${esc(s.file_name || '?')}</b>（chunk ${esc(s.chunk_index ?? '?')}，score ${(+(s.score || 0)).toFixed(3)}）</div>`).join('') + '</details>' : '');
  }
  box.innerHTML = h;
}
// ── App 對話信箱（↔ SSA-RAG Server；/api/maneuver/dialogue）────────────────────────
async function dlgLoad() {
  const box = $('dlg_msgs');
  try {
    const j = await api('/api/maneuver/dialogue', {n: 12});
    if (!j.records.length) { box.innerHTML = `<div class="muted">${esc(t('dlg_empty'))}</div>`; return; }
    box.innerHTML = (j.total > j.records.length ? `<div class="muted">${esc(t('dlg_recent', {n: j.records.length, total: j.total}))}</div>` : '') +
      j.records.map(r => {
        const ts = String(r.timestamp || '').slice(11, 19), cl = r.sender === 'client', who = cl ? '🛰️ client' : '🖥️ server', m = String(r.message ?? '');
        if (m.trim() === '#Echo#') return `<div>${ts} <b>${who}</b>：✓ <code>#Echo#</code>${esc(t('dlg_ack'))}</div>`;
        if (m.trim() === '#Over#') return `<div>${ts} <b>${who}</b>：🔚 <code>#Over#</code>${esc(t('dlg_end'))}</div>`;
        return `<div>${ts} <b style="color:${cl ? '#8ecae6' : '#ffb703'}">${who}</b>：${esc(m)}</div>`;
      }).join('');
    box.scrollTop = box.scrollHeight;
  } catch (e) { box.innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; }
}
async function dlgSend(message) {
  try {
    const r = await fetch('/api/maneuver/dialogue', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({message})});
    const j = await r.json(); if (!r.ok) throw new Error(j.error || r.statusText);
  } catch (e) { $('dlg_msgs').insertAdjacentHTML('beforeend', `<div class="msg bad">${esc(e.message)}</div>`); return; }
  dlgLoad();
}
$('dlg').addEventListener('toggle', () => { if ($('dlg').open) dlgLoad(); });
$('dlg_ref').onclick = dlgLoad;
$('dlg_send').onclick = () => { const m = $('dlg_in').value.trim(); if (m) { $('dlg_in').value = ''; dlgSend(m); } };
$('dlg_in').onkeydown = ev => { if (ev.key === 'Enter') $('dlg_send').click(); };
$('dlg_over').onclick = () => dlgSend('#Over#');
// ── PDF／CSV／Markdown 匯出（/api/maneuver/export，同一份計算、預設門檻）────────────────
let PDF_AUTO = null;
function exportUrl(fmt) { return '/api/maneuver/export?' + new URLSearchParams({norad: CUR.norad, d0: CUR.d0, d1: CUR.d1, fmt}); }
function renderPdf() {
  if (!CUR) return;
  $('pdf_cap').textContent = t('pdf_cap', {n: CUR.norad, a: CUR.d0, b: CUR.d1});
  $('pdf_csv').href = exportUrl('CSV'); $('pdf_md').href = exportUrl('MD');
}
async function pdfGo() {
  if (!CUR) return;
  const fmt = document.querySelector('input[name=pdf_fmt]:checked').value;
  $('pdf_go').disabled = true; $('pdf_msg').textContent = t('pdf_busy');
  try {
    const r = await fetch(exportUrl(fmt));
    if (!r.ok) { let m = r.statusText; try { m = (await r.json()).error || m; } catch (_) {} throw new Error(m); }
    const cd = r.headers.get('content-disposition') || '', m = /filename="([^"]+)"/.exec(cd);
    const a = document.createElement('a'); a.href = URL.createObjectURL(await r.blob());
    a.download = m ? m[1] : `maneuver_report_${CUR.norad}_${fmt}.pdf`; document.body.appendChild(a); a.click();
    setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 2000);
    $('pdf_msg').textContent = t('pdf_done');
  } catch (e) { $('pdf_msg').textContent = t('pdf_fail', {e: e.message}); }
  finally { $('pdf_go').disabled = false; }
}
$('pdf_go').onclick = pdfGo;

// ── 啟動：深層連結 ?norad=&d0=&d1=&lang= ───────────────────────────────────────
applyLang();
fleetKpi();
renderSynth();
renderPairForm();
// 公開網站模式封鎖 /api/maneuver/rag/（單機版專用），整節隱藏
fetch('/api/maneuver/rag/health?url=http://127.0.0.1:8000').then(r => {
  if (r.status === 403 || r.status === 404) { $('sec_rag').style.display = 'none'; RAG_LOCAL = false; return; }
  RAG_LOCAL = true; $('side_rag').style.display = '';
  if (CUR && $('rag_auto').checked && !CUR.ragAuto) ragAuto();
}).catch(() => {});
const P0 = new URLSearchParams(location.search);
if (P0.get('d0')) $('d0').value = P0.get('d0');
if (P0.get('d1')) $('d1').value = P0.get('d1');
if (/^F[12]$/i.test(P0.get('report') || '')) PDF_AUTO = P0.get('report').toUpperCase();
if (P0.get('norad') || P0.get('q')) { $('q').value = P0.get('norad') || P0.get('q'); if (P0.get('norad')) run(); else searchHits(); }
})();
