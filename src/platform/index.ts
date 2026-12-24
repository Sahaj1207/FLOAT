/**
 * FLOAT — Platform Abstraction Layer
 *
 * Isolates all platform-specific (Tauri / OS) calls behind a clean API.
 * The React UI imports only from this module, never directly from Tauri APIs.
 *
 * Future OS-specific adapters (Windows, macOS, Linux) can extend or replace
 * individual functions here without touching the UI layer.
 */

import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { startDrag } from "@crabnebula/tauri-plugin-drag";

/* ------------------------------------------------------------------ */
/*  Window management                                                  */
/* ------------------------------------------------------------------ */

/** Start a native window drag (call on pointerdown on drag-handle areas). */
export async function startWindowDrag(): Promise<void> {
  try {
    await getCurrentWindow().startDragging();
  } catch {
    // Silently fail if not in a Tauri context (e.g. browser dev)
  }
}

/** A rectangle in logical px relative to the island window's top-left. */
export interface HitRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Tell the native side where the island currently is. Everywhere outside
 * these rectangles the window is click-through.
 */
export async function setHitRegions(regions: HitRect[]): Promise<void> {
  try {
    await invoke("set_hit_regions", { regions });
  } catch {
    // Not in a Tauri context
  }
}

/** The island's shape in logical px relative to the window, for the glass backdrop. */
export interface BackdropShape {
  x: number;
  y: number;
  width: number;
  height: number;
  topRadius: number;
  bottomRadius: number;
}

/** False on Windows 10, where FLOAT uses its solid style instead of glass. */
export async function isGlassSupported(): Promise<boolean> {
  try {
    return await invoke<boolean>("glass_supported");
  } catch {
    return true;
  }
}

/** False while Windows has its effects off (Battery Saver, Transparency
 *  effects): the blur would come out black, so the island stays solid. */
export async function glassEffectsEnabled(): Promise<boolean> {
  try {
    return await invoke<boolean>("glass_effects_enabled");
  } catch {
    return true;
  }
}

export async function subscribeToGlassEffects(callback: (enabled: boolean) => void): Promise<UnlistenFn> {
  return await listen<boolean>("glass-effects", (event) => callback(event.payload));
}

/** Watch how bright the screen is around the floating glass island (null = stop). */
export function glassProbe(shape: BackdropShape | null): void {
  invoke("glass_probe", { shape }).catch(() => {});
}

/** Brightness around the glass island, 0 (black) to 1 (white). */
export async function subscribeToGlassLight(callback: (light: number) => void): Promise<UnlistenFn> {
  return await listen<number>("glass-light", (event) => callback(event.payload));
}

/** Mac glass's material: `light` 0 (dark glass) to 1 (light), and the Glass tint setting. */
export function glassTone(light: number, tint: number): void {
  invoke("glass_tone", { light, tint }).catch(() => {});
}

/** Whether Mac glass is drawing under the island (it makes its own material). */
export async function onMacGlass(callback: (on: boolean) => void): Promise<() => void> {
  return await listen<boolean>("mac-glass", (event) => callback(event.payload));
}

/** Liquid motion: turn the native lit rim `degrees` from its resting angle. */
export function islandLight(degrees: number): void {
  invoke("island_light", { degrees }).catch(() => {});
}

/** Position the native blur backdrop under the island (null = no glass). */
export function setBackdrop(shape: BackdropShape | null): void {
  invoke("set_backdrop", { shape }).catch(() => {});
}

/** The island's body for liquid motion: where to morph to, in logical px
 *  relative to the island window, with the spring to get there. */
export interface BodyTarget {
  x: number;
  y: number;
  width: number;
  height: number;
  topRadius: number;
  bottomRadius: number;
  ear: number;
  smoothing: number;
  scale: number;
  glass: boolean;
  tint: number;
  period: number;
  damping: number;
  /** Drop shadow: RGBA 0-255 (alpha 0 = none), blur and downward offset. */
  shadow: [number, number, number, number];
  shadowBlur: number;
  shadowY: number;
  /** 0 = dark glass, 1 = light glass (over bright backgrounds). */
  light?: number;
}

