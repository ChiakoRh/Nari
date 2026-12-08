// SPDX-License-Identifier: GPL-3.0-or-later

// Drop-in replacement for Nora's Electron preload bridge.
//
// The React tree calls `window.api.<group>.<method>` everywhere. Rather than
// rewrite 349 ported files, this module answers the same shape and forwards
// each call to one Rust command (`api_call`) that dispatches on the channel
// name, so the Rust side decides what a channel does.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

/* eslint-disable @typescript-eslint/no-explicit-any */

const call = (channel: string, ...args: unknown[]): Promise<any> =>
  invoke("api_call", { channel, args });

const send = (channel: string, ...args: unknown[]): void => {
  void call(channel, ...args).catch(() => undefined);
};

// Nora removes listeners by callback identity, so the unlisten handles have to
// be kept per callback, not per channel.
const registry = new Map<Function, { event: string; unlisten: () => void }[]>();

const on = (event: string, callback: Function, spreadArgs = false): void => {
  const entry = { event, unlisten: () => undefined as void };
  registry.set(callback, [...(registry.get(callback) ?? []), entry]);
  void listen(event, (payload) => {
    // Nora's IPC hands each argument separately. Multi-argument channels such
    // as the message channel opt into spreading; everything else gets the
    // single payload, which is what the data-update listeners expect.
    if (spreadArgs && Array.isArray(payload.payload)) callback({}, ...payload.payload);
    else callback({}, payload.payload);
  }).then((unlisten) => {
    entry.unlisten = unlisten;
  });
};

const off = (event: string, callback: Function): void => {
  const entries = registry.get(callback);
  if (!entries) return;
  for (const entry of entries) {
    if (entry.event === event) entry.unlisten();
  }
  registry.set(
    callback,
    entries.filter((entry) => entry.event !== event),
  );
};

const removeAll = (event: string): void => {
  for (const [callback, entries] of registry) {
    for (const entry of entries) {
      if (entry.event === event) entry.unlisten();
    }
    registry.set(
      callback,
      entries.filter((entry) => entry.event !== event),
    );
  }
};

const properties = {
  isInDevelopment: import.meta.env.DEV,
  commandLineArgs: [] as string[],
  platform: navigator.userAgent.includes("Win")
    ? "win32"
    : navigator.userAgent.includes("Mac")
      ? "darwin"
      : "linux",
};

const windowControls = {
  minimizeApp: (): void => void getCurrentWindow().minimize(),
  toggleMaximizeApp: (): void => void getCurrentWindow().toggleMaximize(),
  closeApp: (): void => void getCurrentWindow().close(),
  hideApp: (): void => void getCurrentWindow().hide(),
  showApp: (): void => void getCurrentWindow().show(),
  changePlayerType: (type: unknown): Promise<any> => call("app/changePlayerType", type),
  onWindowFocus: (callback: Function) => on("app/focused", callback),
  onWindowBlur: (callback: Function) => on("app/blurred", callback),
};

const theme = {
  listenForSystemThemeChanges: (callback: Function) => on("app/systemThemeChange", callback),
  changeAppTheme: (appTheme?: unknown): void => send("app/changeAppTheme", appTheme),
  stoplisteningForSystemThemeChanges: (callback: Function) => off("app/systemThemeChange", callback),
};

const playerControls = {
  songPlaybackStateChange: (isPlaying: boolean): void =>
    send("app/player/songPlaybackStateChange", isPlaying),
  toggleSongPlayback: (callback: Function) => on("app/player/toggleSongPlaybackState", callback),
  skipForwardToNextSong: (callback: Function) => on("app/player/skipForward", callback),
  skipBackwardToPreviousSong: (callback: Function) => on("app/player/skipBackward", callback),
  sendSongPosition: (position: number): void => send("app/getSongPosition", position),
  setDiscordRpcActivity: (activity: unknown): void => send("app/setDiscordRpcActivity", activity),
  toggleLikeSongs: (songIds: number[], isLikeSong?: boolean): Promise<any> =>
    call("app/toggleLikeSongs", songIds, isLikeSong),
  removeTogglePlaybackStateEvent: (callback: Function) =>
    off("app/player/toggleSongPlaybackState", callback),
  removeSkipBackwardToPreviousSongEvent: (callback: Function) =>
    off("app/player/skipBackward", callback),
  removeSkipForwardToNextSongEvent: (callback: Function) => off("app/player/skipForward", callback),
};

