import "./sections.css";

const FACTS = [
  {
    statement: "Runs on your PC.",
    text: "The work happens on your Windows machine, in a small tray app. It keeps working with the network off.",
  },
  {
    statement: "Never uploads your files.",
    text: "No account. No ads. No analytics. Chalk has no reason to send a file anywhere.",
  },
  {
    statement: "The original stays put.",
    text: "Chalk writes a new file next to it. The original is not changed, moved or renamed.",
  },
];

export default function PrivateByDesign() {
  return (
    <section id="privacy" className="section section--board private">
      <div className="container private-inner">
        <header className="private-head">
          <p className="eyebrow">Private by design</p>
          <h2 className="section-title">
            <span className="highlight">Private</span> by design.
          </h2>
          <p className="section-lede">
            Chalk is a small local tool. It does not need an account, a server or a connection.
          </p>
        </header>

        <ul className="private-facts">
          {FACTS.map((fact) => (
            <li className="private-fact" key={fact.statement}>
              <h3 className="private-statement">{fact.statement}</h3>
              <p className="private-text">{fact.text}</p>
            </li>
          ))}
        </ul>

        <div className="private-strip">
          <p>Chalk is free to use. No account is required.</p>
        </div>
      </div>
    </section>
  );
}