/** Clear glass: FLOAT's own Mac-style glass in place of Windows' blur. */
export function setClearGlass(enabled: boolean): void {
  invoke("set_clear_glass", { enabled }).catch(() => {});
}

/** Liquid motion: Windows draws and springs the island's body (null = the web view draws it). */
export function islandBody(target: BodyTarget | null, instant = false): void {
  invoke("island_body", { target, instant }).catch(() => {});
}

/** Whether the island is docked to the top edge (notch) or floating (pill). */
export async function getIslandAttached(): Promise<boolean> {
  try {
    return await invoke<boolean>("get_island_attached");
  } catch {
    return true;
  }
}

/** Fires after a drag ends, with whether the island docked to the top edge. */
export async function subscribeToIslandAttached(callback: (attached: boolean) => void): Promise<UnlistenFn> {
  return await listen<boolean>("island-attached", (event) => callback(event.payload));
}

/** Tell the native side a drag began, so it settles even if nothing moves. */
export async function islandDragStarted(): Promise<void> {
  try {
    await invoke("island_drag_started");
  } catch {
    // Not in a Tauri context
  }
}

/** Fires when the cursor enters or leaves the island's hit regions. */
export async function subscribeToIslandHover(
  callback: (inside: boolean) => void
): Promise<UnlistenFn> {
  return await listen<{ inside: boolean }>("island-hover", (event) => {
    callback(event.payload.inside);
  });
}

/** Fires when the island window gains or loses keyboard focus. */
export async function subscribeToWindowFocus(
  callback: (focused: boolean) => void
): Promise<UnlistenFn> {
  try {
    return await getCurrentWindow().onFocusChanged((event) => callback(event.payload));
  } catch {
    return () => {};
  }
}

export type IslandCommand = "open" | "toggle" | "search" | "paste" | "controls";

/** Commands from the tray icon, global hotkey, or a second app launch. */
export async function subscribeToIslandCommand(
  callback: (command: IslandCommand) => void
): Promise<UnlistenFn> {
  return await listen<IslandCommand>("island-command", (event) => {
    callback(event.payload);
  });
}

/** What another program (TIDE) asked for on FLOAT's command line. */
export type Ask = { kind: "timer"; seconds: number; label: string } | { kind: "note"; text: string };

export async function subscribeToAsk(callback: (ask: Ask) => void): Promise<UnlistenFn> {
  return await listen<Ask>("ask", (event) => callback(event.payload));
}

/** The global hotkey that opens search, or null if none could be registered. */
export async function getSearchHotkey(): Promise<string | null> {
  try {
    return await invoke<string | null>("get_search_hotkey");
  } catch {
    return null;
  }
}

/* ------------------------------------------------------------------ */
/*  Search                                                             */
/* ------------------------------------------------------------------ */

export type SearchKind = "app" | "setting" | "folder" | "file";

export interface SearchResult {
  kind: SearchKind;
  name: string;
  /** "Application", "Settings", or the containing folder. */
  detail: string;
  /** AUMID, settings URI or path; also the result's identity. */
  target: string;
}

/** Local search over apps, Settings pages and the user's folders. */
export async function searchEverything(
  query: string,
  limit: number,
  boosts: Record<string, number>
): Promise<SearchResult[]> {
  try {
    return await invoke<SearchResult[]>("search", { query, limit, boosts });
  } catch {
    return [];
  }
}

/** Files whose contents match, from the Windows Search index (slower; ask separately). */
export async function searchContents(query: string, limit: number): Promise<SearchResult[]> {
  try {
    return await invoke<SearchResult[]>("search_content", { query, limit });
  } catch {
    return [];
  }
}

export interface SearchPreview {
  /** Base64 PNG thumbnail, or a large icon. */
  image: string | null;
  /** The start of a text file. */
  text: string | null;
  size: number | null;
  modified: number | null;
  items: number | null;
}

/** What Quick Look shows for a file or folder result. */
export async function getSearchPreview(path: string): Promise<SearchPreview | null> {
  try {
    return await invoke<SearchPreview | null>("search_preview", { path });
  } catch {
    return null;
  }
}

