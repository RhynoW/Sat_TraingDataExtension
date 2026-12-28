//! sklearn `HistGradientBoostingClassifier`（二元 log_loss）訓練器之逐位重現。
//!
//! 對照 scikit-learn 1.8.0 `ensemble/_hist_gradient_boosting`（gradient_boosting.py、grower.py、
//! splitting.pyx、histogram.pyx、binning.py）與 `_loss/_loss.pyx.tp`：
//! - 分箱 `_BinMapper`：max_bins=255（+1 缺值箱）；相異值 ≤255 取相鄰中點，否則 `np.percentile(method="midpoint")`；
//!   夾到 1e300；樣本數 > 2e5 時之子抽樣**未實作**（會回錯誤，本專案訓練集遠小於此）。
//! - 損失 HalfBinomialLoss：梯度／Hessian 以 f64 計算後轉 f32（G_H_DTYPE），直方圖以 f64 累加。
//! - 初始值 logit(mean(y))（scipy logit 分段式）、葉值 −G/(H+l2+1e-15)×learning_rate。
//! - 逐葉成長：Python heapq 之 sift 演算法逐步重現（同增益時之出堆順序一致）、max_leaf_nodes／max_depth／
//!   min_samples_leaf／min_hessian_to_split=1e-3、小子節點直方圖暴力計算＋大子節點相減。
//! - early_stopping='auto'（n>10000 開啟）：`RandomState(random_state)` → `_random_seed` →
//!   `train_test_split(stratify=y, test_size=0.1)`（StratifiedShuffleSplit，MT19937 逐位重現）、
//!   scoring='loss'、n_iter_no_change=10、tol=1e-7。
//! - 未實作：sample_weight、class_weight、類別特徵、單調／交互限制、max_features<1、多類別。
//!
//! 預測沿用 sklearn TreePredictor 語意（`x <= num_threshold` 往左；NaN 依 missing_go_to_left）。

use super::num::np_sum;
use anyhow::{bail, Result};

const MISSING_BIN: u8 = 255;
const N_BINS: usize = 256;
const ALMOST_INF: f64 = 1e300;

// ── MT19937（numpy RandomState legacy）──────────────────────────────────────

/// numpy `RandomState(seed)`（整數種子 → init_genrand）
pub struct Mt19937 {
    mt: [u32; 624],
    idx: usize,
}

