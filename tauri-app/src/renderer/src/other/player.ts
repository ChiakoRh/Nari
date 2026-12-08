// SPDX-License-Identifier: GPL-3.0-or-later

// Nora's renderer drove an `<audio>` element and a WebAudio equaliser chain.
// The port keeps this class as the single transport surface the components
// already talk to, but every call now crosses into `nari-core` and reaches
// libmpv through Tauri commands. Chromium never decodes audio again.

import { invoke } from "@tauri-apps/api/core";
import type { Subscription } from "@tanstack/react-store";

import { dispatch, store } from "../store/store";
import storage from "../utils/localStorage";
import PlayerQueue from "./playerQueue";

type PlayerEventType =
  | "timeUpdate"
  | "durationChange"
  | "play"
  | "pause"
  | "error"
  | "seeking"
  | "seeked"
  | "repeatOne"
  | "repeatAll"
  | "playbackComplete"
  | "songLoaded"
  | "loadError"
  | "recordListening"
  | "repeatSong"
  | "repeatModeChange"
  | "queueChange"
  | "queueMetadataChange";

type PlayerEventCallback<T = unknown> = (data: T) => void;

type PlayerStatus = {
  path: string | null;
  playing: boolean;
  paused: boolean;
  position: number;
  duration: number;
  volume: number;
};

const POLL_INTERVAL = 100;

// The ported components still treat the transport as an `<audio>` element:
// they read `currentTime`/`duration`/`paused`, call `addEventListener` and
// `dispatchEvent`. This shim keeps that surface while every real operation is
// forwarded to libmpv through `AudioPlayer`.
class MediaElementShim extends EventTarget {
  private owner: AudioPlayer;
  private loadedSrc = "";

  constructor(owner: AudioPlayer) {
    super();
    this.owner = owner;
  }

  get currentTime(): number {
    return this.owner.currentTime;
  }

  set currentTime(value: number) {
    this.owner.currentTime = value;
  }

  get duration(): number {
    return this.owner.duration;
  }

  get paused(): boolean {
    return this.owner.paused;
  }

  get readyState(): number {
    return this.loadedSrc ? 4 : 0;
  }

  get ended(): boolean {
    return this.owner.duration > 0 && this.owner.currentTime >= this.owner.duration - 0.25;
  }

  get volume(): number {
    return this.owner.volume;
  }

  set volume(value: number) {
    this.owner.volume = value;
  }

  get muted(): boolean {
    return this.owner.muted;
  }

  set muted(value: boolean) {
    this.owner.muted = value;
  }

  get playbackRate(): number {
    return this.owner.playbackRate;
  }

  set playbackRate(value: number) {
    this.owner.playbackRate = value;
  }

  // Assigning a source is how Nora started a track. The song id already
  // reached Rust through `player_load`, so the path is only remembered here to
  // satisfy `readyState` checks.
  get src(): string {
    return this.loadedSrc;
  }

  set src(value: string) {
    this.loadedSrc = value;
  }

  play(): Promise<void> {
    return this.owner.play();
  }

  pause(): Promise<void> {
    return this.owner.pause();
  }
}


class AudioPlayer {
  private listeners: Map<PlayerEventType, Set<PlayerEventCallback<unknown>>>;

  queue: PlayerQueue;
  currentVolume: number;
  audio: MediaElementShim;

  unsubscribeFunc: Subscription;

  private repeatMode: "off" | "one" | "all" = "off";
  private pendingAutoPlay: boolean = false;

  private status: PlayerStatus = {
    path: null,
    playing: false,
    paused: true,
    position: 0,
    duration: 0,
    volume: 50,
  };
  private pollTimer: ReturnType<typeof setInterval> | null = null;
  private loadedSongId: number | null = null;
  private rate = 1;