/** False until the first index build has finished. */
export async function isSearchReady(): Promise<boolean> {
  try {
    return await invoke<boolean>("search_ready");
  } catch {
    return true;
  }
}

/** Launch an app, open a setting or file, or reveal a file in Explorer. */
export async function openSearchResult(target: string, reveal = false): Promise<void> {
  try {
    await invoke("search_open", { target, reveal });
  } catch (e) {
    console.error("openSearchResult failed:", e);
  }
}

/** Base64 PNG shell icon for a file or folder result, or null. */
export async function getSearchIcon(path: string): Promise<string | null> {
  try {
    return await invoke<string | null>("search_icon", { path });
  } catch {
    return null;
  }
}

/* ------------------------------------------------------------------ */
/*  Keyboard shortcuts and the Settings window                         */
/* ------------------------------------------------------------------ */

export type ShortcutAction = "open" | "search" | "text" | "paste" | "mic";

export async function getShortcuts(): Promise<{ action: ShortcutAction; label: string | null }[]> {
  try {
    return await invoke("get_shortcuts");
  } catch {
    return [];
  }
}

/** "Ctrl+Alt+V", "default", or null (off). Resolves to the label in use; rejects with why not. */
export async function setShortcut(action: ShortcutAction, accelerator: string | null): Promise<string | null> {
  return await invoke<string | null>("set_shortcut", { action, accelerator });
}

/** Unregister every shortcut while Settings records a new one. */
export async function pauseShortcuts(paused: boolean): Promise<void> {
  try {
    await invoke("pause_shortcuts", { paused });
  } catch {
    // Not in a Tauri context
  }
}

/** Open the Settings window, optionally at a section ("updates", "keyboard"...). */
export async function openSettingsWindow(section?: string): Promise<void> {
  try {
    await invoke("open_settings", { section: section ?? null });
  } catch {
    // Not in a Tauri context
  }
}

/* ------------------------------------------------------------------ */
/*  Paste into the previous app                                        */
/* ------------------------------------------------------------------ */

/** Paste a clipboard-history item where the cursor was. False: nowhere to paste. */
export async function pasteHistoryEntry(id: number): Promise<boolean> {
  try {
    return await invoke<boolean>("paste_history_entry", { id });
  } catch {
    return false;
  }
}

/** Paste text (a pinned snippet) where the cursor was. */
export async function pasteText(text: string): Promise<boolean> {
  try {
    return await invoke<boolean>("paste_text", { text });
  } catch {
    return false;
  }
}

export async function getPasteHotkey(): Promise<string | null> {
  try {
    return await invoke<string | null>("get_paste_hotkey");
  } catch {
    return null;
  }
}

/* ------------------------------------------------------------------ */
/*  Microphone mute                                                    */
/* ------------------------------------------------------------------ */

export async function toggleMicMute(): Promise<boolean | null> {
  try {
    return await invoke<boolean | null>("toggle_mic_mute");
  } catch {
    return null;
  }
}

export async function getMicMuted(): Promise<boolean | null> {
  try {
    return await invoke<boolean | null>("get_mic_muted");
  } catch {
    return null;
  }
}

export async function getMicHotkey(): Promise<string | null> {
  try {
    return await invoke<string | null>("get_mic_hotkey");
  } catch {
    return null;
  }
}

export async function subscribeToMicMuted(callback: (muted: boolean) => void): Promise<UnlistenFn> {
  return await listen<boolean>("mic-muted", (event) => callback(event.payload));
}

/* ------------------------------------------------------------------ */
/*  Copy Text from Anything (on-device OCR)                            */
/* ------------------------------------------------------------------ */

/** Freeze the screen under the cursor and open the selection overlay. */
export async function textgrabStart(): Promise<void> {
  try {
    await invoke("textgrab_start");
  } catch {
    // Not in a Tauri context
  }
}

/** The frozen screen (base64 PNG) and its size in physical pixels. */
export async function textgrabImage(): Promise<[string, number, number] | null> {
  try {
    return await invoke<[string, number, number] | null>("textgrab_image");
  } catch {
    return null;
  }
}