impl Mt19937 {
    pub fn new(seed: u32) -> Self {
        let mut mt = [0u32; 624];
        mt[0] = seed;
        for i in 1..624 {
            mt[i] = 1_812_433_253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        Self { mt, idx: 624 }
    }

    fn generate(&mut self) {
        const UPPER: u32 = 0x8000_0000;
        const LOWER: u32 = 0x7fff_ffff;
        const MATRIX_A: u32 = 0x9908_b0df;
        for i in 0..624 {
            let y = (self.mt[i] & UPPER) | (self.mt[(i + 1) % 624] & LOWER);
            let mut v = self.mt[(i + 397) % 624] ^ (y >> 1);
            if y & 1 != 0 { v ^= MATRIX_A; }
            self.mt[i] = v;
        }
        self.idx = 0;
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.idx >= 624 { self.generate(); }
        let mut y = self.mt[self.idx];
        self.idx += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    pub fn next_u64(&mut self) -> u64 {
        let hi = self.next_u32() as u64;
        (hi << 32) | self.next_u32() as u64
    }

    /// numpy distributions.c `random_interval`（legacy shuffle 用）
    pub fn interval(&mut self, max: u64) -> u64 {
        if max == 0 { return 0; }
        let mut mask = max;
        for s in [1, 2, 4, 8, 16, 32] { mask |= mask >> s; }
        if max <= 0xffff_ffff {
            loop {
                let v = (self.next_u32() as u64) & mask;
                if v <= max { return v; }
            }
        } else {
            loop {
                let v = self.next_u64() & mask;
                if v <= max { return v; }
            }
        }
    }

    /// `RandomState.randint(high, dtype="u8")`，high ≤ 2^32（masked rejection）
    pub fn randint_u64(&mut self, high: u64) -> u64 {
        let rng = high - 1;
        if rng == 0 { return 0; }
        assert!(rng <= 0xffff_ffff);
        if rng == 0xffff_ffff { return self.next_u32() as u64; }
        let mut mask = rng;
        for s in [1, 2, 4, 8, 16] { mask |= mask >> s; }
        loop {
            let v = (self.next_u32() as u64) & mask;
            if v <= rng { return v; }
        }
    }

    /// `RandomState.shuffle`（一維）
    pub fn shuffle<T>(&mut self, a: &mut [T]) {
        for i in (1..a.len()).rev() {
            let j = self.interval(i as u64) as usize;
            a.swap(i, j);
        }
    }

    /// `RandomState.permutation(n)`
    pub fn permutation(&mut self, n: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        self.shuffle(&mut v);
        v
    }
}

/// sklearn.utils.extmath._approximate_mode
fn approximate_mode(class_counts: &[usize], n_draws: usize, rng: &mut Mt19937) -> Vec<usize> {
    let total: usize = class_counts.iter().sum();
    let cont: Vec<f64> = class_counts.iter().map(|&c| c as f64 / total as f64 * n_draws as f64).collect();
    let mut floored: Vec<f64> = cont.iter().map(|v| v.floor()).collect();
    let mut need = (n_draws as f64 - np_sum(&floored)) as i64;
    if need > 0 {
        let rem: Vec<f64> = cont.iter().zip(&floored).map(|(c, f)| c - f).collect();
        let mut vals = rem.clone();
        vals.sort_by(|a, b| b.partial_cmp(a).unwrap());
        vals.dedup();
        for v in vals {
            let inds: Vec<usize> = (0..rem.len()).filter(|&i| rem[i] == v).collect();
            let add_now = (inds.len() as i64).min(need) as usize;
            // RandomState.choice(inds, size, replace=False) → permutation(len)[:size]
            let perm = rng.permutation(inds.len());
            for &p in &perm[..add_now] { floored[inds[p]] += 1.0; }
            need -= add_now as i64;
            if need == 0 { break; }
        }
    }
    floored.iter().map(|&v| v as usize).collect()
}

/// `train_test_split(..., test_size=frac, stratify=y, random_state=seed)` 之 (train, test) 索引
pub fn stratified_split(y: &[f64], test_frac: f64, seed: u32) -> (Vec<usize>, Vec<usize>) {
    let n = y.len();
    let n_test = (test_frac * n as f64).ceil() as usize;
    let n_train = n - n_test;
    let mut classes: Vec<f64> = y.to_vec();
    classes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    classes.dedup();
    let class_indices: Vec<Vec<usize>> = classes.iter().map(|c| (0..n).filter(|&i| y[i] == *c).collect()).collect();
    let counts: Vec<usize> = class_indices.iter().map(Vec::len).collect();
    let mut rng = Mt19937::new(seed);
    let n_i = approximate_mode(&counts, n_train, &mut rng);
    let rem: Vec<usize> = counts.iter().zip(&n_i).map(|(c, k)| c - k).collect();
    let t_i = approximate_mode(&rem, n_test, &mut rng);
    let mut train = Vec::with_capacity(n_train);
    let mut test = Vec::with_capacity(n_test);
    for (ci, idx) in class_indices.iter().enumerate() {
        let perm = rng.permutation(counts[ci]);
        let p: Vec<usize> = perm.iter().map(|&k| idx[k]).collect();
        train.extend_from_slice(&p[..n_i[ci]]);
        test.extend_from_slice(&p[n_i[ci]..n_i[ci] + t_i[ci]]);
    }
    rng.shuffle(&mut train);
    rng.shuffle(&mut test);
    (train, test)
}

// ── 分箱 ────────────────────────────────────────────────────────────────────

/// `_find_binning_thresholds`
fn binning_thresholds(col: &[f64], max_bins: usize) -> Vec<f64> {
    let mut v: Vec<f64> = col.iter().copied().filter(|x| !x.is_nan()).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut distinct = v.clone();
    distinct.dedup();
    let mut mid: Vec<f64> = if distinct.len() <= max_bins {
        distinct.windows(2).map(|w| (w[0] + w[1]) * 0.5).collect()
    } else {
        let n = v.len();
        let step = 100.0 / max_bins as f64; // np.linspace(0, 100, max_bins+1)
        (1..max_bins).map(|i| {
            let q = (i as f64 * step + 0.0) / 100.0;
            let x = (n - 1) as f64 * q;
            let vi = 0.5 * (x.floor() + x.ceil());
            let (prev, next) = if vi >= (n - 1) as f64 {
                (n - 1, n - 1)
            } else {
                let p = vi.floor() as usize;
                (p, p + 1)
            };
            let gamma = if vi % 1.0 == 0.0 { 0.0 } else { 0.5 };
            let (a, b) = (v[prev], v[next]);
            let d = b - a;
            if gamma >= 0.5 { b - d * (1.0 - gamma) } else { a + d * gamma }
        }).collect()
    };
    for m in mid.iter_mut() { if *m > ALMOST_INF { *m = ALMOST_INF; } }
    mid
}

fn bin_value(x: f64, thr: &[f64]) -> u8 {
    if x.is_nan() { return MISSING_BIN; }
    let (mut l, mut r) = (0usize, thr.len());
    while l < r {
        let m = l + (r - l - 1) / 2;
        if x <= thr[m] { r = m; } else { l = m + 1; }
    }
    l as u8
}

// ── 樹 ──────────────────────────────────────────────────────────────────────

/// 已訓練之一棵樹（sklearn PREDICTOR_RECORD 子集）
#[derive(Debug, Clone, Default)]
pub struct Tree {
    pub value: Vec<f64>,
    pub feature: Vec<usize>,
    pub num_threshold: Vec<f64>,
    pub bin_threshold: Vec<u8>,
    pub missing_left: Vec<bool>,
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    pub is_leaf: Vec<bool>,
}

impl Tree {
    pub fn predict(&self, x: &[f64]) -> f64 {
        let mut i = 0;
        while !self.is_leaf[i] {
            let v = x[self.feature[i]];
            i = if v.is_nan() {
                if self.missing_left[i] { self.left[i] } else { self.right[i] }
            } else if v <= self.num_threshold[i] { self.left[i] } else { self.right[i] };
        }
        self.value[i]
    }

    fn predict_binned(&self, xb: &[u8]) -> f64 {
        let mut i = 0;
        while !self.is_leaf[i] {
            let b = xb[self.feature[i]];
            i = if b == MISSING_BIN {
                if self.missing_left[i] { self.left[i] } else { self.right[i] }
            } else if b <= self.bin_threshold[i] { self.left[i] } else { self.right[i] };
        }
        self.value[i]
    }
}

#[derive(Clone, Copy, Default)]
struct Hist {
    g: f64,
    h: f64,
    c: u32,
}

#[derive(Clone, Copy)]
struct Split {
    gain: f64,
    feature: usize,
    bin: u8,
    missing_left: bool,
    g_left: f64,
    g_right: f64,
    h_left: f64,
    h_right: f64,
    value_left: f64,
    value_right: f64,
}

struct Node {
    depth: usize,
    start: usize,
    stop: usize,
    sum_g: f64,
    sum_h: f64,
    value: f64,
    split: Option<Split>,
    left: usize,
    right: usize,
    is_leaf: bool,
    hist: Option<Vec<Hist>>, // n_features × 256
}

impl Node {
    fn n(&self) -> usize { self.stop - self.start }
}

fn compute_node_value(g: f64, h: f64, l2: f64) -> f64 {
    -g / (h + l2 + 1e-15)
}

struct Grower<'a> {
    xb: &'a [Vec<u8>], // 每特徵一欄
    grad: &'a [f32],
    hess: &'a [f32],
    n_bins_nm: &'a [usize],
    has_missing: &'a [bool],
    p: &'a HgbParams,
    nodes: Vec<Node>,
    partition: Vec<u32>,
    heap: Vec<usize>,
    n_finalized: usize,
}

impl<'a> Grower<'a> {
    fn nf(&self) -> usize { self.xb.len() }

