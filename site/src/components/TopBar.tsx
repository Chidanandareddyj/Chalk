const INSTALLER = "/download/Chalk_0.1.2_x64-setup.exe";

function DownloadIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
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

export default function TopBar() {
  return (
    <header className="topbar">
      <div className="container topbar-inner">
        <a className="brand" href="#top" aria-label="Chalk Windows, back to the top">
          <img src="/icon-192.png" width="30" height="30" alt="" />
          <span className="brand-name">Chalk</span>
          <span className="brand-note">Windows</span>
        </a>

        <nav className="topbar-actions" aria-label="Main">
          <a
            className="btn btn--primary topbar-cta"
            href={INSTALLER}
            download
            aria-label="Download for Windows"
          >
            <DownloadIcon />
            <span className="topbar-cta-long">Download for Windows</span>
            <span className="topbar-cta-short" aria-hidden="true">
              Download
            </span>
          </a>
        </nav>
      </div>
    </header>
  );
}
