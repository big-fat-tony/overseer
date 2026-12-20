//! ultralytics' BYTETracker (bytetrack.yaml) as `model.track(..., tracker="bytetrack.yaml")` runs
//! it after each prediction: two-stage IoU association with a Kalman filter (XYAH), lapjv with a
//! cost limit, new tracks confirmed on their second frame. Ported step for step so track ids and
//! the (Kalman-smoothed) boxes match the Python's.

use super::yolo::Det;

/// bytetrack.yaml
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub track_high_thresh: f32,
    pub track_low_thresh: f32,
    pub new_track_thresh: f32,
    pub track_buffer: i64,
    pub match_thresh: f64,
    pub fuse_score: bool,
    /// a track never takes a detection whose health bar shows another team
    pub team_gate: bool,
    /// weight of the distance between the track's predicted centre and the detection's, in box
    /// heights, added to the IoU cost: through a stack, the champion moving the track's way wins
    pub motion_w: f64,
    /// a new detection with our own bar takes our lost track back (we are one champion: after a
    /// camera snap or a long overlap it is still us)
    pub team_reid: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            track_high_thresh: 0.25,
            track_low_thresh: 0.1,
            new_track_thresh: 0.25,
            track_buffer: 30,
            match_thresh: 0.8,
            fuse_score: true,
            team_gate: false,
            motion_w: 0.0,
            team_reid: false,
        }
    }
}

/// One output box: what ultralytics' Results carry after tracking.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracked {
    pub xyxy: [f32; 4],
    /// -1 when the frame had detections but no confirmed track (ultralytics then keeps the raw boxes)
    pub id: i64,
    pub conf: f32,
    pub cls: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    New,
    Tracked,
    Lost,
    Removed,
}

type M8 = [[f64; 8]; 8];

#[derive(Clone, Debug)]
struct STrack {
    tlwh: [f32; 4],
    mean: Option<[f64; 8]>,
    cov: M8,
    is_activated: bool,
    state: State,
    score: f32,
    cls: usize,
    team: Option<u8>,
    idx: usize,
    track_id: i64,
    frame_id: i64,
    start_frame: i64,
}

