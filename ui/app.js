/* QuotaBar UI — Persian RTL corner bar.
 * Talks to the Rust core through the Tauri global (`window.__TAURI__`):
 *   invoke('get_snapshot' | 'set_expanded' | 'refresh' | 'quit')
 *   listen('snapshot' | 'expanded-changed')
 * All provider strings are rendered with textContent; the only innerHTML use is for the
 * static icon constants below.
 */
(() => {
  'use strict';

  const PANEL_MIN = 160;
  const PANEL_MAX = 640;
  const PANEL_DEFAULT = 420;

  let invoke = null;
  let listen = null;

  const state = {
    providers: [],
    expanded: false,
    refreshing: false,
    refreshTimer: 0,
    fitTimer: 0,
  };

  const pill = document.getElementById('pill');
  const panel = document.getElementById('panel');
  const list = document.getElementById('list');
  const updatedEl = document.getElementById('updated');
  const refreshBtn = document.getElementById('refreshBtn');
  const collapseBtn = document.getElementById('collapseBtn');

  // ------------------------------------------------------------------
  // Small helpers
  // ------------------------------------------------------------------

  const FA = ['۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹'];

  function fa(n) {
    return String(n).replace(/[0-9]/g, (d) => FA[+d]);
  }

  function nowSec() {
    return Math.floor(Date.now() / 1000);
  }

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  // rAF can be paused while the unfocused corner window is being resized by the WM, so every
  // frame wait has a timeout fallback: the expand/collapse flow must never hang.
  function nextFrame() {
    return new Promise((resolve) => {
      let done = false;
      const finish = () => {
        if (!done) {
          done = true;
          resolve();
        }
      };
      requestAnimationFrame(finish);
      setTimeout(finish, 70);
    });
  }

  async function nextFrames(n) {
    for (let i = 0; i < n; i++) await nextFrame();
  }

  // Static trusted SVG icons (never built from provider data).
  const ICONS = {
    lock:
      '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3.2" y="7" width="9.6" height="6.6" rx="1.6"/><path d="M5.4 7V5.2a2.6 2.6 0 0 1 5.2 0V7"/></svg>',
    info:
      '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6.2"/><path d="M8 7.2v4"/><circle cx="8" cy="4.9" r="0.7" fill="currentColor" stroke="none"/></svg>',
    alert:
      '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.2 14.2 13H1.8L8 2.2Z"/><path d="M8 6.4v3.2"/><circle cx="8" cy="11.3" r="0.7" fill="currentColor" stroke="none"/></svg>',
    clock:
      '<svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8.4" r="5.4"/><path d="M8 5.4v3.2l2 1.2"/></svg>',
  };

  function iconEl(name, cls) {
    const span = el('span', 'ico' + (cls ? ' ' + cls : ''));
    span.setAttribute('aria-hidden', 'true');
    span.innerHTML = ICONS[name] || '';
    return span;
  }

  // ------------------------------------------------------------------
  // Formatting
  // ------------------------------------------------------------------

  function remainingOf(win) {
    if (win.used === null || win.used === undefined) return null;
    const used = Number(win.used);
    if (!Number.isFinite(used)) return null;
    const rem = Math.round((1 - Math.min(1, Math.max(0, used))) * 100);
    return Math.min(100, Math.max(0, rem));
  }

  function levelOf(rem) {
    return rem >= 50 ? 'high' : rem >= 20 ? 'mid' : 'low';
  }

  function resetText(resetsAt, now) {
    const diff = resetsAt - now;
    if (diff <= 0) return 'به‌زودی بازنشانی می‌شود';
    const d = Math.floor(diff / 86400);
    const h = Math.floor((diff % 86400) / 3600);
    const m = Math.floor((diff % 3600) / 60);
    if (d > 0) return `بازنشانی تا ${fa(d)} روز و ${fa(h)} ساعت`;
    if (h > 0) return `بازنشانی تا ${fa(h)} ساعت و ${fa(m)} دقیقه`;
    if (m > 0) return `بازنشانی تا ${fa(m)} دقیقه`;
    return 'بازنشانی تا کمتر از یک دقیقه';
  }

  function relTime(ts, now) {
    const diff = Math.max(0, now - ts);
    if (diff < 45) return 'همین الان';
    const m = Math.floor(diff / 60);
    if (m < 60) return `${fa(m)} دقیقه پیش`;
    const h = Math.floor(m / 60);
    if (h < 24) return `${fa(h)} ساعت پیش`;
    return `${fa(Math.floor(h / 24))} روز پیش`;
  }

  // ------------------------------------------------------------------
  // Status labels
  // ------------------------------------------------------------------

  const FIDELITY = { official: 'رسمی', derived: 'استنتاجی', local: 'محلی' };

  function badgeInfo(p) {
    switch (p.status) {
      case 'ok':
        return {
          cls: 'ok',
          label: FIDELITY[p.fidelity] || 'رسمی',
          title: p.fidelity === 'official' ? 'داده از سرویس رسمی خود ایجنت' : 'داده از منبع محلی',
        };
      case 'stale':
        return {
          cls: 'stale',
          label: 'کهنه',
          title: 'آخرین دادهٔ موجود؛ ممکن است قدیمی باشد',
        };
      case 'needs_auth':
        return { cls: 'auth', label: 'نیاز به ورود', title: 'برای دریافت سهمیه باید وارد شوید' };
      case 'unavailable':
        return {
          cls: 'none',
          label: 'بدون سهمیه',
          title: 'سهمیهٔ ۵ساعته/هفتگی برای این ایجنت در دسترس نیست',
        };
      case 'error':
        return { cls: 'err', label: 'خطا', title: 'آخرین تلاش برای خواندن سهمیه ناموفق بود' };
      default:
        return { cls: 'wait', label: 'در حال بررسی…', title: 'در حال خواندن سهمیه' };
    }
  }

  // ------------------------------------------------------------------
  // Rendering
  // ------------------------------------------------------------------

  function isLoading() {
    return state.refreshing || state.providers.some((p) => p.status === 'loading');
  }

  function renderUpdated() {
    const busy = isLoading();
    refreshBtn.classList.toggle('spinning', busy);
    if (busy) {
      updatedEl.textContent = 'در حال خواندن سهمیه‌ها…';
      return;
    }
    let latest = 0;
    for (const p of state.providers) {
      if (p.updatedAt > latest) latest = p.updatedAt;
    }
    updatedEl.textContent = latest ? `به‌روزرسانی: ${relTime(latest, nowSec())}` : '';
  }

  function skeleton() {
    const wrap = el('div', 'skel');
    wrap.append(el('div', 'skel-line short'));
    wrap.append(el('div', 'skel-line'));
    return wrap;
  }

  function renderState(status, text) {
    const wrap = el('div', 'state state-' + (status === 'needs_auth' ? 'auth' : status === 'error' ? 'err' : 'none'));
    const name = status === 'needs_auth' ? 'lock' : status === 'error' ? 'alert' : 'info';
    wrap.append(iconEl(name, 'state-ico'));
    wrap.append(el('div', 'state-text', text));
    return wrap;
  }

  function renderWindow(w) {
    const row = el('div', 'win');
    const rem = remainingOf(w);
    const top = el('div', 'win-top');
    top.append(el('span', 'win-label', w.label || w.id));

    if (rem !== null) {
      const lvl = levelOf(rem);
      const pct = el('span', 'win-pct ' + lvl);
      pct.append(document.createTextNode(fa(rem) + '٪'));
      pct.append(el('small', null, 'باقی‌مانده'));
      pct.title = `${fa(100 - rem)}٪ از این پنجره مصرف شده`;
      top.append(pct);
    }
    row.append(top);

    if (rem !== null) {
      const bar = el('div', 'bar');
      bar.setAttribute('role', 'progressbar');
      bar.setAttribute('aria-valuemin', '0');
      bar.setAttribute('aria-valuemax', '100');
      bar.setAttribute('aria-valuenow', String(rem));
      bar.setAttribute('aria-label', (w.label || w.id) + ' — باقی‌مانده');
      const fill = el('div', 'bar-fill ' + levelOf(rem));
      fill.style.width = rem + '%';
      bar.append(fill);
      row.append(bar);
    }

    if (w.note) row.append(el('div', 'win-extra', w.note));

    if (w.resetsAt) {
      const reset = el('div', 'win-reset');
      reset.dataset.reset = String(w.resetsAt);
      reset.append(iconEl('clock'));
      reset.append(el('span', 'reset-text', resetText(w.resetsAt, nowSec())));
      row.append(reset);
    }
    return row;
  }

  function renderWindows(windows, showGroups) {
    const wrap = el('div', 'wins');
    let lastGroup = null;
    for (const w of windows) {
      const g = showGroups ? w.group || null : null;
      if (g && g !== lastGroup) wrap.append(el('div', 'win-group-title', g));
      lastGroup = g;
      wrap.append(renderWindow(w));
    }
    return wrap;
  }

  function renderCard(p) {
    const card = el('article', 'card');
    card.setAttribute('role', 'listitem');
    card.dataset.id = p.id || '';

    const head = el('div', 'card-head');
    const mono = el('span', 'mono', p.monogram || '••');
    mono.style.setProperty('--accent', p.color || '#60a5fa');
    head.append(mono);

    const titles = el('div', 'titles');
    titles.append(el('div', 'title', p.name || p.id || ''));
    if (p.tagline) titles.append(el('div', 'tagline', p.tagline));
    head.append(titles);

    const badge = badgeInfo(p);
    const badgeEl = el('span', 'badge ' + badge.cls, badge.label);
    if (badge.title) badgeEl.title = badge.title;
    head.append(badgeEl);
    card.append(head);

    if (p.status === 'loading') {
      card.append(skeleton());
      return card;
    }

    if (p.windows && p.windows.length) {
      // Group headings only help when a provider reports windows for several model groups.
      const groups = new Set(p.windows.map((w) => w.group).filter(Boolean));
      card.append(renderWindows(p.windows, groups.size > 1));
      if (p.statusNote) card.append(el('div', 'card-note', p.statusNote));
    } else if (p.statusNote) {
      card.append(renderState(p.status, p.statusNote));
    }
    return card;
  }

  function render() {
    renderUpdated();
    const prevScroll = list.scrollTop;
    list.replaceChildren();

    if (!state.providers.length) {
      const box = el('div', 'empty');
      box.append(el('div', 'empty-title', 'هیچ ایجنت پشتیبانی‌شده‌ای پیدا نشد'));
      box.append(
        el(
          'div',
          'empty-sub',
          'یکی از ایجنت‌ها را نصب کنید (Antigravity، Claude Code، Codex، OpenCode، DeepSeek Harness، AutoClaw، Grok یا ZCode) تا سهمیه‌اش اینجا نمایش داده شود.'
        )
      );
      list.append(box);
    } else {
      for (const p of state.providers) list.append(renderCard(p));
    }
    list.scrollTop = prevScroll;
  }

  function tick() {
    const now = nowSec();
    document.querySelectorAll('[data-reset]').forEach((node) => {
      const ts = Number(node.dataset.reset);
      const txt = node.querySelector('.reset-text');
      if (txt && Number.isFinite(ts)) txt.textContent = resetText(ts, now);
    });
    renderUpdated();
  }

  // ------------------------------------------------------------------
  // Expand / collapse (the Rust side resizes and pins the window)
  // ------------------------------------------------------------------

  function measurePanelHeight() {
    // `offsetHeight` is the layout height and ignores the scale transform of the opening
    // animation, so the first measurement is already final (no second resize flicker).
    const h = Math.round(panel.offsetHeight || PANEL_DEFAULT);
    return Math.max(PANEL_MIN, Math.min(PANEL_MAX, h));
  }

  async function expand() {
    if (state.expanded) return;
    state.expanded = true;
    // Lay the panel out invisibly at its real width so we can measure it while the window is
    // still the tiny pill; the pill stays visible until the resize lands.
    document.body.classList.add('opening');
    render();
    await nextFrames(2);
    const h = measurePanelHeight();
    try {
      await invoke('set_expanded', { expanded: true, panelHeight: h });
    } catch (_) {
      // The core did not accept the resize: fall back to the pill instead of staying blank.
      state.expanded = false;
      document.body.classList.remove('opening');
      renderUpdated();
      return;
    }
    document.body.classList.remove('opening');
    document.body.classList.add('expanded');
    fitSoon();
  }

  async function collapse() {
    if (!state.expanded) return;
    state.expanded = false;
    document.body.classList.remove('expanded', 'opening');
    renderUpdated();
    try {
      await invoke('set_expanded', { expanded: false });
    } catch (_) {
      /* nothing else to do */
    }
  }

  function fitSoon() {
    if (!state.expanded) return;
    clearTimeout(state.fitTimer);
    state.fitTimer = setTimeout(async () => {
      if (!state.expanded || !document.body.classList.contains('expanded')) return;
      const h = measurePanelHeight();
      try {
        await invoke('set_expanded', { expanded: true, panelHeight: h });
      } catch (_) {
        /* ignore */
      }
    }, 40);
  }

  async function onExpandedChanged(expanded) {
    if (expanded === state.expanded) return;
    state.expanded = expanded;
    if (expanded) {
      // Triggered from the tray menu: Rust already resized to the default height.
      document.body.classList.remove('opening');
      document.body.classList.add('expanded');
      render();
      await nextFrames(2);
      try {
        await invoke('set_expanded', { expanded: true, panelHeight: measurePanelHeight() });
      } catch (_) {
        /* ignore */
      }
    } else {
      document.body.classList.remove('expanded', 'opening');
      renderUpdated();
    }
  }

  // ------------------------------------------------------------------
  // Backend events
  // ------------------------------------------------------------------

  function onSnapshot(payload) {
    state.providers = Array.isArray(payload) ? payload : [];
    state.refreshing = false;
    clearTimeout(state.refreshTimer);
    render();
    if (state.expanded && document.body.classList.contains('expanded')) fitSoon();
  }

  async function doRefresh() {
    if (isLoading()) return;
    state.refreshing = true;
    renderUpdated();
    clearTimeout(state.refreshTimer);
    state.refreshTimer = setTimeout(() => {
      if (state.refreshing) {
        state.refreshing = false;
        renderUpdated();
      }
    }, 95000);
    try {
      await invoke('refresh');
    } catch (_) {
      state.refreshing = false;
      clearTimeout(state.refreshTimer);
      renderUpdated();
      updatedEl.textContent = 'خطا در ارتباط با هستهٔ برنامه';
      setTimeout(renderUpdated, 4000);
    }
  }

  // ------------------------------------------------------------------
  // Boot
  // ------------------------------------------------------------------

  function waitForTauri(tries) {
    return new Promise((resolve) => {
      const check = (n) => {
        const t = window.__TAURI__;
        if (t && t.core && typeof t.core.invoke === 'function') return resolve(t);
        if (n <= 0) return resolve(t || null);
        setTimeout(() => check(n - 1), 100);
      };
      check(tries);
    });
  }

  async function boot() {
    if (listen) {
      try {
        await listen('snapshot', (ev) => onSnapshot(ev && ev.payload));
      } catch (_) {
        /* ignore */
      }
      try {
        await listen('expanded-changed', (ev) => onExpandedChanged(Boolean(ev && ev.payload)));
      } catch (_) {
        /* ignore */
      }
    }

    let rows = [];
    try {
      rows = await invoke('get_snapshot');
    } catch (_) {
      rows = [];
    }
    state.providers = Array.isArray(rows) ? rows : [];
    render();
    setInterval(tick, 1000);
  }

  (async () => {
    const t = await waitForTauri(40);
    if (t && t.core && typeof t.core.invoke === 'function') {
      invoke = t.core.invoke.bind(t.core);
    }
    if (t && t.event && typeof t.event.listen === 'function') {
      listen = t.event.listen.bind(t.event);
    }
    if (!invoke) {
      // No Tauri bridge (e.g. the file was opened in a plain browser during development).
      pill.title = 'QuotaBar — پل ارتباطی با هستهٔ برنامه پیدا نشد';
      return;
    }

    pill.addEventListener('click', expand);
    collapseBtn.addEventListener('click', collapse);
    refreshBtn.addEventListener('click', doRefresh);
    await boot();
  })();
})();