const audioLibraryControls = {
  checkForStartUpSongs: (): Promise<any> => call("app/checkForStartUpSongs"),
  addSongsFromFolderStructures: (structures: unknown, sortType?: unknown): Promise<any> =>
    call("app/addSongsFromFolderStructures", structures, sortType),
  getSong: (songId: number, updateListeningRate = true): Promise<any> =>
    call("app/getSong", songId, updateListeningRate),
  getAllSongs: (sortType?: unknown, filterType?: unknown, paginatingData?: unknown): Promise<any> =>
    call("app/getAllSongs", sortType, filterType, paginatingData),
  getSongInfo: (
    songIds: number[],
    sortType?: unknown,
    filterType?: unknown,
    limit?: number,
    preserveIdOrder = false,
  ): Promise<any> =>
    call("app/getSongInfo", songIds, sortType, filterType, limit, preserveIdOrder),
  getAllHistorySongs: (sortType?: unknown, paginatingData?: unknown): Promise<any> =>
    call("app/getAllHistorySongs", sortType, paginatingData),
  getAllFavoriteSongs: (sortType?: unknown, paginatingData?: unknown): Promise<any> =>
    call("app/getAllFavoriteSongs", sortType, paginatingData),
  getSongListeningData: (songIds: number[]): Promise<any> =>
    call("app/getSongListeningData", songIds),
  updateSongListeningData: (songId: number, dataType: unknown, dataUpdateType: number): Promise<any> =>
    call("app/updateSongListeningData", songId, dataType, dataUpdateType),
  resyncSongsLibrary: (): Promise<any> => call("app/resyncSongsLibrary"),
  getBlacklistData: (): Promise<any> => call("app/getBlacklistData"),
  blacklistSongs: (songIds: number[]): Promise<any> => call("app/blacklistSongs", songIds),
  restoreBlacklistedSongs: (songIds: number[]): Promise<any> =>
    call("app/restoreBlacklistedSongs", songIds),
  deleteSongsFromSystem: (paths: string[], permanent: boolean): Promise<any> =>
    call("app/deleteSongsFromSystem", paths, permanent),
  generatePalettes: (): Promise<any> => call("app/generatePalettes"),
  clearSongHistory: (): Promise<any> => call("app/clearSongHistory"),
  scrobbleSong: (songId: number, startTimeInSecs: number): Promise<any> =>
    call("app/scrobbleSong", songId, startTimeInSecs),
  sendNowPlayingSongDataToLastFM: (songId: number): Promise<any> =>
    call("app/sendNowPlayingSongDataToLastFM", songId),
  getSimilarTracksForASong: (songId: number): Promise<any> =>
    call("app/getSimilarTracksForASong", songId),
};

const suggestions = {
  getArtistDuplicates: (artistName: string): Promise<any> =>
    call("app/getArtistDuplicates", artistName),
  resolveArtistDuplicates: (selectedArtistId: number, duplicateIds: number[]): Promise<any> =>
    call("app/resolveArtistDuplicates", selectedArtistId, duplicateIds),
  resolveSeparateArtists: (separateArtistId: number, names: string[]): Promise<any> =>
    call("app/resolveSeparateArtists", separateArtistId, names),
  resolveFeaturingArtists: (
    songId: number,
    featArtistNames: string[],
    removeFeatInfoInTitle?: boolean,
  ): Promise<any> =>
    call("app/resolveFeaturingArtists", songId, featArtistNames, removeFeatInfoInTitle),
};

