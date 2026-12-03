import "./sections.css";

const REPO = "https://github.com/Chidanandareddyj/Chalk";
const LICENSE = `${REPO}/blob/main/LICENSE`;
const AUTHOR = "https://www.chidanandareddy.tech/";

function UpArrow() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M8 13V3m0 0L3.5 7.5M8 3l4.5 4.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export default function Footer() {
  return (
    <footer className="site-footer">
      <div className="container footer-inner">
        <div className="footer-top">
          <div className="footer-brand">
            <a className="footer-wordmark" href="#top" aria-label="Chalk, back to the top">
              <img src="/icon-192.png" width="40" height="40" alt="" />
              <span>Chalk</span>
            </a>
            <p className="footer-made">
              Made by{" "}
              <a href={AUTHOR} target="_blank" rel="noreferrer">
                Chidananda Reddy Jonnala
              </a>
            </p>
          </div>

          <nav className="footer-links" aria-label="Footer">
            <a href={REPO} target="_blank" rel="noreferrer">
              GitHub
            </a>
            <a href={LICENSE} target="_blank" rel="noreferrer">
              MIT license
            </a>
            <a href="/privacy">Privacy</a>
          </nav>
        </div>

        <div className="footer-bottom">
          <p className="footer-line">Free. Offline. Open source. For Windows 10 and 11.</p>
          <a className="footer-top-link" href="#top">
            Back to top <UpArrow />
          </a>
        </div>
      </div>
    </footer>
  );
}