  constructor(queue: PlayerQueue) {
    this.listeners = new Map();
    this.queue = queue;
    this.currentVolume = 50;
    this.audio = new MediaElementShim(this);

    this.unsubscribeFunc = this.subscribeToStoreEvents();
    this.setupQueueIntegration();
    this.startPolling();
  }

  private setupQueueIntegration() {
    this.queue.on("positionChange", () => {
      const songId = this.queue.currentSongId;
      const willAutoPlay = this.pendingAutoPlay;
      if (songId) {
        this.loadSong(songId, { autoPlay: willAutoPlay }).catch((err) => {
          console.error("[AudioPlayer.positionChange] Failed to load song:", err);
          if (this.queue.hasNext) {
            this.pendingAutoPlay = willAutoPlay;
            setTimeout(() => this.queue.moveToNext(), 0);
          }
        });
        this.pendingAutoPlay = false;
      }
    });

    this.queue.on("queueChange", (data) => {
      this.emit("queueChange", data);
    });

    this.queue.on("metadataChange", (data) => {
      this.emit("queueMetadataChange", data);
    });
  }

  // libmpv has no event callback into the WebView, so the transport poll is
  // what turns its state into the events the components already expect.
  private startPolling() {
    if (this.pollTimer) return;
    this.pollTimer = setInterval(() => {
      void this.refreshStatus();
    }, POLL_INTERVAL);
  }

  private async refreshStatus() {
    let next: PlayerStatus;
    try {
      next = await invoke<PlayerStatus>("player_status");
    } catch {
      return;
    }

    const previous = this.status;
    this.status = next;

    if (next.duration > 0 && Math.abs(next.duration - previous.duration) > 0.05) {
      this.emit("durationChange", next.duration);
    }
    if (Math.abs(next.position - previous.position) > 0.01) {
      this.emit("timeUpdate", next.position);
    }
    if (next.playing && !previous.playing) {
      this.emit("play");
    }
    if (!next.playing && previous.playing) {
      this.emit("pause");
      const finished =
        next.duration > 0 && next.position >= next.duration - 0.5;
      if (finished) {
        this.handleSongEnd();
      }
    }
  }

  private async handleSongEnd() {
    if (this.repeatMode === "one") {
      await invoke("player_command", { action: "seek", value: 0 }).catch(() => undefined);
      await this.play();
      this.emit("repeatOne");
      return;
    }

    if (this.queue.hasNext) {
      this.pendingAutoPlay = true;
      this.queue.moveToNext();
    } else if (this.repeatMode === "all" && this.queue.length > 0) {
      this.pendingAutoPlay = true;
      this.queue.moveToPosition(0);
      this.emit("repeatAll");
    } else {
      this.emit("playbackComplete");
    }
  }

  private async loadSong(
    songIdOrData: number | AudioPlayerData,
    options?: { autoPlay?: boolean; updateStore?: boolean },
  ): Promise<AudioPlayerData> {
    let songData: AudioPlayerData;

    try {
      songData =
        typeof songIdOrData === "number"
          ? await window.api.audioLibraryControls.getSong(songIdOrData)
          : songIdOrData;

      if (options?.updateStore !== false) {
        dispatch({ type: "CURRENT_SONG_DATA_CHANGE", data: songData });
        storage.playback.setCurrentSongOptions("songId", songData.songId);
      }

      this.loadedSongId = songData.songId;
      await invoke("player_load", {
        songId: songData.songId,
        autoplay: Boolean(options?.autoPlay),
      });

      const trackChangeEvent = new CustomEvent("player/trackchange", {
        detail: songData.songId,
      });
      document.dispatchEvent(trackChangeEvent);

      this.emit("songLoaded", songData);
      return songData;
    } catch (error) {
      const failedSongId =
        typeof songIdOrData === "number" ? songIdOrData : songIdOrData.songId;
      console.error(
        `Failed to load song (ID: ${failedSongId}):`,
        error instanceof Error ? error.message : error,
      );
      this.emit("loadError", { songId: failedSongId ?? 0, error });
      throw error;
    }
  }