const unknownSource = {
  playSongFromUnknownSource: (callback: Function) => on("app/playSongFromUnknownSource", callback),
  getSongFromUnknownSource: (songPath: string): Promise<any> =>
    call("app/getSongFromUnknownSource", songPath),
  removePlaySongFromUnknownSourceEvent: (callback: Function) =>
    off("app/playSongFromUnknownSource", callback),
};

const quitEvent = {
  beforeQuitEvent: (callback: Function) => on("app/beforeQuitEvent", callback),
  removeBeforeQuitEventListener: (callback: Function) => off("app/beforeQuitEvent", callback),
};

const battery = {
  listenForBatteryPowerStateChanges: (callback: Function) => on("app/isOnBatteryPower", callback),
  stopListeningForBatteryPowerStateChanges: (callback: Function) =>
    off("app/isOnBatteryPower", callback),
};

const fullscreen = {
  onEnterFullscreen: (callback: Function) => on("app/enteredFullscreen", callback),
  onLeaveFullscreen: (callback: Function) => on("app/leftFullscreen", callback),
};

const search = {
  search: (
    filter: unknown,
    value: string,
    updateSearchHistory?: boolean,
    isSimilaritySearchEnabled?: boolean,
  ): Promise<any> =>
    call("app/search", filter, value, updateSearchHistory, isSimilaritySearchEnabled),
  clearSearchHistory: (searchText?: string[]): Promise<any> =>
    call("app/clearSearchHistory", searchText),
};

const lyrics = {
  getSongLyrics: (
    songInfo: unknown,
    lyricsType?: unknown,
    lyricsRequestType?: unknown,
    saveLyricsAutomatically?: unknown,
  ): Promise<any> =>
    call("app/getSongLyrics", songInfo, lyricsType, lyricsRequestType, saveLyricsAutomatically),
  getTranslatedLyrics: (languageCode: unknown): Promise<any> =>
    call("app/getTranslatedLyrics", languageCode),
  romanizeLyrics: (): Promise<any> => call("app/romanizeLyrics"),
  convertLyricsToPinyin: (): Promise<any> => call("app/convertLyricsToPinyin"),
  convertLyricsToRomaja: (): Promise<any> => call("app/convertLyricsToRomaja"),
  resetLyrics: (): Promise<any> => call("app/resetLyrics"),
  saveLyricsToSong: (songPath: string, text: unknown): Promise<any> =>
    call("app/saveLyricsToSong", songPath, text),
};

const messages = {
  getMessageFromMain: (callback: Function) =>
    on("app/sendMessageToRendererEvent", callback, true),
  removeMessageToRendererEventListener: (callback: Function) =>
    off("app/sendMessageToRendererEvent", callback),
};

const dataUpdates = {
  dataUpdateEvent: (callback: Function) => on("app/dataUpdateEvent", callback),
  removeDataUpdateEventListeners: () => removeAll("app/dataUpdateEvent"),
};

const songUpdates = {
  updateSongId3Tags: (
    songIdOrPath: string,
    tags: unknown,
    sendUpdatedData: boolean,
    isKnownSource: boolean,
  ): Promise<any> => call("app/updateSongId3Tags", songIdOrPath, tags, sendUpdatedData, isKnownSource),
  reParseSong: (songPath: string): Promise<any> => call("app/reParseSong", songPath),
  getSongId3Tags: (songIdOrPath: string, isKnownSource: boolean): Promise<any> =>
    call("app/getSongId3Tags", songIdOrPath, isKnownSource),
  getImgFileLocation: (): Promise<any> => call("app/getImgFileLocation"),
  revealSongInFileExplorer: (songId: number): void => send("app/revealSongInFileExplorer", songId),
  saveArtworkToSystem: (artworkPath: string, saveName?: string): void =>
    send("app/saveArtworkToSystem", artworkPath, saveName),
  isMetadataUpdatesPending: (songPath: string): Promise<any> =>
    call("app/isMetadataUpdatesPending", songPath),
};

