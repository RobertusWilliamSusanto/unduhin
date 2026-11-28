(function () {
  "use strict";

  const MAX_UPLOAD_BYTES = 500 * 1024 * 1024;
  const ALLOWED_HOSTS = new Set(["youtube.com", "www.youtube.com", "m.youtube.com", "youtu.be", "music.youtube.com"]);
  const ALLOWED_EXTS = new Set([".mp4", ".mkv", ".webm", ".mov", ".mp3", ".wav", ".m4a", ".ogg", ".flac"]);
  const ROUTES = ["unduh", "konversi", "antrean", "sistem", "pengaturan"];

  const COPY = {
    id: {
      nav: { unduh: "Unduh", konversi: "Konversi", antrean: "Antrean", sistem: "Sistem", pengaturan: "Pengaturan" },
      status: { online: "Online", offline: "Offline", device_offline: "Perangkat Offline", host_unreachable: "Host Mati", internet_down: "Internet Mati", checking: "Memeriksa...", session_expired: "Sesi Berakhir" },
      authHeading: "Hubungkan Sesi",
      authDesc: "Masukkan token sesi yang tampil di komputer utama Anda.",
      tokenLabel: "Token Sesi",
      btnAuth: "Masuk",
      btnPaste: "Tempel",
      endSession: "Akhiri sesi",
      ytHeading: "Unduh dari YouTube",
      urlLabel: "Link Video YouTube (https://)",
      formatLabel: "Format Output",
      btnSubmit: "Mulai Unduh",
      jobPanelHeading: "Status & Hasil",
      jobEmpty: "Belum ada pekerjaan aktif. Tempel link YouTube untuk memulai.",
      goConvert: "Buka Konversi File",
      convertHeading: "Konversi File Lokal",
      dropTitle: "Pilih atau letakkan file video/audio",
      dropSub: "Maksimal 500 MiB (MP4, MKV, WebM, MOV, MP3, WAV, M4A, OGG, FLAC)",
      convertFormatLabel: "Format Tujuan",
      btnConvert: "Konversi File",
      queueHeading: "Antrean Pekerjaan",
      queueEmpty: "Belum ada riwayat pekerjaan di sesi ini.",
      sysHeading: "Status Sistem",
      sysDesc: "Pemeriksaan komponen lokal (tanpa menampilkan path berkas).",
      sysModeLabel: "Mode",
      sysOk: "Siap",
      sysWarn: "Peringatan",
      sysMissing: "Tidak ada",
      sysLocal: "Lokal (127.0.0.1)",
      sysRemote: "Jarak Jauh (Tailscale Serve)",
      setHeading: "Pengaturan",
      setLang: "Bahasa",
      setTheme: "Tema",
      themeAuto: "Otomatis",
      themeLight: "Terang",
      themeDark: "Gelap",
      setGlass: "Efek kaca",
      setGlassHelp: "Matikan jika layar terasa berat atau teks sulit dibaca.",
      setGlassSys: "Dimatikan oleh pengaturan sistem",
      glassOn: "Nyala",
      glassOff: "Mati",
      btnDownload: "Simpan File",
      btnRetry: "Coba Lagi",
      btnReset: "Mulai Lagi",
      btnCancel: "Batalkan",
      dlgTitle: "Akhiri Sesi?",
      dlgDesc: "Semua perangkat yang terhubung harus memasukkan token baru lagi.",
      dlgCancel: "Batal",
      dlgConfirm: "Cabut Semua Sesi",
      steps: ["Memvalidasi", "Mengunduh", "Mengonversi", "Siap"],
      ttlMin: "Dihapus otomatis dalam {m} menit",
      offlineNote: "Koneksi offline. Unduhan YouTube dinonaktifkan; gunakan Konversi File.",
      backOnline: "Koneksi kembali online.",
      hostUnreachable: "Komputer utama sedang mati atau tidur. Nyalakan lalu coba lagi.",
      urlBadHint: "Masukkan link https:// dari youtube.com atau youtu.be.",
      fileTooBig: "Ukuran file melebihi batas 500 MiB.",
      fileBadExt: "Format file tidak didukung.",
      lockoutMsg: "Terlalu banyak percobaan. Tunggu {s} detik.",
      sessionEnded: "Sesi diakhiri.",
      legal: "Catatan Legal: Gunakan alat ini hanya untuk konten milik sendiri, berlisensi terbuka/Creative Commons, domain publik, atau dengan izin pemilik hak cipta. Pengguna bertanggung jawab penuh atas kepatuhan terhadap syarat layanan platform dan hukum hak cipta setempat.",
      errors: {
        INVALID_URL: "Link tidak valid. Pastikan link YouTube diawali https://.",
        RATE_LIMITED: "Terlalu banyak permintaan. Coba lagi sebentar lagi.",
        UNAUTHORIZED: "Token tidak valid atau sesi berakhir. Silakan masuk ulang.",
        NETWORK_OFFLINE: "Tidak ada koneksi internet. Unduhan YouTube dinonaktifkan.",
        FORBIDDEN_ORIGIN_HOST: "Permintaan ditolak karena alamat asal tidak diizinkan.",
        LIMIT_EXCEEDED: "Ukuran atau durasi melebihi batas maksimum.",
        CANCELLED: "Pekerjaan dibatalkan.",
        EXPIRED: "File hasil sudah kedaluwarsa dan dihapus otomatis.",
        "error.live_stream_unsupported": "Siaran langsung (live stream) belum didukung.",
        "error.drm_protected": "Video ini dilindungi DRM dan tidak dapat diunduh.",
        "error.ffmpeg_missing": "FFmpeg belum terpasang di komputer utama.",
        GENERIC: "Terjadi kesalahan sistem. Silakan coba lagi.",
      },
    },
    en: {
      nav: { unduh: "Download", konversi: "Convert", antrean: "Queue", sistem: "System", pengaturan: "Settings" },
      status: { online: "Online", offline: "Offline", device_offline: "Device Offline", host_unreachable: "Host Offline", internet_down: "No Internet", checking: "Checking...", session_expired: "Session Expired" },
      authHeading: "Connect Session",
      authDesc: "Enter the session token shown on your host computer.",
      tokenLabel: "Session Token",
      btnAuth: "Sign In",
      btnPaste: "Paste",
      endSession: "End session",
      ytHeading: "Download from YouTube",
      urlLabel: "YouTube Video Link (https://)",
      formatLabel: "Output Format",
      btnSubmit: "Start Download",
      jobPanelHeading: "Status & Result",
      jobEmpty: "No active job yet. Paste a YouTube link to begin.",
      goConvert: "Open File Converter",
      convertHeading: "Convert Local File",
      dropTitle: "Choose or drop a video/audio file",
      dropSub: "Max 500 MiB (MP4, MKV, WebM, MOV, MP3, WAV, M4A, OGG, FLAC)",
      convertFormatLabel: "Target Format",
      btnConvert: "Convert File",
      queueHeading: "Job Queue",
      queueEmpty: "No jobs in this session yet.",
      sysHeading: "System Status",
      sysDesc: "Local component checks (no file paths exposed).",
      sysModeLabel: "Mode",
      sysOk: "Ready",
      sysWarn: "Warning",
      sysMissing: "Missing",
      sysLocal: "Local (127.0.0.1)",
      sysRemote: "Remote (Tailscale Serve)",
      setHeading: "Settings",
      setLang: "Language",
      setTheme: "Theme",
      themeAuto: "Auto",
      themeLight: "Light",
      themeDark: "Dark",
      setGlass: "Glass effect",
      setGlassHelp: "Turn off if scrolling feels heavy or text is hard to read.",
      setGlassSys: "Disabled by system setting",
      glassOn: "On",
      glassOff: "Off",
      btnDownload: "Save File",
      btnRetry: "Try Again",
      btnReset: "Start Over",
      btnCancel: "Cancel",
      dlgTitle: "End Session?",
      dlgDesc: "All connected devices will need to enter a new token.",
      dlgCancel: "Cancel",
      dlgConfirm: "Revoke All Sessions",
      steps: ["Validating", "Downloading", "Converting", "Ready"],
      ttlMin: "Auto-deleted in {m} min",
      offlineNote: "Offline. YouTube downloads are disabled; use Convert File.",
      backOnline: "Connection is back online.",
      hostUnreachable: "Host computer is offline or asleep. Wake it and try again.",
      urlBadHint: "Enter an https:// link from youtube.com or youtu.be.",
      fileTooBig: "File exceeds the 500 MiB limit.",
      fileBadExt: "Unsupported file format.",
      lockoutMsg: "Too many attempts. Wait {s} seconds.",
      sessionEnded: "Session ended.",
      legal: "Legal Notice: Use this tool only for content you own, content under open/Creative Commons licenses, public domain works, or with explicit permission from the rights holder.",
      errors: {
        INVALID_URL: "Invalid link. Make sure it is a valid https:// YouTube URL.",
        RATE_LIMITED: "Too many requests. Please wait a moment.",
        UNAUTHORIZED: "Invalid token or session expired. Please sign in again.",
        NETWORK_OFFLINE: "No internet connection. YouTube downloads are disabled.",
        FORBIDDEN_ORIGIN_HOST: "Request blocked due to invalid Origin or Host.",
        LIMIT_EXCEEDED: "File size or duration exceeds the allowed limit.",
        CANCELLED: "Job cancelled.",
        EXPIRED: "Result file has expired and was auto-deleted.",
        "error.live_stream_unsupported": "Live streams are not supported.",
        "error.drm_protected": "This video is DRM-protected and cannot be downloaded.",
        "error.ffmpeg_missing": "FFmpeg is missing on the host computer.",
        GENERIC: "System error. Please try again.",
      },
    },
  };

  let lang = "id";
  let ytFmt = "mp3";
  let cvFmt = "mp3";
  let authenticated = false;
  let activeJobId = null;
  let lastJobPayload = null;
  let pollTimer = null;
  let statusTimer = null;
  let lockoutTimer = null;
  let selectedFile = null;
  let fetchFails = 0;
  let serverInternet = "unknown";
  let lastDisplayKind = "checking";
  let lastDisplayAt = 0;

  const $ = (id) => document.getElementById(id);

  function safePrefGet(k, fallback) {
    try { return localStorage.getItem(k) || fallback; } catch (_e) { return fallback; }
  }
  function safePrefSet(k, v) {
    try { localStorage.setItem(k, v); } catch (_e) {}
  }
  function mapError(code) {
    const errs = COPY[lang].errors;
    return errs[code] || errs.GENERIC;
  }
  function showToast(msg) {
    const t = $("toast-region");
    t.textContent = msg;
    t.classList.remove("hidden");
    setTimeout(() => t.classList.add("hidden"), 3200);
  }

  function setLang(next) {
    lang = next === "en" ? "en" : "id";
    safePrefSet("unduhin_lang", lang);
    document.documentElement.lang = lang;
    $("btn-lang-id").setAttribute("aria-checked", String(lang === "id"));
    $("btn-lang-en").setAttribute("aria-checked", String(lang === "en"));
    const c = COPY[lang];
    ROUTES.forEach((r) => { $("nav-label-" + r).textContent = c.nav[r]; });
    $("auth-heading").textContent = c.authHeading;
    $("auth-desc").textContent = c.authDesc;
    $("token-label").textContent = c.tokenLabel;
    $("btn-auth").textContent = c.btnAuth;
    $("btn-paste-token").textContent = c.btnPaste;
    $("end-session-text").textContent = c.endSession;
    $("yt-heading").textContent = c.ytHeading;
    $("url-label").textContent = c.urlLabel;
    $("paste-url-text").textContent = c.btnPaste;
    $("format-label").textContent = c.formatLabel;
    $("btn-submit-text").textContent = c.btnSubmit;
    $("job-panel-heading").textContent = c.jobPanelHeading;
    $("job-empty").textContent = c.jobEmpty;
    $("yt-offline-text").textContent = c.offlineNote;
    $("btn-go-convert").textContent = c.goConvert;
    $("convert-heading").textContent = c.convertHeading;
    $("drop-title").textContent = c.dropTitle;
    $("drop-sub").textContent = c.dropSub;
    $("convert-format-label").textContent = c.convertFormatLabel;
    $("btn-convert").textContent = c.btnConvert;
    $("queue-heading").textContent = c.queueHeading;
    $("queue-empty").textContent = c.queueEmpty;
    $("sys-heading").textContent = c.sysHeading;
    $("sys-desc").textContent = c.sysDesc;
    $("sys-mode-label").textContent = c.sysModeLabel;
    $("set-heading").textContent = c.setHeading;
    $("set-lang-label").textContent = c.setLang;
    $("set-theme-label").textContent = c.setTheme;
    $("theme-auto-lbl").textContent = c.themeAuto;
    $("theme-light-lbl").textContent = c.themeLight;
    $("theme-dark-lbl").textContent = c.themeDark;
    $("set-glass-label").textContent = c.setGlass;
    $("set-glass-help").textContent = c.setGlassHelp;
    $("set-glass-sys").textContent = c.setGlassSys;
    const isGlassOn = document.documentElement.getAttribute("data-glass") !== "off";
    $("glass-state-lbl").textContent = isGlassOn ? c.glassOn : c.glassOff;
    $("btn-download").textContent = c.btnDownload;
    $("btn-retry").textContent = c.btnRetry;
    $("btn-reset").textContent = c.btnReset;
    $("btn-cancel").textContent = c.btnCancel;
    $("dlg-title").textContent = c.dlgTitle;
    $("dlg-desc").textContent = c.dlgDesc;
    $("btn-dlg-cancel").textContent = c.dlgCancel;
    $("btn-dlg-confirm").textContent = c.dlgConfirm;
    $("legal-text").textContent = c.legal;
    $("step-validating").textContent = c.steps[0];
    $("step-downloading").textContent = c.steps[1];
    $("step-converting").textContent = c.steps[2];
    $("step-done").textContent = c.steps[3];
    renderConnectivity(true);
  }

  function applyTheme(theme) {
    const val = ["auto", "light", "dark"].includes(theme) ? theme : "auto";
    document.documentElement.setAttribute("data-theme", val);
    safePrefSet("unduhin_theme", val);
    ["auto", "light", "dark"].forEach((t) => $("theme-" + t).setAttribute("aria-checked", String(t === val)));
  }

  function applyGlass(rawVal, systemReduced) {
    const safeVal = systemReduced ? "off" : window.UnduhinStatus.normalizeGlassPref(rawVal);
    document.documentElement.setAttribute("data-glass", safeVal);
    const btn = $("btn-glass-switch");
    btn.setAttribute("aria-checked", String(safeVal === "on"));
    btn.disabled = Boolean(systemReduced);
    $("set-glass-sys").classList.toggle("hidden", !systemReduced);
    $("glass-state-lbl").textContent = safeVal === "on" ? COPY[lang].glassOn : COPY[lang].glassOff;
    if (!systemReduced) safePrefSet("unduhin_glass", safeVal);
  }

  function initGlassPref() {
    try {
      const legacy = localStorage.getItem("unduhin_effect");
      if (legacy !== null) {
        const migrated = window.UnduhinStatus.migrateLegacyEffect(legacy);
        if (migrated !== null && !localStorage.getItem("unduhin_glass")) {
          safePrefSet("unduhin_glass", migrated);
        }
        localStorage.removeItem("unduhin_effect");
      }
    } catch (_e) {}
    const sysReduced = Boolean(
      window.matchMedia && window.matchMedia("(prefers-reduced-transparency: reduce)").matches
    );
    const stored = safePrefGet("unduhin_glass", "on");
    applyGlass(stored === "off" ? "off" : "on", sysReduced);
  }

  function navigate(route) {
    const target = ROUTES.includes(route) ? route : "unduhin";
    const r = target === "unduhin" ? "unduh" : target;
    ROUTES.forEach((name) => {
      $("view-" + name).classList.toggle("hidden", name !== r);
      const nav = $("nav-" + name);
      if (name === r) nav.setAttribute("aria-current", "page");
      else nav.removeAttribute("aria-current");
    });
    if (r === "antrean" && authenticated) loadQueue();
    if (r === "sistem" && authenticated) loadSystem();
  }

  function renderConnectivity(force) {
    const isLocal = ["127.0.0.1", "localhost"].includes(window.location.hostname);
    const out = window.UnduhinStatus.reduceStatus({
      authExpired: !authenticated && lastDisplayKind === "session_expired",
      deviceOnline: navigator.onLine,
      consecutiveFetchFails: fetchFails,
      serverInternet,
      isLocalHost: isLocal,
    });
    const now = Date.now();
    if (!force && out.kind !== lastDisplayKind && !window.UnduhinStatus.canSwitchDisplay(lastDisplayAt, now, 1500)) {
      return;
    }
    if (out.kind !== lastDisplayKind && lastDisplayKind !== "checking" && out.kind === "online") {
      showToast(COPY[lang].backOnline);
    }
    lastDisplayKind = out.kind;
    lastDisplayAt = now;
    const pill = $("status-pill");
    pill.className = "pill pill-" + out.tone;
    $("status-text").textContent = COPY[lang].status[out.kind] || COPY[lang].status.checking;
    $("yt-offline-note").classList.toggle("hidden", out.youtubeAllowed);
    $("btn-submit").disabled = !out.youtubeAllowed;
  }

  async function pollConnectivity() {
    if (!authenticated || document.visibilityState === "hidden") return;
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 4000);
    try {
      const res = await fetch("/api/status", { credentials: "same-origin", signal: ctrl.signal });
      clearTimeout(timer);
      if (res.status === 401) {
        handleSessionExpired();
        return;
      }
      if (res.ok) {
        const data = await res.json();
        fetchFails = 0;
        serverInternet = data.internet || "unknown";
      } else {
        fetchFails += 1;
      }
    } catch (_e) {
      clearTimeout(timer);
      fetchFails += 1;
    }
    renderConnectivity(false);
    scheduleStatusPoll();
  }

  function scheduleStatusPoll() {
    if (statusTimer) clearTimeout(statusTimer);
    if (!authenticated || document.visibilityState === "hidden") return;
    const delay = window.UnduhinStatus.nextPollDelayMs(fetchFails);
    statusTimer = setTimeout(pollConnectivity, delay);
  }

  function handleSessionExpired() {
    authenticated = false;
    lastDisplayKind = "session_expired";
    if (statusTimer) clearTimeout(statusTimer);
    if (pollTimer) clearInterval(pollTimer);
    $("app-shell").classList.remove("is-authed");
    $("app-sidebar").classList.add("hidden");
    $("workspace").classList.add("hidden");
    $("main-nav").classList.add("hidden");
    $("btn-end-session").classList.add("hidden");
    $("auth-card").classList.remove("hidden");
    renderConnectivity(true);
  }

  async function apiJson(url, method, bodyObj) {
    const opts = { method, credentials: "same-origin", headers: { "X-Unduhin-CSRF": "1" } };
    if (bodyObj !== undefined) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(bodyObj);
    }
    return fetch(url, opts);
  }

  function startLockoutCountdown(seconds) {
    if (lockoutTimer) clearInterval(lockoutTimer);
    let left = seconds;
    const el = $("lockout-timer");
    el.classList.remove("hidden");
    const tick = () => {
      if (left <= 0) {
        clearInterval(lockoutTimer);
        el.classList.add("hidden");
        return;
      }
      el.textContent = COPY[lang].lockoutMsg.replace("{s}", String(left));
      left -= 1;
    };
    tick();
    lockoutTimer = setInterval(tick, 1000);
  }

  async function authenticate(token) {
    $("auth-error").classList.add("hidden");
    try {
      const res = await apiJson("/api/auth/session", "POST", { token });
      if (!res.ok) {
        $("auth-error").textContent = mapError(res.status === 429 ? "RATE_LIMITED" : "UNAUTHORIZED");
        $("auth-error").classList.remove("hidden");
        if (res.status === 429) startLockoutCountdown(300);
        return;
      }
      authenticated = true;
      fetchFails = 0;
      $("token-input").value = "";
      $("app-shell").classList.add("is-authed");
      $("app-sidebar").classList.remove("hidden");
      $("auth-card").classList.add("hidden");
      $("workspace").classList.remove("hidden");
      $("main-nav").classList.remove("hidden");
      $("btn-end-session").classList.remove("hidden");
      navigate(window.location.hash.replace(/^#\/?/, "") || "unduh");
      pollConnectivity();
    } catch (_e) {
      $("auth-error").textContent = COPY[lang].hostUnreachable;
      $("auth-error").classList.remove("hidden");
    }
  }

  function validateUrlInline(raw) {
    const val = raw.trim();
    const meta = $("url-meta");
    $("host-chip").classList.add("hidden");
    $("url-hint").classList.add("hidden");
    if (!val) {
      meta.classList.add("hidden");
      return;
    }
    meta.classList.remove("hidden");
    try {
      const u = new URL(val);
      const h = u.hostname.toLowerCase();
      if (u.protocol === "https:" && ALLOWED_HOSTS.has(h)) {
        $("host-chip").textContent = h;
        $("host-chip").classList.remove("hidden");
        return;
      }
    } catch (_e) {}
    $("url-hint").textContent = COPY[lang].urlBadHint;
    $("url-hint").classList.remove("hidden");
  }

  function handleFilePick(file) {
    selectedFile = null;
    $("file-picked").classList.add("hidden");
    $("file-hint").classList.add("hidden");
    $("btn-convert").disabled = true;
    if (!file) return;
    const dot = file.name.lastIndexOf(".");
    const ext = dot >= 0 ? file.name.slice(dot).toLowerCase() : "";
    if (!ALLOWED_EXTS.has(ext)) {
      $("file-hint").textContent = COPY[lang].fileBadExt;
      $("file-hint").classList.remove("hidden");
      return;
    }
    if (file.size > MAX_UPLOAD_BYTES) {
      $("file-hint").textContent = COPY[lang].fileTooBig;
      $("file-hint").classList.remove("hidden");
      return;
    }
    selectedFile = file;
    const mb = (file.size / (1024 * 1024)).toFixed(1);
    $("file-picked").textContent = `${file.name} (${mb} MiB)`;
    $("file-picked").classList.remove("hidden");
    $("btn-convert").disabled = false;
  }

  function updateStepper(status) {
    const order = ["validating", "downloading", "converting", "done"];
    const idx = order.indexOf(status);
    order.forEach((s, i) => {
      const el = $("step-" + s);
      el.classList.remove("active", "done");
      if (status === "done" || (idx > i && idx !== -1)) el.classList.add("done");
      else if (idx === i) el.classList.add("active");
    });
  }

  async function triggerDownload(jobId, safeTitle) {
    const url = `/api/jobs/${encodeURIComponent(jobId)}/download`;
    const isIos = /iPad|iPhone|iPod/.test(navigator.userAgent);
    const standalone = window.navigator.standalone === true || window.matchMedia("(display-mode: standalone)").matches;
    if (isIos && standalone && navigator.share) {
      const res = await fetch(url, { credentials: "same-origin" });
      if (!res.ok) return;
      const blob = await res.blob();
      const ext = res.headers.get("content-type") === "audio/mpeg" ? ".mp3" : ".mp4";
      const f = new File([blob], (safeTitle || "media") + ext, { type: blob.type });
      await navigator.share({ files: [f] });
      return;
    }
    const a = document.createElement("a");
    a.href = url;
    a.download = "";
    document.body.appendChild(a);
    a.click();
    a.remove();
  }

  async function pollJob() {
    if (!activeJobId || !authenticated) return;
    try {
      const res = await fetch(`/api/jobs/${encodeURIComponent(activeJobId)}`, { credentials: "same-origin" });
      if (res.status === 401) {
        handleSessionExpired();
        return;
      }
      if (!res.ok) return;
      const data = await res.json();
      $("job-title").textContent = data.title_safe || activeJobId;
      const pct = Math.round(data.progress_pct || 0);
      $("job-pct").textContent = `${pct}%`;
      $("job-progress").value = pct;
      updateStepper(data.status);

      if (data.status === "done") {
        clearInterval(pollTimer);
        $("btn-cancel").classList.add("hidden");
        $("btn-download").classList.remove("hidden");
        $("btn-reset").classList.remove("hidden");
        $("btn-download").onclick = () => triggerDownload(activeJobId, data.title_safe);
        if (typeof data.ttl_remaining_seconds === "number") {
          const mins = Math.max(1, Math.ceil(data.ttl_remaining_seconds / 60));
          $("job-ttl").textContent = COPY[lang].ttlMin.replace("{m}", String(mins));
          $("job-ttl").classList.remove("hidden");
        }
      } else if (data.status === "failed" || data.status === "cancelled" || data.status === "expired") {
        clearInterval(pollTimer);
        $("btn-cancel").classList.add("hidden");
        $("btn-reset").classList.remove("hidden");
        if (data.status === "failed") {
          $("btn-retry").classList.remove("hidden");
          $("job-error").textContent = mapError(data.error_code || "GENERIC");
          $("job-error").classList.remove("hidden");
        } else if (data.status === "expired") {
          $("job-error").textContent = mapError("EXPIRED");
          $("job-error").classList.remove("hidden");
        }
      }
    } catch (_e) {
      $("job-error").textContent = COPY[lang].hostUnreachable;
      $("job-error").classList.remove("hidden");
    }
  }

  function openJobPanel(jobId) {
    activeJobId = jobId;
    $("job-empty").classList.add("hidden");
    $("job-active").classList.remove("hidden");
    $("job-error").classList.add("hidden");
    $("job-ttl").classList.add("hidden");
    $("btn-download").classList.add("hidden");
    $("btn-retry").classList.add("hidden");
    $("btn-reset").classList.add("hidden");
    $("btn-cancel").classList.remove("hidden");
    if (pollTimer) clearInterval(pollTimer);
    pollTimer = setInterval(pollJob, 1000);
    pollJob();
  }

  async function loadQueue() {
    try {
      const res = await fetch("/api/jobs", { credentials: "same-origin" });
      if (!res.ok) return;
      const data = await res.json();
      const list = $("queue-list");
      while (list.firstChild) list.removeChild(list.firstChild);
      const items = data.jobs || [];
      $("queue-empty").classList.toggle("hidden", items.length > 0);
      items.forEach((j) => {
        const li = document.createElement("li");
        li.className = "queue-item";
        const span = document.createElement("span");
        span.textContent = `${j.title_safe || j.job_id} (${j.mode.toUpperCase()}) - ${j.status} ${Math.round(j.progress_pct || 0)}%`;
        li.appendChild(span);
        if (j.status === "done") {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "btn-secondary";
          btn.textContent = COPY[lang].btnDownload;
          btn.addEventListener("click", () => triggerDownload(j.job_id, j.title_safe));
          li.appendChild(btn);
        }
        list.appendChild(li);
      });
    } catch (_e) {}
  }

  async function loadSystem() {
    try {
      const res = await fetch("/api/system", { credentials: "same-origin" });
      if (!res.ok) return;
      const d = await res.json();
      const c = COPY[lang];
      const lbl = (v) => (v === "ok" ? c.sysOk : v === "warn" ? c.sysWarn : c.sysMissing);
      $("sys-ffmpeg").textContent = lbl(d.ffmpeg);
      $("sys-deno").textContent = lbl(d.deno);
      $("sys-ytdlp").textContent = lbl(d.ytdlp);
      $("sys-mode").textContent = d.mode === "remote" ? c.sysRemote : c.sysLocal;
    } catch (_e) {}
  }

  document.addEventListener("DOMContentLoaded", () => {
    setLang(safePrefGet("unduhin_lang", "id"));
    applyTheme(safePrefGet("unduhin_theme", "auto"));
    initGlassPref();

    $("btn-lang-id").addEventListener("click", () => setLang("id"));
    $("btn-lang-en").addEventListener("click", () => setLang("en"));
    ["auto", "light", "dark"].forEach((t) => $("theme-" + t).addEventListener("click", () => applyTheme(t)));
    $("btn-glass-switch").addEventListener("click", () => {
      if ($("btn-glass-switch").disabled) return;
      const next = document.documentElement.getAttribute("data-glass") === "off" ? "on" : "off";
      applyGlass(next, false);
    });

    window.addEventListener("hashchange", () => {
      if (authenticated) navigate(window.location.hash.replace(/^#\/?/, ""));
    });
    window.addEventListener("online", () => pollConnectivity());
    window.addEventListener("offline", () => renderConnectivity(true));
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible") pollConnectivity();
      else if (statusTimer) clearTimeout(statusTimer);
    });

    if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
      $("btn-paste-token").classList.remove("hidden");
      $("btn-paste-url").classList.remove("hidden");
      $("btn-paste-token").addEventListener("click", async () => {
        try { $("token-input").value = (await navigator.clipboard.readText()).trim(); } catch (_e) {}
      });
      $("btn-paste-url").addEventListener("click", async () => {
        try {
          const txt = (await navigator.clipboard.readText()).trim();
          $("url-input").value = txt;
          validateUrlInline(txt);
        } catch (_e) {}
      });
    }

    $("btn-toggle-token").addEventListener("click", () => {
      const inp = $("token-input");
      const show = inp.type === "password";
      inp.type = show ? "text" : "password";
      $("btn-toggle-token").setAttribute("aria-pressed", String(show));
    });
    $("auth-form").addEventListener("submit", (e) => {
      e.preventDefault();
      authenticate($("token-input").value.trim());
    });

    ["fmt-mp4", "fmt-mp3"].forEach((id) => {
      $(id).addEventListener("click", () => {
        ytFmt = $(id).dataset.fmt;
        $("fmt-mp4").setAttribute("aria-checked", String(ytFmt === "mp4"));
        $("fmt-mp3").setAttribute("aria-checked", String(ytFmt === "mp3"));
      });
    });
    ["cfmt-mp4", "cfmt-mp3"].forEach((id) => {
      $(id).addEventListener("click", () => {
        cvFmt = $(id).dataset.cfmt;
        $("cfmt-mp4").setAttribute("aria-checked", String(cvFmt === "mp4"));
        $("cfmt-mp3").setAttribute("aria-checked", String(cvFmt === "mp3"));
      });
    });

    $("url-input").addEventListener("input", (e) => validateUrlInline(e.target.value));
    $("btn-go-convert").addEventListener("click", () => { window.location.hash = "#/konversi"; });

    $("file-input").addEventListener("change", (e) => handleFilePick(e.target.files[0]));
    const dz = $("drop-zone");
    dz.addEventListener("dragover", (e) => { e.preventDefault(); dz.classList.add("drag-over"); });
    dz.addEventListener("dragleave", () => dz.classList.remove("drag-over"));
    dz.addEventListener("drop", (e) => {
      e.preventDefault();
      dz.classList.remove("drag-over");
      if (e.dataTransfer.files[0]) handleFilePick(e.dataTransfer.files[0]);
    });

    const submitYt = async (payload) => {
      lastJobPayload = payload;
      const res = await apiJson("/api/jobs", "POST", payload);
      if (!res.ok) {
        const d = await res.json().catch(() => ({}));
        showToast(mapError((d.detail && d.detail.code) || (res.status === 429 ? "RATE_LIMITED" : "INVALID_URL")));
        return;
      }
      const data = await res.json();
      openJobPanel(data.job_id);
    };

    $("job-form").addEventListener("submit", (e) => {
      e.preventDefault();
      submitYt({ url: $("url-input").value.trim(), format: ytFmt });
    });

    $("convert-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!selectedFile) return;
      const fd = new FormData();
      fd.append("file", selectedFile);
      fd.append("format", cvFmt);
      const res = await fetch("/api/convert", {
        method: "POST",
        credentials: "same-origin",
        headers: { "X-Unduhin-CSRF": "1" },
        body: fd,
      });
      if (!res.ok) {
        const d = await res.json().catch(() => ({}));
        showToast(mapError((d.detail && d.detail.code) || "GENERIC"));
        return;
      }
      const data = await res.json();
      window.location.hash = "#/unduh";
      openJobPanel(data.job_id);
    });

    $("btn-cancel").addEventListener("click", async () => {
      if (activeJobId) await apiJson(`/api/jobs/${encodeURIComponent(activeJobId)}/cancel`, "POST", {});
    });
    $("btn-reset").addEventListener("click", () => {
      $("job-active").classList.add("hidden");
      $("job-empty").classList.remove("hidden");
      activeJobId = null;
    });
    $("btn-retry").addEventListener("click", () => {
      if (lastJobPayload) submitYt(lastJobPayload);
    });

    $("btn-end-session").addEventListener("click", () => $("revoke-dialog").showModal());
    $("btn-dlg-cancel").addEventListener("click", () => $("revoke-dialog").close());
    $("btn-dlg-confirm").addEventListener("click", async () => {
      await apiJson("/api/auth/revoke", "POST", {});
      $("revoke-dialog").close();
      handleSessionExpired();
      showToast(COPY[lang].sessionEnded);
    });

    if ("serviceWorker" in navigator) {
      navigator.serviceWorker.register("/sw.js").catch(() => {});
    }

    const hash = window.location.hash || "";
    const tokMatch = hash.match(/^#(?:token|t)=(.+)$/);
    if (tokMatch) {
      const tok = decodeURIComponent(tokMatch[1]);
      history.replaceState(null, "", window.location.pathname);
      if (tok) authenticate(tok);
    }
  });
})();