/** Read and copy the text in a box (physical px). Rejects with a readable message. */
export async function textgrabRecognize(x: number, y: number, width: number, height: number): Promise<number> {
  return await invoke<number>("textgrab_recognize", { x, y, width, height });
}

export async function textgrabCancel(): Promise<void> {
  try {
    await invoke("textgrab_cancel");
  } catch {
    // Not in a Tauri context
  }
}

export async function getTextHotkey(): Promise<string | null> {
  try {
    return await invoke<string | null>("get_text_hotkey");
  } catch {
    return null;
  }
}

export async function subscribeToTextGrabbed(callback: (payload: { text: string; lines: number }) => void): Promise<UnlistenFn> {
  return await listen<{ text: string; lines: number }>("text-grabbed", (event) => callback(event.payload));
}

/* ------------------------------------------------------------------ */
/*  Downloads (and Nearby Share, which saves into Downloads)           */
/* ------------------------------------------------------------------ */

export interface DownloadPayload {
  name: string;
  path: string;
  size: number;
}

export async function subscribeToDownloads(callback: (payload: DownloadPayload) => void): Promise<UnlistenFn> {
  return await listen<DownloadPayload>("download-finished", (event) => callback(event.payload));
}

export async function setDownloadAlerts(enabled: boolean): Promise<void> {
  try {
    await invoke("set_download_alerts", { enabled });
  } catch {
    // Not in a Tauri context
  }
}

export async function openDownload(path: string, reveal = false): Promise<void> {
  try {
    await invoke("open_download", { path, reveal });
  } catch (e) {
    console.error("openDownload failed:", e);
  }
}

/* ------------------------------------------------------------------ */
/*  Updates (manual: only when the user asks)                          */
/* ------------------------------------------------------------------ */

export interface UpdateInfo {
  current: string;
  latest: string;
  available: boolean;
  notes: string;
  page: string;
  channel: "msix" | "setup";
}

export async function checkForUpdate(): Promise<UpdateInfo> {
  return await invoke<UpdateInfo>("check_for_update");
}

/** Download, verify and open the latest installer. Rejects with a readable message. */
export async function installUpdate(): Promise<void> {
  await invoke("install_update");
}

export async function subscribeToUpdateProgress(
  callback: (progress: { received: number; total: number }) => void
): Promise<UnlistenFn> {
  return await listen<{ received: number; total: number }>("update-progress", (event) => callback(event.payload));
}

/** The global hotkey that opens the island, or null if none could be registered. */
export async function getHotkey(): Promise<string | null> {
  try {
    return await invoke<string | null>("get_hotkey");
  } catch {
    return null;
  }
}

export async function getAutostart(): Promise<boolean> {
  try {
    return await invoke<boolean>("get_autostart");
  } catch {
    return false;
  }
}

/** Returns the resulting state, which may differ from the request. */
export async function setAutostart(enabled: boolean): Promise<boolean> {
  try {
    return await invoke<boolean>("set_autostart", { enabled });
  } catch {
    return false;
  }
}

export async function subscribeToAutostart(
  callback: (enabled: boolean) => void
): Promise<UnlistenFn> {
  return await listen<boolean>("autostart-changed", (event) => {
    callback(event.payload);
  });
}

export interface VolumeState {
  /** 0..1 */
  level: number;
  muted: boolean;
}

export async function getVolume(): Promise<VolumeState | null> {
  try {
    return await invoke<VolumeState | null>("get_volume");
  } catch {
    return null;
  }
}

/** Nudge system volume by delta (-1..1); returns the new state. */
export async function changeVolume(delta: number): Promise<VolumeState | null> {
  try {
    return await invoke<VolumeState | null>("change_volume", { delta });
  } catch {
    return null;
  }
}

export async function toggleMute(): Promise<VolumeState | null> {
  try {
    return await invoke<VolumeState | null>("toggle_mute");
  } catch {
    return null;
  }
}

/** Fires when the system volume changes (including hardware volume keys). */
export async function subscribeToVolumeChanged(
  callback: (state: VolumeState) => void
): Promise<UnlistenFn> {
  return await listen<VolumeState>("volume-changed", (event) => callback(event.payload));
}

