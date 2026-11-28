(function () {
  "use strict";

  const MAX_UPLOAD_BYTES = 500 * 1024 * 1024;
  const ALLOWED_HOSTS = new Set([
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "youtu.be",
    "music.youtube.com",
  ]);
  const ALLOWED_EXTS = new Set([".mp4", ".mkv", ".webm", ".mov", ".mp3", ".wav", ".m4a", ".ogg", ".flac"]);

  const COPY = {
    id: {
      online: "Online",
      offline: "Offline",
      offlineBadge: "Offline",
      authHeading: "Hubungkan Sesi",
      authDesc: "Masukkan token sesi yang tampil di komputer utama Anda.",
      tokenLabel: "Token Sesi",
      btnAuth: "Masuk",
      btnPaste: "Tempel",
      tabYt: "YouTube",
      tabConvert: "Konversi File",
      endSession: "Akhiri sesi",
      ytHeading: "Unduh dari YouTube",
      urlLabel: "Link Video YouTube (https://)",
      formatLabel: "Format Output",
      btnSubmit: "Mulai Unduh",
      convertHeading: "Konversi File Lokal",
      dropTitle: "Pilih atau letakkan file video/audio",
      dropSub: "Maksimal 500 MiB (MP4, MKV, WebM, MOV, MP3, WAV, M4A, OGG, FLAC)",
      convertFormatLabel: "Format Tujuan",
      btnConvert: "Konversi File",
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
      ttlSec: "Dihapus otomatis dalam {s} detik",
      offlineNote: "Internet tidak tersedia. Unduhan YouTube dinonaktifkan; gunakan tab Konversi File.",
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
      online: "Online",
      offline: "Offline",
      offlineBadge: "Offline",
      authHeading: "Connect Session",
      authDesc: "Enter the session token shown on your host computer.",
      tokenLabel: "Session Token",
      btnAuth: "Sign In",
      btnPaste: "Paste",
      tabYt: "YouTube",
      tabConvert: "Convert File",
      endSession: "End session",
      ytHeading: "Download from YouTube",
      urlLabel: "YouTube Video Link (https://)",
      formatLabel: "Output Format",
      btnSubmit: "Start Download",
      convertHeading: "Convert Local File",
      dropTitle: "Choose or drop a video/audio file",
      dropSub: "Max 500 MiB (MP4, MKV, WebM, MOV, MP3, WAV, M4A, OGG, FLAC)",
      convertFormatLabel: "Target Format",
      btnConvert: "Convert File",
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
      ttlSec: "Auto-deleted in {s} sec",
      offlineNote: "No internet connection. YouTube downloads are disabled; use Convert File.",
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
  let activeJobId = null;
  let lastJobPayload = null;
  let pollTimer = null;
  let lockoutTimer = null;
  let selectedFile = null;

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
    $("btn-lang-id").setAttribute("aria-pressed", String(lang === "id"));
    $("btn-lang-en").setAttribute("aria-pressed", String(lang === "en"));
    const c = COPY[lang];
    $("auth-heading").textContent = c.authHeading;
    $("auth-desc").textContent = c.authDesc;
    $("token-label").textContent = c.tokenLabel;
    $("btn-auth").textContent = c.btnAuth;
    $("btn-paste-token").textContent = c.btnPaste;
    $("tab-youtube").textContent = c.tabYt;
    $("tab-convert-label").textContent = c.tabConvert;
    $("offline-badge").textContent = c.offlineBadge;
    $("btn-end-session").textContent = c.endSession;
    $("yt-heading").textContent = c.ytHeading;
    $("url-label").textContent = c.urlLabel;
    $("paste-url-text").textContent = c.btnPaste;
    $("format-label").textContent = c.formatLabel;
    $("btn-submit-text").textContent = c.btnSubmit;
    $("convert-heading").textContent = c.convertHeading;
    $("drop-title").textContent = c.dropTitle;
    $("drop-sub").textContent = c.dropSub;
    $("convert-format-label").textContent = c.convertFormatLabel;
    $("btn-convert").textContent = c.btnConvert;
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
  }

  function applyTheme(theme) {
    const val = ["auto", "light", "dark"].includes(theme) ? theme : "auto";
    document.documentElement.setAttribute("data-theme", val);
    $("theme-select").value = val;
    safePrefSet("unduhin_theme", val);
  }

  function applyEffect(eff) {
    const val = ["off", "soft", "full"].includes(eff) ? eff : "soft";
    document.documentElement.setAttribute("data-effect", val);
    $("effect-select").value = val;
    safePrefSet("unduhin_effect", val);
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
      $("token-input").value = "";
      $("auth-card").classList.add("hidden");
      $("workspace").classList.remove("hidden");
    } catch (_e) {
      $("auth-error").textContent = COPY[lang].hostUnreachable;
      $("auth-error").classList.remove("hidden");
    }
  }

  function validateUrlInline(raw) {
    const val = raw.trim();
    $("host-chip").classList.add("hidden");
    $("url-hint").classList.add("hidden");
    if (!val) return;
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
    if (!activeJobId) return;
    try {
      const res = await fetch(`/api/jobs/${encodeURIComponent(activeJobId)}`, { credentials: "same-origin" });
      if (res.status === 401) {
        clearInterval(pollTimer);
        $("workspace").classList.add("hidden");
        $("job-sheet").classList.add("hidden");
        $("auth-card").classList.remove("hidden");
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

  function openJobSheet(jobId) {
    activeJobId = jobId;
    $("job-sheet").classList.remove("hidden");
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

  async function checkHealth() {
    try {
      const res = await fetch("/api/health", { credentials: "same-origin" });
      const data = await res.json();
      const online = Boolean(data.internet_reachable);
      const pill = $("net-pill");
      pill.textContent = online ? COPY[lang].online : COPY[lang].offline;
      pill.className = online ? "pill pill-info" : "pill pill-warn";
      $("offline-badge").classList.toggle("hidden", online);
      $("yt-offline-note").textContent = COPY[lang].offlineNote;
      $("yt-offline-note").classList.toggle("hidden", online);
      $("btn-submit").disabled = !online;
    } catch (_e) {
      $("net-pill").textContent = COPY[lang].offline;
      $("net-pill").className = "pill pill-warn";
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    setLang(safePrefGet("unduhin_lang", "id"));
    applyTheme(safePrefGet("unduhin_theme", "auto"));
    applyEffect(safePrefGet("unduhin_effect", "soft"));

    $("btn-lang-id").addEventListener("click", () => setLang("id"));
    $("btn-lang-en").addEventListener("click", () => setLang("en"));
    $("theme-select").addEventListener("change", (e) => applyTheme(e.target.value));
    $("effect-select").addEventListener("change", (e) => applyEffect(e.target.value));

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

    const switchTab = (tab) => {
      const isYt = tab === "yt";
      $("tab-youtube").setAttribute("aria-selected", String(isYt));
      $("tab-convert").setAttribute("aria-selected", String(!isYt));
      $("panel-youtube").classList.toggle("hidden", !isYt);
      $("panel-convert").classList.toggle("hidden", isYt);
    };
    $("tab-youtube").addEventListener("click", () => switchTab("yt"));
    $("tab-convert").addEventListener("click", () => switchTab("cv"));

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
      openJobSheet(data.job_id);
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
      openJobSheet(data.job_id);
    });

    $("btn-cancel").addEventListener("click", async () => {
      if (activeJobId) await apiJson(`/api/jobs/${encodeURIComponent(activeJobId)}/cancel`, "POST", {});
    });
    $("btn-reset").addEventListener("click", () => {
      $("job-sheet").classList.add("hidden");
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
      $("workspace").classList.add("hidden");
      $("job-sheet").classList.add("hidden");
      $("auth-card").classList.remove("hidden");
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

    checkHealth();
  });
})();