    fn hist_brute(&self, start: usize, stop: usize) -> Vec<Hist> {
        let nf = self.nf();
        let mut h = vec![Hist::default(); nf * N_BINS];
        let idx = &self.partition[start..stop];
        for f in 0..nf {
            let col = &self.xb[f];
            let hf = &mut h[f * N_BINS..(f + 1) * N_BINS];
            for &s in idx {
                let s = s as usize;
                let b = &mut hf[col[s] as usize];
                b.g += self.grad[s] as f64;
                b.h += self.hess[s] as f64;
                b.c += 1;
            }
        }
        h
    }

    fn lt(&self, a: usize, b: usize) -> bool {
        self.nodes[a].split.unwrap().gain > self.nodes[b].split.unwrap().gain
    }

    // Python heapq（_siftdown／_siftup）
    fn sift_down(&mut self, startpos: usize, mut pos: usize) {
        let item = self.heap[pos];
        while pos > startpos {
            let pp = (pos - 1) >> 1;
            let parent = self.heap[pp];
            if self.lt(item, parent) {
                self.heap[pos] = parent;
                pos = pp;
                continue;
            }
            break;
        }
        self.heap[pos] = item;
    }

    fn sift_up(&mut self, mut pos: usize) {
        let end = self.heap.len();
        let start = pos;
        let item = self.heap[pos];
        let mut child = 2 * pos + 1;
        while child < end {
            let right = child + 1;
            if right < end && !self.lt(self.heap[child], self.heap[right]) {
                child = right;
            }
            self.heap[pos] = self.heap[child];
            pos = child;
            child = 2 * pos + 1;
        }
        self.heap[pos] = item;
        self.sift_down(start, pos);
    }

