import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { NewTripModal } from "./NewTripModal";
import { backend } from "./test-setup";
import type { NewTrip } from "./types";

function fill(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
}

function fillValidTrip() {
  fill("Trip Name", "  Winter Course ");
  fill("Start Date", "2026-01-12");
  fill("End Date", "2026-01-16");
  fill("Location", "Test City");
  fill("Daily Lodging Cap ($)", "100.50");
  fill("Daily M&IE Cap ($)", "50");
}

const submit = () => fireEvent.click(screen.getByRole("button", { name: "Create Trip" }));

test("New Trip blocks an empty form and names each problem", () => {
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);

  submit();

  for (const message of [
    "Trip name is required.",
    "Start date is required.",
    "End date is required.",
    "Location is required.",
  ]) {
    expect(screen.getByText(message)).toBeInTheDocument();
  }
  expect(screen.getAllByText("Enter a dollar amount of 0 or more.")).toHaveLength(2);
  expect(screen.getByLabelText("Trip Name")).toHaveAttribute("aria-invalid", "true");
  expect(invoke).not.toHaveBeenCalled();
});

test("New Trip rejects an end date before the start date", () => {
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  fillValidTrip();
  fill("End Date", "2026-01-11");

  submit();

  expect(screen.getByText("End date is before start date.")).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalled();
});

test("New Trip sends a valid trip to the backend with caps in cents", async () => {
  backend({ create_trip: "X:\\Trips\\Winter Course" });
  const onCreated = vi.fn();
  render(<NewTripModal onClose={() => {}} onCreated={onCreated} />);
  fillValidTrip();
  fireEvent.click(screen.getByRole("radio", { name: "FTR" }));
  fill("Default Payment Method", "Personal");

  submit();

  await waitFor(() => expect(onCreated).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("create_trip", {
    newTrip: {
      name: "Winter Course",
      start_date: "2026-01-12",
      end_date: "2026-01-16",
      location: "Test City",
      ruleset: "FTR",
      lodging_cap_cents: 10050,
      mie_cap_cents: 5000,
      default_payment_method: "Personal",
    },
  });
});

test("Trip Settings opens with the trip's values and saves changed caps in cents", async () => {
  const tripPath = "X:\\Trips\\Winter Course";
  const trip: NewTrip = {
    name: "Winter Course",
    start_date: "2026-01-12",
    end_date: "2026-01-16",
    location: "Test City",
    ruleset: "FTR",
    lodging_cap_cents: 10050,
    mie_cap_cents: 5000,
    default_payment_method: "Personal",
  };
  const saved = { trip_path: tripPath, last_modified_ms: 2, trip: { ...trip, id: "trip-1", receipts: [] } };
  backend({ update_trip_setup: saved });
  const onSaved = vi.fn();
  render(<NewTripModal onClose={() => {}} editing={{ tripPath, trip, onSaved }} />);

  expect(screen.getByRole("heading", { name: "Trip Settings" })).toBeInTheDocument();
  expect(screen.getByLabelText("Trip Name")).toHaveValue("Winter Course");
  expect(screen.getByLabelText("Start Date")).toHaveValue("2026-01-12");
  expect(screen.getByLabelText("Location")).toHaveValue("Test City");
  expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(100.5);
  expect(screen.getByRole("radio", { name: "FTR" })).toBeChecked();
  expect(screen.getByLabelText("Default Payment Method")).toHaveValue("Personal");

  fill("Daily Lodging Cap ($)", "150");
  fill("Daily M&IE Cap ($)", "60.25");
  fireEvent.click(screen.getByRole("button", { name: "Save Changes" }));

  await waitFor(() => expect(onSaved).toHaveBeenCalledWith(saved));
  expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
    tripPath,
    tripConfig: { ...trip, lodging_cap_cents: 15000, mie_cap_cents: 6025 },
  });
  expect(invoke).not.toHaveBeenCalledWith("create_trip", expect.anything());
});

test("New Trip shows the backend's reason when the trip cannot be created", async () => {
  vi.mocked(invoke).mockRejectedValue({
    kind: "Invalid",
    message: "A trip folder with that name already exists.",
  });
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  fillValidTrip();

  submit();

  expect(await screen.findByRole("alert")).toHaveTextContent(
    "A trip folder with that name already exists.",
  );
});

test("Look Up Rates fills both caps from the ZIP code and says where the rates came from", async () => {
  backend({
    lookup_per_diem: {
      city: "District of Columbia",
      county: "Fairfax",
      state: "VA",
      fiscal_year: 2027,
      lodging_cap_cents: 18800,
      mie_cap_cents: 7900,
      lodging_varies: true,
      standard_rate: false,
    },
  });
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  fill("Start Date", "2027-02-26");
  fill("End Date", "2027-03-03");
  fill("ZIP Code", " 20171 ");

  fireEvent.click(screen.getByRole("button", { name: "Look Up Rates" }));

  await waitFor(() => expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(188));
  expect(screen.getByLabelText("Daily M&IE Cap ($)")).toHaveValue(79);
  expect(invoke).toHaveBeenCalledWith("lookup_per_diem", {
    zip: "20171",
    startDate: "2027-02-26",
    endDate: "2027-03-03",
  });
  const note = screen.getByRole("status");
  expect(note).toHaveTextContent("District of Columbia, VA");
  expect(note).toHaveTextContent("lodging $188.00, M&IE $79.00, fiscal year 2027");
  // One cap cannot hold two monthly rates, so the form says so.
  expect(note).toHaveTextContent("The lodging rate changes during this trip");
});

test("a failed lookup says why and leaves the caps alone", async () => {
  vi.mocked(invoke).mockRejectedValue({
    kind: "MissingApiKey",
    message: "No GSA API key was found.",
  });
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  fill("Daily Lodging Cap ($)", "120");
  fill("ZIP Code", "20171");

  fireEvent.click(screen.getByRole("button", { name: "Look Up Rates" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("No GSA API key was found.");
  expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(120);
});