const songDataFromInternet = {
  searchSongMetadataResultsInInternet: (songTitle: string, songArtists: string[]): Promise<any> =>
    call("app/searchSongMetadataResultsInInternet", songTitle, songArtists),
  fetchSongMetadataFromInternet: (songTitle: string, songArtists: string[]): Promise<any> =>
    call("app/fetchSongMetadataFromInternet", songTitle, songArtists),
  fetchSongInfoFromNet: (songTitle: string, songArtists: string[]): Promise<any> =>
    call("app/fetchSongInfoFromNet", songTitle, songArtists),
};

const userData = {
  getUserData: (): Promise<any> => call("app/getUserData"),
  saveUserData: (dataType: unknown, data: unknown): Promise<any> =>
    call("app/saveUserData", dataType, data),
};

const storageData = {
  getStorageUsage: (forceRefresh?: boolean): Promise<any> =>
    call("app/getStorageUsage", forceRefresh),
  getDatabaseMetrics: (): Promise<any> => call("app/getDatabaseMetrics"),
};

const settings = {
  getUserSettings: (): Promise<any> => call("app/getUserSettings"),
  saveUserSettings: (settings: unknown): Promise<any> => call("app/saveUserSettings", settings),
  updateDiscordRpcState: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { enableDiscordRPC: enable }),
  updateSongScrobblingToLastFMState: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { sendSongScrobblingDataToLastFM: enable }),
  updateSongFavoritesToLastFMState: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { sendSongFavoritesDataToLastFM: enable }),
  updateNowPlayingSongDataToLastFMState: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { sendNowPlayingSongDataToLastFM: enable }),
  updateSaveLyricsInLrcFilesForSupportedSongs: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { saveLyricsInLrcFilesForSupportedSongs: enable }),
  updateCustomLrcFilesSaveLocation: (location: string): Promise<any> =>
    call("app/saveUserSettings", { customLrcFilesSaveLocation: location }),
  updateOpenWindowAsHiddenOnSystemStart: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { openWindowAsHiddenOnSystemStart: enable }),
  updateHideWindowOnCloseState: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { hideWindowOnClose: enable }),
  updateTraySingleClickBehavior: (enable: boolean): Promise<any> =>
    call("app/updateTraySingleClickBehavior", enable),
  updateSaveVerboseLogs: (enable: boolean): Promise<any> =>
    call("app/saveUserSettings", { saveVerboseLogs: enable }),
};

const folderData = {
  getFolderData: (folderPaths: string[], sortType?: unknown): Promise<any> =>
    call("app/getFolderData", folderPaths, sortType),
  blacklistFolders: (folderPaths: string[]): Promise<any> =>
    call("app/blacklistFolders", folderPaths),
  restoreBlacklistedFolders: (folderPaths: string[]): Promise<any> =>
    call("app/restoreBlacklistedFolders", folderPaths),
  toggleBlacklistedFolders: (folderPaths: string[], isBlacklistFolder?: boolean): Promise<any> =>
    call("app/toggleBlacklistedFolders", folderPaths, isBlacklistFolder),
  revealFolderInFileExplorer: (folderPath: string): void =>
    send("app/revealFolderInFileExplorer", folderPath),
  getFolderStructures: (): Promise<any> => call("app/getFolderStructures"),
  removeAMusicFolder: (absolutePath: string): Promise<any> =>
    call("app/removeAMusicFolder", absolutePath),
};

