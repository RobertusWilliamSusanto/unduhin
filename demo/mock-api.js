(function () {
  "use strict";

  let simOnline = true;
  let simFmt = "mp3";
  let timer = null;
  const $ = (id) => document.getElementById(id);

  function showRoute(route) {
    ["unduh", "konversi", "pengaturan"].forEach((r) => {
      $("view-" + r).classList.toggle("hidden", r !== route);
      const nav = $("nav-" + r);
      if (r === route) nav.setAttribute("aria-current", "page");
      else nav.removeAttribute("aria-current");
    });
  }

  function updateSimNet() {
    const out = window.UnduhinStatus.reduceStatus({
      deviceOnline: true,
      serverInternet: simOnline ? "up" : "down",
      isLocalHost: true,
    });
    $("status-pill").className = "pill pill-" + out.tone;
    $("status-text").textContent = simOnline ? "Online (Demo)" : "Offline (Demo)";
    $("btn-sim-net").textContent = simOnline ? "Simulasikan Offline" : "Simulasikan Online";
    $("btn-demo-submit").disabled = !simOnline;
  }

  document.addEventListener("DOMContentLoaded", () => {
    window.addEventListener("hashchange", () => {
      const r = window.location.hash.replace(/^#\/?/, "");
      if (["unduh", "konversi", "pengaturan"].includes(r)) showRoute(r);
    });

    $("btn-sim-net").addEventListener("click", () => {
      simOnline = !simOnline;
      updateSimNet();
    });

    ["mp4", "mp3"].forEach((f) => {
      $("dfmt-" + f).addEventListener("click", () => {
        simFmt = f;
        $("dfmt-mp4").setAttribute("aria-checked", String(f === "mp4"));
        $("dfmt-mp3").setAttribute("aria-checked", String(f === "mp3"));
      });
    });

    $("demo-job-form").addEventListener("submit", (e) => {
      e.preventDefault();
      if (!simOnline) return;
      if (timer) clearInterval(timer);
      $("demo-job-empty").classList.add("hidden");
      $("demo-job-active").classList.remove("hidden");
      $("demo-job-title").textContent = `Contoh Audio Berlisensi Terbuka (CC-BY).${simFmt}`;
      let pct = 0;
      const stages = ["Memvalidasi...", "Mengunduh (simulasi)...", "Mengonversi (simulasi)...", "Siap (Simulasi selesai)"];
      timer = setInterval(() => {
        pct = Math.min(100, pct + 25);
        $("demo-job-pct").textContent = `${pct}%`;
        $("demo-progress").value = pct;
        $("demo-job-state").textContent = stages[Math.min(3, Math.floor(pct / 30))];
        if (pct >= 100) clearInterval(timer);
      }, 350);
    });

    $("demo-file").addEventListener("change", (e) => {
      const f = e.target.files[0];
      if (!f) return;
      const mb = (f.size / (1024 * 1024)).toFixed(2);
      $("demo-file-info").textContent = `${f.name} (${mb} MiB) — simulasi lokal, tidak diunggah`;
      $("demo-file-info").classList.remove("hidden");
    });

    ["auto", "light", "dark"].forEach((t) => {
      $("dtheme-" + t).addEventListener("click", () => {
        document.documentElement.setAttribute("data-theme", t);
        ["auto", "light", "dark"].forEach((x) => $("dtheme-" + x).setAttribute("aria-checked", String(x === t)));
      });
    });
    $("btn-demo-glass").addEventListener("click", () => {
      const next = document.documentElement.getAttribute("data-glass") === "off" ? "on" : "off";
      document.documentElement.setAttribute("data-glass", next);
      $("btn-demo-glass").setAttribute("aria-checked", String(next === "on"));
      $("demo-glass-lbl").textContent = next === "on" ? "Efek kaca: Nyala" : "Efek kaca: Mati";
    });
  });
})();
