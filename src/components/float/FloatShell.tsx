import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { motion, LayoutGroup, AnimatePresence } from "framer-motion";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FloatPill } from "./FloatPill";
import { FloatSurface, SurfaceRequest } from "./FloatSurface";
import { FloatOrb, OrbNotificationState, OrbFocusState } from "./FloatOrb";
import { SplitBubble } from "./SplitBubble";
import { useAlbumArt } from "./useAlbumArt";
import { useArtColor } from "./useArtColor";
import {
  startWindowDrag,
  subscribeToMultiSessionState,
  subscribeToSessionPosition,
  subscribeToNotificationPresence,
  NotificationPresencePayload,
  NotificationItem,
  removeNotification,
  clearAllNotifications,
  getActiveNotifications,
  subscribeToFocusPresence,
  getFocusPresence,
  FocusPresencePayload,
  setHitRegions,
  subscribeToIslandHover,
  subscribeToWindowFocus,
  subscribeToAsk,
  subscribeToIslandCommand,
  changeVolume,
  subscribeToVolumeChanged,
  subscribeToPower,
  subscribeToPrivacy,
  getPrivacyState,
  subscribeToBluetoothDevice,
  isGlassSupported,
  glassEffectsEnabled,
  subscribeToGlassEffects,
  getBluetoothBattery,
  subscribeToFileDrag,
  subscribeToBrightness,
  subscribeToDownloads,
  checkForUpdate,
  subscribeToTextGrabbed,
  subscribeToMicMuted,
  getMicMuted,
  getIslandAttached,
  subscribeToIslandAttached,
  islandDragStarted,
  setBackdrop,
  glassProbe,
  islandLight,
  glassTone,
  onMacGlass,
  subscribeToGlassLight,
  islandBody,
  setClearGlass,
  PrivacyState,
  HitRect,
  getMultiSessionState,
  selectMediaSession,
  mediaPlayPause,
  mediaNext,
  mediaPrev,
} from "../../platform";
import { MediaSession, MultiSessionState, SessionPositionPayload } from "../../platform/media";
import { mediaTimeline } from "./mediaTimeline";
import { loadSettings, saveSettings, subscribeToSettings, FloatSettings } from "../../services/settings";
import { useActivities } from "../../activities/useActivities";
import { Activity, ActivityPriority, isStatusActivity } from "../../activities/types";
import { timer, useTimerState } from "../../activities/timerStore";
import { noteList } from "../../activities/notesStore";
import { focus, focusFinished, useFocusState } from "../../activities/focusStore";
import { useNextEvent } from "./Widgets";
import { MicOff } from "lucide-react";
import { playChime } from "./Timer";
import { shelf } from "./Shelf";
import { islandPath } from "../../island/shape";
import { shouldShowWelcome } from "./Welcome";
import "./FloatShell.css";
import { SPRING } from "../../motion/springs";

export type IslandVisualMode = "orb" | "compact" | "compactPreview" | "expanded";

// Notch geometry per state (logical px). The island hangs flush from the
// top edge, so only its bottom corners are rounded.
// MacBook Pro notch proportions (~6:1).
const NOTCH_IDLE_WIDTH = 196;
const NOTCH_IDLE_HEIGHT = 32;
const ACTIVITY_HEIGHT = 36;
const PREVIEW_HEIGHT = 50;
const PREVIEW_EXTRA_WIDTH = 30;
const NOTIFICATION_HEIGHT = 62;
const NOTIFICATION_MIN_WIDTH = 340;
const DROP_WIDTH = 360;
const DROP_HEIGHT = 86;
const BUBBLE_SIZE = 38;
// Floating shapes (the orb, and the pill once dragged off the edge) sit
// just below the top of the window.
const FLOAT_TOP = 8;
// Apple-style continuous corners (see island/shape.ts); capsules stay circular.
const CORNER_SMOOTHING = 0.6;
// Concave ears joining the docked notch to the screen edge.
const EAR_SIZE = 7;
const FLOATING_IDLE_WIDTH = 150;
const FLOATING_IDLE_HEIGHT = 36;
// The detached pill (default shape) docks a few px below the screen edge,
// like the Dynamic Island on iPhone and the new MacBook Pro.
const PILL_DOCK_TOP = 6;
const SURFACE_WIDTH = 580;
// 12 px taller than before, so the inset is 16 on every side (concentric
// corners need an equal inset), with room for the same content.
const SURFACE_HEIGHT = 256;
const NOTIF_PREVIEW_WIDTH = 240;
const NOTIF_PREVIEW_HEIGHT = 56;
const QUICK_ACTIONS_WIDTH = 176;
const QUICK_ACTIONS_HEIGHT = 48;

// Must match the native window width (window.rs) and #root's padding-top.
const WINDOW_WIDTH = 720;
const HIT_PADDING = 4;
const BUBBLE_GAP = 8;
// Long enough for the morph spring to settle before hit regions shrink.
const MORPH_SETTLE_MS = 700;
const NOTIFICATION_DWELL_MS = 3500;
const VOLUME_HUD_MS = 1600;
const STATUS_HUD_MS = 2600;
const TIMER_DONE_MS = 10_000;
const NOTE_ADDED_MS = 2_500;
const DOWNLOAD_MS = 7000;
// A call banner stays until the call's notification goes away, at most this long.
const CALL_MAX_MS = 45_000;
// A download within this long of a Nearby Share notification came from it.
const NEARBY_WINDOW_MS = 120_000;
// Touch: a flick opens/closes; moving the island needs a short hold first.
const TOUCH_SWIPE_PX = 14;
const TOUCH_HOLD_TO_MOVE_MS = 350;
const VOLUME_STEP = 0.02;
const WHEEL_NOTCH = 100;
const SKIP_COOLDOWN_MS = 600;
const SWIPE_DISMISS_PX = 12;

const DOUBLE_TAP_WINDOW_MS = 250;

/** "hsl(210 60% 64%)" (useArtColor's format) as 0-255 RGB. */
function hslToRgb(color: string): [number, number, number] | null {
  const m = /hsl\(([\d.]+)\s+([\d.]+)%\s+([\d.]+)%\)/.exec(color);
  if (!m) return null;
  const [h, s, l] = [+m[1], +m[2] / 100, +m[3] / 100];
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
  return [f(0), f(8), f(4)];
}

/** Liquid motion's shadow, the same as the web body's drop-shadows: the album
 *  deep shadow under the open solid panel, the album glow while music plays,
 *  a soft one under glass, and none on the docked pill. */
function liquidShadow(glowColor: string | null, glass: boolean, expanded: boolean) {
  const glow = glowColor ? hslToRgb(glowColor) : null;
  if (!glass && expanded) return { shadow: [0, 0, 0, 128] as [number, number, number, number], shadowBlur: 28, shadowY: 16 };
  if (glow) return { shadow: [...glow, 82] as [number, number, number, number], shadowBlur: 9, shadowY: 3 };
  if (glass) return { shadow: [0, 0, 0, 36] as [number, number, number, number], shadowBlur: 32, shadowY: 16 };
  return { shadow: [0, 0, 0, 0] as [number, number, number, number], shadowBlur: 0, shadowY: 0 };
}
const IDLE_TO_ORB_DELAY_MS = 3000;
const HOVER_OPEN_MS = { short: 140, normal: 280, long: 550 };
const HOVER_CLOSE_MS = 320;

// Morph spring per Animation Intensity, Apple's presets: subtle is `.smooth`
// (never overshoots), balanced `.snappy` (the Dynamic Island's slight
// bounce), expressive `.bouncy`.
const MORPH_SPRINGS = {
  subtle: SPRING.smooth,
  balanced: SPRING.snappy,
  expressive: SPRING.bouncy,
};
// How far the island squishes while pressed.
const PRESS_SCALE = { subtle: 0.985, balanced: 0.97, expressive: 0.955 };
const PRESS_SPRING = SPRING.press;

// --- Glass that adapts -----------------------------------------------------
// Like macOS 26, glass over something bright turns light and its labels turn
// dark (FloatShell.css). The brightness around the island (glassprobe.rs,
// 0..1) flips it, with a gap between the two thresholds so it doesn't
// flicker at the edge, and the change is eased over LIGHT_MS.
const LIGHT_ON = 0.6;
const LIGHT_OFF = 0.42;
const LIGHT_MS = 350;
/** The glass fill's opacity for a Glass Tint setting, dark (0) to light (1). */
const glassFill = (tint: number, light: number) => tint * 0.5 * (1 - light) + (0.3 + tint * 0.4) * light;

const getRestingDestination = (cfg: FloatSettings): "orb" | "compact" => {
  if (cfg.idleBehavior === "alwaysOrb") return "orb";
  if (cfg.idleBehavior === "alwaysPill") return "compact";
  return cfg.rememberedRestingMode ?? "compact";
};