const artistsData = {
  getArtistData: (
    idsOrNames?: (string | number)[],
    sortType?: unknown,
    filterType?: unknown,
    start?: number,
    end?: number,
    limit?: number,
  ): Promise<any> => call("app/getArtistData", idsOrNames, sortType, filterType, start, end, limit),
  toggleLikeArtists: (artistIds: number[], likeArtist?: boolean): Promise<any> =>
    call("app/toggleLikeArtists", artistIds, likeArtist),
  getArtistArtworks: (artistId: number): Promise<any> => call("app/getArtistArtworks", artistId),
};

const genresData = {
  getGenresData: (
    namesOrIds?: (string | number)[],
    sortType?: unknown,
    start?: number,
    end?: number,
  ): Promise<any> => call("app/getGenresData", namesOrIds, sortType, start, end),
};

const albumsData = {
  getAlbumData: (
    titlesOrIds?: (string | number)[],
    sortType?: unknown,
    start?: number,
    end?: number,
  ): Promise<any> => call("app/getAlbumData", titlesOrIds, sortType, start, end),
  getAlbumInfoFromLastFM: (albumId: number): Promise<any> =>
    call("app/getAlbumInfoFromLastFM", albumId),
};

const playlistsData = {
  getPlaylistData: (
    playlistIds?: number[],
    sortType?: unknown,
    start?: number,
    end?: number,
    onlyMutablePlaylists?: boolean,
  ): Promise<any> =>
    call("app/getPlaylistData", playlistIds, sortType, start, end, onlyMutablePlaylists),
  addNewPlaylist: (name: string, songIds?: number[], artworkPath?: string): Promise<any> =>
    call("app/addNewPlaylist", name, songIds, artworkPath),
  addSongsToPlaylist: (playlistId: number, songIds: number[]): Promise<any> =>
    call("app/addSongsToPlaylist", playlistId, songIds),
  addArtworkToAPlaylist: (playlistId: number, artworkPath: string): Promise<any> =>
    call("app/addArtworkToAPlaylist", playlistId, artworkPath),
  renameAPlaylist: (playlistId: number, newName: string): Promise<any> =>
    call("app/renameAPlaylist", playlistId, newName),
  removeSongFromPlaylist: (playlistId: number, songId: number): Promise<any> =>
    call("app/removeSongFromPlaylist", playlistId, songId),
  removePlaylists: (playlistIds: number[]): Promise<any> =>
    call("app/removePlaylists", playlistIds),
  getArtworksForMultipleArtworksCover: (songIds: number[]): Promise<any> =>
    call("app/getArtworksForMultipleArtworksCover", songIds),
  exportPlaylist: (playlistId: number): Promise<any> => call("app/exportPlaylist", playlistId),
  importPlaylist: (targetPlaylistId?: number): Promise<any> =>
    call("app/importPlaylist", targetPlaylistId),
};

const queue = {
  getQueueInfo: (queueType: unknown, id: string): Promise<any> =>
    call("app/getQueueInfo", queueType, id),
};

const log = {
  sendLogs: (
    message: string | Error,
    data?: Record<string, unknown>,
    logType: string = "INFO",
    forceWindowRestart = false,
    forceMainRestart = false,
  ): Promise<any> =>
    call("app/getRendererLogs", message, data, logType, forceWindowRestart, forceMainRestart),
  openLogFile: (): void => send("app/openLogFile"),
};

const miniPlayer = {
  toggleMiniPlayerAlwaysOnTop: (alwaysOnTop: boolean): Promise<any> =>
    call("app/toggleMiniPlayerAlwaysOnTop", alwaysOnTop),
};

