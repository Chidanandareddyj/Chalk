import TopBar from "./components/TopBar";
import Hero from "./components/Hero";
import Demo from "./components/DemoStub";
import WorksWith from "./components/WorksWith";
import PrivateByDesign from "./components/PrivateByDesign";
import Screenshots from "./components/Screenshots";
import Faq from "./components/Faq";
import Footer from "./components/Footer";
import "./styles/hero.css";

export default function App() {
  return (
    <>
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <TopBar />
      <main id="main" tabIndex={-1}>
        <Hero />
        <Demo />
        <WorksWith />
        <PrivateByDesign />
        <Screenshots />
        <Faq />
      </main>
      <Footer />
    </>
  );
}
