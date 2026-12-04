import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import { backend } from "./test-setup";
import type { LoadedTrip, TripSummary } from "./types";

const summary: TripSummary = {
  trip_path: "X:\\Trips\\Winter Course",
  name: "Winter Course",
  start_date: "2026-01-12",
  end_date: "2026-01-16",
  ruleset: "JTR",
  receipt_count: 2,
  location: "Test City",
  lodging_cap_cents: 10000,
  lodging_caps_by_month: {},
  mie_cap_cents: 5000,
  default_payment_method: "GTCC",
};

test("Trips Home shows the onboarding card when no trips folder is chosen", async () => {
  backend({ get_trips_root: { path: null, exists: false } });
  render(<App />);

  expect(
    await screen.findByRole("heading", { name: "Choose your trips folder" }),
  ).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Use this folder" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "+ New Trip" })).not.toBeInTheDocument();
});

test("Trips Home saves the pasted folder and lists its trips", async () => {
  backend({
    get_trips_root: { path: null, exists: false },
    set_trips_root: { path: "X:\\Trips", exists: true },
    list_trips: [summary],
  });
  render(<App />);

  fireEvent.change(await screen.findByLabelText(/Trips folder path/), {
    target: { value: "X:\\Trips" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Use this folder" }));

  const row = await screen.findByRole("button", { name: /Winter Course/ });
  expect(invoke).toHaveBeenCalledWith("set_trips_root", { path: "X:\\Trips" });
  expect(row).toHaveTextContent("JTR");
  expect(row).toHaveTextContent("2 receipts");
  expect(screen.getByText("X:\\Trips")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "+ New Trip" })).toBeInTheDocument();
});

test("Browse fills the path from the folder picker and leaves it alone on cancel", async () => {
  backend({ get_trips_root: { path: null, exists: false }, pick_folder: "X:\\Picked" });
  render(<App />);
  const path = await screen.findByLabelText("Trips folder path");
  const browse = screen.getByRole("button", { name: "Browse…" });

  fireEvent.click(browse);

  await waitFor(() => expect(path).toHaveValue("X:\\Picked"));
  expect(invoke).toHaveBeenCalledWith("pick_folder");

  backend({ pick_folder: null });
  fireEvent.click(browse);

  await waitFor(() => expect(invoke).toHaveBeenCalledTimes(3));
  expect(path).toHaveValue("X:\\Picked");
});

test("Trips Home warns without blocking when the trips folder is missing", async () => {
  backend({ get_trips_root: { path: "X:\\Trips", exists: false } });
  render(<App />);

  expect(await screen.findByRole("alert")).toHaveTextContent("Trips folder not found");
  expect(screen.getByRole("button", { name: "Change" })).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalledWith("list_trips");
});

test("Trip Settings on Trips Home edits a trip without opening it", async () => {
  backend({
    get_trips_root: { path: "X:\\Trips", exists: true },
    list_trips: [summary],
    update_trip_setup: null,
  });
  render(<App />);
  const listings = () =>
    vi.mocked(invoke).mock.calls.filter(([command]) => command === "list_trips");

  fireEvent.click(await screen.findByRole("button", { name: "Trip Settings" }));

  expect(screen.getByRole("heading", { name: "Trip Settings" })).toBeInTheDocument();
  expect(screen.getByLabelText("Location")).toHaveValue("Test City");
  expect(screen.getByLabelText("Daily M&IE Cap ($)")).toHaveValue(50);
  expect(screen.getByRole("radio", { name: "JTR" })).toBeChecked();

  fireEvent.click(screen.getByRole("radio", { name: "FTR" }));
  fireEvent.click(screen.getByRole("button", { name: "Save Changes" }));

  // The list is read again, so the row shows what was saved.
  await waitFor(() => expect(listings()).toHaveLength(2));
  expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
    tripPath: summary.trip_path,
    tripConfig: {
      name: "Winter Course",
      start_date: "2026-01-12",
      end_date: "2026-01-16",
      location: "Test City",
      ruleset: "FTR",
      lodging_cap_cents: 10000,
      lodging_caps_by_month: {},
      mie_cap_cents: 5000,
      default_payment_method: "GTCC",
    },
  });
  expect(screen.queryByRole("heading", { name: "Trip Settings" })).not.toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalledWith("open_trip", expect.anything());
});

test("opening a trip shows its dashboard, and All Trips goes back", async () => {
  const loaded: LoadedTrip = {
    trip_path: summary.trip_path,
    last_modified_ms: 1,
    trip: {
      id: "trip-1",
      name: "Winter Course",
      start_date: "2026-01-12",
      end_date: "2026-01-16",
      location: "Test City",
      ruleset: "JTR",
      lodging_cap_cents: 10000,
      mie_cap_cents: 5000,
      default_payment_method: "GTCC",
      receipts: [],
    },
  };
  backend({
    get_trips_root: { path: "X:\\Trips", exists: true },
    list_trips: [summary],
    open_trip: loaded,
    close_trip: null,
  });
  render(<App />);

  fireEvent.click(await screen.findByRole("button", { name: /Winter Course/ }));

  expect(await screen.findByRole("heading", { name: "Receipt Queue" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("open_trip", { tripPath: summary.trip_path });

  fireEvent.click(screen.getByRole("button", { name: "← All Trips" }));

  expect(await screen.findByRole("heading", { name: "Trips" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("close_trip");
});
