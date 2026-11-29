import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

function App() {
  const [backend, setBackend] = useState("Checking Rust backend...");

  useEffect(() => {
    invoke<string>("backend_status")
      .then(setBackend)
      .catch(() => setBackend("Rust backend not connected"));
  }, []);

  return (
    <main className="workshop">
      <section className="workshop-card">
        <h1 className="text-page-title">TripTally — Workshop Ready</h1>
        <p className="text-body">
          Phase 4 scaffold. No trip features yet.
        </p>

        <h2 className="text-section-heading">Token check</h2>
        <p className="text-figure-lg">$1,234.56</p>
        <p className="text-figure">2026-01-31</p>
        <div className="workshop-row">
          <button type="button" className="btn btn-primary">
            Primary
          </button>
          <button type="button" className="btn btn-secondary">
            Secondary
          </button>
          <button type="button" className="btn btn-ghost">
            Ghost
          </button>
        </div>

        <p className="text-caption" role="status">
          {backend}
        </p>
      </section>
    </main>
  );
}

export default App;