  destroy() {
    if (this.pollTimer) clearInterval(this.pollTimer);
    this.pollTimer = null;
    if (this.unsubscribeFunc) this.unsubscribeFunc.unsubscribe();
    this.queue.removeAllListeners();
    this.removeAllListeners();
    void invoke("player_command", { action: "stop" }).catch(() => undefined);
  }

  on<T = unknown>(eventType: PlayerEventType, callback: PlayerEventCallback<T>): void {
    if (!this.listeners.has(eventType)) {
      this.listeners.set(eventType, new Set());
    }
    this.listeners.get(eventType)?.add(callback as PlayerEventCallback<unknown>);
  }

  off<T = unknown>(eventType: PlayerEventType, callback: PlayerEventCallback<T>): void {
    this.listeners.get(eventType)?.delete(callback as PlayerEventCallback<unknown>);
  }

  protected emit<T = unknown>(eventType: PlayerEventType, data?: T): void {
    const callbacks = this.listeners.get(eventType);
    if (callbacks) {
      callbacks.forEach((callback) => callback(data));
    }
    this.forwardToMediaElement(eventType, data);
  }

  // DOM event names the ported hooks subscribe to, keyed by player event.
  private forwardToMediaElement(eventType: PlayerEventType, data?: unknown): void {
    const domEvent = (name: string) => new CustomEvent(name, { detail: data });
    switch (eventType) {
      case "play":
        this.audio.dispatchEvent(domEvent("play"));
        break;
      case "pause":
        this.audio.dispatchEvent(domEvent("pause"));
        break;
      case "timeUpdate":
        this.audio.dispatchEvent(domEvent("timeupdate"));
        break;
      case "durationChange":
        this.audio.dispatchEvent(domEvent("durationchange"));
        break;
      case "songLoaded":
        this.audio.dispatchEvent(domEvent("loadedmetadata"));
        this.audio.dispatchEvent(domEvent("canplay"));
        break;
      case "loadError":
      case "error":
        this.audio.dispatchEvent(domEvent("error"));
        break;
      case "seeked":
        this.audio.dispatchEvent(domEvent("seeked"));
        break;
      case "playbackComplete":
        this.audio.dispatchEvent(domEvent("ended"));
        break;
      default:
        break;
    }
  }

  removeAllListeners(): void {
    this.listeners.clear();
  }

  private updatePlayerVolume(volume: PlayerVolume) {
    this.currentVolume = volume.value;
    if (volume.isMuted) {
      void invoke("player_command", { action: "volume", value: 0 }).catch(() => undefined);
    } else {
      void invoke("player_command", {
        action: "volume",
        value: volume.value,
      }).catch(() => undefined);
    }
  }

  private updatePlaybackRate(playbackRate: number) {
    void invoke("player_command", { action: "rate", value: playbackRate }).catch(
      () => undefined,
    );
  }

  private subscribeToStoreEvents() {
    return store.subscribe(() => {
      const { player } = store.state;
      this.updatePlayerVolume(player.volume);
      this.updatePlaybackRate(player.playbackRate);
      this.syncRepeatModeFromStore(player.isRepeating);
    });
  }

  private syncRepeatModeFromStore(isRepeating: RepeatTypes) {
    const newMode =
      isRepeating === "repeat-1" ? "one" : isRepeating === "repeat" ? "all" : "off";
    if (this.repeatMode !== newMode) this.repeatMode = newMode;
  }

  async play() {
    await invoke("player_command", { action: "play" }).catch(() => undefined);
    this.status.playing = true;
  }

  async pause() {
    this.emit("seeking");
    await invoke("player_command", { action: "pause" }).catch(() => undefined);
    this.status.playing = false;
    this.emit("seeked", this.status.position);
  }

