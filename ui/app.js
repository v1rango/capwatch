/* CapWatch UI — minimal black & white corner bar (FA / EN / RU / TR / JA / ZH).
 * Talks to the Rust core through window.__TAURI__:
 *   invoke('get_snapshot' | 'get_settings' | 'set_settings' | 'get_version' | 'set_expanded' | 'refresh' | 'quit')
 *   listen('snapshot' | 'expanded-changed')
 */
(() => {
  'use strict';

  const PANEL_MIN = 160;
  const PANEL_MAX = 640;
  const PANEL_DEFAULT = 420;
  const LANG_ORDER = ['fa', 'en', 'ru', 'tr', 'ja', 'zh'];

  const AGENT_ICONS = {
    antigravity: 'icons/antigravity.svg',
    claude: 'icons/claude.svg',
    codex: 'icons/codex.svg',
    opencode: 'icons/opencode.svg',
    grok: 'icons/grok.svg',
    zcode: 'icons/zcode.svg',
  };

  let invoke = null;
  let listen = null;

  const state = {
    providers: [],
    settings: { theme: 'dark', lang: 'fa', indicator: true, showNoQuota: true },
    version: '',
    expanded: false,
    view: 'list',
    refreshing: false,
    refreshTimer: 0,
    fitTimer: 0,
  };

  const pill = document.getElementById('pill');
  const pillLamp = document.getElementById('pillLamp');
  const panel = document.getElementById('panel');
  const list = document.getElementById('list');
  const updatedEl = document.getElementById('updated');
  const refreshBtn = document.getElementById('refreshBtn');
  const langBtn = document.getElementById('langBtn');
  const gearBtn = document.getElementById('gearBtn');
  const collapseBtn = document.getElementById('collapseBtn');
  const footText = document.getElementById('footText');
  const lightMedia = window.matchMedia ? window.matchMedia('(prefers-color-scheme: light)') : null;

  // ------------------------------------------------------------------
  // Helpers
  // ------------------------------------------------------------------

  const FA_DIGITS = ['۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹'];
  const fa = (n) => String(n).replace(/[0-9]/g, (d) => FA_DIGITS[+d]);
  const num = (n) => (state.settings.lang === 'fa' ? fa(n) : String(n));
  const nowSec = () => Math.floor(Date.now() / 1000);

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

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

  const ICONS = {
    lock: '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3.2" y="7" width="9.6" height="6.6" rx="1.6"/><path d="M5.4 7V5.2a2.6 2.6 0 0 1 5.2 0V7"/></svg>',
    info: '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6.2"/><path d="M8 7.2v4"/><circle cx="8" cy="4.9" r="0.7" fill="currentColor" stroke="none"/></svg>',
    alert: '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.2 14.2 13H1.8L8 2.2Z"/><path d="M8 6.4v3.2"/><circle cx="8" cy="11.3" r="0.7" fill="currentColor" stroke="none"/></svg>',
    clock: '<svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8.4" r="5.4"/><path d="M8 5.4v3.2l2 1.2"/></svg>',
    back: '<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3.5 5.5 8 10 12.5"/></svg>',
  };

  function iconEl(name) {
    const span = el('span', 'ico');
    span.setAttribute('aria-hidden', 'true');
    span.innerHTML = ICONS[name] || '';
    return span;
  }

  // ------------------------------------------------------------------
  // 6-language strings (fa, en, ru, tr, ja, zh)
  // ------------------------------------------------------------------

  const STR = {
    fa: {
      dir: 'rtl',
      code: 'FA',
      native: 'فارسی',
      openApp: 'باز کردن CapWatch',
      panelLabel: 'سهمیهٔ ایجنت‌ها',
      refresh: 'به‌روزرسانی',
      langTitle: 'تغییر زبان',
      settingsTitle: 'تنظیمات',
      collapse: 'جمع کردن',
      loadingQuotas: 'در حال خواندن…',
      updatedRel: (r) => `به‌روزرسانی: ${r}`,
      justNow: 'همین الان',
      minAgo: (m) => `${fa(m)} دقیقه پیش`,
      hourAgo: (h) => `${fa(h)} ساعت پیش`,
      dayAgo: (d) => `${fa(d)} روز پیش`,
      coreError: 'خطا در ارتباط با هستهٔ برنامه',
      foot: 'فقط ایجنت‌های نصب‌شده روی این سیستم • کاملاً محلی',
      emptyTitle: 'هیچ ایجنت پشتیبانی‌شده‌ای پیدا نشد',
      emptySub: 'یکی از ایجنت‌های Antigravity، Claude Code، Codex، OpenCode، ZCode یا Grok Build را نصب کنید.',
      hiddenTitle: 'همهٔ ایجنت‌ها پنهان شده‌اند',
      hiddenSub: 'گزینهٔ «ایجنت‌های بدون سهمیه» را در تنظیمات روشن کنید.',
      remaining: 'باقی‌مانده',
      usedTitle: (u) => `${fa(u)}٪ مصرف شده`,
      resetSoon: 'به‌زودی بازنشانی می‌شود',
      resetUnderMin: 'کمتر از ۱ دقیقه',
      resetDH: (d, h) => `${fa(d)} روز و ${fa(h)} ساعت`,
      resetHM: (h, m) => `${fa(h)} ساعت و ${fa(m)} دقیقه`,
      resetM: (m) => `${fa(m)} دقیقه`,
      fidOfficial: 'رسمی',
      fidDerived: 'استنتاجی',
      fidLocal: 'محلی',
      badgeStale: 'کهنه',
      badgeAuth: 'نیاز به ورود',
      badgeNone: 'بدون سهمیه',
      badgeErr: 'خطا',
      badgeWait: 'در حال بررسی…',
      back: 'بازگشت',
      themeLabel: 'تم',
      themeDark: 'تاریک',
      themeLight: 'روشن',
      themeSystem: 'سیستم',
      languageLabel: 'زبان',
      indicatorTitle: 'نشانگر وضعیت',
      indicatorSub: 'نقطهٔ وضعیت روی قرص کوچک بر اساس کمترین سهمیه',
      showNoQuotaTitle: 'ایجنت‌های بدون سهمیه',
      showNoQuotaSub: 'نمایش ایجنت‌هایی که پنجرهٔ سهمیه ندارند',
      about: (v) => `CapWatch ${v ? fa(v) : ''} — محلی، مینیمال، بدون تلمتری`.trim(),
      win: {
        '5-hour': '۵ ساعته',
        'Weekly': 'هفتگی',
        'Monthly': 'ماهانه',
        'Weekly Opus': 'هفتگی Opus',
        'Weekly (model-scoped)': 'هفتگی (مدل)',
        'Monthly MCP': 'ماهانهٔ MCP',
        'Current session': 'نشست فعلی',
        'Longer window': 'بازهٔ بلندتر',
        'Other window': 'پنجرهٔ دیگر',
      },
    },
    en: {
      dir: 'ltr',
      code: 'EN',
      native: 'English',
      openApp: 'Open CapWatch',
      panelLabel: 'Agent quotas',
      refresh: 'Refresh',
      langTitle: 'Switch language',
      settingsTitle: 'Settings',
      collapse: 'Collapse',
      loadingQuotas: 'Reading quotas…',
      updatedRel: (r) => `Updated ${r}`,
      justNow: 'just now',
      minAgo: (m) => `${m}m ago`,
      hourAgo: (h) => `${h}h ago`,
      dayAgo: (d) => `${d}d ago`,
      coreError: 'Could not reach app core',
      foot: 'Installed agents only • Data stays local',
      emptyTitle: 'No supported agents found',
      emptySub: 'Install Antigravity, Claude Code, Codex, OpenCode, ZCode, or Grok Build to track quotas here.',
      hiddenTitle: 'All agents are hidden',
      hiddenSub: 'Enable “Agents without quota” in Settings to view them.',
      remaining: 'left',
      usedTitle: (u) => `${u}% used`,
      resetSoon: 'Resetting soon',
      resetUnderMin: 'Under 1 min',
      resetDH: (d, h) => `${d}d ${h}h`,
      resetHM: (h, m) => `${h}h ${m}m`,
      resetM: (m) => `${m}m`,
      fidOfficial: 'Official',
      fidDerived: 'Derived',
      fidLocal: 'Local',
      badgeStale: 'Stale',
      badgeAuth: 'Sign in',
      badgeNone: 'No quota',
      badgeErr: 'Error',
      badgeWait: 'Checking…',
      back: 'Back',
      themeLabel: 'Theme',
      themeDark: 'Dark',
      themeLight: 'Light',
      themeSystem: 'System',
      languageLabel: 'Language',
      indicatorTitle: 'Status dot',
      indicatorSub: 'Minimal indicator on the pill based on lowest remaining quota',
      showNoQuotaTitle: 'Agents without quota',
      showNoQuotaSub: 'Show installed agents that expose no quota windows',
      about: (v) => `CapWatch ${v || ''} — local-only, minimal, zero telemetry`.trim(),
      win: {},
    },
    ru: {
      dir: 'ltr',
      code: 'RU',
      native: 'Русский',
      openApp: 'Открыть CapWatch',
      panelLabel: 'Квоты агентов',
      refresh: 'Обновить',
      langTitle: 'Сменить язык',
      settingsTitle: 'Настройки',
      collapse: 'Свернуть',
      loadingQuotas: 'Загрузка квот…',
      updatedRel: (r) => `Обновлено ${r}`,
      justNow: 'только что',
      minAgo: (m) => `${m} мин назад`,
      hourAgo: (h) => `${h} ч назад`,
      dayAgo: (d) => `${d} дн назад`,
      coreError: 'Нет связи с ядром приложения',
      foot: 'Только установленные агенты • Данные локальны',
      emptyTitle: 'Агенты не найдены',
      emptySub: 'Установите Antigravity, Claude Code, Codex, OpenCode, ZCode или Grok Build.',
      hiddenTitle: 'Все агенты скрыты',
      hiddenSub: 'Включите «Агенты без квоты» в настройках.',
      remaining: 'осталось',
      usedTitle: (u) => `Использовано ${u}%`,
      resetSoon: 'Скоро сброс',
      resetUnderMin: 'Меньше минуты',
      resetDH: (d, h) => `${d} д ${h} ч`,
      resetHM: (h, m) => `${h} ч ${m} мин`,
      resetM: (m) => `${m} мин`,
      fidOfficial: 'Официально',
      fidDerived: 'Расчётно',
      fidLocal: 'Локально',
      badgeStale: 'Устарело',
      badgeAuth: 'Войти',
      badgeNone: 'Нет квоты',
      badgeErr: 'Ошибка',
      badgeWait: 'Проверка…',
      back: 'Назад',
      themeLabel: 'Тема',
      themeDark: 'Тёмная',
      themeLight: 'Светлая',
      themeSystem: 'Система',
      languageLabel: 'Язык',
      indicatorTitle: 'Индикатор статуса',
      indicatorSub: 'Точка на пилюле по минимальному остатку квоты',
      showNoQuotaTitle: 'Агенты без квоты',
      showNoQuotaSub: 'Показывать агентов без окон лимитов',
      about: (v) => `CapWatch ${v || ''} — локально, минималистично, без телеметрии`.trim(),
      win: {
        '5-hour': '5 часов',
        'Weekly': 'Неделя',
        'Monthly': 'Месяц',
        'Weekly Opus': 'Неделя · Opus',
        'Weekly (model-scoped)': 'Неделя (модель)',
        'Monthly MCP': 'Месяц · MCP',
        'Current session': 'Текущая сессия',
        'Longer window': 'Длинное окно',
        'Other window': 'Другое окно',
      },
    },
    tr: {
      dir: 'ltr',
      code: 'TR',
      native: 'Türkçe',
      openApp: 'CapWatch’i aç',
      panelLabel: 'Ajan kotaları',
      refresh: 'Yenile',
      langTitle: 'Dili değiştir',
      settingsTitle: 'Ayarlar',
      collapse: 'Daralt',
      loadingQuotas: 'Kotalar okunuyor…',
      updatedRel: (r) => `Güncelleme: ${r}`,
      justNow: 'az önce',
      minAgo: (m) => `${m} dk önce`,
      hourAgo: (h) => `${h} sa önce`,
      dayAgo: (d) => `${d} g önce`,
      coreError: 'Uygulama çekirdeğine ulaşılamadı',
      foot: 'Yalnızca yüklü ajanlar • Veriler yerel kalır',
      emptyTitle: 'Desteklenen ajan bulunamadı',
      emptySub: 'Antigravity, Claude Code, Codex, OpenCode, ZCode veya Grok Build yükleyin.',
      hiddenTitle: 'Tüm ajanlar gizli',
      hiddenSub: 'Ayarlardan “Kotası olmayan ajanlar” seçeneğini açın.',
      remaining: 'kaldı',
      usedTitle: (u) => `%${u} kullanıldı`,
      resetSoon: 'Yakında sıfırlanır',
      resetUnderMin: '1 dk’dan az',
      resetDH: (d, h) => `${d}g ${h}s`,
      resetHM: (h, m) => `${h}s ${m}dk`,
      resetM: (m) => `${m}dk`,
      fidOfficial: 'Resmi',
      fidDerived: 'Türetilmiş',
      fidLocal: 'Yerel',
      badgeStale: 'Eski',
      badgeAuth: 'Giriş yap',
      badgeNone: 'Kota yok',
      badgeErr: 'Hata',
      badgeWait: 'Kontrol…',
      back: 'Geri',
      themeLabel: 'Tema',
      themeDark: 'Koyu',
      themeLight: 'Açık',
      themeSystem: 'Sistem',
      languageLabel: 'Dil',
      indicatorTitle: 'Durum noktası',
      indicatorSub: 'En düşük kalan kotaya göre hap üzerinde gösterge',
      showNoQuotaTitle: 'Kotası olmayan ajanlar',
      showNoQuotaSub: 'Kota penceresi sunmayan ajanları göster',
      about: (v) => `CapWatch ${v || ''} — yerel, minimal, telemetri yok`.trim(),
      win: {
        '5-hour': '5 saat',
        'Weekly': 'Haftalık',
        'Monthly': 'Aylık',
        'Weekly Opus': 'Haftalık Opus',
        'Weekly (model-scoped)': 'Haftalık (model)',
        'Monthly MCP': 'Aylık MCP',
        'Current session': 'Mevcut oturum',
        'Longer window': 'Uzun pencere',
        'Other window': 'Diğer pencere',
      },
    },
    ja: {
      dir: 'ltr',
      code: 'JA',
      native: '日本語',
      openApp: 'CapWatch を開く',
      panelLabel: 'エージェント枠',
      refresh: '更新',
      langTitle: '言語を切り替え',
      settingsTitle: '設定',
      collapse: '折りたたむ',
      loadingQuotas: '読み込み中…',
      updatedRel: (r) => `更新: ${r}`,
      justNow: 'たった今',
      minAgo: (m) => `${m}分前`,
      hourAgo: (h) => `${h}時間前`,
      dayAgo: (d) => `${d}日前`,
      coreError: 'アプリコアに接続できません',
      foot: 'インストール済みのみ • データはローカル',
      emptyTitle: '対応エージェントが見つかりません',
      emptySub: 'Antigravity・Claude Code・Codex・OpenCode・ZCode・Grok Build をインストールしてください。',
      hiddenTitle: 'すべて非表示です',
      hiddenSub: '設定で「枠なしのエージェント」を有効にしてください。',
      remaining: '残り',
      usedTitle: (u) => `${u}% 使用済み`,
      resetSoon: 'まもなくリセット',
      resetUnderMin: '1分未満',
      resetDH: (d, h) => `${d}日 ${h}時間`,
      resetHM: (h, m) => `${h}時間 ${m}分`,
      resetM: (m) => `${m}分`,
      fidOfficial: '公式',
      fidDerived: '推定',
      fidLocal: 'ローカル',
      badgeStale: '古い',
      badgeAuth: '要ログイン',
      badgeNone: '枠なし',
      badgeErr: 'エラー',
      badgeWait: '確認中…',
      back: '戻る',
      themeLabel: 'テーマ',
      themeDark: 'ダーク',
      themeLight: 'ライト',
      themeSystem: 'システム',
      languageLabel: '言語',
      indicatorTitle: 'ステータスドット',
      indicatorSub: '最小残量に応じてピル上にドットを表示',
      showNoQuotaTitle: '枠なしのエージェント',
      showNoQuotaSub: 'クォータ枠を持たないエージェントも表示',
      about: (v) => `CapWatch ${v || ''} — ローカル・ミニマル・テレメトリなし`.trim(),
      win: {
        '5-hour': '5時間',
        'Weekly': '週間',
        'Monthly': '月間',
        'Weekly Opus': '週間 Opus',
        'Weekly (model-scoped)': '週間 (モデル)',
        'Monthly MCP': '月間 MCP',
        'Current session': '現在のセッション',
        'Longer window': '長期枠',
        'Other window': 'その他',
      },
    },
    zh: {
      dir: 'ltr',
      code: 'ZH',
      native: '中文',
      openApp: '打开 CapWatch',
      panelLabel: '代理额度',
      refresh: '刷新',
      langTitle: '切换语言',
      settingsTitle: '设置',
      collapse: '收起',
      loadingQuotas: '读取中…',
      updatedRel: (r) => `更新于 ${r}`,
      justNow: '刚刚',
      minAgo: (m) => `${m} 分钟前`,
      hourAgo: (h) => `${h} 小时前`,
      dayAgo: (d) => `${d} 天前`,
      coreError: '无法连接应用核心',
      foot: '仅显示已安装代理 • 数据保存在本地',
      emptyTitle: '未检测到支持的代理',
      emptySub: '请安装 Antigravity、Claude Code、Codex、OpenCode、ZCode 或 Grok Build。',
      hiddenTitle: '所有代理已隐藏',
      hiddenSub: '请在设置中开启“无额度代理”。',
      remaining: '剩余',
      usedTitle: (u) => `已用 ${u}%`,
      resetSoon: '即将重置',
      resetUnderMin: '不到 1 分钟',
      resetDH: (d, h) => `${d}天 ${h}小时`,
      resetHM: (h, m) => `${h}小时 ${m}分`,
      resetM: (m) => `${m}分钟`,
      fidOfficial: '官方',
      fidDerived: '估算',
      fidLocal: '本地',
      badgeStale: '过期',
      badgeAuth: '需登录',
      badgeNone: '无额度',
      badgeErr: '错误',
      badgeWait: '检测中…',
      back: '返回',
      themeLabel: '主题',
      themeDark: '深色',
      themeLight: '浅色',
      themeSystem: '系统',
      languageLabel: '语言',
      indicatorTitle: '状态圆点',
      indicatorSub: '在胶囊上根据最低剩余额度显示状态点',
      showNoQuotaTitle: '无额度代理',
      showNoQuotaSub: '显示没有额度窗口的已安装代理',
      about: (v) => `CapWatch ${v || ''} — 纯本地、极简、零遥测`.trim(),
      win: {
        '5-hour': '5 小时',
        'Weekly': '每周',
        'Monthly': '每月',
        'Weekly Opus': '每周 Opus',
        'Weekly (model-scoped)': '每周 (模型)',
        'Monthly MCP': '每月 MCP',
        'Current session': '当前会话',
        'Longer window': '较长周期',
        'Other window': '其他窗口',
      },
    },
  };

  const dict = () => STR[state.settings.lang] || STR.fa;
  function t(key, ...args) {
    const v = dict()[key];
    return typeof v === 'function' ? v(...args) : v ?? key;
  }

  function localizedText(faText, enText) {
    return state.settings.lang === 'fa' ? faText || enText || '' : enText || faText || '';
  }

  function localizedWindowLabel(w) {
    if (state.settings.lang === 'fa') return w.label || w.labelEn || '';
    const en = w.labelEn || w.label || '';
    const map = dict().win || {};
    return map[en] || en;
  }

  // ------------------------------------------------------------------
  // Settings / Theme / Lang
  // ------------------------------------------------------------------

  function normalizeSettings(raw) {
    const theme = ['dark', 'light', 'system'].includes(raw && raw.theme) ? raw.theme : 'dark';
    const lang = LANG_ORDER.includes(raw && raw.lang) ? raw.lang : 'fa';
    return {
      theme,
      lang,
      indicator: raw && typeof raw.indicator === 'boolean' ? raw.indicator : true,
      showNoQuota: raw && typeof raw.showNoQuota === 'boolean' ? raw.showNoQuota : true,
    };
  }

  function effectiveTheme() {
    if (state.settings.theme === 'system') {
      return lightMedia && lightMedia.matches ? 'light' : 'dark';
    }
    return state.settings.theme;
  }

  function applyTheme() {
    document.documentElement.dataset.theme = effectiveTheme();
  }

  function applyStaticStrings() {
    const d = dict();
    document.documentElement.lang = state.settings.lang;
    document.documentElement.dir = d.dir;
    pill.title = 'CapWatch';
    pill.setAttribute('aria-label', d.openApp);
    panel.setAttribute('aria-label', d.panelLabel);
    refreshBtn.title = d.refresh;
    refreshBtn.setAttribute('aria-label', d.refresh);
    langBtn.textContent = d.code;
    langBtn.title = d.langTitle;
    langBtn.setAttribute('aria-label', d.langTitle);
    gearBtn.title = d.settingsTitle;
    gearBtn.setAttribute('aria-label', d.settingsTitle);
    collapseBtn.title = d.collapse;
    collapseBtn.setAttribute('aria-label', d.collapse);
    footText.textContent = d.foot;
  }

  function applyAll() {
    applyTheme();
    applyStaticStrings();
    render();
    if (state.expanded) fitSoon();
  }

  async function updateSettings(patch) {
    state.settings = normalizeSettings({ ...state.settings, ...patch });
    applyAll();
    if (!invoke) return;
    try {
      const saved = await invoke('set_settings', { settings: state.settings });
      if (saved) state.settings = normalizeSettings(saved);
    } catch (_) {
      /* keep local choice */
    }
  }

  function cycleLang() {
    const idx = LANG_ORDER.indexOf(state.settings.lang);
    const next = LANG_ORDER[(idx + 1) % LANG_ORDER.length];
    updateSettings({ lang: next });
  }

  function setView(v) {
    state.view = v;
    gearBtn.setAttribute('aria-pressed', v === 'settings' ? 'true' : 'false');
  }

  function toggleSettings() {
    setView(state.view === 'settings' ? 'list' : 'settings');
    render();
    fitSoon();
  }

  // ------------------------------------------------------------------
  // Formatting & level helpers
  // ------------------------------------------------------------------

  function isLoading() {
    return state.refreshing || state.providers.some((p) => p.status === 'loading');
  }

  function relTime(ts) {
    const delta = Math.max(0, nowSec() - ts);
    if (delta < 45) return t('justNow');
    if (delta < 3600) return t('minAgo', Math.floor(delta / 60));
    if (delta < 86400) return t('hourAgo', Math.floor(delta / 3600));
    return t('dayAgo', Math.floor(delta / 86400));
  }

  function resetText(ts, now) {
    const left = ts - now;
    if (left <= 0) return t('resetSoon');
    if (left < 60) return t('resetUnderMin');
    const mins = Math.floor(left / 60);
    const d = Math.floor(mins / 1440);
    const h = Math.floor((mins % 1440) / 60);
    const m = mins % 60;
    if (d > 0) return t('resetDH', d, h);
    if (h > 0) return t('resetHM', h, m);
    return t('resetM', m);
  }

  function levelFor(remFrac) {
    if (remFrac >= 0.45) return 'high';
    if (remFrac >= 0.2) return 'mid';
    return 'low';
  }

  function badgeInfo(p) {
    if (p.status === 'ok') {
      const text = p.fidelity === 'local' ? t('fidLocal') : p.fidelity === 'derived' ? t('fidDerived') : t('fidOfficial');
      return { cls: 'ok', text };
    }
    if (p.status === 'stale') return { cls: 'stale', text: t('badgeStale') };
    if (p.status === 'needs_auth') return { cls: 'needs_auth', text: t('badgeAuth') };
    if (p.status === 'unavailable') return { cls: 'unavailable', text: t('badgeNone') };
    if (p.status === 'error') return { cls: 'error', text: t('badgeErr') };
    return { cls: 'loading', text: t('badgeWait') };
  }

  function lowestRemaining() {
    let min = null;
    for (const p of state.providers) {
      if (!Array.isArray(p.windows)) continue;
      for (const w of p.windows) {
        if (typeof w.used === 'number' && Number.isFinite(w.used)) {
          const rem = Math.max(0, Math.min(1, 1 - w.used));
          if (min === null || rem < min) min = rem;
        }
      }
    }
    return min;
  }

  // ------------------------------------------------------------------
  // Rendering
  // ------------------------------------------------------------------

  function renderUpdated() {
    refreshBtn.classList.toggle('spinning', isLoading());
    if (isLoading()) {
      updatedEl.textContent = t('loadingQuotas');
      return;
    }
    let latest = 0;
    for (const p of state.providers) {
      if (p.updatedAt > latest) latest = p.updatedAt;
    }
    updatedEl.textContent = latest > 0 ? t('updatedRel', relTime(latest)) : '';
  }

  function renderLamp() {
    pill.classList.toggle('no-lamp', !state.settings.indicator);
    const min = lowestRemaining();
    pillLamp.className = 'pill-lamp';
    if (min === null) return;
    pillLamp.classList.add(levelFor(min));
  }

  function makeAvatar(p) {
    const box = el('div', 'avatar');
    const src = AGENT_ICONS[p.id];
    if (src) {
      const img = document.createElement('img');
      img.className = 'agent-icon';
      img.src = src;
      img.alt = p.name;
      img.width = 18;
      img.height = 18;
      img.draggable = false;
      box.append(img);
    } else {
      box.append(el('span', 'avatar-mono', p.monogram || (p.name || '?').slice(0, 2)));
    }
    return box;
  }

  function renderCard(p) {
    const card = el('article', 'card');
    card.setAttribute('role', 'listitem');
    card.dataset.id = p.id;

    const top = el('div', 'card-top');
    top.append(makeAvatar(p));

    const title = el('div', 'card-title');
    title.append(el('div', 'card-name', p.name));
    title.append(el('div', 'card-sub', localizedText(p.tagline, p.taglineEn)));
    top.append(title);

    const b = badgeInfo(p);
    top.append(el('span', `badge ${b.cls}`, b.text));
    card.append(top);

    if (p.status === 'loading') {
      const sk = el('div', 'windows');
      sk.append(el('div', 'skel'));
      sk.append(el('div', 'skel short'));
      card.append(sk);
      return card;
    }

    const wins = Array.isArray(p.windows) ? p.windows : [];
    if (wins.length > 0) {
      const wrap = el('div', 'windows');
      let lastGroup = null;
      const now = nowSec();
      for (const w of wins) {
        if (w.group && w.group !== lastGroup) {
          lastGroup = w.group;
          wrap.append(el('div', 'win-group', w.group));
        }
        const row = el('div', 'win');
        const head = el('div', 'win-head');
        head.append(el('span', 'win-label', localizedWindowLabel(w)));

        if (typeof w.used === 'number' && Number.isFinite(w.used)) {
          const clampedUsed = Math.max(0, Math.min(1, w.used));
          const usedPct = Math.round(clampedUsed * 100);
          const remFrac = 1 - clampedUsed;
          const remPct = 100 - usedPct;
          const val = el('span', 'win-val', `${num(remPct)}${state.settings.lang === 'fa' ? '٪' : '%'}`);
          val.title = t('usedTitle', usedPct);
          val.append(el('span', 'win-val-word', t('remaining')));
          head.append(val);
          row.append(head);

          const bar = el('div', 'bar');
          const fill = el('div', `bar-fill ${levelFor(remFrac)}`);
          fill.style.width = `${Math.max(remPct > 0 ? 2 : 0, remPct)}%`;
          bar.append(fill);
          row.append(bar);
        } else {
          head.append(el('span', 'win-val', localizedText(w.note, w.noteEn) || '—'));
          row.append(head);
        }

        if (w.resetsAt) {
          const meta = el('div', 'win-meta');
          const rw = el('span', 'reset-wrap');
          rw.dataset.reset = String(w.resetsAt);
          rw.append(iconEl('clock'));
          rw.append(el('span', 'reset-text', resetText(w.resetsAt, now)));
          meta.append(rw);
          row.append(meta);
        }
        wrap.append(row);
      }
      card.append(wrap);
    }

    const note = localizedText(p.statusNote, p.statusNoteEn);
    if (note && wins.length === 0) {
      const box = el('div', 'state-box');
      box.append(iconEl(p.status === 'needs_auth' ? 'lock' : p.status === 'error' ? 'alert' : 'info'));
      box.append(el('span', '', note));
      card.append(box);
    }

    return card;
  }

  function renderList() {
    list.setAttribute('role', 'list');
    list.classList.remove('settings-view');
    list.replaceChildren();

    if (!state.providers.length) {
      const e = el('div', 'empty');
      e.append(el('div', 'empty-title', t('emptyTitle')));
      e.append(el('div', 'empty-sub', t('emptySub')));
      list.append(e);
      return;
    }

    const visible = state.settings.showNoQuota
      ? state.providers
      : state.providers.filter((p) => p.status !== 'unavailable');

    if (!visible.length) {
      const e = el('div', 'empty');
      e.append(el('div', 'empty-title', t('hiddenTitle')));
      e.append(el('div', 'empty-sub', t('hiddenSub')));
      list.append(e);
      return;
    }

    for (const p of visible) {
      list.append(renderCard(p));
    }
  }

  function segmented(label, options, extraCls) {
    const group = el('div', 'set-group');
    group.append(el('div', 'set-label', label));
    const seg = el('div', 'seg' + (extraCls ? ' ' + extraCls : ''));
    for (const o of options) {
      const btn = el('button', 'seg-btn' + (o.active ? ' active' : ''), o.label);
      btn.type = 'button';
      btn.dataset.value = o.value;
      btn.setAttribute('aria-pressed', o.active ? 'true' : 'false');
      btn.addEventListener('click', o.onPick);
      seg.append(btn);
    }
    group.append(seg);
    return group;
  }

  function settingRow(title, sub, on, onToggle) {
    const btn = el('button', 'set-row');
    btn.type = 'button';
    btn.setAttribute('role', 'switch');
    btn.setAttribute('aria-checked', on ? 'true' : 'false');
    const txt = el('div', 'set-row-text');
    txt.append(el('div', 'set-row-title', title));
    txt.append(el('div', 'set-row-sub', sub));
    btn.append(txt);
    btn.append(el('span', 'switch' + (on ? ' on' : '')));
    btn.addEventListener('click', onToggle);
    return btn;
  }

  function renderSettings() {
    list.setAttribute('role', 'region');
    list.setAttribute('aria-label', t('settingsTitle'));
    list.classList.add('settings-view');
    list.replaceChildren();

    const s = state.settings;
    const wrap = el('div', 'settings');

    const top = el('div', 'set-top');
    const back = el('button', 'icon-btn back-btn');
    back.type = 'button';
    back.title = t('back');
    back.setAttribute('aria-label', t('back'));
    back.innerHTML = ICONS.back;
    back.addEventListener('click', () => {
      setView('list');
      render();
      fitSoon();
    });
    top.append(back);
    top.append(el('span', 'set-heading', t('settingsTitle')));
    wrap.append(top);

    wrap.append(
      segmented(t('themeLabel'), [
        { value: 'dark', label: t('themeDark'), active: s.theme === 'dark', onPick: () => updateSettings({ theme: 'dark' }) },
        { value: 'light', label: t('themeLight'), active: s.theme === 'light', onPick: () => updateSettings({ theme: 'light' }) },
        { value: 'system', label: t('themeSystem'), active: s.theme === 'system', onPick: () => updateSettings({ theme: 'system' }) },
      ])
    );

    wrap.append(
      segmented(
        t('languageLabel'),
        LANG_ORDER.map((code) => ({
          value: code,
          label: STR[code].native,
          active: s.lang === code,
          onPick: () => updateSettings({ lang: code }),
        })),
        'lang-grid'
      )
    );

    wrap.append(el('div', 'set-sep'));

    const rows = el('div', 'set-rows');
    rows.append(
      settingRow(t('indicatorTitle'), t('indicatorSub'), s.indicator, () =>
        updateSettings({ indicator: !state.settings.indicator })
      )
    );
    rows.append(
      settingRow(t('showNoQuotaTitle'), t('showNoQuotaSub'), s.showNoQuota, () =>
        updateSettings({ showNoQuota: !state.settings.showNoQuota })
      )
    );
    wrap.append(rows);
    wrap.append(el('div', 'about', t('about', state.version)));

    list.append(wrap);
    list.scrollTop = 0;
  }

  function render() {
    renderUpdated();
    renderLamp();
    if (state.view === 'settings') renderSettings();
    else renderList();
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
  // Expand / collapse
  // ------------------------------------------------------------------

  function measurePanelHeight() {
    const h = Math.round(panel.offsetHeight || PANEL_DEFAULT);
    return Math.max(PANEL_MIN, Math.min(PANEL_MAX, h));
  }

  async function expand() {
    if (state.expanded) return;
    state.expanded = true;
    if (state.view !== 'list') setView('list');
    document.body.classList.add('opening');
    render();
    await nextFrames(2);
    if (!state.expanded) return;
    const h = measurePanelHeight();
    try {
      await invoke('set_expanded', { expanded: true, panelHeight: h });
    } catch (_) {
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
    setView('list');
    document.body.classList.remove('expanded', 'opening');
    renderUpdated();
    try {
      await invoke('set_expanded', { expanded: false });
    } catch (_) {
      /* ignore */
    }
  }

  function fitSoon() {
    if (!state.expanded) return;
    clearTimeout(state.fitTimer);
    state.fitTimer = setTimeout(async () => {
      if (!state.expanded || !document.body.classList.contains('expanded')) return;
      try {
        await invoke('set_expanded', { expanded: true, panelHeight: measurePanelHeight() });
      } catch (_) {
        /* ignore */
      }
    }, 40);
  }

  async function onExpandedChanged(expanded) {
    if (expanded === state.expanded) return;
    state.expanded = expanded;
    if (expanded) {
      setView('list');
      document.body.classList.remove('opening');
      document.body.classList.add('expanded');
      render();
      await nextFrames(2);
      if (!state.expanded) return;
      try {
        await invoke('set_expanded', { expanded: true, panelHeight: measurePanelHeight() });
      } catch (_) {
        /* ignore */
      }
    } else {
      setView('list');
      document.body.classList.remove('expanded', 'opening');
      renderUpdated();
    }
  }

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
      updatedEl.textContent = t('coreError');
      setTimeout(renderUpdated, 4000);
    }
  }

  function waitForTauri(tries) {
    return new Promise((resolve) => {
      const check = (n) => {
        const tauri = window.__TAURI__;
        if (tauri && tauri.core && typeof tauri.core.invoke === 'function') return resolve(tauri);
        if (n <= 0) return resolve(tauri || null);
        setTimeout(() => check(n - 1), 100);
      };
      check(tries);
    });
  }

  async function boot() {
    if (listen) {
      try { await listen('snapshot', (ev) => onSnapshot(ev && ev.payload)); } catch (_) {}
      try { await listen('expanded-changed', (ev) => onExpandedChanged(Boolean(ev && ev.payload))); } catch (_) {}
    }
    const safe = (c) => Promise.resolve(c).catch(() => null);
    const [rows, saved, version] = await Promise.all([
      safe(invoke('get_snapshot')),
      safe(invoke('get_settings')),
      safe(invoke('get_version')),
    ]);
    state.providers = Array.isArray(rows) ? rows : [];
    state.settings = normalizeSettings(saved);
    if (typeof version === 'string') state.version = version;
    applyAll();
    setInterval(tick, 1000);
  }

  if (lightMedia) {
    const onSchemeChange = () => {
      if (state.settings.theme === 'system') applyTheme();
    };
    if (typeof lightMedia.addEventListener === 'function') lightMedia.addEventListener('change', onSchemeChange);
    else if (typeof lightMedia.addListener === 'function') lightMedia.addListener(onSchemeChange);
  }

  (async () => {
    const tauri = await waitForTauri(40);
    if (tauri && tauri.core && typeof tauri.core.invoke === 'function') invoke = tauri.core.invoke.bind(tauri.core);
    if (tauri && tauri.event && typeof tauri.event.listen === 'function') listen = tauri.event.listen.bind(tauri.event);
    if (!invoke) {
      pill.title = 'CapWatch';
      return;
    }
    pill.addEventListener('click', expand);
    collapseBtn.addEventListener('click', collapse);
    refreshBtn.addEventListener('click', doRefresh);
    gearBtn.addEventListener('click', toggleSettings);
    langBtn.addEventListener('click', cycleLang);
    await boot();
  })();
})();