    fn heappush(&mut self, n: usize) {
        self.heap.push(n);
        let l = self.heap.len() - 1;
        self.sift_down(0, l);
    }

    fn heappop(&mut self) -> usize {
        let last = self.heap.pop().unwrap();
        if self.heap.is_empty() { return last; }
        let ret = self.heap[0];
        self.heap[0] = last;
        self.sift_up(0);
        ret
    }

    fn finalize(&mut self, n: usize) {
        self.nodes[n].is_leaf = true;
        self.nodes[n].hist = None;
        self.n_finalized += 1;
    }

    fn find_split(&self, node: &Node) -> Option<Split> {
        let hist = node.hist.as_ref().unwrap();
        let (n, sg, sh, value) = (node.n() as u32, node.sum_g, node.sum_h, node.value);
        let msl = self.p.min_samples_leaf as u32;
        let l2 = self.p.l2_regularization;
        const MIN_H: f64 = 1e-3;
        let loss_cur = sg * value;
        let gain_of = |gl: f64, hl: f64, gr: f64, hr: f64| {
            let vl = compute_node_value(gl, hl, l2);
            let vr = compute_node_value(gr, hr, l2);
            let mut g = loss_cur;
            g -= gl * vl;
            g -= gr * vr;
            g
        };
        let mut best_idx = 0usize;
        let mut infos: Vec<Option<Split>> = Vec::with_capacity(self.nf());
        let mut gains: Vec<f64> = Vec::with_capacity(self.nf());
        for f in 0..self.nf() {
            let hf = &hist[f * N_BINS..(f + 1) * N_BINS];
            let hm = self.has_missing[f];
            let mut best_gain = -1.0f64;
            let mut best: Option<(usize, f64, f64, bool)> = None; // bin, gl, hl, missing_left
            // 左→右
            let end = self.n_bins_nm[f] - 1 + hm as usize;
            let (mut gl, mut hl, mut nl) = (0.0f64, 0.0f64, 0u32);
            for b in 0..end {
                let hb = hf[b];
                nl += hb.c;
                let nr = n - nl;
                hl += hb.h;
                let hr = sh - hl;
                gl += hb.g;
                let gr = sg - gl;
                if nl < msl { continue; }
                if nr < msl { break; }
                if hl < MIN_H { continue; }
                if hr < MIN_H { break; }
                let g = gain_of(gl, hl, gr, hr);
                if g > best_gain && g > 0.0 {
                    best_gain = g;
                    best = Some((b, gl, hl, false));
                }
            }
            // 右→左（僅有缺值時）
            if hm {
                let (mut gr, mut hr, mut nr) = (0.0f64, 0.0f64, 0u32);
                let start = self.n_bins_nm[f] as i64 - 2;
                let mut b = start;
                while b >= 0 {
                    let hb = hf[b as usize + 1];
                    nr += hb.c;
                    let nl = n - nr;
                    hr += hb.h;
                    let hl = sh - hr;
                    gr += hb.g;
                    let gl = sg - gr;
                    b -= 1;
                    if nr < msl { continue; }
                    if nl < msl { break; }
                    if hr < MIN_H { continue; }
                    if hl < MIN_H { break; }
                    let g = gain_of(gl, hl, gr, hr);
                    if g > best_gain && g > 0.0 {
                        best_gain = g;
                        best = Some(((b + 1) as usize, gl, hl, true));
                    }
                }
            }
            let info = best.map(|(bin, gl, hl, ml)| {
                let gr = sg - gl;
                let hr = sh - hl;
                Split {
                    gain: best_gain, feature: f, bin: bin as u8, missing_left: ml, g_left: gl, g_right: gr,
                    h_left: hl, h_right: hr, value_left: compute_node_value(gl, hl, l2),
                    value_right: compute_node_value(gr, hr, l2),
                }
            });
            gains.push(if info.is_some() { best_gain } else { -1.0 });
            infos.push(info);
        }
        for i in 1..gains.len() {
            if gains[i] > gains[best_idx] { best_idx = i; }
        }
        // gain ≤ 0 視為無有效分割（grower._compute_best_split_and_push）
        infos[best_idx].filter(|s| s.gain > 0.0)
    }

