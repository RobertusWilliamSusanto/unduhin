(function () {
  "use strict";

  const COPY = {
    id: {
      subtitle: "Pengunduh & konverter media lokal (MP3 / MP4), tanpa iklan & pelacakan.",
      authHeading: "Hubungkan Sesi",
      authDesc: "Masukkan token sesi yang tampil di komputer utama Anda.",
      tokenLabel: "Token Sesi",
      btnAuth: "Masuk",
      downloadHeading: "Unduh dari YouTube",
      btnLogout: "Keluar",
      urlLabel: "Link Video YouTube (https://)",
      formatLabel: "Format Output",
      btnSubmit: "Mulai Unduh",
      convertHeading: "Konversi File Lokal (Mode Offline)",
      fileLabel: "Pilih file video/audio (maks 500 MiB)",
      convertFormatLabel: "Format Tujuan",
      btnConvert: "Konversi File",
      btnDownload: "Simpan File",
      btnCancel: "Batalkan",
      legal: "Catatan Legal: Gunakan alat ini hanya untuk konten milik sendiri, berlisensi terbuka/Creative Commons, domain publik, atau dengan izin pemilik hak cipta. Pengguna bertanggung jawab penuh atas kepatuhan terhadap syarat layanan platform dan hukum hak cipta setempat.",
      offlineBanner: "Tidak ada koneksi internet. Unduhan YouTube dinonaktifkan; Anda tetap bisa memakai konversi file lokal.",
      hostUnreachable: "Komputer utama (host) sedang mati atau tidur. Nyalakan komputer utama Anda lalu coba lagi.",
      errInvalidUrl: "Link tidak valid. Pastikan Anda menyalin link video YouTube yang benar (https://...).",
      errRateLimit: "Terlalu banyak permintaan. Coba lagi sebentar lagi.",
      errAuth: "Token tidak valid atau sesi berakhir. Silakan masuk ulang.",
      errGeneric: "Terjadi kesalahan sistem. Silakan coba lagi.",
    },
    en: {
      subtitle: "Local-first media downloader & converter (MP3 / MP4), zero ads & telemetry.",
      authHeading: "Connect Session",
      authDesc: "Enter the session token shown on your host computer.",
      tokenLabel: "Session Token",
      btnAuth: "Sign In",
      downloadHeading: "Download from YouTube",
      btnLogout: "Sign Out",
      urlLabel: "YouTube Video Link (https://)",
      formatLabel: "Output Format",
      btnSubmit: "Start Download",
      convertHeading: "Convert Local File (Offline Mode)",
      fileLabel: "Select video/audio file (max 500 MiB)",
      convertFormatLabel: "Target Format",
      btnConvert: "Convert File",
      btnDownload: "Save File",
      btnCancel: "Cancel",
      legal: "Legal Notice: Use this tool only for content you own, content under open/Creative Commons licenses, public domain works, or with explicit permission from the rights holder.",
      offlineBanner: "No internet connection. YouTube downloads are disabled; local file conversion remains available.",
      hostUnreachable: "Your host computer is offline or asleep. Wake your host computer and try again.",
      errInvalidUrl: "Invalid link. Please paste a valid YouTube https:// URL.",
      errRateLimit: "Too many requests. Please try again in a moment.",
      errAuth: "Invalid token or session expired. Please sign in again.",
      errGeneric: "System error. Please try again.",
    },
  };

  let lang = "id";
  let activeJobId = null;
  let pollTimer = null;

  const $ = (id) => document.getElementById(id);

  function setLang(next) {
    lang = next === "en" ? "en" : "id";
    const c = COPY[lang];
    $("subtitle").textContent = c.subtitle;
    $("auth-heading").textContent = c.authHeading;
    $("auth-desc").textContent = c.authDesc;
    $("token-label").textContent = c.tokenLabel;
    $("btn-auth").textContent = c.btnAuth;
    $("download-heading").textContent = c.downloadHeading;
    $("btn-logout").textContent = c.btnLogout;
    $("url-label").textContent = c.urlLabel;
    $("format-label").textContent = c.formatLabel;
    $("btn-submit").textContent = c.btnSubmit;
    $("convert-heading").textContent = c.convertHeading;
    $("file-label").textContent = c.fileLabel;
    $("convert-format-label").textContent = c.convertFormatLabel;
    $("btn-convert").textContent = c.btnConvert;
    $("btn-download").textContent = c.btnDownload;
    $("btn-cancel").textContent = c.btnCancel;
    $("legal-text").textContent = c.legal;
  }

  function showError(el, msg) {
    el.textContent = msg;
    el.classList.remove("hidden");
  }

  function clearError(el) {
    el.textContent = "";
    el.classList.add("hidden");
  }

  async function apiJson(url, method, bodyObj) {
    const opts = {
      method: method,
      credentials: "same-origin",
      headers: { "X-Unduhin-CSRF": "1" },
    };
    if (bodyObj !== undefined) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(bodyObj);
    }
    return fetch(url, opts);
  }

  async function authenticate(token) {
    clearError($("auth-error"));
    try {
      const res = await apiJson("/api/auth/session", "POST", { token });
      if (!res.ok) {
        const c = COPY[lang];
        showError($("auth-error"), res.status === 429 ? c.errRateLimit : c.errAuth);
        return;
      }
      $("auth-card").classList.add("hidden");
      $("main-card").classList.remove("hidden");
    } catch (_err) {
      showError($("auth-error"), COPY[lang].hostUnreachable);
    }
  }

  async function checkHealth() {
    try {
      const res = await fetch("/api/health", { credentials: "same-origin" });
      const data = await res.json();
      if (!data.internet_reachable) {
        $("health-banner").textContent = COPY[lang].offlineBanner;
        $("health-banner").classList.remove("hidden");
        $("btn-submit").disabled = true;
      } else {
        $("health-banner").classList.add("hidden");
        $("btn-submit").disabled = false;
      }
    } catch (_err) {
      $("health-banner").textContent = COPY[lang].hostUnreachable;
      $("health-banner").classList.remove("hidden");
    }
  }

  function isIosStandalone() {
    const isIos = /iPad|iPhone|iPod/.test(navigator.userAgent);
    const standalone = window.navigator.standalone === true ||
      window.matchMedia("(display-mode: standalone)").matches;
    return isIos && standalone;
  }

  async function triggerDownload(jobId, safeTitle) {
    const url = `/api/jobs/${encodeURIComponent(jobId)}/download`;
    if (isIosStandalone() && navigator.share) {
      const res = await fetch(url, { credentials: "same-origin" });
      if (!res.ok) return;
      const blob = await res.blob();
      const ext = res.headers.get("content-type") === "audio/mpeg" ? ".mp3" : ".mp4";
      const file = new File([blob], (safeTitle || "media") + ext, { type: blob.type });
      await navigator.share({ files: [file] });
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
        $("main-card").classList.add("hidden");
        $("auth-card").classList.remove("hidden");
        return;
      }
      if (!res.ok) return;
      const data = await res.json();
      $("job-title").textContent = data.title_safe || activeJobId;
      $("job-state").textContent = data.status;
      $("job-progress").value = data.progress_pct || 0;

      if (data.status === "done") {
        clearInterval(pollTimer);
        $("btn-cancel").classList.add("hidden");
        $("btn-download").classList.remove("hidden");
        $("btn-download").onclick = () => triggerDownload(activeJobId, data.title_safe);
      } else if (data.status === "failed" || data.status === "cancelled" || data.status === "expired") {
        clearInterval(pollTimer);
        $("btn-cancel").classList.add("hidden");
        if (data.error_message) {
          showError($("job-error"), data.error_message);
        }
      }
    } catch (_err) {
      showError($("job-error"), COPY[lang].hostUnreachable);
    }
  }

  function startPolling(jobId) {
    activeJobId = jobId;
    clearError($("job-error"));
    $("job-status-box").classList.remove("hidden");
    $("btn-download").classList.add("hidden");
    $("btn-cancel").classList.remove("hidden");
    if (pollTimer) clearInterval(pollTimer);
    pollTimer = setInterval(pollJob, 1000);
    pollJob();
  }

  document.addEventListener("DOMContentLoaded", () => {
    $("btn-lang-id").addEventListener("click", () => setLang("id"));
    $("btn-lang-en").addEventListener("click", () => setLang("en"));

    $("auth-form").addEventListener("submit", (e) => {
      e.preventDefault();
      authenticate($("token-input").value.trim());
    });

    $("btn-logout").addEventListener("click", async () => {
      await apiJson("/api/auth/logout", "POST", {});
      $("main-card").classList.add("hidden");
      $("auth-card").classList.remove("hidden");
    });

    $("job-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      clearError($("job-error"));
      const res = await apiJson("/api/jobs", "POST", {
        url: $("url-input").value.trim(),
        format: $("format-select").value,
      });
      if (!res.ok) {
        const c = COPY[lang];
        showError($("job-error"), res.status === 429 ? c.errRateLimit : c.errInvalidUrl);
        $("job-status-box").classList.remove("hidden");
        return;
      }
      const data = await res.json();
      startPolling(data.job_id);
    });

    $("convert-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      clearError($("job-error"));
      const file = $("file-input").files[0];
      if (!file) return;
      const fd = new FormData();
      fd.append("file", file);
      fd.append("format", $("convert-format").value);
      const res = await fetch("/api/convert", {
        method: "POST",
        credentials: "same-origin",
        headers: { "X-Unduhin-CSRF": "1" },
        body: fd,
      });
      if (!res.ok) {
        showError($("job-error"), COPY[lang].errGeneric);
        $("job-status-box").classList.remove("hidden");
        return;
      }
      const data = await res.json();
      startPolling(data.job_id);
    });

    $("btn-cancel").addEventListener("click", async () => {
      if (!activeJobId) return;
      await apiJson(`/api/jobs/${encodeURIComponent(activeJobId)}/cancel`, "POST", {});
    });

    if ("serviceWorker" in navigator) {
      navigator.serviceWorker.register("/sw.js").catch(() => {});
    }

    const hash = window.location.hash || "";
    if (hash.startsWith("#token=")) {
      const tok = decodeURIComponent(hash.slice(7));
      history.replaceState(null, "", window.location.pathname);
      if (tok) authenticate(tok);
    }

    checkHealth();
  });
})();
