// Louder than 100%, per song. Songs are already recorded near the maximum, so a plain limiter took most of the boost away (300% = +2.8 dB).
// Now: gain, a little presence, then a soft curve that rounds the peaks (300% = about +7 dB on the same song).
// At 100% on every song nothing is touched at all. Choices are kept in this browser only.
(() => {
  if (window.__daniBoost) return; window.__daniBoost = true;
  const KEY = 'daniBoost', STEPS = [100, 125, 150, 200, 300];
  let db; try { db = JSON.parse(localStorage.getItem(KEY)) || {}; } catch { db = {}; }
  db.songs = db.songs || {}; db.all = db.all || 100;
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(db)); } catch {} };
  const video = () => document.querySelector('#movie_player video, ytmusic-player video, video');
  const song = () => { try { const d = document.querySelector('#movie_player').getVideoData(); if (d && d.video_id) return { id: d.video_id, name: d.title || '' }; } catch {} const v = new URL(location.href).searchParams.get('v'); return v ? { id: v, name: '' } : null; };
  const want = () => { const s = song(); return s && db.songs[s.id] ? db.songs[s.id] : db.all; };

  let ctx, gain, tone, limit; const wired = new WeakMap(); let shown = 0;
  // Only takes over the sound once the browser allows it to run, otherwise the page would go silent.
  async function apply() {
    const v = video(), w = want(); if (v) {
      if (w !== 100 && !wired.has(v)) {
        ctx = ctx || new AudioContext({ latencyHint: 'playback' });
        if (ctx.state !== 'running') { try { await Promise.race([ctx.resume(), new Promise(r => setTimeout(r, 300))]); } catch {} }
        if (ctx.state === 'running' && !wired.has(v)) {
          if (!gain) { gain = ctx.createGain(); tone = ctx.createBiquadFilter(); tone.type = 'peaking'; tone.frequency.value = 3000; tone.Q.value = 0.7; const pre = ctx.createGain(); pre.gain.value = 1 / RANGE; limit = ctx.createWaveShaper(); limit.curve = curve(); limit.oversample = '4x'; tone.connect(pre); pre.connect(limit); gain.connect(tone); }
          const src = ctx.createMediaElementSource(v); src.connect(gain); wired.set(v, src);
        }
      }
      if (wired.has(v)) { if (ctx.state === 'suspended') ctx.resume(); gain.gain.setTargetAtTime(w / 100, ctx.currentTime, 0.04); tone.gain.setTargetAtTime(Math.max(0, Math.min(4, (w - 100) / 50)), ctx.currentTime, 0.04); route(w !== 100); }
    }
    paint();
  }
  // straight up to half volume, then bends softly and never passes 0.97
  const RANGE = 4; function curve() { const n = 8193, a = new Float32Array(n), k = 0.5, top = 0.97 - k; for (let i = 0; i < n; i++) { const x = (i / (n - 1) * 2 - 1) * RANGE, m = Math.abs(x); a[i] = Math.sign(x) * (m <= k ? m : k + top * Math.tanh((m - k) / top)); } return a; }
  let limited = null;
  function route(on) { if (limited === on) return; limited = on; try { gain.disconnect(); limit.disconnect(); } catch {} if (on) { gain.connect(tone); limit.connect(ctx.destination); } else gain.connect(ctx.destination); }

  const el = (t, css, txt) => { const e = document.createElement(t); e.style.cssText = css; if (txt) e.textContent = txt; return e; };
  const box = el('div', 'position:fixed;right:18px;bottom:92px;z-index:2147483000;font:600 13px "Segoe UI Variable Text","Segoe UI",sans-serif;color:#fff;user-select:none');
  const root = box.attachShadow({ mode: 'open' });
  const pill = el('div', 'padding:9px 14px;border-radius:18px;background:rgba(22,28,54,.94);border:1px solid rgba(255,255,255,.16);cursor:pointer;box-shadow:0 6px 20px rgba(0,0,0,.35);text-align:center;color:#fff');
  const panel = el('div', 'display:none;margin-bottom:8px;padding:14px;border-radius:18px;width:236px;background:rgba(22,28,54,.97);border:1px solid rgba(255,255,255,.16);box-shadow:0 10px 30px rgba(0,0,0,.45);color:#fff');
  const title = el('div', 'margin-bottom:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis'); const row = el('div', 'display:flex;gap:5px');
  const buttons = STEPS.map(p => { const b = el('div', 'flex:1;padding:8px 0;border-radius:11px;text-align:center;cursor:pointer;font-size:12px', String(p)); b.onclick = () => { const s = song(); if (every) { db.all = p; } else if (s) { if (p === db.all) delete db.songs[s.id]; else db.songs[s.id] = p; } save(); apply(); }; row.append(b); return b; });
  let every = false; const mode = el('div', 'margin-top:11px;font-weight:400;font-size:12px;cursor:pointer;opacity:.8'); mode.onclick = () => { every = !every; paint(); };
  panel.append(title, row, mode); root.append(panel, pill);
  pill.onclick = () => { panel.style.display = panel.style.display === 'none' ? 'block' : 'none'; paint(); };
  // the wheel over the pill goes through the steps
  box.addEventListener('wheel', e => { e.preventDefault(); const i = STEPS.indexOf(want()), n = Math.max(0, Math.min(STEPS.length - 1, (i < 0 ? 0 : i) + (e.deltaY < 0 ? 1 : -1))); buttons[n].onclick(); }, { passive: false });
  function paint() {
    const s = song(), w = want(); box.style.display = s && !document.fullscreenElement ? 'block' : 'none'; pill.textContent = 'Volume ' + w + '%'; pill.style.background = w > 100 ? 'rgba(86,108,230,.96)' : 'rgba(22,28,54,.94)';
    title.textContent = every ? 'All songs' : (s && s.name) || 'This song'; const on = every ? db.all : w; buttons.forEach((b, i) => { b.style.background = STEPS[i] === on ? '#6c86f5' : 'rgba(255,255,255,.09)'; }); mode.textContent = every ? 'For all songs. Click: only this one' : 'Only for this song. Click: for all';
  }
  const start = () => { (document.body || document.documentElement).append(box); apply(); }; start();
  let was = ''; setInterval(() => { const s = song(), id = (s ? s.id + s.name : '') + want() + !!document.fullscreenElement; const v = video(); if (id !== was || (v && want() !== 100 && !wired.has(v))) { was = id; if (!box.isConnected) document.body.append(box); apply(); } }, 700);
  for (const e of ['pointerdown', 'keydown']) addEventListener(e, () => { if (want() !== 100) apply(); }, true);
  window.__daniBoostState = () => ({ want: want(), gain: gain && gain.gain.value, state: ctx && ctx.state, wired: !!(video() && wired.has(video())), out: () => ({ ctx, limit, gain }) });
})();
