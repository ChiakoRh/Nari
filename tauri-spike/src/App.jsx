// SPDX-License-Identifier: GPL-3.0-or-later

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

const ROWS = 5000;
const ROW_H = 64;
const OVERSCAN = 6;

const TITLES = [
  "Michizure", "BAKENOHANA", "Crime And Punishment", "Vampire", "Idol",
  "Shukusei", "Stellar Stellar", "Plastic Love", "Hana ni Natte", "Kaikai Kitan",
];
const ARTISTS = ["Hoshimachi Suisei", "Vaundy", "Ado", "YOASOBI", "Mariya Takeuchi"];

const songs = Array.from({ length: ROWS }, (_, index) => ({
  id: index,
  title: `${TITLES[index % TITLES.length]} ${index + 1}`,
  artist: ARTISTS[index % ARTISTS.length],
  album: `Album ${(index % 120) + 1}`,
  seconds: 180 + ((index * 7) % 140),
}));

function frames(duration) {
  return new Promise((resolve) => {
    const deltas = [];
    let last = performance.now();
    const start = last;
    const tick = (now) => {
      deltas.push(now - last);
      last = now;
      if (now - start < duration) requestAnimationFrame(tick);
      else resolve(deltas);
    };
    requestAnimationFrame(tick);
  });
}

function p95(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))] ?? 0;
}

async function drive(element, pixelsPerFrame, duration) {
  const deltas = [];
  let last = performance.now();
  const start = last;
  await new Promise((resolve) => {
    const tick = (now) => {
      deltas.push(now - last);
      last = now;
      element.scrollTop += pixelsPerFrame;
      if (now - start < duration) requestAnimationFrame(tick);
      else resolve();
    };
    requestAnimationFrame(tick);
  });
  return deltas;
}

async function runBench(list) {
  await frames(400);
  const runs = [];
  for (const speed of [4, 10, 24]) {
    list.scrollTop = 0;
    await frames(120);
    const deltas = await drive(list, speed, 3000);
    runs.push({
      pxPerFrame: speed,
      frames: deltas.length,
      fps: +(1000 / (deltas.reduce((a, b) => a + b, 0) / deltas.length)).toFixed(1),
      p95FrameMs: +p95(deltas).toFixed(2),
      worstFrameMs: +Math.max(...deltas).toFixed(2),
      over33ms: deltas.filter((d) => d > 33.4).length,
    });
  }
  return runs;
}

export default function App() {
  const listRef = useRef(null);
  const [top, setTop] = useState(0);
  const [status, setStatus] = useState("loading");

  useEffect(() => {
    let cancelled = false;
    (async () => {
      const mode = await invoke("spike_mode");
      if (mode !== "scroll") {
        setStatus("idle");
        return;
      }
      setStatus("running");
      const runs = await runBench(listRef.current);
      if (cancelled) return;
      setStatus(`done ${runs[0].fps} fps`);
      await invoke("report", {
        payload: JSON.stringify(
          {
            rows: ROWS,
            rowHeight: ROW_H,
            dpr: window.devicePixelRatio,
            size: [window.innerWidth, window.innerHeight],
            cores: navigator.hardwareConcurrency,
            userAgent: navigator.userAgent,
            runs,
          },
          null,
          2,
        ),
      });
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const first = Math.max(0, Math.floor(top / ROW_H) - OVERSCAN);
  const visible = Math.ceil(window.innerHeight / ROW_H) + OVERSCAN * 2;
  const slice = songs.slice(first, first + visible);

  return (
    <div className="app">
      <header className="top">
        <span className="mark">ナリ</span>
        <span className="title">Spike</span>
        <span className="status">{status}</span>
      </header>
      <div
        className="list"
        ref={listRef}
        onScroll={(event) => setTop(event.currentTarget.scrollTop)}
      >
        <div className="spacer" style={{ height: ROWS * ROW_H }} />
        <div className="window" style={{ transform: `translateY(${first * ROW_H}px)` }}>
          {slice.map((song) => (
            <div className="row" key={song.id}>
              <div className="art" />
              <div className="meta">
                <div className="name">{song.title}</div>
                <div className="sub">
                  {song.artist} · {song.album}
                </div>
              </div>
              <div className="time">
                {Math.floor(song.seconds / 60)}:{String(song.seconds % 60).padStart(2, "0")}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