const FloatShell: React.FC = () => {
  // First run (or first launch after upgrading to 2.0) opens on the welcome.
  const [visualMode, setVisualMode] = useState<IslandVisualMode>(() =>
    shouldShowWelcome() ? "expanded" : getRestingDestination(loadSettings())
  );
  const [multiState, setMultiState] = useState<MultiSessionState | null>(null);
  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(null);
  const [notificationState, setNotificationState] = useState<OrbNotificationState | null>(null);
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);
  const [notificationPreviewOpen, setNotificationPreviewOpen] = useState(false);
  const [quickActionsOpen, setQuickActionsOpen] = useState(false);
  const [focusState, setFocusState] = useState<OrbFocusState | null>(null);
  const [settings, setSettings] = useState<FloatSettings>(() => loadSettings());
  const [pillWidth, setPillWidth] = useState<number>(() => loadSettings().pillLength);
  const [orbSize, setOrbSize] = useState<number>(() => loadSettings().orbSize);

  const isExpanded = visualMode === "expanded";
  const previewTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const leaveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clickTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const lastClickTimeRef = useRef<number>(0);
  const notificationTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const idleToOrbTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  // `handle`: pressed on the open panel's handle, which moves the island.
  const dragStartRef = useRef<{ x: number; y: number; handle: boolean } | null>(null);
  const isDraggingRef = useRef(false);
  const shellRef = useRef<HTMLDivElement>(null);
  const hoveringRef = useRef(false);
  // The panel was opened by hovering, so leaving it closes it again.
  const openedByHoverRef = useRef(false);
  const [pressed, setPressed] = useState(false);
  const fileDragRef = useRef(false);
  // Which tab the panel should show when it opens from a command.
  const [surfaceRequest, setSurfaceRequest] = useState<SurfaceRequest | null>(null);
  const requestNonceRef = useRef(0);
  const requestTab = useCallback((tab: SurfaceRequest["tab"]) => {
    setSurfaceRequest({ tab, nonce: ++requestNonceRef.current });
  }, []);

  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const searchShowingRef = useRef(false);
  // Windows 10 has no real glass; the island stays solid there.
  const [glassSupported, setGlassSupported] = useState(true);
  const [glassEffects, setGlassEffects] = useState(true);
  useEffect(() => {
    isGlassSupported().then(setGlassSupported);
    // Battery Saver or Transparency effects off: Windows draws no blur.
    glassEffectsEnabled().then(setGlassEffects);
    const unlisten = subscribeToGlassEffects(setGlassEffects);
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);
  const pasteShowingRef = useRef(false);

  const visualModeRef = useRef(visualMode);
  visualModeRef.current = visualMode;

  const allSessions = multiState?.sessions || [];

  // Effective selected session ID:
  // Priority: explicit local selection > multiState.selectedSessionId > multiState.activeSessionId > first session with media > first session
  const effectiveSelectedId = (selectedSessionId && allSessions.some(s => s.id === selectedSessionId))
    ? selectedSessionId
    : (multiState?.selectedSessionId && allSessions.some(s => s.id === multiState.selectedSessionId))
    ? multiState.selectedSessionId
    : (multiState?.activeSessionId && allSessions.some(s => s.id === multiState.activeSessionId))
    ? multiState.activeSessionId
    : (allSessions.find(s => s.hasMedia || (s.title && s.title.trim().length > 0))?.id || allSessions[0]?.id || null);

  // Authoritative single-session snapshot: all displayed media fields MUST derive from this object
  const activeMedia: MediaSession | null = effectiveSelectedId
    ? allSessions.find(s => s.id === effectiveSelectedId) || null
    : null;

  // A running or paused timer / stopwatch is an ongoing activity.
  const timerState = useTimerState();
  const session = useFocusState();
  const sessionRef = useRef(session);
  sessionRef.current = session;
  const sessionDone = focusFinished(session);

  // --- Next meeting: in the island from 10 min before until 5 min after it starts.
  const nextEvent = useNextEvent();
  const [clock, setClock] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setClock(Date.now()), 15_000);
    return () => clearInterval(id);
  }, []);
  const [dismissedMeeting, setDismissedMeeting] = useState<string | null>(null);
  const meetingKey = nextEvent ? `${nextEvent.title}@${nextEvent.start}` : null;
  const meetingLive =
    !!nextEvent &&
    !nextEvent.allDay &&
    loadSettings().meetingAlerts &&
    meetingKey !== dismissedMeeting &&
    nextEvent.start - clock <= 10 * 60_000 &&
    clock < nextEvent.start + 5 * 60_000;
  const meetingSoon = meetingLive && nextEvent!.start - clock <= 2 * 60_000;

  // A meeting starting pauses a running focus session (once per meeting).
  const pausedForRef = useRef<string | null>(null);
  useEffect(() => {
    if (!meetingLive || !nextEvent || clock < nextEvent.start || pausedForRef.current === meetingKey) return;
    pausedForRef.current = meetingKey;
    if (sessionRef.current.phase === "focus" && !sessionRef.current.paused) focus.pause("meeting");
  }, [meetingLive, nextEvent, clock, meetingKey]);

  const ongoing = useMemo<Activity[]>(() => {
    const list: Activity[] = [];
    if (session.phase !== "idle") {
      list.push({
        kind: "session",
        id: "session",
        priority: sessionDone ? ActivityPriority.sessionEnd : ActivityPriority.session,
        state: session,
      });
    }
    if (meetingLive && nextEvent) {
      list.push({
        kind: "meeting",
        id: "meeting",
        priority: meetingSoon ? ActivityPriority.meetingNow : ActivityPriority.meeting,
        title: nextEvent.title,
        start: nextEvent.start,
        joinUrl: nextEvent.joinUrl,
      });
    }
    if (timerState.active) list.push({ kind: "timer", id: "timer", priority: ActivityPriority.timer, state: timerState });
    return list;
  }, [timerState, session, sessionDone, meetingLive, meetingSoon, nextEvent]);
  const { primary, secondary, show, dismissKind } = useActivities(activeMedia, ongoing);

  // --- Update available ---------------------------------------------------
  // Once a day (and shortly after launch) ask GitHub for the latest version.
  // A newer one is offered once in the island; Later hides it for that version.
  const updateOfferRef = useRef<{ version: string } | null>(null);
  const showUpdate = useCallback(
    (version: string, ms: number) =>
      show({ kind: "update", id: "update", priority: ActivityPriority.update, version }, ms),
    [show]
  );
  useEffect(() => {
    const KEY = "float_update_check_v1";
    const DAY = 24 * 60 * 60_000;
    const read = (): { at: number; dismissed: string } => {
      try {
        return { at: 0, dismissed: "", ...JSON.parse(localStorage.getItem(KEY) || "{}") };
      } catch {
        return { at: 0, dismissed: "" };
      }
    };
    const check = () => {
      if (!settingsRef.current.autoUpdateCheck) return;
      const saved = read();
      if (Date.now() - saved.at < DAY) return;
      checkForUpdate()
        .then((info) => {
          try {
            localStorage.setItem(KEY, JSON.stringify({ ...read(), at: Date.now() }));
          } catch {
            // Not saved; it checks again next time.
          }
          if (info.available && info.latest !== read().dismissed) {
            updateOfferRef.current = { version: info.latest };
            showUpdate(info.latest, 20_000);
          }
        })
        .catch(() => {});
    };
    const first = setTimeout(check, 20_000);
    const every = setInterval(check, 60 * 60_000);
    return () => {
      clearTimeout(first);
      clearInterval(every);
    };
  }, [showUpdate]);

  const handleUpdateLater = useCallback(() => {
    const version = updateOfferRef.current?.version;
    try {
      const KEY = "float_update_check_v1";
      const saved = JSON.parse(localStorage.getItem(KEY) || "{}");
      localStorage.setItem(KEY, JSON.stringify({ ...saved, dismissed: version ?? "" }));
    } catch {
      // Not saved; the offer may come back tomorrow.
    }
    dismissKind("update");
  }, [dismissKind]);

  // While downloading, keep the offer on screen; then let it fade away.
  const handleUpdateBusy = useCallback(
    (busy: boolean) => {
      const version = updateOfferRef.current?.version;
      if (version) showUpdate(version, busy ? 10 * 60_000 : 6000);
    },
    [showUpdate]
  );

  // A focus phase or break running out: a chime; the island shows the choice.
  useEffect(() => focus.onPhaseEnd(() => playChime()), []);

  // Notifications held during focus, summarised when it ends.
  const heldRef = useRef<string[]>([]);
  const focusActive = session.phase === "focus" && !sessionDone;
  useEffect(() => {
    if (focusActive || heldRef.current.length === 0) return;
    const held = heldRef.current;
    heldRef.current = [];
    const counts = new Map<string, number>();
    held.forEach((app) => counts.set(app, (counts.get(app) ?? 0) + 1));
    const apps = [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([app]) => app);
    show({ kind: "focusSummary", id: "focusSummary", priority: ActivityPriority.focusSummary, count: held.length, apps }, 8000);
  }, [focusActive, show]);

  useEffect(
    () =>
      timer.onFinish((durationMs, label) => {
        playChime();
        show({ kind: "timerDone", id: "timerDone", priority: ActivityPriority.timerDone, durationMs, label }, TIMER_DONE_MS);
      }),
    [show]
  );

  // Timers and notes sent by TIDE: done without opening the island.
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    subscribeToAsk((ask) => {
      if (ask.kind === "timer") {
        timer.start(ask.seconds * 1000, ask.label || undefined);
      } else {
        noteList.add(ask.text);
        const title = ask.text.trim().split("\n")[0].slice(0, 80);
        show({ kind: "noteAdded", id: "noteAdded", priority: ActivityPriority.noteAdded, title }, NOTE_ADDED_MS);
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, [show]);

  // Album-art accent tints the equalizer, progress and a soft glow.
  const accent = useArtColor(useAlbumArt(activeMedia));
  const accentGlow = !!accent && !!activeMedia?.isPlaying;
  const isNotificationActive = primary?.kind === "notification";
  // Any transient (notification, volume HUD...) holds the island awake.
  const hasTransient = primary !== null && primary.kind !== "media";
  const hasTransientRef = useRef(hasTransient);
  hasTransientRef.current = hasTransient;
  const primaryRef = useRef(primary);
  primaryRef.current = primary;

  const clearHoverTimers = useCallback(() => {
    if (previewTimerRef.current) {
      clearTimeout(previewTimerRef.current);
      previewTimerRef.current = null;
    }
    if (leaveTimerRef.current) {
      clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
  }, []);

  const clearClickTimer = useCallback(() => {
    if (clickTimerRef.current) {
      clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
    }
  }, []);

  const clearIdleToOrbTimer = useCallback(() => {
    if (idleToOrbTimerRef.current) {
      clearTimeout(idleToOrbTimerRef.current);
      idleToOrbTimerRef.current = null;
    }
  }, []);

  const transitionTo = useCallback((nextMode: IslandVisualMode, reason: string) => {
    console.log(`[ISLAND] visual: ${visualModeRef.current} -> ${nextMode} reason=${reason}`);
    clearHoverTimers();
    clearClickTimer();
    clearIdleToOrbTimer();
    lastClickTimeRef.current = 0;
    setNotificationPreviewOpen(false);
    setQuickActionsOpen(false);
    if (nextMode !== "expanded" || reason !== "hover-open") {
      openedByHoverRef.current = false;
    }
    if (nextMode !== "expanded") {
      // The next open starts on Home again.
      setSurfaceRequest(null);
      searchShowingRef.current = false;
    }
    setVisualMode(nextMode);
  }, [clearHoverTimers, clearClickTimer, clearIdleToOrbTimer]);

  const resetIdleToOrbTimer = useCallback(() => {
    clearIdleToOrbTimer();
    if (
      // Island mode (and "remember" after choosing the pill) never shrinks to the orb.
      getRestingDestination(settingsRef.current) !== "orb" ||
      hasTransientRef.current ||
      visualModeRef.current !== "compact" ||
      isDraggingRef.current ||
      hoveringRef.current
    ) {
      return;
    }

    idleToOrbTimerRef.current = setTimeout(() => {
      idleToOrbTimerRef.current = null;
      if (
        !isDraggingRef.current &&
        !hoveringRef.current &&
        visualModeRef.current === "compact" &&
        !hasTransientRef.current
      ) {
        console.log("[ISLAND] idle ~3s untouched -> morph to Orb");
        transitionTo("orb", "idle-to-orb");
      }
    }, IDLE_TO_ORB_DELAY_MS);
  }, [clearIdleToOrbTimer, transitionTo]);

  const handleDismissNotification = useCallback(() => {
    dismissKind("notification");
    setNotificationPreviewOpen(false);
  }, [dismissKind]);

  const handleDismissNotificationItem = useCallback((id: number) => {
    removeNotification(id);
    setNotifications((prev) => {
      const remaining = prev.filter((n) => n.id !== id);
      if (remaining.length === 0) {
        setNotificationState((state) => (state ? { ...state, hasNotification: false } : null));
      }
      return remaining;
    });
  }, []);

  const handleClearAllNotifications = useCallback(() => {
    clearAllNotifications();
    setNotifications([]);
    setNotificationState({
      hasNotification: false,
      isNew: false,
    });
    dismissKind("notification");
    setNotificationPreviewOpen(false);
  }, [dismissKind]);

  const handlePillClick = useCallback(() => {
    if (isDraggingRef.current) return;
    clearIdleToOrbTimer();
    if (primaryRef.current?.kind === "focusSummary") {
      requestTab("notifications");
      dismissKind("focusSummary");
    } else if (primaryRef.current?.kind === "session") {
      requestTab("timer");
    }
    // The double-click (pill -> orb) gesture only exists in the orb modes.
    // In Island mode a click opens at once instead of waiting it out.
    if (settingsRef.current.idleBehavior === "alwaysPill") {
      clearClickTimer();
      transitionTo("expanded", "user-click");
      return;
    }
    const now = Date.now();
    const timeSinceLastClick = now - lastClickTimeRef.current;

    if (timeSinceLastClick < DOUBLE_TAP_WINDOW_MS) {
      // Second tap inside window -> double tap to Orb
      clearClickTimer();
      lastClickTimeRef.current = 0;
      const currentSettings = loadSettings();
      if (currentSettings.rememberedRestingMode !== "orb") {
        saveSettings({ ...currentSettings, rememberedRestingMode: "orb" });
      }
      transitionTo("orb", "double-tap");
    } else {
      // First tap -> defer single click to Expanded
      lastClickTimeRef.current = now;
      clearClickTimer();
      clickTimerRef.current = setTimeout(() => {
        clickTimerRef.current = null;
        lastClickTimeRef.current = 0;
        if (!isDraggingRef.current) {
          transitionTo("expanded", "user-click");
        }
      }, DOUBLE_TAP_WINDOW_MS);
    }
  }, [clearClickTimer, clearIdleToOrbTimer, transitionTo, requestTab, dismissKind]);

  const handleOrbClick = useCallback(() => {
    if (isDraggingRef.current) return;
    clearIdleToOrbTimer();
    const now = Date.now();
    const timeSinceLastClick = now - lastClickTimeRef.current;

    if (timeSinceLastClick < DOUBLE_TAP_WINDOW_MS) {
      // Second tap on Orb -> toggle to Compact Pill
      clearClickTimer();
      lastClickTimeRef.current = 0;
      setNotificationPreviewOpen(false);
      setQuickActionsOpen(false);
      const currentSettings = loadSettings();
      if (currentSettings.rememberedRestingMode !== "compact") {
        saveSettings({ ...currentSettings, rememberedRestingMode: "compact" });
      }
      transitionTo("compact", "orb-double-tap");
    } else {
      // First tap on Orb -> record timestamp & evaluate preview / quick actions toggle
      lastClickTimeRef.current = now;
      clearClickTimer();
      if (notificationPreviewOpen) {
        clickTimerRef.current = setTimeout(() => {
          clickTimerRef.current = null;
          lastClickTimeRef.current = 0;
          if (!isDraggingRef.current) {
            setNotificationPreviewOpen(false);
            if (settings.idleBehavior === "alwaysPill") {
              transitionTo("compact", "preview-close");
            }
          }
        }, DOUBLE_TAP_WINDOW_MS);
      } else if (quickActionsOpen) {
        clickTimerRef.current = setTimeout(() => {
          clickTimerRef.current = null;
          lastClickTimeRef.current = 0;
          if (!isDraggingRef.current) {
            setQuickActionsOpen(false);
            if (settings.idleBehavior === "alwaysPill") {
              transitionTo("compact", "quick-actions-close");
            }
          }
        }, DOUBLE_TAP_WINDOW_MS);
      } else if (
        notificationState?.hasNotification &&
        settings.notificationPresence &&
        settings.notificationPreview
      ) {
        clickTimerRef.current = setTimeout(() => {
          clickTimerRef.current = null;
          lastClickTimeRef.current = 0;
          if (!isDraggingRef.current) {
            setNotificationPreviewOpen(true);
          }
        }, DOUBLE_TAP_WINDOW_MS);
      } else {
        // Single tap on Orb without active notification preview -> open Quick Actions
        clickTimerRef.current = setTimeout(() => {
          clickTimerRef.current = null;
          lastClickTimeRef.current = 0;
          if (!isDraggingRef.current) {
            setQuickActionsOpen(true);
          }
        }, DOUBLE_TAP_WINDOW_MS);
      }
    }
  }, [
    clearClickTimer,
    notificationPreviewOpen,
    quickActionsOpen,
    notificationState?.hasNotification,
    settings.notificationPresence,
    settings.notificationPreview,
    settings.idleBehavior,
    transitionTo,
  ]);

  const collapse = useCallback(() => {
    if (isDraggingRef.current) return;
    const dest = getRestingDestination(settings);
    transitionTo(dest, "user-collapse");
  }, [settings, transitionTo]);

  // Keyboard Escape: dismiss the topmost transient surface
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (visualModeRef.current === "expanded") {
        collapse();
      } else if (quickActionsOpen) {
        setQuickActionsOpen(false);
        if (settings.idleBehavior === "alwaysPill") {
          transitionTo("compact", "escape-quick-actions");
        }
      } else if (notificationPreviewOpen) {
        setNotificationPreviewOpen(false);
        if (settings.idleBehavior === "alwaysPill") {
          transitionTo("compact", "escape-notification-preview");
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [quickActionsOpen, notificationPreviewOpen, settings.idleBehavior, transitionTo, collapse]);

  // Clicking anywhere outside the island (the window losing focus) collapses it
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    subscribeToWindowFocus((focused) => {
      if (!focused && visualModeRef.current === "expanded") {
        collapse();
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, [collapse]);

  // Tray icon, global hotkey and second launches
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    subscribeToIslandCommand((command) => {
      const expanded = visualModeRef.current === "expanded";
      if (command === "controls") {
        requestTab("controls");
        if (!expanded) transitionTo("expanded", "command-controls");
        return;
      }
      if (command === "paste") {
        // The paste key toggles too.
        if (expanded && pasteShowingRef.current) {
          collapse();
          return;
        }
        requestTab("paste");
        if (!expanded) transitionTo("expanded", "command-paste");
        return;
      }
      if (command === "search") {
        // The search key toggles: press again to put it away.
        if (expanded && searchShowingRef.current) {
          collapse();
          return;
        }
        requestTab("search");
        if (!expanded) transitionTo("expanded", "command-search");
      } else if (command === "toggle" && expanded) {
        collapse();
      } else if (!expanded) {
        transitionTo("expanded", `command-${command}`);
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, [collapse, transitionTo, requestTab]);

  // Ambient idle timer: Compact Pill -> ~3s untouched -> Orb
  useEffect(() => {
    if (visualMode === "compact" && !hasTransient) {
      resetIdleToOrbTimer();
    } else {
      clearIdleToOrbTimer();
    }
    return () => {
      clearIdleToOrbTimer();
    };
  }, [visualMode, hasTransient, resetIdleToOrbTimer, clearIdleToOrbTimer]);

  useEffect(() => {
    return () => {
      clearHoverTimers();
      clearClickTimer();
      mediaTimeline.stop();
    };
  }, [clearHoverTimers, clearClickTimer]);

  // Listen to multi-session media state & position streaming safely
  useEffect(() => {
    let isMounted = true;
    let unlistenState: (() => void) | null = null;
    let unlistenPos: (() => void) | null = null;

    subscribeToMultiSessionState((payload: MultiSessionState) => {
      if (isMounted) setMultiState(payload);
    }).then((fn) => {
      if (isMounted) unlistenState = fn;
      else fn();
    });

    subscribeToSessionPosition((payload: SessionPositionPayload) => {
      if (!isMounted) return;
      setMultiState((prev) => {
        if (!prev) return prev;
        let changed = false;
        const updated = prev.sessions.map((sess) => {
          if (sess.id === payload.id) {
            if (sess.position === payload.position && sess.duration === payload.duration) {
              return sess;
            }
            changed = true;
            return {
              ...sess,
              position: payload.position,
              duration: payload.duration,
            };
          }
          return sess;
        });
        return changed ? { ...prev, sessions: updated } : prev;
      });
    }).then((fn) => {
      if (isMounted) unlistenPos = fn;
      else fn();
    });

    getMultiSessionState().then((res) => {
      if (isMounted && res) setMultiState(res);
    });

    return () => {
      isMounted = false;
      unlistenState?.();
      unlistenPos?.();
    };
  }, []);

  // The notification behind the current call banner, if any.
  const callNotificationRef = useRef<number | null>(null);

  // Listen to Windows notification presence events
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;

    subscribeToNotificationPresence((payload: NotificationPresencePayload) => {
      if (!isMounted) return;
      const cfg = settingsRef.current;

      // 1. Update persistent notification collection
      if (payload.initialItems) {
        setNotifications(payload.initialItems);
      }

      if (payload.item) {
        const incomingItem = payload.item;
        setNotifications((prev) => {
          const exists = prev.some((n) => n.id === incomingItem.id);
          if (exists) {
            return prev.map((n) => (n.id === incomingItem.id ? incomingItem : n));
          }
          return [incomingItem, ...prev];
        });
      }

      if (payload.removedId) {
        const remId = payload.removedId;
        // Answered, declined or missed: the ringing banner goes too.
        if (remId === callNotificationRef.current) {
          callNotificationRef.current = null;
          dismissKind("call");
        }
        setNotifications((prev) => prev.filter((n) => n.id !== remId));
      }

      // 2. Presence indicator, and a transient activity for new arrivals
      if (payload.hasNotification) {
        setNotificationState({
          hasNotification: true,
          isNew: payload.isNew,
          appId: payload.item?.appId,
          appName: payload.appName,
          title: payload.title,
          body: payload.body,
        });

        const item = payload.item;
        const appText = `${item?.appId ?? ""} ${payload.appName ?? ""}`.toLowerCase();
        if (payload.isNew && /nearby|nearshare/.test(appText)) {
          lastNearbyRef.current = Date.now();
        }
        // Phone Link rings as a toast; show it as a call activity instead.
        const isCall =
          payload.isNew &&
          /yourphone|phone link|phonelink/.test(appText) &&
          /incoming|calling|call from|is calling/i.test(`${payload.title ?? ""} ${payload.body ?? ""}`);
        if (isCall) {
          callNotificationRef.current = item?.id ?? null;
          const caller =
            payload.title && !/incoming call/i.test(payload.title) ? payload.title : payload.body || "Unknown caller";
          show(
            {
              kind: "call",
              id: "call",
              priority: ActivityPriority.call,
              caller: caller.replace(/^(incoming call|call) from\s*/i, ""),
              appId: item?.appId,
              appName: payload.appName,
            },
            CALL_MAX_MS
          );
        } else if (payload.isNew && cfg.notificationPresence) {
          const s = sessionRef.current;
          const focusing = s.phase === "focus" && !focusFinished(s);
          if (focusing && cfg.focusNotifications === "hold") {
            heldRef.current.push(payload.appName || "An app");
          }
          if (cfg.notificationPreview && !focusing) {
            const openedPreview = visualModeRef.current === "orb";
            if (openedPreview) {
              setNotificationPreviewOpen(true);
            }
            show(
              {
                kind: "notification",
                id: `notification:${payload.item?.id ?? Date.now()}`,
                priority: ActivityPriority.notification,
                appId: payload.item?.appId,
                appName: payload.appName,
                title: payload.title,
                body: payload.body,
              },
              NOTIFICATION_DWELL_MS,
              () => {
                if (openedPreview) setNotificationPreviewOpen(false);
              }
            );
          }

          if (notificationTimerRef.current) {
            clearTimeout(notificationTimerRef.current);
          }
          // Allow the one-shot arrival entrance animation (220ms) to complete and settle
          notificationTimerRef.current = setTimeout(() => {
            if (isMounted) {
              setNotificationState((prev) => (prev ? { ...prev, isNew: false } : prev));
            }
            notificationTimerRef.current = null;
          }, 500);
        }
      } else {
        // All active notifications cleared
        if (notificationTimerRef.current) {
          clearTimeout(notificationTimerRef.current);
          notificationTimerRef.current = null;
        }
        dismissKind("notification");
        if (callNotificationRef.current !== null) {
          callNotificationRef.current = null;
          dismissKind("call");
        }
        setNotificationPreviewOpen(false);
        setNotificationState({
          hasNotification: false,
          isNew: false,
        });
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });

    // The native seed event fires during startup, usually before this
    // listener exists, so fetch the current list explicitly.
    getActiveNotifications().then((items) => {
      if (!isMounted || items.length === 0) return;
      setNotifications((prev) => (prev.length > 0 ? prev : items));
      setNotificationState((prev) => prev ?? { hasNotification: true, isNew: false });
    });

    return () => {
      isMounted = false;
      if (notificationTimerRef.current) {
        clearTimeout(notificationTimerRef.current);
      }
      unlisten?.();
    };
  }, [show, dismissKind]);

  // Listen to Windows Focus / Quiet Hours presence events
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;

    subscribeToFocusPresence((payload: FocusPresencePayload) => {
      if (isMounted) {
        setFocusState({ status: payload.status });
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });

    getFocusPresence().then((res) => {
      if (isMounted && res) {
        setFocusState({ status: res.status });
      }
    });

    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, []);

  // Listen to user settings changes (e.g. pill length, orb size, notifications, idle behavior)
  useEffect(() => {
    return subscribeToSettings((newSettings) => {
      setSettings(newSettings);
      setPillWidth(newSettings.pillLength);
      setOrbSize(newSettings.orbSize);

      // If currently resting at idle (not expanded, not preview, not dragging), adapt to new idle destination
      setVisualMode((currentMode) => {
        if (currentMode === "orb" || currentMode === "compact") {
          const targetDest = getRestingDestination(newSettings);
          if (targetDest !== currentMode) {
            return targetDest;
          }
        }
        return currentMode;
      });
    });
  }, []);

  const handleQuickPrev = useCallback(() => {
    mediaPrev(activeMedia?.id);
    setQuickActionsOpen(false);
    if (settings.idleBehavior === "alwaysPill") {
      transitionTo("compact", "quick-action-prev");
    }
  }, [activeMedia?.id, settings.idleBehavior, transitionTo]);

  const handleQuickPlayPause = useCallback(() => {
    mediaPlayPause(activeMedia?.id);
    setQuickActionsOpen(false);
    if (settings.idleBehavior === "alwaysPill") {
      transitionTo("compact", "quick-action-playpause");
    }
  }, [activeMedia?.id, settings.idleBehavior, transitionTo]);

  const handleQuickNext = useCallback(() => {
    mediaNext(activeMedia?.id);
    setQuickActionsOpen(false);
    if (settings.idleBehavior === "alwaysPill") {
      transitionTo("compact", "quick-action-next");
    }
  }, [activeMedia?.id, settings.idleBehavior, transitionTo]);

  // Immediate synchronous session switch handler
  const handleSelectSession = useCallback((sessionId: string) => {
    console.log(`[SESSION SELECT] requested=${sessionId}`);
    const target = allSessions.find((s) => s.id === sessionId);
    if (target) {
      setSelectedSessionId(sessionId);
      console.log(`[SESSION SELECT] resolved=${sessionId}`);
      console.log(`[MEDIA SNAPSHOT] session=${target.id} title=${target.title || "none"} artist=${target.artist || "none"} position=${target.position ?? 0} duration=${target.duration ?? 0}`);
      console.log(`[MEDIA DISPLAY] session=${target.id}`);
      mediaTimeline.sync(
        target.id,
        target.title,
        target.position ?? 0,
        target.duration ?? 0,
        target.isPlaying
      );
    }
    selectMediaSession(sessionId);
  }, [allSessions]);

  // Sync authoritative state parameter updates to the central timeline manager
  useEffect(() => {
    if (activeMedia) {
      mediaTimeline.sync(
        activeMedia.id,
        activeMedia.title,
        activeMedia.position ?? 0,
        activeMedia.duration ?? 0,
        activeMedia.isPlaying
      );
    } else {
      mediaTimeline.sync(undefined, undefined, 0, 0, false);
    }
  }, [activeMedia?.id, activeMedia?.title, activeMedia?.position, activeMedia?.duration, activeMedia?.isPlaying]);

  // Hover comes from the native hit-test monitor: the window is click-through
  // outside the island, so DOM pointerenter/leave are not reliable.
  const handleHoverChange = (inside: boolean) => {
    hoveringRef.current = inside;
    if (!inside) setPressed(false);
    const mode = visualModeRef.current;
    clearHoverTimers();

    if (inside) {
      clearIdleToOrbTimer();
      if (isDraggingRef.current || mode === "expanded") return;
      if (mode === "orb" && !notificationPreviewOpen) {
        transitionTo("compact", "orb-hover");
      }
      if (settingsRef.current.openOnHover) {
        // Rest on the notch briefly and the whole panel opens. A passing
        // cursor, a drag, or a live banner/HUD never triggers it.
        const delay = HOVER_OPEN_MS[settingsRef.current.hoverDelay];
        const tryOpen = () => {
          if (!hoveringRef.current || isDraggingRef.current || hasTransientRef.current || fileDragRef.current) return;
          // Resting on a control (play/pause, dismiss) means "use it", not
          // "open": wait until the pointer is back on the island itself.
          if (shellRef.current?.querySelector("button:hover, [data-no-drag]:hover")) {
            previewTimerRef.current = setTimeout(tryOpen, delay);
            return;
          }
          openedByHoverRef.current = true;
          transitionTo("expanded", "hover-open");
        };
        previewTimerRef.current = setTimeout(tryOpen, delay);
      } else if (mode === "compact") {
        previewTimerRef.current = setTimeout(() => {
          if (!isDraggingRef.current) {
            transitionTo("compactPreview", "hover-dwell");
          }
        }, 200);
      }
    } else if (mode === "expanded") {
      if (openedByHoverRef.current) {
        leaveTimerRef.current = setTimeout(() => {
          // Stay open while the user is typing (e.g. a Wi-Fi password).
          const typing = document.activeElement instanceof HTMLInputElement && document.activeElement.type !== "range";
          if (!hoveringRef.current && !isDraggingRef.current && !typing) collapse();
        }, HOVER_CLOSE_MS);
      }
    } else if (mode === "compactPreview") {
      leaveTimerRef.current = setTimeout(() => {
        if (!isDraggingRef.current) {
          transitionTo("compact", "hover-leave");
        }
      }, 160);
    } else if (mode === "compact" && !hasTransientRef.current) {
      resetIdleToOrbTimer();
    }
  };
  const hoverHandlerRef = useRef(handleHoverChange);
  hoverHandlerRef.current = handleHoverChange;

  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    subscribeToIslandHover((inside) => hoverHandlerRef.current(inside)).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, []);

  // --- File drops onto the notch (Shelf) --------------------------------
  // Number of files being dragged over the window, or null.
  const [fileDrag, setFileDrag] = useState<number | null>(null);
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    subscribeToFileDrag((event) => {
      if (event.type === "enter") {
        setFileDrag(event.paths?.length || 1);
      } else if (event.type === "leave") {
        setFileDrag(null);
      } else if (event.type === "drop") {
        setFileDrag(null);
        if (event.paths.length > 0) {
          shelf.add(event.paths);
          show({ kind: "shelf", id: "shelf", priority: ActivityPriority.shelf, count: event.paths.length }, STATUS_HUD_MS);
        }
      }
    }).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, [show]);
  const showDrop = fileDrag !== null && !isExpanded;
  fileDragRef.current = fileDrag !== null;

  // --- Docked notch vs floating pill ------------------------------------
  // Docked to the top edge the island is the notch; dragged away it becomes
  // a floating pill until it's dropped back near the edge.
  const [attached, setAttached] = useState(true);
  useEffect(() => {
    let isMounted = true;
    let unlisten: (() => void) | null = null;
    getIslandAttached().then((value) => isMounted && setAttached(value));
    subscribeToIslandAttached((value) => isMounted && setAttached(value)).then((fn) => {
      if (isMounted) unlisten = fn;
      else fn();
    });
    return () => {
      isMounted = false;
      unlisten?.();
    };
  }, []);

  // --- Geometry & hit regions -------------------------------------------
  const isOrb = visualMode === "orb" && !showDrop;
  const orbOpen = isOrb && (notificationPreviewOpen || quickActionsOpen);
  const isPreview = visualMode === "compactPreview";

  let islandWidth: number;
  let islandHeight: number;
  let bottomRadius: number;
  if (isExpanded) {
    // Keep in step with --r-panel (index.css): the tiles inside are concentric with it.
    [islandWidth, islandHeight, bottomRadius] = [SURFACE_WIDTH, SURFACE_HEIGHT, 30];
  } else if (showDrop) {
    [islandWidth, islandHeight, bottomRadius] = [DROP_WIDTH, DROP_HEIGHT, 26];
  } else if (isOrb) {
    islandWidth = notificationPreviewOpen ? NOTIF_PREVIEW_WIDTH : quickActionsOpen ? QUICK_ACTIONS_WIDTH : orbSize;
    islandHeight = notificationPreviewOpen ? NOTIF_PREVIEW_HEIGHT : quickActionsOpen ? QUICK_ACTIONS_HEIGHT : orbSize;
    bottomRadius = orbOpen ? 24 : Math.round(orbSize / 2);
  } else if (primary?.kind === "notification") {
    [islandWidth, islandHeight, bottomRadius] = [Math.max(pillWidth, NOTIFICATION_MIN_WIDTH), NOTIFICATION_HEIGHT, 24];
  } else if (primary) {
    islandWidth = pillWidth + (isPreview ? PREVIEW_EXTRA_WIDTH : 0);
    islandHeight = isPreview ? PREVIEW_HEIGHT : ACTIVITY_HEIGHT;
    bottomRadius = isPreview ? 20 : 15;
  } else if (attached && settings.islandShape === "notch") {
    // Nothing live: a quiet notch; hovering reveals the time.
    islandWidth = isPreview ? pillWidth : NOTCH_IDLE_WIDTH;
    islandHeight = isPreview ? ACTIVITY_HEIGHT : NOTCH_IDLE_HEIGHT;
    bottomRadius = isPreview ? 15 : 11;
  } else {
    islandWidth = isPreview ? pillWidth : FLOATING_IDLE_WIDTH;
    islandHeight = isPreview ? ACTIVITY_HEIGHT : FLOATING_IDLE_HEIGHT;
    bottomRadius = 18;
  }
  // Notch: square top, flush with the edge. Pill (docked below the edge or
  // floating): a full capsule, or a rounded card when expanded.
  const docked = attached && !isOrb && settings.islandShape === "notch";
  if (!docked && !isExpanded && !isOrb) {
    bottomRadius = Math.round(islandHeight / 2);
  }
  const topRadius = docked ? 0 : bottomRadius;
  const islandTop = docked ? 0 : attached && !isOrb ? PILL_DOCK_TOP : FLOAT_TOP;

  const bubbleActivity =
    secondary && (visualMode === "compact" || visualMode === "compactPreview") ? secondary : null;
  const hasBubble = bubbleActivity !== null;

  // --- Surface: solid black or liquid glass ------------------------------
  // Auto = black while docked at the top (notch or pill), glass once it floats.
  const glass = glassSupported && glassEffects && (settings.visualStyle === "glass" || (settings.visualStyle === "auto" && !(attached && !isOrb)));
  const glassRef = useRef(glass);
  glassRef.current = glass;
  // Liquid motion: Windows draws and springs the body; the web view draws content.
  const liquid = settings.liquidMotion && glassSupported;
  const liquidRef = useRef(liquid);
  liquidRef.current = liquid;
  // How light liquid motion's native body is drawn (see below).
  const [liquidLight, setLiquidLight] = useState(0);
  // Mac glass makes the glass's whole material (see lens.hlsl), so while it
  // draws, the island lays no tinted veil of its own over it.
  const [macGlass, setMacGlass] = useState(false);
  useEffect(() => {
    let off: (() => void) | undefined;
    onMacGlass(setMacGlass).then((f) => (off = f));
    return () => off?.();
  }, []);
  useEffect(() => glassTone(liquidLight, settings.transparency), [liquidLight, settings.transparency]);
  // Floating pills and the orb are true capsules; everything else uses
  // continuous corners.
  const isCapsule = !docked && !isExpanded;
  const ear = docked ? EAR_SIZE : 0;

  // --- Outline ----------------------------------------------------------
  // The island's shape is one vector path (fill, rim and content clip). It
  // is redrawn imperatively on every animation frame of a morph, together
  // with the native blur backdrop, so nothing re-renders.
  const outlineRef = useRef<SVGGElement>(null);
  const clipRef = useRef<HTMLDivElement>(null);
  const frameRef = useRef({ width: islandWidth, height: islandHeight, y: islandTop, top: topRadius, bottom: bottomRadius, ear, scale: 1 });
  const smoothingRef = useRef(CORNER_SMOOTHING);
  smoothingRef.current = isCapsule ? 0 : CORNER_SMOOTHING;

  const drawFrame = useCallback(() => {
    const f = frameRef.current;
    const d = islandPath({
      width: f.width,
      height: f.height,
      topRadius: f.top,
      bottomRadius: f.bottom,
      ear: f.ear,
      smoothing: smoothingRef.current,
    });
    outlineRef.current?.querySelectorAll("path").forEach((path) => path.setAttribute("d", d));
    if (clipRef.current) clipRef.current.style.clipPath = `path("${d}")`;
    if (glassRef.current && !liquidRef.current) {
      const width = f.width * f.scale;
      setBackdrop({
        x: (WINDOW_WIDTH - width) / 2,
        y: f.y,
        width,
        height: f.height * f.scale,
        topRadius: f.top * f.scale,
        bottomRadius: f.bottom * f.scale,
      });
    }
  }, []);

  const syncFrame = (latest: Record<string, unknown>) => {
    const f = frameRef.current;
    const read = (key: string, current: number) => {
      const v = latest[key];
      return typeof v === "number" ? v : typeof v === "string" && v !== "" && !isNaN(parseFloat(v)) ? parseFloat(v) : current;
    };
    f.width = read("width", f.width);
    f.height = read("height", f.height);
    f.y = read("y", f.y);
    f.top = read("--island-top-r", f.top);
    f.bottom = read("--island-bottom-r", f.bottom);
    f.ear = read("--island-ear", f.ear);
    f.scale = read("scale", f.scale);
    drawFrame();
  };

  // First paint, and whenever the corner style flips without a morph.
  useLayoutEffect(drawFrame, [drawFrame, isCapsule]);

  // Clear glass (FLOAT's own Mac-style glass) or the system blur.
  useEffect(() => {
    setClearGlass(settings.clearGlass);
  }, [settings.clearGlass]);

  // Glass switching on or off outside a morph (e.g. from Settings).
  useEffect(() => {
    if (liquid) return;
    if (glass) drawFrame();
    else setBackdrop(null);
  }, [glass, liquid, drawFrame]);

  // Liquid motion: one message per change of shape; the compositor springs
  // the body there with the same spring as the content (MORPH_SPRINGS).
  const liquidShown = useRef(false);
  const lastPressScale = useRef(1);
  const pressScale = pressed && !isExpanded ? PRESS_SCALE[settings.animationIntensity] : 1;
  useEffect(() => {
    if (!liquid) {
      if (liquidShown.current) {
        liquidShown.current = false;
        islandBody(null);
        setBackdrop(null);
        drawFrame();
      }
      return;
    }
    // A press (or its release) springs back faster than a change of shape.
    const pressChanged = pressScale !== lastPressScale.current;
    lastPressScale.current = pressScale;
    const spring = pressChanged ? PRESS_SPRING : MORPH_SPRINGS[settings.animationIntensity];
    const mass = "mass" in spring ? (spring.mass as number) : 1;
    islandBody(
      {
        x: (WINDOW_WIDTH - islandWidth) / 2,
        y: islandTop,
        width: islandWidth,
        height: islandHeight,
        topRadius,
        bottomRadius,
        ear,
        smoothing: isCapsule ? 0 : CORNER_SMOOTHING,
        scale: pressScale,
        glass,
        tint: glassFill(settings.transparency, liquidLight),
        light: liquidLight,
        period: (2 * Math.PI) / Math.sqrt(spring.stiffness / mass),
        damping: spring.damping / (2 * Math.sqrt(spring.stiffness * mass)),
        ...liquidShadow(accentGlow ? accent : null, glass, isExpanded),
      },
      !liquidShown.current
    );
    liquidShown.current = true;
  }, [liquid, islandWidth, islandHeight, islandTop, topRadius, bottomRadius, ear, isCapsule, pressScale, glass, settings.transparency, liquidLight, settings.animationIntensity, accentGlow, accent, isExpanded]);

  // --- Light or dark glass: follows the brightness behind the glass --------
  const [behindLight, setBehindLight] = useState(0);
  useEffect(() => {
    const pending = subscribeToGlassLight(setBehindLight);
    return () => {
      pending.then((unlisten) => unlisten());
      glassProbe(null);
    };
  }, []);
  // Watch only while the island is glass, around where it settles.
  useEffect(() => {
    if (!glass) {
      glassProbe(null);
      setBehindLight(0);
      return;
    }
    glassProbe({ x: (WINDOW_WIDTH - islandWidth) / 2, y: islandTop, width: islandWidth, height: islandHeight, topRadius, bottomRadius });
  }, [glass, islandWidth, islandHeight, islandTop, topRadius, bottomRadius]);
  const [lightGlass, setLightGlass] = useState(false);
  useEffect(() => {
    if (!glass) setLightGlass(false);
    else if (behindLight >= LIGHT_ON) setLightGlass(true);
    else if (behindLight <= LIGHT_OFF) setLightGlass(false);
  }, [glass, behindLight]);
  const targetLight = lightGlass ? 1 : 0;
  const lightRef = useRef(0);
  // Eased over LIGHT_MS on the CSS variable; liquid motion's native body
  // follows in a few steps.
  useEffect(() => {
    const from = lightRef.current;
    if (Math.abs(from - targetLight) < 0.005) return;
    const start = performance.now();
    let frame = 0;
    let lastStep = Math.round(from * 5);
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / LIGHT_MS);
      const eased = t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
      const value = from + (targetLight - from) * eased;
      lightRef.current = value;
      shellRef.current?.style.setProperty("--glass-light", value.toFixed(3));
      const step = Math.round(value * 5);
      // In steps, for the native body and Mac glass (cheap to send).
      if (step !== lastStep || t === 1) {
        lastStep = step;
        setLiquidLight(t === 1 ? targetLight : step / 5);
      }
      if (t < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [targetLight]);

  // --- A highlight that moves with the glass -------------------------------
  // Light falls from above the middle of the screen: the lit rim and the
  // sheen turn toward it as the pill crosses the screen, and lag a little
  // while it's dragged, then settle on a spring.
  const rimGradientRef = useRef<SVGLinearGradientElement>(null);
  const glossGradientRef = useRef<SVGRadialGradientElement>(null);
  useEffect(() => {
    let tilt = 0;
    let lastX: number | null = null;
    let lastTime = 0;
    let frame = 0;
    let windowX = window.screenX;
    let lastDegrees = 0;
    const apply = () => {
      const screenLeft = (window.screen as Screen & { availLeft?: number }).availLeft ?? 0;
      const across = (windowX + WINDOW_WIDTH / 2 - screenLeft) / Math.max(1, window.screen.width);
      const side = Math.min(1, Math.max(0, across)) - 0.5;
      const degrees = Math.round((-side * 50 + tilt) * 2) / 2;
      rimGradientRef.current?.setAttribute("gradientTransform", `rotate(${degrees} 0.5 0.5)`);
      // The native glass (liquid motion's rim, clear glass's shading) follows
      // the light too; tell it only when it turns.
      if (glassRef.current && degrees !== lastDegrees) islandLight(degrees);
      lastDegrees = degrees;
      glossGradientRef.current?.setAttribute("cx", (0.3 - side * 0.5 - tilt / 80).toFixed(3));
    };
    const settle = () => {
      tilt *= 0.86;
      if (Math.abs(tilt) < 0.2) tilt = 0;
      apply();
      frame = tilt !== 0 ? requestAnimationFrame(settle) : 0;
    };
    apply();
    const pending = getCurrentWindow().onMoved(({ payload }) => {
      const now = performance.now();
      windowX = payload.x / (window.devicePixelRatio || 1);
      if (lastX !== null && now - lastTime < 120) {
        const velocity = (windowX - lastX) / Math.max(1, now - lastTime);
        tilt = Math.max(-14, Math.min(14, tilt * 0.6 - velocity * 6));
      }
      lastX = windowX;
      lastTime = now;
      if (!frame) frame = requestAnimationFrame(settle);
    });
    return () => {
      pending.then((unlisten) => unlisten());
      cancelAnimationFrame(frame);
    };
  }, []);

  const prevGeometryRef = useRef({ width: islandWidth, height: islandHeight });
  useEffect(() => {
    const regionsFor = (width: number, height: number): HitRect[] => {
      const left = (WINDOW_WIDTH - width) / 2;
      const regions: HitRect[] = [{
        x: left - HIT_PADDING,
        y: islandTop - HIT_PADDING,
        width: width + HIT_PADDING * 2,
        height: height + HIT_PADDING * 2,
      }];
      if (hasBubble) {
        regions.push({
          x: left + width + BUBBLE_GAP - HIT_PADDING,
          y: islandTop - HIT_PADDING,
          width: BUBBLE_SIZE + HIT_PADDING * 2,
          height: BUBBLE_SIZE + HIT_PADDING * 2,
        });
      }
      return regions;
    };

    // While morphing, cover both the old and new shape so the island never
    // turns click-through under the cursor mid-animation.
    const prev = prevGeometryRef.current;
    setHitRegions([
      ...regionsFor(Math.max(prev.width, islandWidth), Math.max(prev.height, islandHeight)),
      ...regionsFor(islandWidth, islandHeight),
    ]);
    prevGeometryRef.current = { width: islandWidth, height: islandHeight };

    const settle = setTimeout(() => setHitRegions(regionsFor(islandWidth, islandHeight)), MORPH_SETTLE_MS);
    return () => clearTimeout(settle);
  }, [islandWidth, islandHeight, islandTop, hasBubble]);

  const touchRef = useRef<{ touch: boolean; at: number }>({ touch: false, at: 0 });

  const handlePointerDown = (e: React.PointerEvent) => {
    // Roomier controls while the island is being used by touch.
    document.documentElement.dataset.input = e.pointerType === "touch" ? "touch" : "mouse";
    if (e.button === 1) {
      // Middle-click: play / pause, like a headset button.
      if (settingsRef.current.middleClickPlayPause && activeMedia?.hasMedia && visualModeRef.current !== "expanded") {
        e.preventDefault();
        mediaPlayPause(activeMedia.id);
      }
      return;
    }
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    const handle = !!target.closest("[data-drag-handle]");
    if (!handle && target.closest("button, a, input, [data-no-drag]")) {
      // Pressing a control is never the start of a hover-open.
      clearHoverTimers();
      return;
    }
    // The open panel moves only by its handle, and flicks closed only from
    // its top bar, so clicking, selecting and scrolling inside never drag it.
    if (visualModeRef.current === "expanded" && !handle && !target.closest(".float-surface-top-bar")) {
      clearHoverTimers();
      return;
    }

    clearHoverTimers();
    clearIdleToOrbTimer();
    isDraggingRef.current = false;
    dragStartRef.current = { x: e.screenX, y: e.screenY, handle };
    touchRef.current = { touch: e.pointerType === "touch", at: Date.now() };
    setPressed(true);
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    const start = dragStartRef.current;
    if (!start) return;
    const dx = e.screenX - start.x;
    const dy = e.screenY - start.y;

    // Touch: flick down to open, flick up to close. Moving the island
    // needs a short hold first, so a flick is never mistaken for a drag;
    // the panel's handle is for moving, so it moves at once.
    if (touchRef.current.touch && !start.handle) {
      const vertical = Math.abs(dy) > Math.abs(dx) * 1.4;
      const held = Date.now() - touchRef.current.at >= TOUCH_HOLD_TO_MOVE_MS;
      if (!held) {
        const expanded = visualModeRef.current === "expanded";
        if (vertical && !expanded && dy > TOUCH_SWIPE_PX && primaryRef.current?.kind !== "notification") {
          dragStartRef.current = null;
          setPressed(false);
          transitionTo("expanded", "touch-swipe-down");
        } else if (vertical && expanded && dy < -TOUCH_SWIPE_PX) {
          dragStartRef.current = null;
          collapse();
        }
        if (primaryRef.current?.kind !== "notification") return;
      }
    }

    // Swipe up on a notification banner dismisses it instead of dragging.
    if (primaryRef.current?.kind === "notification" && dy < -SWIPE_DISMISS_PX && Math.abs(dy) > Math.abs(dx)) {
      dragStartRef.current = null;
      setPressed(false);
      clearClickTimer();
      lastClickTimeRef.current = 0;
      handleDismissNotification();
      return;
    }
    const dist = Math.sqrt(dx * dx + dy * dy);
    const movable = visualModeRef.current !== "expanded" || start.handle;

    if (dist > 5 && movable) {
      clearHoverTimers();
      clearClickTimer();
      clearIdleToOrbTimer();
      lastClickTimeRef.current = 0;
      isDraggingRef.current = true;
      // The native drag loop swallows pointerup, so release the squish now.
      setPressed(false);
      // Pulling the notch off the edge turns it into a floating pill right
      // away; the native side reports where it lands when the drag ends.
      setAttached(false);
      islandDragStarted();

      if (visualModeRef.current === "compactPreview") {
        setVisualMode("compact");
      }
      startWindowDrag();
    }
  };

  const handlePointerUp = () => {
    dragStartRef.current = null;
    setPressed(false);
    setTimeout(() => {
      isDraggingRef.current = false;
    }, 100);
  };

  // --- Wheel gestures ------------------------------------------------------
  // Vertical: system volume. Horizontal (or Shift+wheel): previous/next track.
  const wheelRef = useRef({
    volumeDelta: 0,
    flushTimer: null as ReturnType<typeof setTimeout> | null,
    skip: 0,
    lastSkip: 0,
  });

  const showVolume = useCallback((state: { level: number; muted: boolean }) => {
    show(
      { kind: "volume", id: "volume", priority: ActivityPriority.volume, level: state.level, muted: state.muted },
      VOLUME_HUD_MS
    );
  }, [show]);

  const handleWheel = (e: React.WheelEvent) => {
    if (visualModeRef.current === "expanded") return;
    const cfg = settingsRef.current;
    // Scrolling means "adjust", not "open": cancel a pending hover-open.
    clearHoverTimers();
    const wheel = wheelRef.current;
    const horizontal = e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY);

    if (horizontal) {
      if (!cfg.scrollSkip || !activeMedia?.hasMedia) return;
      wheel.skip += e.shiftKey ? e.deltaY : e.deltaX;
      const now = Date.now();
      if (Math.abs(wheel.skip) >= WHEEL_NOTCH && now - wheel.lastSkip > SKIP_COOLDOWN_MS) {
        (wheel.skip > 0 ? mediaNext : mediaPrev)(activeMedia.id);
        wheel.skip = 0;
        wheel.lastSkip = now;
      }
      return;
    }

    if (!cfg.scrollVolume) return;
    // One mouse-wheel notch (deltaY 100) = 2%. Touchpads send many small
    // deltas, so batch them into one native call per flush.
    wheel.volumeDelta += (-e.deltaY / WHEEL_NOTCH) * VOLUME_STEP;
    if (!wheel.flushTimer) {
      wheel.flushTimer = setTimeout(() => {
        const delta = Math.max(-0.2, Math.min(0.2, wheel.volumeDelta));
        wheel.volumeDelta = 0;
        wheel.flushTimer = null;
        changeVolume(delta).then((state) => state && showVolume(state));
      }, 40);
    }
  };

  // --- Microphone mute ----------------------------------------------------
  const [micMuted, setMicMuted] = useState(false);
  useEffect(() => {
    getMicMuted().then((m) => setMicMuted(!!m));
    const unlisten = subscribeToMicMuted((muted) => {
      setMicMuted(muted);
      show({ kind: "mic", id: "mic", priority: ActivityPriority.mic, muted }, VOLUME_HUD_MS);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [show]);

  // --- System status activities ------------------------------------------
  // When Nearby Share last posted a notification (its files land in Downloads).
  const lastNearbyRef = useRef(0);
  const [privacy, setPrivacy] = useState<PrivacyState>({ microphone: null, camera: null });
  const privacyRef = useRef(privacy);

  useEffect(() => {
    let isMounted = true;
    const unlisteners: Promise<() => void>[] = [];

    // Hardware volume keys and other apps changing the volume.
    unlisteners.push(subscribeToVolumeChanged((state) => showVolume(state)));

    unlisteners.push(subscribeToTextGrabbed(({ text, lines }) => {
      show(
        { kind: "textCopied", id: "textCopied", priority: ActivityPriority.textCopied, lines, preview: text.split("\n")[0] ?? "" },
        STATUS_HUD_MS
      );
    }));

    unlisteners.push(subscribeToDownloads(({ name, path }) => {
      const nearby = Date.now() - lastNearbyRef.current < NEARBY_WINDOW_MS;
      show(
        { kind: "download", id: `download:${path}`, priority: ActivityPriority.download, name, path, nearby },
        DOWNLOAD_MS
      );
    }));

    unlisteners.push(subscribeToBrightness((level) => {
      show({ kind: "brightness", id: "brightness", priority: ActivityPriority.brightness, level }, VOLUME_HUD_MS);
    }));

    unlisteners.push(subscribeToBluetoothDevice(({ name, connected }) => {
      show(
        { kind: "bluetooth", id: "bluetooth", priority: ActivityPriority.bluetooth, device: name, connected },
        STATUS_HUD_MS
      );
      // Headsets report their battery a few seconds after connecting.
      if (connected) {
        const ask = (tries: number) =>
          getBluetoothBattery(name).then((battery) => {
            if (battery != null) {
              show(
                { kind: "bluetooth", id: "bluetooth", priority: ActivityPriority.bluetooth, device: name, connected, battery },
                STATUS_HUD_MS + 1000
              );
            } else if (tries > 1) {
              setTimeout(() => ask(tries - 1), 2500);
            }
          });
        setTimeout(() => ask(4), 2500);
      }
    }));

    unlisteners.push(subscribeToPower(({ percent, charging, low }) => {
      show(
        { kind: "battery", id: "battery", priority: ActivityPriority.battery, percent, charging, low },
        STATUS_HUD_MS
      );
    }));

    getPrivacyState().then((state) => {
      if (!isMounted) return;
      privacyRef.current = state;
      setPrivacy(state);
    });
    unlisteners.push(subscribeToPrivacy((next) => {
      const prev = privacyRef.current;
      privacyRef.current = next;
      setPrivacy(next);
      // Announce whichever device just started (or stopped) being used.
      const changed = (["camera", "microphone"] as const).find((d) => prev[d] !== next[d]);
      if (changed) {
        show(
          { kind: "privacy", id: "privacy", priority: ActivityPriority.privacy, device: changed, app: next[changed] },
          STATUS_HUD_MS
        );
      }
    }));

    return () => {
      isMounted = false;
      unlisteners.forEach((p) => p.then((fn) => fn()));
    };
  }, [show, showVolume]);

  // Announce Focus Assist turning on or off (not its initial state).
  const prevFocusRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    const status = focusState?.status;
    const prev = prevFocusRef.current;
    prevFocusRef.current = status;
    if (!prev || !status || status === "unknown" || prev === "unknown" || prev === status) return;
    show({ kind: "focus", id: "focus", priority: ActivityPriority.focus, active: status === "active" }, STATUS_HUD_MS);
  }, [focusState?.status, show]);

  const pillNotification: OrbNotificationState | null =
    primary?.kind === "notification"
      ? { hasNotification: true, appId: primary.appId, appName: primary.appName, title: primary.title, body: primary.body }
      : notificationState;

  return (
    <motion.div
      ref={shellRef}
      className={`float-shell ${liquid ? "native-body" : ""} ${accentGlow ? "accent-glow" : ""} ${docked ? "attached" : "floating"} ${glass ? "glass" : "solid"} ${glass && macGlass ? "mac-glass" : ""} ${isExpanded ? "expanded" : ""} ${isCapsule ? "capsule" : ""}`}
      onUpdate={syncFrame}
      style={accent ? ({ "--float-accent": accent } as React.CSSProperties) : undefined}
      animate={{
        width: islandWidth,
        height: islandHeight,
        y: islandTop,
        "--island-top-r": topRadius,
        "--island-bottom-r": bottomRadius,
        "--island-ear": ear,
        scale: pressScale,
      }}
      transition={{ ...MORPH_SPRINGS[settings.animationIntensity], scale: PRESS_SPRING }}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onWheel={handleWheel}
    >
      <svg className="island-outline" aria-hidden="true">
        <defs>
          {/* Glass: light catches the top-left and bottom-right corners. */}
          <linearGradient ref={rimGradientRef} id="island-rim" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#fff" stopOpacity="0.9" />
            <stop offset="0.18" stopColor="#fff" stopOpacity="0.3" />
            <stop offset="0.45" stopColor="#fff" stopOpacity="0.1" />
            <stop offset="0.6" stopColor="#fff" stopOpacity="0.1" />
            <stop offset="0.85" stopColor="#fff" stopOpacity="0.45" />
            <stop offset="1" stopColor="#fff" stopOpacity="0.7" />
          </linearGradient>
          <radialGradient ref={glossGradientRef} id="island-gloss" cx="0.3" cy="-0.2" r="1.1">
            <stop offset="0" stopColor="#fff" stopOpacity="0.18" />
            <stop offset="0.55" stopColor="#fff" stopOpacity="0" />
          </radialGradient>
          {/* The rim gathers light, like the edge of a lens, and the bottom sinks into shade. */}
          <linearGradient id="island-edge" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#fff" stopOpacity="0.2" />
            <stop offset="0.6" stopColor="#fff" stopOpacity="0.08" />
            <stop offset="1" stopColor="#000" stopOpacity="0.3" />
          </linearGradient>
          <filter id="island-edge-blur" x="-10%" y="-10%" width="120%" height="120%">
            <feGaussianBlur stdDeviation="6" />
          </filter>
        </defs>
        <g ref={outlineRef}>
          <clipPath id="island-shape">
            <path />
          </clipPath>
          <path className="island-fill" />
          <g clipPath="url(#island-shape)">
            <path className="island-edge" />
          </g>
          <path className="island-gloss" />
          <path className="island-rim" />
        </g>
      </svg>
      {(privacy.camera || privacy.microphone || micMuted) && (
        <span className="privacy-dots" aria-label="Camera or microphone in use">
          {micMuted && <MicOff className="privacy-mic-off" strokeWidth={2.6} aria-label="Microphone muted" />}
          {privacy.camera && <span className="privacy-dot camera" title={`Camera: ${privacy.camera}`} />}
          {privacy.microphone && <span className="privacy-dot microphone" title={`Microphone: ${privacy.microphone}`} />}
        </span>
      )}
      <div className="island-clip" ref={clipRef}>
      <LayoutGroup>
        {isExpanded ? (
          <FloatSurface
            key="surface"
            onCollapse={collapse}
            media={activeMedia}
            multiState={multiState}
            onSelectSession={handleSelectSession}
            notifications={notifications}
            onDismissNotification={handleDismissNotificationItem}
            onClearAllNotifications={handleClearAllNotifications}
            focusActive={focusState?.status === "active"}
            request={surfaceRequest}
            onTabChange={(tab) => {
              searchShowingRef.current = tab === "search";
              pasteShowingRef.current = tab === "paste";
            }}
          />
        ) : isOrb ? (
          <FloatOrb
            key="orb"
            media={activeMedia}
            onClick={handleOrbClick}
            notification={notificationState}
            focus={focusState}
            isPreviewOpen={notificationPreviewOpen}
            onClosePreview={() => {
              setNotificationPreviewOpen(false);
              if (settings.idleBehavior === "alwaysPill") {
                transitionTo("compact", "preview-close");
              }
            }}
            isQuickActionsOpen={quickActionsOpen}
            onCloseQuickActions={() => {
              setQuickActionsOpen(false);
              if (settings.idleBehavior === "alwaysPill") {
                transitionTo("compact", "quick-actions-close");
              }
            }}
            onPrev={handleQuickPrev}
            onPlayPause={handleQuickPlayPause}
            onNext={handleQuickNext}
            showPresence={settings.notificationPresence}
            showContent={settings.notificationContent}
          />
        ) : (
          <FloatPill
            key="pill"
            onClick={handlePillClick}
            media={activeMedia}
            sessionCount={allSessions.length}
            isPreview={visualMode === "compactPreview"}
            notification={pillNotification}
            isNotificationActive={isNotificationActive}
            onDismissNotification={handleDismissNotification}
            showContent={settings.notificationContent}
            idleClock={settings.idleClock}
            volume={primary?.kind === "volume" ? primary : null}
            status={isStatusActivity(primary) ? primary : null}
            timer={primary?.kind === "timer" ? primary : null}
            session={primary?.kind === "session" ? primary : null}
            meeting={primary?.kind === "meeting" ? primary : null}
            onDismissMeeting={() => setDismissedMeeting(meetingKey)}
            update={primary?.kind === "update" ? primary : null}
            onUpdateLater={handleUpdateLater}
            onUpdateBusy={handleUpdateBusy}
            dropCount={showDrop ? fileDrag : null}
            onVolumeChange={showVolume}
          />
        )}
      </LayoutGroup>
      </div>
      <AnimatePresence>
        {bubbleActivity && (
          <SplitBubble
            key={bubbleActivity.kind}
            activity={bubbleActivity}
            size={BUBBLE_SIZE}
            docked={docked}
            gap={BUBBLE_GAP}
            onClick={() => transitionTo("expanded", "bubble-click")}
          />
        )}
      </AnimatePresence>
    </motion.div>
  );
};

export default FloatShell;
