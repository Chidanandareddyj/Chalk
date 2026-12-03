import "./sections.css";

type WheelTile = {
  label: string;
  sub: string;
  /** Sizes use Space Mono, as they do in the app. */
  mono?: boolean;
};

type FileGroup = {
  name: string;
  ext: string[];
  actions: WheelTile[];
};

const GROUPS: FileGroup[] = [
  {
    name: "Photos",
    ext: ["PNG", "JPG", "JPEG", "WebP", "TIFF", "BMP", "GIF", "ICO", "AVIF"],
    actions: [
      { label: "JPG", sub: "Convert" },
      { label: "PDF", sub: "Convert" },
      { label: "WebP", sub: "Convert" },
      { label: "Compress", sub: "Edit" },
      { label: "1 MB", sub: "Fit under", mono: true },
      { label: "100 KB", sub: "Fit under", mono: true },
      { label: "50 KB", sub: "Fit under", mono: true },
    ],
  },
  {
    name: "Video",
    ext: ["MP4", "MOV", "MKV", "WebM", "AVI", "M4V"],
    actions: [
      { label: "MP4", sub: "Convert" },
      { label: "GIF", sub: "Convert" },
      { label: "MP3", sub: "Audio only" },
      { label: "Compress", sub: "Edit" },
      { label: "25 MB", sub: "Fit under", mono: true },
      { label: "10 MB", sub: "Fit under", mono: true },
      { label: "20 MB", sub: "Fit under", mono: true },
    ],
  },
  {
    name: "Audio",
    ext: ["M4A", "MP3", "WAV", "FLAC", "AAC", "OGG", "OPUS", "WMA"],
    actions: [
      { label: "M4A", sub: "Convert" },
      { label: "WAV", sub: "Convert" },
      { label: "FLAC", sub: "Convert" },
      { label: "Trim", sub: "Edit" },
      { label: "Join", sub: "2+ files" },
      { label: "MP3", sub: "Convert" },
      { label: "Even out", sub: "Volume" },
    ],
  },
  {
    name: "PDF",
    ext: ["PDF"],
    actions: [
      { label: "JPG", sub: "Each page" },
      { label: "PNG", sub: "Each page" },
      { label: "Text", sub: "Extract" },
      { label: "Password", sub: "Protect" },
      { label: "Merge", sub: "2+ PDFs" },
      { label: "Compress", sub: "Smaller" },
      { label: "Split", sub: "Into pages" },
    ],
  },
  {
    name: "Word",
    ext: ["DOCX"],
    actions: [
      { label: "PDF", sub: "Convert" },
      { label: "Text", sub: "Convert" },
      { label: "HTML", sub: "Web page" },
      { label: "PNG", sub: "Image" },
      { label: "ZIP", sub: "Archive" },
    ],
  },
];

export default function WorksWith() {
  return (
    <section id="files" className="section section--paper works">
      <div className="container">
        <header className="works-head">
          <div className="works-head-main">
            <p className="eyebrow eyebrow--pen">Five kinds of file</p>
            <h2 className="section-title">
              Works with <span className="highlight">your files</span>.
            </h2>
          </div>
          <div className="works-head-copy">
            <p className="section-lede">
              Photos, video, audio, PDF and Word. Each kind has its own set of actions. Drop one on
              the puck and pick a tile.
            </p>
            <p className="works-note">
              <span className="works-note-label">More</span>
              The More tile opens the full list for that kind, with a search box. Type a few letters,
              press Enter.
            </p>
          </div>
        </header>

        <div className="works-groups">
          {GROUPS.map((group) => {
            const headingId = `works-group-${group.name.toLowerCase()}`;
            return (
              <article className="works-group" key={group.name} aria-labelledby={headingId}>
                <div className="works-group-head">
                  <h3 className="works-label" id={headingId}>
                    <span className="highlight">{group.name}</span>
                  </h3>
                  <p className="works-ext">{group.ext.join(" · ")}</p>
                </div>
                <ul className="works-actions">
                  {group.actions.map((tile) => (
                    <li key={`${tile.label}-${tile.sub}`}>
                      <span className={`works-tile${tile.mono ? " works-tile--mono" : ""}`}>
                        <span className="works-tile-label">{tile.label}</span>
                        <span className="works-tile-sub">{tile.sub}</span>
                      </span>
                    </li>
                  ))}
                </ul>
              </article>
            );
          })}
        </div>
      </div>
    </section>
  );
}