export interface PowerPayload {
  percent: number;
  charging: boolean;
  /** This change crossed a low-battery threshold while discharging. */
  low: boolean;
}

/** Battery level and charging state, or null on machines without a battery. */
export async function getPowerState(): Promise<PowerPayload | null> {
  try {
    return await invoke<PowerPayload | null>("get_power_state");
  } catch {
    return null;
  }
}

/** Fires on plug / unplug and when crossing 20% / 10% on battery. */
export async function subscribeToPower(callback: (payload: PowerPayload) => void): Promise<UnlistenFn> {
  return await listen<PowerPayload>("power-changed", (event) => callback(event.payload));
}

export interface PrivacyState {
  /** Name of an app using the microphone / camera, or null. */
  microphone: string | null;
  camera: string | null;
}

export async function getPrivacyState(): Promise<PrivacyState> {
  try {
    return await invoke<PrivacyState>("get_privacy_state");
  } catch {
    return { microphone: null, camera: null };
  }
}

export async function subscribeToPrivacy(callback: (state: PrivacyState) => void): Promise<UnlistenFn> {
  return await listen<PrivacyState>("privacy-changed", (event) => callback(event.payload));
}

export async function setVolume(level: number): Promise<VolumeState | null> {
  try {
    return await invoke<VolumeState | null>("set_volume", { level });
  } catch {
    return null;
  }
}

/** Built-in display brightness 0-100, or null if it can't be controlled. */
export async function getBrightness(): Promise<number | null> {
  try {
    return await invoke<number | null>("get_brightness");
  } catch {
    return null;
  }
}

export async function setBrightness(level: number): Promise<void> {
  try {
    await invoke("set_brightness", { level: Math.round(level) });
  } catch (e) {
    console.error("setBrightness failed:", e);
  }
}

/** Fires when brightness changes (including the brightness keys). */
export async function subscribeToBrightness(callback: (level: number) => void): Promise<UnlistenFn> {
  return await listen<number>("brightness-changed", (event) => callback(event.payload));
}

export interface ConnectivityState {
  wifi: { available: boolean; on: boolean; ssid: string | null; signal: number | null };
  bluetooth: { available: boolean; on: boolean; devices: string[] };
  /** Name of a non-Wi-Fi internet connection (e.g. Ethernet). */
  wired: string | null;
}

export async function getConnectivity(): Promise<ConnectivityState | null> {
  try {
    return await invoke<ConnectivityState>("get_connectivity");
  } catch {
    return null;
  }
}

/** Turn a radio on or off. Rejects with a message if Windows refuses. */
export async function setRadio(kind: "wifi" | "bluetooth", on: boolean): Promise<ConnectivityState> {
  return await invoke<ConnectivityState>("set_radio", { kind, on });
}

export async function subscribeToConnectivity(
  callback: (state: ConnectivityState) => void
): Promise<UnlistenFn> {
  return await listen<ConnectivityState>("connectivity-changed", (event) => callback(event.payload));
}

/** Fires when a Bluetooth device connects or disconnects. */
export async function subscribeToBluetoothDevice(
  callback: (event: { name: string; connected: boolean }) => void
): Promise<UnlistenFn> {
  return await listen<{ name: string; connected: boolean }>("bluetooth-device", (event) => callback(event.payload));
}

export interface WifiNetwork {
  ssid: string;
  /** 0..5 */
  signal: number;
  secured: boolean;
  connected: boolean;
}

/** Nearby networks. Rejects with a message if Windows blocks Wi-Fi access. */
export async function getWifiNetworks(rescan: boolean): Promise<WifiNetwork[]> {
  return await invoke<WifiNetwork[]>("wifi_networks", { rescan });
}

/**
 * Join a network. Rejects with "password-required" when the network needs a
 * password Windows doesn't already have (or the one given was wrong).
 */
export async function wifiConnect(ssid: string, password?: string): Promise<ConnectivityState> {
  return await invoke<ConnectivityState>("wifi_connect", { ssid, password });
}

export interface BluetoothDeviceInfo {
  name: string;
  connected: boolean;
}

export type SystemCommand = "lock" | "sleep" | "restart" | "shutdown" | "signout" | "dark" | "light" | "recyclebin" | "mic";