impl STrack {
    fn from_det(d: &Det, idx: usize) -> Self {
        // xywh2ltwh of the float32 xywh made from the xyxy box
        let (x0, y0, x1, y1) = (d.xyxy[0], d.xyxy[1], d.xyxy[2], d.xyxy[3]);
        let (w, h) = (x1 - x0, y1 - y0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        Self {
            tlwh: [cx - w / 2.0, cy - h / 2.0, w, h],
            mean: None,
            cov: [[0.0; 8]; 8],
            is_activated: false,
            state: State::New,
            score: d.conf,
            cls: d.cls,
            team: d.team,
            idx,
            track_id: 0,
            frame_id: 0,
            start_frame: 0,
        }
    }

    /// current box (top-left, size): the Kalman mean when there is one
    fn cur_tlwh(&self) -> [f64; 4] {
        match &self.mean {
            None => self.tlwh.map(|v| v as f64),
            Some(m) => {
                let w = m[2] * m[3];
                [m[0] - w / 2.0, m[1] - m[3] / 2.0, w, m[3]]
            }
        }
    }

    fn xyxy(&self) -> [f32; 4] {
        match &self.mean {
            // a detection: float32 all the way
            None => {
                let t = self.tlwh;
                [t[0], t[1], t[0] + t[2], t[1] + t[3]]
            }
            Some(_) => {
                let t = self.cur_tlwh();
                [
                    t[0] as f32,
                    t[1] as f32,
                    (t[0] + t[2]) as f32,
                    (t[1] + t[3]) as f32,
                ]
            }
        }
    }

    /// tlwh_to_xyah on the detection's float32 box
    fn det_xyah(&self) -> [f64; 4] {
        let t = self.tlwh;
        let cx = t[0] + t[2] / 2.0;
        let cy = t[1] + t[3] / 2.0;
        [cx as f64, cy as f64, (t[2] / t[3]) as f64, t[3] as f64]
    }

    fn end_frame(&self) -> i64 {
        self.frame_id
    }
}

// --- Kalman filter (KalmanFilterXYAH) ------------------------------------------------------------

const POS_W: f64 = 1.0 / 20.0;
const VEL_W: f64 = 1.0 / 160.0;

fn initiate(m: [f64; 4]) -> ([f64; 8], M8) {
    let mean = [m[0], m[1], m[2], m[3], 0.0, 0.0, 0.0, 0.0];
    let std = [
        2.0 * POS_W * m[3],
        2.0 * POS_W * m[3],
        0.01,
        2.0 * POS_W * m[3],
        10.0 * VEL_W * m[3],
        10.0 * VEL_W * m[3],
        1e-5,
        10.0 * VEL_W * m[3],
    ];
    let mut cov = [[0.0; 8]; 8];
    for i in 0..8 {
        cov[i][i] = std[i] * std[i];
    }
    (mean, cov)
}

fn predict(mean: &mut [f64; 8], cov: &mut M8) {
    let h = mean[3];
    let std = [
        POS_W * h,
        POS_W * h,
        0.01,
        POS_W * h,
        VEL_W * h,
        VEL_W * h,
        1e-5,
        VEL_W * h,
    ];
    // mean = F mean (F = I with dt on the velocity block)
    for i in 0..4 {
        mean[i] += mean[i + 4];
    }
    // cov = F cov F^T + Q
    let mut fc = *cov;
    for i in 0..4 {
        for j in 0..8 {
            fc[i][j] += cov[i + 4][j];
        }
    }
    let mut out = fc;
    for i in 0..8 {
        for j in 0..4 {
            out[i][j] += fc[i][j + 4];
        }
    }
    for i in 0..8 {
        out[i][i] += std[i] * std[i];
    }
    *cov = out;
}

fn update(mean: &mut [f64; 8], cov: &mut M8, z: [f64; 4]) {
    let h = mean[3];
    let std = [POS_W * h, POS_W * h, 0.1, POS_W * h];
    // projected covariance S (4x4)
    let mut s = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            s[i][j] = cov[i][j];
        }
        s[i][i] += std[i] * std[i];
    }
    // K = P[:, :4] S^-1 (8x4)
    let si = inv4(&s);
    let mut k = [[0.0; 4]; 8];
    for i in 0..8 {
        for j in 0..4 {
            k[i][j] = (0..4).map(|l| cov[i][l] * si[l][j]).sum();
        }
    }
    let innov: Vec<f64> = (0..4).map(|i| z[i] - mean[i]).collect();
    for i in 0..8 {
        mean[i] += (0..4).map(|j| k[i][j] * innov[j]).sum::<f64>();
    }
    // P - K S K^T, then symmetrised
    let mut ks = [[0.0; 4]; 8];
    for i in 0..8 {
        for j in 0..4 {
            ks[i][j] = (0..4).map(|l| k[i][l] * s[l][j]).sum();
        }
    }
    let mut out = *cov;
    for i in 0..8 {
        for j in 0..8 {
            out[i][j] -= (0..4).map(|l| ks[i][l] * k[j][l]).sum::<f64>();
        }
    }
    for i in 0..8 {
        for j in 0..8 {
            cov[i][j] = (out[i][j] + out[j][i]) / 2.0;
        }
    }
}

/// inverse of a 4x4 (Gauss-Jordan with partial pivoting; S is symmetric positive definite)
fn inv4(m: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut a = [[0.0; 8]; 4];
    for i in 0..4 {
        for j in 0..4 {
            a[i][j] = m[i][j];
        }
        a[i][4 + i] = 1.0;
    }
    for c in 0..4 {
        let p = (c..4)
            .max_by(|&x, &y| a[x][c].abs().partial_cmp(&a[y][c].abs()).unwrap())
            .unwrap();
        a.swap(c, p);
        let d = a[c][c];
        for v in a[c].iter_mut() {
            *v /= d;
        }
        for r in 0..4 {
            if r != c {
                let f = a[r][c];
                for j in 0..8 {
                    a[r][j] -= f * a[c][j];
                }
            }
        }
    }
    let mut out = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = a[i][4 + j];
        }
    }
    out
}