const settingsHelpers = {
  getAppLanguage: (lang: unknown): void => send("app/getAppLanguage", lang),
  openInBrowser: (url: string): void => send("app/openInBrowser", url),
  toggleAutoLaunch: (autoLaunchState: boolean): Promise<any> =>
    call("app/toggleAutoLaunch", autoLaunchState),
  openDevtools: () => send("app/openDevTools"),
  networkStatusChange: (isConnected: boolean): void => send("app/networkStatusChange", isConnected),
  exportAppData: (localStorageData: string): Promise<any> =>
    call("app/exportAppData", localStorageData),
  importAppData: (): Promise<any> => call("app/importAppData"),
  compareEncryptedData: (): Promise<any> => call("app/compareEncryptedData"),
  loginToLastFmInBrowser: () => send("app/loginToLastFmInBrowser"),
  getFolderLocation: (): Promise<any> => call("app/getFolderLocation"),
  getUserKeyboardShortcuts: (): Promise<any> => call("app/getUserKeyboardShortcuts"),
  saveUserKeyboardShortcuts: (shortcuts: Record<string, string>): Promise<any> =>
    call("app/saveUserKeyboardShortcuts", shortcuts),
  getUserEqualizerPreset: (): Promise<any> => call("app/getUserEqualizerPreset"),
  saveUserEqualizerPreset: (presetData: unknown): Promise<any> =>
    call("app/saveUserEqualizerPreset", presetData),
  getIgnoredArtists: (): Promise<any> => call("app/getIgnoredArtists"),
  addIgnoredArtist: (artistId: number): Promise<any> => call("app/addIgnoredArtist", artistId),
  removeIgnoredArtist: (artistId: number): Promise<any> => call("app/removeIgnoredArtist", artistId),
  getIgnoredFeaturingArtists: (): Promise<any> => call("app/getIgnoredFeaturingArtists"),
  addIgnoredFeaturingArtist: (artistId: number): Promise<any> =>
    call("app/addIgnoredFeaturingArtist", artistId),
  removeIgnoredFeaturingArtist: (artistId: number): Promise<any> =>
    call("app/removeIgnoredFeaturingArtist", artistId),
  getIgnoredDuplicateMetadata: (): Promise<any> => call("app/getIgnoredDuplicateMetadata"),
  addIgnoredDuplicate: (duplicateGroupId: string, songId: number): Promise<any> =>
    call("app/addIgnoredDuplicate", duplicateGroupId, songId),
};

const appControls = {
  restartRenderer: (reason: string): void => send("app/restartRenderer", reason),
  restartApp: (reason: string): void => send("app/restartApp", reason),
  resetApp: (): void => {
    removeAll("app/beforeQuitEvent");
    send("app/resetApp");
  },
  stopScreenSleeping: () => send("app/stopScreenSleeping"),
  allowScreenSleeping: () => send("app/allowScreenSleeping"),
};

const utils = {
  // WebView2 does not expose a file path, so a dropped file keeps its name and
  // the Rust side resolves it against the music folders.
  showFilePath: (file: File) => (file as File & { path?: string }).path || file.name,
  path: {
    join: (...args: string[]) => args.join("/"),
  },
  getExtension: (dir: string) => {
    const match = dir.match(/(?<name>.+)\.(?<ext>[\w\d]+)(?<search>\?.+)?$/);
    return match?.groups?.ext || "";
  },
  getBaseName: (dir: string) => dir.split(/[/\\]/).filter((x) => x).at(-1) || "",
  removeDefaultAppProtocolFromFilePath: (filePath: string) =>
    filePath.replace(/nora:[/\\]{1,2}localfiles[/\\]{1,2}|\?[\w+=\w+&?]+$/gm, ""),
  // Tauri serves local files only through its asset protocol.
  toAssetUrl: (filePath: string) => convertFileSrc(filePath),
};

export const api = {
  properties,
  windowControls,
  theme,
  playerControls,
  audioLibraryControls,
  suggestions,
  unknownSource,
  quitEvent,
  battery,
  fullscreen,
  search,
  lyrics,
  messages,
  dataUpdates,
  songUpdates,
  songDataFromInternet,
  userData,
  storageData,
  folderData,
  artistsData,
  genresData,
  albumsData,
  playlistsData,
  log,
  miniPlayer,
  settings,
  settingsHelpers,
  appControls,
  utils,
  queue,
};

declare global {
  interface Window {
    api: typeof api;
  }
}

window.api = api;