/** Run one of the fixed system commands search offers. */
export async function runSystemCommand(name: SystemCommand): Promise<void> {
  await invoke("system_command", { name });
}

/** Battery % a Bluetooth headset or phone reports, or null. */
export async function getBluetoothBattery(name: string): Promise<number | null> {
  try {
    return await invoke<number | null>("bluetooth_battery", { name });
  } catch {
    return null;
  }
}

/** Paired Bluetooth devices, connected first. */
export async function getBluetoothDevices(): Promise<BluetoothDeviceInfo[]> {
  try {
    return await invoke<BluetoothDeviceInfo[]>("bluetooth_devices");
  } catch {
    return [];
  }
}

export type SettingsPage =
  | "network-wifi"
  | "bluetooth"
  | "sound"
  | "quiethours"
  | "batterysaver"
  | "notifications"
  // Windows' connect flyout (Win+K), for connecting a paired device.
  | "connect-devices";

export async function openSettingsPage(page: SettingsPage): Promise<void> {
  try {
    await invoke("open_settings_page", { page });
  } catch (e) {
    console.error("openSettingsPage failed:", e);
  }
}

export interface SystemStats {
  /** 0..100 across all cores. */
  cpu: number;
  memoryUsed: number;
  memoryTotal: number;
  /** Bytes per second since the previous call. */
  down: number;
  up: number;
}

export async function getSystemStats(): Promise<SystemStats | null> {
  try {
    return await invoke<SystemStats>("get_system_stats");
  } catch {
    return null;
  }
}

export interface Weather {
  city: string;
  temperature: number;
  high: number | null;
  low: number | null;
  /** WMO weather code. */
  code: number;
  isDay: boolean;
}

/** Current weather from Open-Meteo (network). Only call when the user opted in. */
export async function getWeather(city: string, fahrenheit: boolean): Promise<Weather> {
  return await invoke<Weather>("get_weather", { city, fahrenheit });
}

export interface CalendarEvent {
  title: string;
  /** Unix ms. */
  start: number;
  end: number;
  allDay: boolean;
  location: string | null;
  /** Teams / Zoom / Meet / Webex link for a Join button. */
  joinUrl: string | null;
}

/** Upcoming events from the user's private ICS link (network). */
export async function getCalendarEvents(url: string): Promise<CalendarEvent[]> {
  return await invoke<CalendarEvent[]>("get_calendar_events", { url });
}

export interface LyricLine {
  /** Seconds from the start of the track. */
  time: number;
  text: string;
}

/** Synced lyrics from LRCLIB (network). Only call when the user opted in. */
export async function getLyrics(
  title: string,
  artist: string,
  album?: string,
  duration?: number
): Promise<LyricLine[] | null> {
  try {
    return await invoke<LyricLine[] | null>("get_lyrics", { title, artist, album, duration });
  } catch {
    return null;
  }
}

/* ------------------------------------------------------------------ */
/*  Clipboard history                                                   */
/* ------------------------------------------------------------------ */

export interface ClipboardEntry {
  id: number;
  /** Unix ms when copied. */
  at: number;
  kind: "text" | "image";
  text?: string;
  /** base64 PNG thumbnail for images. */
  thumb?: string;
  width?: number;
  height?: number;
}

export async function getClipboardHistory(): Promise<ClipboardEntry[]> {
  try {
    return await invoke<ClipboardEntry[]>("get_clipboard_history");
  } catch {
    return [];
  }
}

export async function copyClipboardEntry(id: number): Promise<boolean> {
  try {
    await invoke("copy_clipboard_entry", { id });
    return true;
  } catch (e) {
    console.error("copyClipboardEntry failed:", e);
    return false;
  }
}

export async function removeClipboardEntry(id: number): Promise<ClipboardEntry[]> {
  try {
    return await invoke<ClipboardEntry[]>("remove_clipboard_entry", { id });
  } catch {
    return [];
  }
}

export async function clearClipboardHistory(): Promise<void> {
  try {
    await invoke("clear_clipboard_history");
  } catch {
    // Not in a Tauri context
  }
}

