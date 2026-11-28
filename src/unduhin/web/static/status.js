(function (root) {
  "use strict";

  const POLL_BASE_MS = 5000;
  const POLL_MAX_MS = 15000;
  const MIN_HOLD_MS = 1500;

  function reduceStatus(input) {
    const authExpired = Boolean(input.authExpired);
    const deviceOnline = input.deviceOnline !== false;
    const consecutiveFetchFails = Number(input.consecutiveFetchFails || 0);
    const serverInternet = input.serverInternet || "unknown";
    const isLocalHost = Boolean(input.isLocalHost);

    if (authExpired) {
      return { kind: "session_expired", tone: "err", youtubeAllowed: false };
    }
    if (!deviceOnline) {
      return {
        kind: isLocalHost ? "offline" : "device_offline",
        tone: "err",
        youtubeAllowed: false,
      };
    }
    if (consecutiveFetchFails >= 2) {
      return {
        kind: isLocalHost ? "offline" : "host_unreachable",
        tone: "err",
        youtubeAllowed: false,
      };
    }
    if (serverInternet === "down") {
      return {
        kind: isLocalHost ? "offline" : "internet_down",
        tone: "warn",
        youtubeAllowed: false,
      };
    }
    if (serverInternet === "up") {
      return { kind: "online", tone: "ok", youtubeAllowed: true };
    }
    return { kind: "checking", tone: "muted", youtubeAllowed: true };
  }

  function nextPollDelayMs(consecutiveFailures) {
    const fails = Math.max(0, Number(consecutiveFailures || 0));
    if (fails === 0) return POLL_BASE_MS;
    return Math.min(POLL_MAX_MS, POLL_BASE_MS * Math.pow(1.5, fails));
  }

  function canSwitchDisplay(lastChangeMs, nowMs, minHoldMs) {
    const hold = minHoldMs === undefined ? MIN_HOLD_MS : minHoldMs;
    return nowMs - lastChangeMs >= hold;
  }

  function normalizeGlassPref(raw) {
    return raw === "off" ? "off" : "on";
  }

  function migrateLegacyEffect(legacy) {
    if (legacy === "mati" || legacy === "off") return "off";
    if (legacy === "lembut" || legacy === "soft" || legacy === "penuh" || legacy === "full") return "on";
    return null;
  }

  const api = {
    reduceStatus,
    nextPollDelayMs,
    canSwitchDisplay,
    normalizeGlassPref,
    migrateLegacyEffect,
  };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
  root.UnduhinStatus = api;
})(typeof globalThis !== "undefined" ? globalThis : window);