// --- matching ------------------------------------------------------------------------------------

/// bbox_ioa(iou=True) in float32, eps 1e-7: 1 - IoU
fn iou_distance(a: &[[f32; 4]], b: &[[f32; 4]]) -> Vec<Vec<f64>> {
    a.iter()
        .map(|p| {
            b.iter()
                .map(|q| {
                    let iw = (p[2].min(q[2]) - p[0].max(q[0])).max(0.0);
                    let ih = (p[3].min(q[3]) - p[1].max(q[1])).max(0.0);
                    let inter = iw * ih;
                    let area =
                        (q[2] - q[0]) * (q[3] - q[1]) + (p[2] - p[0]) * (p[3] - p[1]) - inter;
                    1.0 - (inter / (area + 1e-7)) as f64
                })
                .collect()
        })
        .collect()
}

fn fuse_score(cost: &mut [Vec<f64>], scores: &[f32]) {
    for row in cost.iter_mut() {
        for (c, s) in row.iter_mut().zip(scores) {
            *c = 1.0 - (1.0 - *c) * *s as f64;
        }
    }
}

/// lap.lapjv(cost, extend_cost=True, cost_limit=thresh): (matches, unmatched rows, unmatched cols)
#[allow(clippy::type_complexity)]
fn linear_assignment(
    cost: &[Vec<f64>],
    rows: usize,
    cols: usize,
    thresh: f64,
) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    if rows == 0 || cols == 0 {
        return (Vec::new(), (0..rows).collect(), (0..cols).collect());
    }
    let n = rows + cols;
    let mut c = vec![vec![thresh / 2.0; n]; n];
    for row in c.iter_mut().skip(rows) {
        for v in row.iter_mut().skip(cols) {
            *v = 0.0;
        }
    }
    for i in 0..rows {
        c[i][..cols].copy_from_slice(&cost[i][..cols]);
    }
    let x = hungarian(&c);
    let mut matches = Vec::new();
    let mut ua = Vec::new();
    let mut col_used = vec![false; cols];
    for (i, &j) in x.iter().enumerate().take(rows) {
        if j < cols {
            matches.push((i, j));
            col_used[j] = true;
        } else {
            ua.push(i);
        }
    }
    let ub = (0..cols).filter(|&j| !col_used[j]).collect();
    (matches, ua, ub)
}