export async function setClipboardHistoryEnabled(enabled: boolean): Promise<void> {
  try {
    await invoke("set_clipboard_history_enabled", { enabled });
  } catch {
    // Not in a Tauri context
  }
}

export async function subscribeToClipboard(callback: (entries: ClipboardEntry[]) => void): Promise<UnlistenFn> {
  return await listen<ClipboardEntry[]>("clipboard-changed", (event) => callback(event.payload));
}

/* ------------------------------------------------------------------ */
/*  File shelf                                                          */
/* ------------------------------------------------------------------ */

export interface ShelfItem {
  path: string;
  name: string;
  isDir: boolean;
}

async function shelfCall(cmd: string, args?: Record<string, unknown>): Promise<ShelfItem[]> {
  try {
    return await invoke<ShelfItem[]>(cmd, args);
  } catch (e) {
    console.error(`${cmd} failed:`, e);
    return [];
  }
}

export const getShelf = () => shelfCall("get_shelf");
export const addToShelf = (paths: string[]) => shelfCall("add_to_shelf", { paths });
export const removeFromShelf = (path: string) => shelfCall("remove_from_shelf", { path });
export const clearShelf = () => shelfCall("clear_shelf");

export async function openShelfItem(path: string, reveal = false): Promise<void> {
  try {
    await invoke("open_shelf_item", { path, reveal });
  } catch (e) {
    console.error("openShelfItem failed:", e);
  }
}

export async function getShelfThumbnail(path: string): Promise<string | null> {
  try {
    return await invoke<string | null>("get_shelf_thumbnail", { path });
  } catch {
    return null;
  }
}

/** Start a native drag of a shelf file out to other apps. */
export async function dragShelfItemOut(path: string): Promise<void> {
  try {
    const icon = await invoke<string | null>("shelf_drag_icon", { path });
    await startDrag({ item: [path], icon: icon ?? "" });
  } catch (e) {
    console.error("dragShelfItemOut failed:", e);
  }
}

export type FileDragEvent =
  | { type: "enter" | "over"; paths?: string[] }
  | { type: "drop"; paths: string[] }
  | { type: "leave" };

/** OS file drags over the island window. */
export async function subscribeToFileDrag(callback: (event: FileDragEvent) => void): Promise<UnlistenFn> {
  try {
    return await getCurrentWebview().onDragDropEvent((event) => {
      const p = event.payload;
      if (p.type === "drop") callback({ type: "drop", paths: p.paths });
      else if (p.type === "leave") callback({ type: "leave" });
      else callback({ type: p.type, paths: "paths" in p ? p.paths : undefined });
    });
  } catch {
    return () => {};
  }
}

export interface AudioLevelsPayload {
  /** Six band levels from bass to treble, 0..1. */
  levels: number[];
  silent: boolean;
}

/** Start or stop native loopback capture for the equalizer. */
export async function setVisualizerActive(active: boolean): Promise<void> {
  try {
    await invoke("set_visualizer_active", { active });
  } catch {
    // Not in a Tauri context
  }
}

export async function subscribeToAudioLevels(
  callback: (payload: AudioLevelsPayload) => void
): Promise<UnlistenFn> {
  try {
    return await listen<AudioLevelsPayload>("audio-levels", (event) => callback(event.payload));
  } catch {
    return () => {};
  }
}

export async function setHideInFullscreen(enabled: boolean): Promise<void> {
  try {
    await invoke("set_hide_in_fullscreen", { enabled });
  } catch {
    // Not in a Tauri context
  }
}

/* ------------------------------------------------------------------ */
/*  Platform detection                                                  */
/* ------------------------------------------------------------------ */

export type Platform = "windows" | "macos" | "linux" | "unknown";

export function detectPlatform(): Platform {
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("win")) return "windows";
  if (ua.includes("mac")) return "macos";
  if (ua.includes("linux")) return "linux";
  return "unknown";
}

/* ------------------------------------------------------------------ */
/*  Media Control (Normalized)                                          */
/* ------------------------------------------------------------------ */

import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { MultiSessionState, SessionPositionPayload } from "./media";