    fn compute_split_and_push(&mut self, n: usize) {
        let s = self.find_split(&self.nodes[n]);
        self.nodes[n].split = s;
        match s {
            None => self.finalize(n),
            Some(_) => self.heappush(n),
        }
    }

    fn grow(mut self) -> (Vec<Node>, Vec<u32>) {
        let n = self.partition.len();
        let hist = self.hist_brute(0, n);
        let g0: Vec<f64> = hist[..N_BINS].iter().map(|h| h.g).collect();
        let h0: Vec<f64> = hist[..N_BINS].iter().map(|h| h.h).collect();
        self.nodes.push(Node {
            depth: 0, start: 0, stop: n, sum_g: np_sum(&g0), sum_h: np_sum(&h0), value: 0.0, split: None,
            left: 0, right: 0, is_leaf: false, hist: Some(hist),
        });
        if n < 2 * self.p.min_samples_leaf || self.nodes[0].sum_h < 1e-3 {
            self.finalize(0);
        } else {
            self.compute_split_and_push(0);
        }
        while !self.heap.is_empty() {
            self.split_next();
        }
        let lr = self.p.learning_rate;
        for nd in self.nodes.iter_mut() {
            if nd.is_leaf { nd.value *= lr; }
        }
        (self.nodes, self.partition)
    }