/// Minimum-cost assignment on a square matrix (shortest augmenting paths with potentials);
/// returns the column of each row.
fn hungarian(c: &[Vec<f64>]) -> Vec<usize> {
    let n = c.len();
    let inf = f64::INFINITY;
    let mut u = vec![0.0; n + 1];
    let mut v = vec![0.0; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let cur = c[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut col = vec![0usize; n];
    for j in 1..=n {
        if p[j] > 0 {
            col[p[j] - 1] = j - 1;
        }
    }
    col
}

// --- the tracker ---------------------------------------------------------------------------------

pub struct ByteTracker {
    s: Settings,
    arena: Vec<STrack>,
    tracked: Vec<usize>,
    lost: Vec<usize>,
    frame_id: i64,
    next_id: i64,
}

impl ByteTracker {
    pub fn new(s: Settings) -> Self {
        Self {
            s,
            arena: Vec::new(),
            tracked: Vec::new(),
            lost: Vec::new(),
            frame_id: 0,
            next_id: 1,
        }
    }

    fn xyxys(&self, ids: &[usize]) -> Vec<[f32; 4]> {
        ids.iter().map(|&i| self.arena[i].xyxy()).collect()
    }

    fn dists(&self, tracks: &[usize], dets: &[usize]) -> Vec<Vec<f64>> {
        let mut d = iou_distance(&self.xyxys(tracks), &self.xyxys(dets));
        if self.s.fuse_score {
            let scores: Vec<f32> = dets.iter().map(|&i| self.arena[i].score).collect();
            fuse_score(&mut d, &scores);
        }
        self.gate(&mut d, tracks, dets);
        d
    }

    /// The team gate and the motion term on a cost matrix (tracks x detections).
    fn gate(&self, d: &mut [Vec<f64>], tracks: &[usize], dets: &[usize]) {
        let centre = |b: [f32; 4]| (((b[0] + b[2]) / 2.0) as f64, ((b[1] + b[3]) / 2.0) as f64);
        for (r, &ti) in tracks.iter().enumerate() {
            let t = &self.arena[ti];
            let tb = t.xyxy();
            let (tx, ty) = centre(tb);
            let h = ((tb[3] - tb[1]) as f64).max(1.0);
            for (c, &di) in dets.iter().enumerate() {
                let q = &self.arena[di];
                if self.s.team_gate {
                    if let (Some(a), Some(b)) = (t.team, q.team) {
                        if a != b {
                            d[r][c] = 1.0;
                            continue;
                        }
                    }
                }
                if self.s.motion_w > 0.0 {
                    let (qx, qy) = centre(q.xyxy());
                    let m = ((tx - qx).powi(2) + (ty - qy).powi(2)).sqrt() / h;
                    d[r][c] = (d[r][c] + self.s.motion_w * m).min(1.0);
                }
            }
        }
    }

    fn activate(&mut self, i: usize) {
        let id = self.next_id;
        self.next_id += 1;
        let frame = self.frame_id;
        let t = &mut self.arena[i];
        t.track_id = id;
        let (m, c) = initiate(t.det_xyah());
        t.mean = Some(m);
        t.cov = c;
        t.state = State::Tracked;
        if frame == 1 {
            t.is_activated = true;
        }
        t.frame_id = frame;
        t.start_frame = frame;
    }

    /// update (tracked) or re_activate (lost): the same except the tracklet counter
    fn apply(&mut self, ti: usize, di: usize) -> bool {
        let det = self.arena[di].clone();
        let frame = self.frame_id;
        let t = &mut self.arena[ti];
        let was_tracked = t.state == State::Tracked;
        let (mut m, mut c) = (t.mean.expect("a track has a mean"), t.cov);
        update(&mut m, &mut c, det.det_xyah());
        t.mean = Some(m);
        t.cov = c;
        t.state = State::Tracked;
        t.is_activated = true;
        t.frame_id = frame;
        t.score = det.score;
        t.cls = det.cls;
        if det.team.is_some() {
            t.team = det.team;
        }
        t.idx = det.idx;
        was_tracked
    }

    /// The camera moved: everything on screen shifted by (dx, dy) px since the last frame.
    pub fn shift(&mut self, dx: f64, dy: f64) {
        for &i in self.tracked.iter().chain(&self.lost) {
            if let Some(m) = self.arena[i].mean.as_mut() {
                m[0] += dx;
                m[1] += dy;
            }
        }
    }

    /// One frame's detections -> the confirmed tracks (ultralytics' Results after tracking).
    pub fn update(&mut self, dets: &[Det]) -> Vec<Tracked> {
        self.frame_id += 1;
        let s = self.s;
        let mut activated: Vec<usize> = Vec::new();
        let mut refind: Vec<usize> = Vec::new();
        let mut lost_now: Vec<usize> = Vec::new();
        let mut removed_now: Vec<usize> = Vec::new();

        let valid = |d: &Det| d.xyxy[2] - d.xyxy[0] > 0.0 && d.xyxy[3] - d.xyxy[1] > 0.0;
        let mut high = Vec::new();
        let mut low = Vec::new();
        for (i, d) in dets.iter().enumerate() {
            if !valid(d) {
                continue;
            }
            if d.conf >= s.track_high_thresh {
                self.arena.push(STrack::from_det(d, i));
                high.push(self.arena.len() - 1);
            } else if d.conf > s.track_low_thresh {
                self.arena.push(STrack::from_det(d, i));
                low.push(self.arena.len() - 1);
            }
        }
        let (unconfirmed, tracked): (Vec<usize>, Vec<usize>) = self
            .tracked
            .iter()
            .partition(|&&i| !self.arena[i].is_activated);
        let pool = joint(&self.arena, &tracked, &self.lost);
        for &i in &pool {
            let t = &mut self.arena[i];
            let mut m = t.mean.expect("pooled tracks have a mean");
            if t.state != State::Tracked {
                m[7] = 0.0;
            }
            predict(&mut m, &mut t.cov);
            t.mean = Some(m);
        }

        // first association: high-score detections with every pooled track
        let d = self.dists(&pool, &high);
        let (matches, u_track, u_det) =
            linear_assignment(&d, pool.len(), high.len(), s.match_thresh);
        for (it, id) in matches {
            let (ti, di) = (pool[it], high[id]);
            if self.apply(ti, di) {
                activated.push(ti);
            } else {
                refind.push(ti);
            }
        }
        // second association: the remaining tracked ones with the low-score detections
        let r_tracked: Vec<usize> = u_track
            .iter()
            .map(|&i| pool[i])
            .filter(|&i| self.arena[i].state == State::Tracked)
            .collect();
        let u_track2: Vec<usize> = if !r_tracked.is_empty() && !low.is_empty() {
            let mut d = iou_distance(&self.xyxys(&r_tracked), &self.xyxys(&low));
            self.gate(&mut d, &r_tracked, &low);
            let (m2, ut, _) = linear_assignment(&d, r_tracked.len(), low.len(), 0.5);
            for (it, id) in m2 {
                let (ti, di) = (r_tracked[it], low[id]);
                if self.apply(ti, di) {
                    activated.push(ti);
                } else {
                    refind.push(ti);
                }
            }
            ut
        } else {
            (0..r_tracked.len()).collect()
        };
        for it in u_track2 {
            let ti = r_tracked[it];
            self.arena[ti].state = State::Lost;
            lost_now.push(ti);
        }
        // unconfirmed tracks with the unmatched high detections
        let rest: Vec<usize> = u_det.iter().map(|&i| high[i]).collect();
        let u_det2: Vec<usize> = if unconfirmed.is_empty() {
            (0..rest.len()).collect()
        } else {
            let d = self.dists(&unconfirmed, &rest);
            let (m3, uu, ud) = linear_assignment(&d, unconfirmed.len(), rest.len(), 0.7);
            for (it, id) in m3 {
                let ti = unconfirmed[it];
                self.apply(ti, rest[id]);
                activated.push(ti);
            }
            for it in uu {
                let ti = unconfirmed[it];
                self.arena[ti].state = State::Removed;
                removed_now.push(ti);
            }
            ud
        };
        // new tracks (or, with team re-identification, a lost track of the same team taken back)
        for inew in u_det2 {
            let di = rest[inew];
            if self.arena[di].score < s.new_track_thresh {
                continue;
            }
            if s.team_reid {
                if let Some(team) = self.arena[di].team {
                    let cands: Vec<usize> = self
                        .lost
                        .iter()
                        .copied()
                        .filter(|&li| {
                            self.arena[li].state == State::Lost
                                && self.arena[li].team == Some(team)
                                && !refind.contains(&li)
                        })
                        .collect();
                    let on_screen = self.tracked.iter().chain(&activated).any(|&ti| {
                        self.arena[ti].state == State::Tracked && self.arena[ti].team == Some(team)
                    });
                    // only for us, who can't be anyone else: one lost track, none on screen
                    if team == 0 && cands.len() == 1 && !on_screen {
                        let li = cands[0];
                        self.apply(li, di);
                        refind.push(li);
                        continue;
                    }
                }
            }
            self.activate(di);
            activated.push(di);
        }
        // stale lost tracks
        for &li in &self.lost {
            if self.frame_id - self.arena[li].end_frame() > s.track_buffer {
                self.arena[li].state = State::Removed;
                removed_now.push(li);
            }
        }
        // merge_track_pools
        let mut tracked: Vec<usize> = self
            .tracked
            .iter()
            .copied()
            .filter(|&i| self.arena[i].state == State::Tracked)
            .collect();
        tracked = joint(&self.arena, &tracked, &activated);
        tracked = joint(&self.arena, &tracked, &refind);
        let mut lost = sub(&self.arena, &self.lost, &tracked);
        lost.extend(lost_now);
        let lost = sub(&self.arena, &lost, &removed_now);
        let (tracked, lost) = remove_duplicates(&self.arena, tracked, lost);
        self.tracked = tracked;
        self.lost = lost;
        self.compact();

        let out: Vec<Tracked> = self
            .tracked
            .iter()
            .map(|&i| &self.arena[i])
            .filter(|t| t.is_activated)
            .map(|t| Tracked {
                xyxy: t.xyxy(),
                id: t.track_id,
                conf: t.score,
                cls: t.cls,
            })
            .collect();
        if out.is_empty() {
            // ultralytics keeps the raw detections (without ids) when no track is confirmed
            return dets
                .iter()
                .map(|d| Tracked {
                    xyxy: d.xyxy,
                    id: -1,
                    conf: d.conf,
                    cls: d.cls,
                })
                .collect();
        }
        out
    }

    /// Drops tracks no list refers to any more (removed ones are only kept by ultralytics for
    /// its own bookkeeping, never looked at again).
    fn compact(&mut self) {
        let keep: Vec<usize> = self.tracked.iter().chain(&self.lost).copied().collect();
        let mut map = std::collections::HashMap::new();
        let mut arena = Vec::with_capacity(keep.len());
        for &i in &keep {
            map.entry(i).or_insert_with(|| {
                arena.push(self.arena[i].clone());
                arena.len() - 1
            });
        }
        self.tracked = self.tracked.iter().map(|i| map[i]).collect();
        self.lost = self.lost.iter().map(|i| map[i]).collect();
        self.arena = arena;
    }
}

fn joint(arena: &[STrack], a: &[usize], b: &[usize]) -> Vec<usize> {
    let ids: std::collections::HashSet<i64> = a.iter().map(|&i| arena[i].track_id).collect();
    let mut out = a.to_vec();
    out.extend(
        b.iter()
            .copied()
            .filter(|&i| !ids.contains(&arena[i].track_id)),
    );
    out
}

fn sub(arena: &[STrack], a: &[usize], b: &[usize]) -> Vec<usize> {
    let ids: std::collections::HashSet<i64> = b.iter().map(|&i| arena[i].track_id).collect();
    a.iter()
        .copied()
        .filter(|&i| !ids.contains(&arena[i].track_id))
        .collect()
}

fn remove_duplicates(arena: &[STrack], a: Vec<usize>, b: Vec<usize>) -> (Vec<usize>, Vec<usize>) {
    let xa: Vec<[f32; 4]> = a.iter().map(|&i| arena[i].xyxy()).collect();
    let xb: Vec<[f32; 4]> = b.iter().map(|&i| arena[i].xyxy()).collect();
    let d = iou_distance(&xa, &xb);
    let mut dupa = std::collections::HashSet::new();
    let mut dupb = std::collections::HashSet::new();
    for (p, row) in d.iter().enumerate() {
        for (q, &v) in row.iter().enumerate() {
            if v < 0.15 {
                let tp = arena[a[p]].frame_id - arena[a[p]].start_frame;
                let tq = arena[b[q]].frame_id - arena[b[q]].start_frame;
                if tp > tq {
                    dupb.insert(q);
                } else {
                    dupa.insert(p);
                }
            }
        }
    }
    let ra = a
        .iter()
        .enumerate()
        .filter(|(i, _)| !dupa.contains(i))
        .map(|(_, &t)| t)
        .collect();
    let rb = b
        .iter()
        .enumerate()
        .filter(|(i, _)| !dupb.contains(i))
        .map(|(_, &t)| t)
        .collect();
    (ra, rb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x: f32, conf: f32) -> Det {
        Det {
            xyxy: [x, 100.0, x + 60.0, 220.0],
            conf,
            cls: 2,
            team: None,
        }
    }

    #[test]
    fn the_first_frame_confirms_and_ids_carry_over() {
        let mut t = ByteTracker::new(Settings::default());
        let a = t.update(&[det(100.0, 0.9), det(400.0, 0.8)]);
        assert_eq!(a.iter().map(|x| x.id).collect::<Vec<_>>(), vec![1, 2]);
        let b = t.update(&[det(404.0, 0.8), det(103.0, 0.9)]);
        let mut ids: Vec<(i64, f32)> = b.iter().map(|x| (x.id, x.xyxy[0])).collect();
        ids.sort_by_key(|x| x.0);
        assert_eq!(ids.len(), 2);
        assert!(
            (ids[0].1 - 103.0).abs() < 3.0 && (ids[1].1 - 404.0).abs() < 3.0,
            "{ids:?}"
        );
    }

    fn timed() -> Settings {
        Settings {
            team_gate: true,
            team_reid: true,
            ..Settings::default()
        }
    }

    fn teamed(x: f32, team: u8) -> Det {
        Det {
            team: Some(team),
            ..det(x, 0.9)
        }
    }

    fn id_at(out: &[Tracked], x: f32, y: f32) -> i64 {
        out.iter()
            .min_by(|a, b| {
                let d = |t: &Tracked| (t.xyxy[0] - x).abs() + (t.xyxy[1] - y).abs();
                d(a).total_cmp(&d(b))
            })
            .map(|b| b.id)
            .expect("a box")
    }

    fn at(x: f32, y: f32, team: u8) -> Det {
        Det {
            xyxy: [x, y, x + 60.0, y + 120.0],
            ..teamed(x, team)
        }
    }

    #[test]
    fn two_champions_crossing_keep_their_tracks_by_team() {
        let mut t = ByteTracker::new(timed());
        // an ally walking right and an enemy walking left through each other
        let mut ally = 0;
        let mut enemy = 0;
        for k in 0..12 {
            let (xa, xe) = (100.0 + 10.0 * k as f32, 220.0 - 10.0 * k as f32);
            // a little apart in height, so each box can be told apart in the output
            let out = t.update(&[at(xa, 100.0, 1), at(xe, 110.0, 2)]);
            let ids = (id_at(&out, xa, 100.0), id_at(&out, xe, 110.0));
            if k == 0 {
                (ally, enemy) = ids;
            } else {
                assert_eq!(ids, (ally, enemy), "frame {k}");
            }
        }
    }

    #[test]
    fn a_camera_pan_moves_the_tracks_with_it() {
        let mut t = ByteTracker::new(timed());
        let a = t.update(&[teamed(100.0, 2)]);
        // the camera snaps: the champion is 150 px further right on screen, no overlap
        t.shift(150.0, 0.0);
        let b = t.update(&[teamed(250.0, 2)]);
        assert_eq!(a[0].id, b[0].id);
    }

    #[test]
    fn our_champion_takes_its_track_back_after_a_jump() {
        let mut t = ByteTracker::new(timed());
        let a = t.update(&[teamed(100.0, 0)]);
        t.update(&[]);
        // seen again far away (a flash or a camera snap the pan missed)
        let b = t.update(&[teamed(900.0, 0)]);
        assert_eq!(b.len(), 1);
        assert_eq!(a[0].id, b[0].id);
    }

    #[test]
    fn a_new_box_after_the_first_frame_waits_a_frame() {
        let mut t = ByteTracker::new(Settings::default());
        t.update(&[det(100.0, 0.9)]);
        let b = t.update(&[det(100.0, 0.9), det(600.0, 0.9)]);
        assert_eq!(b.len(), 1);
        let c = t.update(&[det(100.0, 0.9), det(600.0, 0.9)]);
        assert_eq!(c.iter().map(|x| x.id).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn no_confirmed_track_keeps_the_raw_boxes() {
        let mut t = ByteTracker::new(Settings::default());
        t.update(&[]);
        let b = t.update(&[det(100.0, 0.9)]);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].id, -1);
    }

    #[test]
    fn hungarian_finds_the_cheapest_pairing() {
        let c = vec![
            vec![4.0, 1.0, 3.0],
            vec![2.0, 0.0, 5.0],
            vec![3.0, 2.0, 2.0],
        ];
        let x = hungarian(&c);
        let total: f64 = x.iter().enumerate().map(|(i, &j)| c[i][j]).sum();
        assert_eq!(total, 5.0);
    }
}