export async function subscribeToMultiSessionState(
  callback: (payload: MultiSessionState) => void
): Promise<UnlistenFn> {
  return await listen<MultiSessionState>("multi-session-changed", (event) => {
    callback(event.payload);
  });
}

export async function subscribeToSessionPosition(
  callback: (payload: SessionPositionPayload) => void
): Promise<UnlistenFn> {
  return await listen<SessionPositionPayload>("session-position-changed", (event) => {
    callback(event.payload);
  });
}

export interface NotificationItem {
  id: number;
  appName: string;
  title: string;
  body: string;
  timestamp: number;
  appId?: string;
  isRead?: boolean;
}

export interface NotificationPresencePayload {
  hasNotification: boolean;
  isNew: boolean;
  item?: NotificationItem;
  removedId?: number;
  initialItems?: NotificationItem[];
  appName?: string;
  title?: string;
  body?: string;
}

export async function subscribeToNotificationPresence(
  callback: (payload: NotificationPresencePayload) => void
): Promise<UnlistenFn> {
  return await listen<NotificationPresencePayload>("notification-presence", (event) => {
    callback(event.payload);
  });
}

export async function removeNotification(id: number): Promise<void> {
  try {
    await invoke("remove_notification", { id });
  } catch (e) {
    console.error("removeNotification failed:", e);
  }
}

export async function clearAllNotifications(): Promise<void> {
  try {
    await invoke("clear_all_notifications");
  } catch (e) {
    console.error("clearAllNotifications failed:", e);
  }
}

/** Base64 PNG logo for an app (by AppUserModelId), or null. */
export async function getAppIcon(appId: string): Promise<string | null> {
  try {
    return await invoke<string | null>("get_app_icon", { appId });
  } catch {
    return null;
  }
}

export async function getActiveNotifications(): Promise<NotificationItem[]> {
  try {
    return await invoke<NotificationItem[]>("get_active_notifications");
  } catch (e) {
    console.error("getActiveNotifications failed:", e);
    return [];
  }
}

export interface FocusPresencePayload {
  status: "normal" | "active" | "unknown";
}

export async function subscribeToFocusPresence(
  callback: (payload: FocusPresencePayload) => void
): Promise<UnlistenFn> {
  return await listen<FocusPresencePayload>("focus-presence", (event) => {
    callback(event.payload);
  });
}

export async function getFocusPresence(): Promise<FocusPresencePayload> {
  try {
    return await invoke<FocusPresencePayload>("get_focus_presence");
  } catch {
    return { status: "unknown" };
  }
}

export async function getMultiSessionState(): Promise<MultiSessionState> {
  try {
    return await invoke<MultiSessionState>("get_multi_session_state");
  } catch (e) {
    console.error("getMultiSessionState failed:", e);
    return { sessions: [] };
  }
}

export async function getAlbumArt(sessionId: string): Promise<string | null> {
  try {
    return await invoke<string | null>("get_album_art", { sessionId });
  } catch (e) {
    console.error("getAlbumArt failed:", e);
    return null;
  }
}

export async function selectMediaSession(sessionId: string): Promise<void> {
  try {
    await invoke("select_media_session", { sessionId });
  } catch (e) {
    console.error("selectMediaSession failed:", e);
  }
}

export async function mediaPlayPause(sessionId?: string): Promise<void> {
  try {
    await invoke("media_play_pause", { sessionId });
  } catch (e) {
    console.error("[MEDIA UI ERROR] mediaPlayPause failed:", e);
  }
}

export async function mediaNext(sessionId?: string): Promise<void> {
  try {
    await invoke("media_next", { sessionId });
  } catch (e) {
    console.error("[MEDIA UI ERROR] mediaNext failed:", e);
  }
}

export async function mediaPrev(sessionId?: string): Promise<void> {
  try {
    await invoke("media_prev", { sessionId });
  } catch (e) {
    console.error("[MEDIA UI ERROR] mediaPrev failed:", e);
  }
}

export async function mediaSeek(position: number, sessionId?: string): Promise<void> {
  try {
    await invoke("media_seek", { position, sessionId });
  } catch (e) {
    console.error("[MEDIA UI ERROR] mediaSeek failed:", e);
  }
}
