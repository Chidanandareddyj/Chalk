import { useEffect, useRef, useState } from "react";

const REPO = "https://github.com/Chidanandareddyj/Chalk";
const RELEASE = `${REPO}/releases/latest`;

function DownloadIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M8 1.5v8.3m0 0 3.2-3.2M8 9.8 4.8 6.6M2 12.2v1.3c0 .6.4 1 1 1h10c.6 0 1-.4 1-1v-1.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function SoundIcon({ on }: { on: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M2 5.8h2.4L7.6 3v10L4.4 10.2H2Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      {on ? (
        <>
          <path d="M10 5.4a4 4 0 0 1 0 5.2M12.2 3.4a6.7 6.7 0 0 1 0 9.2" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
        </>
      ) : (
        <path d="m10.4 5.9 3.8 4.2m0-4.2-3.8 4.2" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
      )}
    </svg>
  );
}

function PlaybackIcon({ playing }: { playing: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      {playing ? (
        <path d="M4.5 3.5h2v9h-2zm5 0h2v9h-2z" fill="currentColor" />
      ) : (
        <path d="M5 3.2v9.6L13 8z" fill="currentColor" />
      )}
    </svg>
  );
}

export default function Hero() {
  const [narrow, setNarrow] = useState(
    () => typeof window !== "undefined" && window.matchMedia("(max-width: 700px)").matches,
  );
  const [muted, setMuted] = useState(true);
  const [reducedMotion, setReducedMotion] = useState(
    () => typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  const [playing, setPlaying] = useState(false);
  const videoRef = useRef<HTMLVideoElement>(null);

  useEffect(() => {
    const query = window.matchMedia("(max-width: 700px)");
    const onChange = (event: MediaQueryListEvent) => {
      setNarrow(event.matches);
      setMuted(true);
    };
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    const query = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = (event: MediaQueryListEvent) => setReducedMotion(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  const src = narrow
    ? "/media/chalk-launch-vertical-1080x1350.mp4"
    : "/media/chalk-launch.mp4";
  const poster = narrow ? "/media/poster-vertical.webp" : "/media/poster-horizontal.webp";

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    if (reducedMotion) {
      video.pause();
      setPlaying(false);
      return;
    }
    video.play().then(() => setPlaying(true)).catch(() => setPlaying(false));
  }, [reducedMotion, src]);

  function togglePlayback() {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) {
      video.play().then(() => setPlaying(true)).catch(() => setPlaying(false));
    } else {
      video.pause();
      setPlaying(false);
    }
  }

  function toggleSound() {
    const video = videoRef.current;
    if (!video) return;
    const next = !muted;
    video.muted = next;
    setMuted(next);
    if (!next) {
      video.play().then(() => setPlaying(true)).catch(() => {
        /* Autoplay with sound may be blocked; the control still reflects the change. */
      });
    }
  }

  return (
    <section className="hero" id="top">
      <div className="hero-ring" aria-hidden="true" />
      <div className="container hero-grid">
        <div className="hero-copy">
          <p className="eyebrow">A corner file app for Windows</p>
          <h1 className="display hero-title">
            Drop a file in the corner.
            <span className="hero-title-second">
              Get <span className="highlight">the file</span> you need.
            </span>
          </h1>
          <p className="hero-lede">
            Chalk sits in a screen corner. Drag a file onto the puck, pick an action, and a new
            file appears next to the original. The original is never changed.
          </p>
          <p className="hero-facts">
            <span>Free.</span>
            <span>Offline.</span>
            <span>Open source.</span>
            <span>For Windows 10 and 11.</span>
          </p>
          <div className="hero-actions">
            <a className="btn btn--primary hero-cta" href={RELEASE} target="_blank" rel="noreferrer">
              <DownloadIcon />
              Download for Windows
            </a>
            <a className="text-link" href={REPO} target="_blank" rel="noreferrer">
              View source
              <span aria-hidden="true">↗</span>
            </a>
          </div>
          <a className="hero-jump" href="#try">
            Try the flow below <span aria-hidden="true">↓</span>
          </a>
        </div>

        <div className="hero-media">
          <div className="hero-player">
            <div className="player-chrome" aria-hidden="true">
              <span className="player-dots">
                <i />
                <i />
                <i />
              </span>
              <span className="player-label">Chalk</span>
              <span className="player-hint">drop · pick · done</span>
            </div>
            <div className="player-screen">
              <video
                {...({ fetchpriority: "high" } as Record<string, string>)}
                key={src}
                ref={videoRef}
                src={src}
                poster={poster}
                autoPlay={!reducedMotion}
                muted={muted}
                loop
                playsInline
                preload="metadata"
                aria-label="Chalk in action: a photo is dragged onto the corner puck, shrunk under 100 KB, and saved next to the original."
                aria-describedby="video-description"
                onPlay={() => setPlaying(true)}
                onPause={() => setPlaying(false)}
              />
              <div className="player-controls">
                <button
                  type="button"
                  className="player-toggle"
                  onClick={togglePlayback}
                  aria-label={playing ? "Pause video" : "Play video"}
                >
                  <PlaybackIcon playing={playing} />
                  <span>{playing ? "Pause" : "Play"}</span>
                </button>
                <button
                  type="button"
                  className="player-toggle sound-toggle"
                  onClick={toggleSound}
                  aria-pressed={!muted}
                  aria-label={muted ? "Sound off; turn sound on" : "Sound on; turn sound off"}
                >
                  <SoundIcon on={!muted} />
                  <span>{muted ? "Sound off" : "Sound on"}</span>
                </button>
              </div>
            </div>
          </div>
          <p className="hero-caption">
            <span className="hero-caption-mark" aria-hidden="true" />
            The real flow, start to finish.
          </p>
          <p id="video-description" className="sr-only">
            The video shows a Windows desktop. A photo named photo.png is dragged from Explorer
            onto the round puck in the corner. The wheel opens. The 100 KB tile is chosen. A
            progress card appears, then a Done card says 2.4 MB became 96 KB. The new
            photo-100kb.jpg appears in the folder, beside the original photo.png. Later frames
            show a PDF, an audio file and the More panel.
          </p>
        </div>
      </div>
    </section>
  );
}
