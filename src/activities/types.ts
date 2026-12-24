import { MediaSession } from "../platform/media";
import { TimerState } from "./timerStore";
import { FocusState } from "./focusStore";

/**
 * Live activities are the things the island can show. At most two are
 * visible at once: the highest-priority one owns the pill, and the next one
 * detaches into a split bubble beside it.
 */
export const ActivityPriority = {
  media: 10,
  // A running timer outranks music, which moves to the split bubble.
  timer: 30,
  // A meeting coming up soon, below a running focus session.
  meeting: 31,
  // A focus session outranks music and timers.
  session: 32,
  // What came in while you focused.
  focusSummary: 114,
  // The session ran out and needs a choice (Done / +5 / Break).
  sessionEnd: 116,
  // The meeting is about to start (or just has).
  meetingNow: 117,
  notification: 100,
  focus: 104,
  privacy: 105,
  bluetooth: 108,
  shelf: 112,
  battery: 110,
  // A newer FLOAT is out.
  update: 111,
  download: 113,
  timerDone: 115,
  // A ringing phone beats everything but your own adjustments.
  call: 118,
  // User-initiated feedback wins over everything else.
  textCopied: 119,
  noteAdded: 119,
  mic: 120,
  volume: 120,
  brightness: 120,
} as const;

export interface NotificationActivity {
  kind: "notification";
  id: string;
  priority: number;
  appId?: string;
  appName?: string;
  title?: string;
  body?: string;
}

export interface MediaActivity {
  kind: "media";
  id: string;
  priority: number;
  session: MediaSession;
}

export interface VolumeActivity {
  kind: "volume";
  id: string;
  priority: number;
  level: number;
  muted: boolean;
}

export interface BatteryActivity {
  kind: "battery";
  id: string;
  priority: number;
  percent: number;
  charging: boolean;
  low: boolean;
}

export interface PrivacyActivity {
  kind: "privacy";
  id: string;
  priority: number;
  device: "camera" | "microphone";
  /** App now using the device, or null when it stopped. */
  app: string | null;
}

export interface BluetoothActivity {
  kind: "bluetooth";
  id: string;
  priority: number;
  device: string;
  connected: boolean;
  /** Battery %, once the device reports it. */
  battery?: number | null;
}

export interface BrightnessActivity {
  kind: "brightness";
  id: string;
  priority: number;
  /** 0-100 */
  level: number;
}

export interface ShelfActivity {
  kind: "shelf";
  id: string;
  priority: number;
  /** Number of items just added. */
  count: number;
}

export interface DownloadActivity {
  kind: "download";
  id: string;
  priority: number;
  name: string;
  path: string;
  /** Arrived with Nearby Share rather than a browser download. */
  nearby: boolean;
}

export interface CallActivity {
  kind: "call";
  id: string;
  priority: number;
  caller: string;
  /** App showing the call (Phone Link), for its icon. */
  appId?: string;
  appName?: string;
}

export interface SessionActivity {
  kind: "session";
  id: string;
  priority: number;
  state: FocusState;
}

export interface MeetingActivity {
  kind: "meeting";
  id: string;
  priority: number;
  title: string;
  /** Unix ms. */
  start: number;
  joinUrl: string | null;
}

export interface MicActivity {
  kind: "mic";
  id: string;
  priority: number;
  muted: boolean;
}

export interface UpdateActivity {
  kind: "update";
  id: string;
  priority: number;
  version: string;
}

export interface TextCopiedActivity {
  kind: "textCopied";
  id: string;
  priority: number;
  lines: number;
  /** First line, for the preview. */
  preview: string;
}

export interface FocusSummaryActivity {
  kind: "focusSummary";
  id: string;
  priority: number;
  count: number;
  /** App names, most frequent first. */
  apps: string[];
}

export interface FocusActivity {
  kind: "focus";
  id: string;
  priority: number;
  active: boolean;
}

export interface TimerActivity {
  kind: "timer";
  id: string;
  priority: number;
  state: TimerState;
}

export interface TimerDoneActivity {
  kind: "timerDone";
  id: string;
  priority: number;
  durationMs: number;
  /** What it was for, if it was given a name. */
  label?: string;
}

export interface NoteAddedActivity {
  kind: "noteAdded";
  id: string;
  priority: number;
  /** The note's first line. */
  title: string;
}

export type Activity =
  | SessionActivity
  | MeetingActivity
  | FocusSummaryActivity
  | TextCopiedActivity
  | NoteAddedActivity
  | UpdateActivity
  | MicActivity
  | TimerActivity
  | TimerDoneActivity
  | NotificationActivity
  | MediaActivity
  | VolumeActivity
  | BatteryActivity
  | PrivacyActivity
  | FocusActivity
  | BluetoothActivity
  | ShelfActivity
  | DownloadActivity
  | CallActivity
  | BrightnessActivity;

/** Short system-status activities rendered by StatusHud. */
export type StatusActivity =
  | BatteryActivity
  | PrivacyActivity
  | FocusActivity
  | TimerDoneActivity
  | BluetoothActivity
  | ShelfActivity
  | DownloadActivity
  | CallActivity
  | FocusSummaryActivity
  | TextCopiedActivity
  | NoteAddedActivity
  | MicActivity
  | BrightnessActivity;

const STATUS_KINDS = new Set<string>(["battery", "privacy", "focus", "timerDone", "bluetooth", "shelf", "download", "call", "focusSummary", "textCopied", "noteAdded", "mic", "brightness"]);

export const isStatusActivity = (a: Activity | null): a is StatusActivity => a !== null && STATUS_KINDS.has(a.kind);

export type ActivityKind = Activity["kind"];