  async togglePlayback(forcePlay?: boolean): Promise<void> {
    const shouldPlay = forcePlay !== undefined ? forcePlay : !this.status.playing;
    if (shouldPlay) await this.play();
    else await this.pause();
  }

  seek(time: number) {
    this.status.position = time;
    void invoke("player_command", { action: "seek", value: time }).catch(
      () => undefined,
    );
  }

  async playSongById(
    songId: number,
    options: {
      autoPlay?: boolean;
      recordListening?: boolean;
      onError?: (error: unknown) => void;
    } = {},
  ): Promise<void> {
    const { autoPlay = true, recordListening = true, onError } = options;

    try {
      const songData = await window.api.audioLibraryControls.getSong(songId);
      await this.loadSong(songData, { autoPlay, updateStore: true });

      if (recordListening) {
        this.emit("recordListening", { songId, duration: songData.duration });
      }
    } catch (error) {
      if (onError) onError(error);
      else throw error;
    }
  }

  async skipForward(reason: SongSkipReason = "USER_SKIP"): Promise<void> {
    if (this.repeatMode === "one" && reason !== "USER_SKIP") {
      await invoke("player_command", { action: "seek", value: 0 }).catch(
        () => undefined,
      );
      await this.play();
      if (store.state.currentSongData?.songId) {
        this.emit("repeatSong", {
          songId: store.state.currentSongData.songId,
          duration: store.state.currentSongData.duration,
        });
      }
      return;
    }

    if (this.queue.hasNext) {
      this.pendingAutoPlay = true;
      this.queue.moveToNext();
    } else if (this.repeatMode === "all" && this.queue.length > 0) {
      this.pendingAutoPlay = true;
      this.queue.moveToStart();
    }
  }

  skipBackward(): void {
    if (this.status.position > 5) {
      this.seek(0);
      return;
    }

    if (this.queue.currentSongId !== null) {
      if (this.queue.hasPrevious) {
        this.pendingAutoPlay = true;
        this.queue.moveToPrevious();
      } else {
        this.pendingAutoPlay = true;
        this.queue.moveToStart();
      }
    } else if (this.queue.length > 0) {
      this.pendingAutoPlay = true;
      this.queue.moveToStart();
    }
  }

  playNext() {
    if (this.queue.hasNext) this.queue.moveToNext();
  }

  playPrevious() {
    if (this.queue.hasPrevious) this.queue.moveToPrevious();
  }

  playSongAtPosition(position: number) {
    this.pendingAutoPlay = true;
    const moved = this.queue.moveToPosition(position);
    if (!moved) {
      console.error("[AudioPlayer.playSongAtPosition] Failed to move to position:", position);
    }
  }

  setRepeatMode(mode: "off" | "one" | "all") {
    this.repeatMode = mode;
    this.emit("repeatModeChange", mode);
  }

  getRepeatMode(): "off" | "one" | "all" {
    return this.repeatMode;
  }

  get currentSongId(): number | null {
    return this.loadedSongId ?? this.queue.currentSongId;
  }

  get currentTime(): number {
    return this.status.position;
  }

  set currentTime(time: number) {
    this.seek(time);
  }

  get duration(): number {
    return this.status.duration;
  }

  get paused(): boolean {
    return !this.status.playing;
  }

  get volume(): number {
    return this.currentVolume / 100;
  }

  set volume(volume: number) {
    this.currentVolume = volume * 100;
    void invoke("player_command", {
      action: "volume",
      value: this.currentVolume,
    }).catch(() => undefined);
  }

  get muted(): boolean {
    return this.status.volume === 0;
  }

  set muted(value: boolean) {
    void invoke("player_command", {
      action: "volume",
      value: value ? 0 : this.currentVolume,
    }).catch(() => undefined);
  }

  get playbackRate(): number {
    return this.rate;
  }

  set playbackRate(value: number) {
    this.rate = value;
    void invoke("player_command", { action: "rate", value }).catch(() => undefined);
  }
}

export default AudioPlayer;
