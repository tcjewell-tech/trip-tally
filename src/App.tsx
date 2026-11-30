import { useState } from "react";
import { TripDashboard } from "./TripDashboard";
import { TripsHome } from "./TripsHome";
import type { LoadedTrip } from "./types";
import "./App.css";

function App() {
  const [openTrip, setOpenTrip] = useState<LoadedTrip | null>(null);
  return openTrip ? (
    <TripDashboard initial={openTrip} onBack={() => setOpenTrip(null)} />
  ) : (
    <TripsHome onOpen={setOpenTrip} />
  );
}

export default App;
