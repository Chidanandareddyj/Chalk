import type { ReactNode } from "react";
import "./sections.css";

const REPO = "https://github.com/Chidanandareddyj/Chalk";

const FAQS: { question: string; answer: ReactNode }[] = [
  {
    question: "Is it free?",
    answer:
      "Yes. Chalk is free and open source under the MIT license. There is no paid tier and no account.",
  },
  {
    question: "Does it upload my files?",
    answer: "No. Everything runs on your PC. Chalk does not upload, send or share your files.",
  },
  {
    question: "Which Windows versions?",
    answer: "Windows 10 version 1809 or later, and Windows 11. It is a 64-bit app.",
  },
  {
    question: "Does it need admin?",
    answer:
      "No. Chalk installs for your user and runs as a normal app. It cannot run as administrator, because Explorer does not drop files on an elevated window.",
  },
  {
    question: "What happens to the original file?",
    answer:
      "It stays where it is. Chalk writes a new file next to it and never changes, moves or renames the original. Undo deletes only the new file, using the Recycle Bin.",
  },
  {
    question: "How do I change the corner?",
    answer:
      "Right-click the tray icon and choose Settings, or click the puck or tray icon for the hint card and choose Settings. Pick top left, top right, bottom left or bottom right.",
  },
  {
    question: "How do I uninstall?",
    answer:
      "Open Windows Settings → Apps → Installed apps, find Chalk and choose Uninstall. Your original files are never touched.",
  },
  {
    question: "Why does Windows show a SmartScreen warning?",
    answer: (
      <>
        The installer is not code-signed yet. Click More info, then Run anyway. Only download it
        from the Chalk GitHub releases page (
        <a href={`${REPO}/releases/latest`} target="_blank" rel="noreferrer">
          github.com/Chidanandareddyj/Chalk/releases/latest
        </a>
        ).
      </>
    ),
  },
];

export default function Faq() {
  return (
    <section id="faq" className="section section--paper faq">
      <div className="container faq-inner">
        <header className="faq-head">
          <p className="eyebrow eyebrow--pen">Questions</p>
          <h2 className="section-title">Questions, answered.</h2>
          <p className="section-lede">
            The short answers to the things people ask before they drop their first file.
          </p>
        </header>

        <div className="faq-body">
          <div className="faq-list">
            {FAQS.map((item) => (
              <details className="faq-item" key={item.question}>
                <summary className="faq-q">
                  <span className="faq-q-text">{item.question}</span>
                  <span className="faq-mark" aria-hidden="true" />
                </summary>
                <div className="faq-a">{item.answer}</div>
              </details>
            ))}
          </div>

          <p className="faq-more">
            Something else?{" "}
            <a href={`${REPO}/issues`} target="_blank" rel="noreferrer">
              Open an issue on GitHub
            </a>
            .
          </p>
        </div>
      </div>
    </section>
  );
}