    fn split_next(&mut self) {
        let ni = self.heappop();
        let sp = self.nodes[ni].split.unwrap();
        let (start, stop, depth) = (self.nodes[ni].start, self.nodes[ni].stop, self.nodes[ni].depth + 1);
        // 穩定分割（sklearn 多執行緒分塊後依序串接＝穩定）
        let col = &self.xb[sp.feature];
        let seg = &self.partition[start..stop];
        let mut lbuf: Vec<u32> = Vec::with_capacity(seg.len());
        let mut rbuf: Vec<u32> = Vec::new();
        for &s in seg {
            let b = col[s as usize];
            let go_left = (sp.missing_left && b == MISSING_BIN) || b <= sp.bin;
            if go_left { lbuf.push(s) } else { rbuf.push(s) }
        }
        let mid = start + lbuf.len();
        self.partition[start..mid].copy_from_slice(&lbuf);
        self.partition[mid..stop].copy_from_slice(&rbuf);

        let n_leaf = self.n_finalized + self.heap.len() + 2;
        let li = self.nodes.len();
        let ri = li + 1;
        self.nodes.push(Node {
            depth, start, stop: mid, sum_g: sp.g_left, sum_h: sp.h_left, value: sp.value_left, split: None,
            left: 0, right: 0, is_leaf: false, hist: None,
        });
        self.nodes.push(Node {
            depth, start: mid, stop, sum_g: sp.g_right, sum_h: sp.h_right, value: sp.value_right, split: None,
            left: 0, right: 0, is_leaf: false, hist: None,
        });
        self.nodes[ni].left = li;
        self.nodes[ni].right = ri;
        if !self.has_missing[sp.feature] {
            let ml = self.nodes[li].n() > self.nodes[ri].n();
            self.nodes[ni].split.as_mut().unwrap().missing_left = ml;
        }
        if self.p.max_leaf_nodes.is_some_and(|m| n_leaf == m) {
            self.finalize(li);
            self.finalize(ri);
            while let Some(k) = self.heap.pop() { self.finalize(k); }
            self.nodes[ni].hist = None;
            return;
        }
        if self.p.max_depth.is_some_and(|m| depth == m) {
            self.finalize(li);
            self.finalize(ri);
            self.nodes[ni].hist = None;
            return;
        }
        let msl2 = self.p.min_samples_leaf * 2;
        if self.nodes[li].n() < msl2 { self.finalize(li); }
        if self.nodes[ri].n() < msl2 { self.finalize(ri); }
        let sl = !self.nodes[li].is_leaf;
        let sr = !self.nodes[ri].is_leaf;
        if sl || sr {
            let (small, large) = if self.nodes[li].n() < self.nodes[ri].n() { (li, ri) } else { (ri, li) };
            let hs = self.hist_brute(self.nodes[small].start, self.nodes[small].stop);
            let mut hp = self.nodes[ni].hist.take().unwrap();
            for (p, s) in hp.iter_mut().zip(&hs) {
                p.g -= s.g;
                p.h -= s.h;
                p.c -= s.c;
            }
            self.nodes[small].hist = Some(hs);
            self.nodes[large].hist = Some(hp);
            if sl { self.compute_split_and_push(li); }
            if sr { self.compute_split_and_push(ri); }
            for c in [li, ri] {
                if self.nodes[c].is_leaf { self.nodes[c].hist = None; }
            }
        }
        self.nodes[ni].hist = None;
    }
}

fn make_tree(nodes: &[Node], thresholds: &[Vec<f64>], n_bins_nm: &[usize]) -> Tree {
    let mut t = Tree::default();
    fn rec(nodes: &[Node], i: usize, t: &mut Tree, thr: &[Vec<f64>], nbnm: &[usize]) -> usize {
        let me = t.value.len();
        let nd = &nodes[i];
        t.value.push(nd.value);
        t.feature.push(0);
        t.num_threshold.push(0.0);
        t.bin_threshold.push(0);
        t.missing_left.push(false);
        t.left.push(0);
        t.right.push(0);
        t.is_leaf.push(nd.is_leaf);
        if nd.is_leaf { return me; }
        let sp = nd.split.unwrap();
        t.feature[me] = sp.feature;
        t.bin_threshold[me] = sp.bin;
        t.missing_left[me] = sp.missing_left;
        t.num_threshold[me] = if sp.bin as usize == nbnm[sp.feature] - 1 { f64::INFINITY } else { thr[sp.feature][sp.bin as usize] };
        let l = rec(nodes, nd.left, t, thr, nbnm);
        t.left[me] = l;
        let r = rec(nodes, nd.right, t, thr, nbnm);
        t.right[me] = r;
        me
    }
    rec(nodes, 0, &mut t, thresholds, n_bins_nm);
    t
}

// ── 損失 ────────────────────────────────────────────────────────────────────

fn log1pexp(x: f64) -> f64 {
    if x <= -37.0 { x.exp() } else if x <= -2.0 { x.exp().ln_1p() } else if x <= 18.0 { (1.0 + x.exp()).ln() } else if x <= 33.3 { x + (-x).exp() } else { x }
}

fn grad_hess(y: f64, raw: f64) -> (f64, f64) {
    if raw > -37.0 {
        let e = (-raw).exp();
        (((1.0 - y) - y * e) / (1.0 + e), e / ((1.0 + e) * (1.0 + e)))
    } else {
        let e = raw.exp();
        (e - y, e)
    }
}

fn mean_loss(y: &[f64], raw: &[f64]) -> f64 {
    let l: Vec<f64> = y.iter().zip(raw).map(|(&y, &r)| log1pexp(r) - y * r).collect();
    np_sum(&l) / l.len() as f64
}

/// scipy.special.logit（scipy ≥1.11 分段式）
fn logit(p: f64) -> f64 {
    if !(0.3..=0.65).contains(&p) {
        (p / (1.0 - p)).ln()
    } else {
        let s = 2.0 * (p - 0.5);
        s.ln_1p() - (-s).ln_1p()
    }
}

/// scipy.special.expit
pub fn expit(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

// ── 對外 API ────────────────────────────────────────────────────────────────

/// 超參數（預設值＝sklearn 1.8 預設）
#[derive(Debug, Clone)]
pub struct HgbParams {
    pub max_iter: usize,
    pub learning_rate: f64,
    pub max_leaf_nodes: Option<usize>,
    pub max_depth: Option<usize>,
    pub min_samples_leaf: usize,
    pub l2_regularization: f64,
    pub max_bins: usize,
    /// None＝'auto'（n_samples > 10000 時開啟）
    pub early_stopping: Option<bool>,
    pub validation_fraction: f64,
    pub n_iter_no_change: usize,
    pub tol: f64,
    pub random_state: u32,
}

impl Default for HgbParams {
    fn default() -> Self {
        Self {
            max_iter: 100, learning_rate: 0.1, max_leaf_nodes: Some(31), max_depth: None, min_samples_leaf: 20,
            l2_regularization: 0.0, max_bins: 255, early_stopping: None, validation_fraction: 0.1,
            n_iter_no_change: 10, tol: 1e-7, random_state: 42,
        }
    }
}

/// 已訓練模型
#[derive(Debug, Clone)]
pub struct HgbModel {
    pub baseline: f64,
    pub trees: Vec<Tree>,
    pub do_early_stopping: bool,
    pub train_score: Vec<f64>,
    pub validation_score: Vec<f64>,
}

impl HgbModel {
    pub fn n_iter(&self) -> usize { self.trees.len() }

    pub fn raw(&self, x: &[f64]) -> f64 {
        let mut s = self.baseline;
        for t in &self.trees { s += t.predict(x); }
        s
    }

    /// predict_proba[:, 1]
    pub fn predict_proba(&self, x: &[f64]) -> f64 { expit(self.raw(x)) }
}

/// `HistGradientBoostingClassifier(**p).fit(x, y)`；x 為列（樣本）主序，y ∈ {0, 1}
pub fn fit(x: &[Vec<f64>], y: &[f64], p: &HgbParams) -> Result<HgbModel> {
    let n_all = x.len();
    if n_all == 0 || y.len() != n_all { bail!("樣本數不符"); }
    if y.iter().any(|&v| v != 0.0 && v != 1.0) { bail!("僅支援二元標籤 0/1"); }
    let nf = x[0].len();
    let mut rng = Mt19937::new(p.random_state);
    let random_seed = rng.randint_u64(u32::MAX as u64) as u32;
    let _feature_subsample_seed = rng.randint_u64(u32::MAX as u64);
    let do_es = p.early_stopping.unwrap_or(n_all > 10_000);
    let (tr_idx, va_idx): (Vec<usize>, Vec<usize>) = if do_es {
        stratified_split(y, p.validation_fraction, random_seed)
    } else {
        ((0..n_all).collect(), Vec::new())
    };
    let n = tr_idx.len();
    if n > 200_000 { bail!("樣本數 > 2e5 之分箱子抽樣未實作"); }
    let y_tr: Vec<f64> = tr_idx.iter().map(|&i| y[i]).collect();
    let y_va: Vec<f64> = va_idx.iter().map(|&i| y[i]).collect();

    // 分箱
    let thresholds: Vec<Vec<f64>> = (0..nf).map(|f| {
        let col: Vec<f64> = tr_idx.iter().map(|&i| x[i][f]).collect();
        binning_thresholds(&col, p.max_bins)
    }).collect();
    let n_bins_nm: Vec<usize> = thresholds.iter().map(|t| t.len() + 1).collect();
    let xb: Vec<Vec<u8>> = (0..nf).map(|f| tr_idx.iter().map(|&i| bin_value(x[i][f], &thresholds[f])).collect()).collect();
    let xb_va: Vec<Vec<u8>> = va_idx.iter().map(|&i| (0..nf).map(|f| bin_value(x[i][f], &thresholds[f])).collect()).collect();
    let has_missing: Vec<bool> = xb.iter().map(|c| c.iter().any(|&b| b == MISSING_BIN)).collect();

    // 初始值
    let eps = 10.0 * f64::EPSILON;
    let ym = (np_sum(&y_tr) / n as f64).clamp(eps, 1.0 - eps);
    let baseline = logit(ym);
    let mut raw = vec![baseline; n];
    let mut raw_va = vec![baseline; va_idx.len()];
    let mut model = HgbModel { baseline, trees: Vec::new(), do_early_stopping: do_es, train_score: Vec::new(), validation_score: Vec::new() };
    let should_stop = |scores: &[f64]| -> bool {
        let rp = p.n_iter_no_change + 1;
        if scores.len() < rp { return false; }
        let reference = scores[scores.len() - rp] + p.tol;
        !scores[scores.len() - rp + 1..].iter().any(|&s| s > reference)
    };
    if do_es {
        model.train_score.push(-mean_loss(&y_tr, &raw));
        model.validation_score.push(-mean_loss(&y_va, &raw_va));
    }
    let mut grad = vec![0f32; n];
    let mut hess = vec![0f32; n];
    for _ in 0..p.max_iter {
        for i in 0..n {
            let (g, h) = grad_hess(y_tr[i], raw[i]);
            grad[i] = g as f32;
            hess[i] = h as f32;
        }
        let gr = Grower {
            xb: &xb, grad: &grad, hess: &hess, n_bins_nm: &n_bins_nm, has_missing: &has_missing, p,
            nodes: Vec::new(), partition: (0..n as u32).collect(), heap: Vec::new(), n_finalized: 0,
        };
        let (nodes, partition) = gr.grow();
        for nd in nodes.iter().filter(|nd| nd.is_leaf) {
            for &s in &partition[nd.start..nd.stop] { raw[s as usize] += nd.value; }
        }
        let tree = make_tree(&nodes, &thresholds, &n_bins_nm);
        if do_es {
            for (k, xbv) in xb_va.iter().enumerate() { raw_va[k] += tree.predict_binned(xbv); }
        }
        model.trees.push(tree);
        if do_es {
            model.train_score.push(-mean_loss(&y_tr, &raw));
            model.validation_score.push(-mean_loss(&y_va, &raw_va));
            if should_stop(&model.validation_score) { break; }
        }
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/maneuver/gbdt_train_fixture.json");
        serde_json::from_str(&std::fs::read_to_string(p).expect("fixture")).unwrap()
    }

    /// 與 fixture 產生器（scripts 端 Python）相同之整數 LCG 資料
    fn gen_data(n: usize, seed: u64, nan_every: usize) -> (Vec<Vec<f64>>, Vec<f64>) {
        let mut s = seed;
        let mut next = || { s = (s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)) % (1u64 << 63); (s >> 20) % 100_000 };
        let mut x = Vec::with_capacity(n);
        let mut y = Vec::with_capacity(n);
        for i in 0..n {
            let a = next() as f64 / 1000.0;          // 連續（>255 相異值）
            let b = (next() % 7) as f64;              // 少數相異值
            let c = next() as f64 / 100.0 - 500.0;
            let mut d = (next() % 1000) as f64 / 10.0;
            if nan_every > 0 && i % nan_every == 3 { d = f64::NAN; }
            let r = next();
            let score = a / 100.0 + if b >= 4.0 { 0.3 } else { 0.0 } + if c > 0.0 { 0.2 } else { -0.1 }
                + if d.is_nan() { 0.25 } else { d / 400.0 };
            let yv = if (r as f64 / 100_000.0) < score * 0.6 { 1.0 } else { 0.0 };
            x.push(vec![a, b, c, d]);
            y.push(yv);
        }
        (x, y)
    }

    #[test]
    fn mt19937_and_split_match_numpy() {
        let fx = fixture();
        let mut r = Mt19937::new(42);
        assert_eq!(r.randint_u64(u32::MAX as u64), fx["seed42_randint"].as_u64().unwrap());
        let mut r = Mt19937::new(7);
        let perm: Vec<u64> = r.permutation(20).iter().map(|&v| v as u64).collect();
        let want: Vec<u64> = fx["perm7_20"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
        assert_eq!(perm, want);
    }

    #[test]
    fn hgb_trainer_matches_sklearn() {
        let fx = fixture();
        for case in fx["cases"].as_array().unwrap() {
            let n = case["n"].as_u64().unwrap() as usize;
            let (x, y) = gen_data(n, case["seed"].as_u64().unwrap(), case["nan_every"].as_u64().unwrap() as usize);
            let p = HgbParams {
                max_iter: case["max_iter"].as_u64().unwrap() as usize,
                learning_rate: case["learning_rate"].as_f64().unwrap(),
                random_state: 42,
                ..Default::default()
            };
            let m = fit(&x, &y, &p).unwrap();
            let name = case["name"].as_str().unwrap();
            assert_eq!(m.n_iter() as u64, case["n_iter"].as_u64().unwrap(), "{name} n_iter");
            assert_eq!(m.do_early_stopping, case["early_stopping"].as_bool().unwrap(), "{name}");
            assert!((m.baseline - case["baseline"].as_f64().unwrap()).abs() < 1e-15, "{name} baseline");
            let idx: Vec<usize> = case["probe_idx"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            let want: Vec<f64> = case["proba"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let mut worst = 0.0f64;
            for (k, &i) in idx.iter().enumerate() {
                worst = worst.max((m.predict_proba(&x[i]) - want[k]).abs());
            }
            assert!(worst <= 1e-9, "{name}: max |Δp| = {worst:e}");
        }
    }
}
