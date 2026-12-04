import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
      lodging_caps_by_month: {},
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
    tripConfig: {
      ...trip,
      lodging_cap_cents: 15000,
      lodging_caps_by_month: {},
      mie_cap_cents: 6025,
    },
  });
  expect(invoke).not.toHaveBeenCalledWith("create_trip", expect.anything());
  // A trip with one lodging cap shows no monthly ones.
  expect(screen.queryByRole("group", { name: "Lodging Cap by Month" })).not.toBeInTheDocument();
});

test("Trip Settings shows a trip's monthly lodging caps and saves a changed one", async () => {
  const tripPath = "X:\\Trips\\Spring Course";
  const trip: NewTrip = {
    name: "Spring Course",
    start_date: "2027-02-26",
    end_date: "2027-03-03",
    location: "Test City",
    ruleset: "JTR",
    lodging_cap_cents: 18800,
    lodging_caps_by_month: { "2027-03": 25800, "2027-02": 18800 },
    mie_cap_cents: 7900,
    default_payment_method: "GTCC",
  };
  backend({ update_trip_setup: { trip_path: tripPath, last_modified_ms: 2, trip } });
  const onSaved = vi.fn();
  render(<NewTripModal onClose={() => {}} editing={{ tripPath, trip, onSaved }} />);
  const months = within(screen.getByRole("group", { name: "Lodging Cap by Month" }));

  // In calendar order, each named in words.
  expect(months.getAllByRole("spinbutton").map((box) => (box as HTMLInputElement).value)).toEqual([
    "188.00",
    "258.00",
  ]);
  expect(months.getByLabelText("February 2027 ($)")).toHaveValue(188);
  fill("March 2027 ($)", "261.50");
  fireEvent.click(screen.getByRole("button", { name: "Save Changes" }));

  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
    tripPath,
    tripConfig: { ...trip, lodging_caps_by_month: { "2027-02": 18800, "2027-03": 26150 } },
  });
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
      lodging_by_month: [
        { month: "2027-02", cap_cents: 18800 },
        { month: "2027-03", cap_cents: 25800 },
      ],
      mie_varies: false,
    },
    create_trip: "X:\\Trips\\Spring Course",
  });
  const onCreated = vi.fn();
  render(<NewTripModal onClose={() => {}} onCreated={onCreated} />);
  fill("Trip Name", "Spring Course");
  fill("Location", "Test City");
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
  // One cap cannot hold two monthly rates, so the form says so and gives each month its own.
  expect(note).toHaveTextContent("The lodging rate changes during this trip");
  const months = within(screen.getByRole("group", { name: "Lodging Cap by Month" }));
  expect(months.getByLabelText("February 2027 ($)")).toHaveValue(188);
  expect(months.getByLabelText("March 2027 ($)")).toHaveValue(258);
  expect(months.getByText(/Each lodging night is checked against the cap for its month/)).toBeInTheDocument();

  submit();

  await waitFor(() => expect(onCreated).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("create_trip", {
    newTrip: expect.objectContaining({
      lodging_cap_cents: 18800,
      lodging_caps_by_month: { "2027-02": 18800, "2027-03": 25800 },
    }),
  });
});

test("a rate that does not change keeps one cap, and Use One Cap goes back to one", async () => {
  const steady = {
    city: "Fayetteville",
    county: "Cumberland",
    state: "NC",
    fiscal_year: 2027,
    lodging_cap_cents: 12900,
    mie_cap_cents: 6800,
    lodging_varies: false,
    standard_rate: false,
    lodging_by_month: [
      { month: "2027-02", cap_cents: 12900 },
      { month: "2027-03", cap_cents: 12900 },
    ],
    mie_varies: false,
  };
  backend({ lookup_per_diem: steady });
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  fill("ZIP Code", "28303");
  const lookUp = () => fireEvent.click(screen.getByRole("button", { name: "Look Up Rates" }));
  const monthly = () => screen.queryByRole("group", { name: "Lodging Cap by Month" });

  lookUp();
  await waitFor(() => expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(129));
  expect(monthly()).not.toBeInTheDocument();
  expect(screen.getByRole("status")).not.toHaveTextContent("The lodging rate changes");

  // The trip now runs past October 1: GSA has no rate yet for the new fiscal year.
  backend({
    lookup_per_diem: {
      ...steady,
      lodging_varies: true,
      lodging_by_month: [
        { month: "2027-09", cap_cents: 12900 },
        { month: "2027-10", cap_cents: null },
      ],
      mie_varies: true,
    },
  });
  lookUp();
  await waitFor(() => expect(monthly()).toBeInTheDocument());
  const note = screen.getByRole("status");
  // The month with no rate is named and left empty: no rate is guessed for it.
  expect(note).toHaveTextContent("GSA gave no rate for October 2027");
  expect(screen.getByLabelText("September 2027 ($)")).toHaveValue(129);
  expect(screen.getByLabelText("October 2027 ($)")).toHaveValue(null);
  expect(note).toHaveTextContent("The M&IE rate also changes on October 1");
  // Until the owner types it, the trip cannot be saved with that month blank.
  fireEvent.click(screen.getByRole("button", { name: "Create Trip" }));
  expect(screen.getByText("Enter a dollar amount of 0 or more for every month.")).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalledWith("create_trip", expect.anything());

  fireEvent.click(screen.getByRole("button", { name: "Use One Cap" }));
  expect(monthly()).not.toBeInTheDocument();

  // A lookup that no longer varies also takes the monthly caps away.
  lookUp();
  await waitFor(() => expect(monthly()).toBeInTheDocument());
  backend({ lookup_per_diem: steady });
  lookUp();
  await waitFor(() => expect(monthly()).not.toBeInTheDocument());
});

test("an answer to an earlier Look Up Rates does not replace a later one", async () => {
  const answer: ((found: unknown) => void)[] = [];
  vi.mocked(invoke).mockImplementation(() => new Promise((resolve) => answer.push(resolve)));
  const rates = (city: string, lodging: number, varies: boolean) => ({
    city,
    county: "",
    state: "VA",
    fiscal_year: 2027,
    lodging_cap_cents: lodging,
    mie_cap_cents: 7900,
    lodging_varies: varies,
    standard_rate: false,
    lodging_by_month: [
      { month: "2027-02", cap_cents: lodging },
      { month: "2027-03", cap_cents: varies ? 25800 : lodging },
    ],
    mie_varies: false,
  });
  render(<NewTripModal onClose={() => {}} onCreated={() => {}} />);
  const lookUp = (zip: string) => {
    fill("ZIP Code", zip);
    fireEvent.click(screen.getByRole("button", { name: "Look Up Rates" }));
  };

  lookUp("20171");
  lookUp("28303");
  // The second answer arrives first; the first one, for the ZIP code typed over, comes in late.
  await act(async () => answer[1](rates("Second City", 12900, false)));
  await act(async () => answer[0](rates("First City", 18800, true)));

  expect(screen.getByRole("status")).toHaveTextContent("Second City");
  expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(129);
  expect(screen.queryByRole("group", { name: "Lodging Cap by Month" })).not.toBeInTheDocument();
});

test("a monthly cap left blank blocks the save and says so", async () => {
  const tripPath = "X:\\Trips\\Spring Course";
  const trip: NewTrip = {
    name: "Spring Course",
    start_date: "2027-02-26",
    end_date: "2027-03-03",
    location: "Test City",
    ruleset: "JTR",
    lodging_cap_cents: 18800,
    lodging_caps_by_month: { "2027-02": 18800, "2027-03": 25800 },
    mie_cap_cents: 7900,
    default_payment_method: "GTCC",
  };
  render(<NewTripModal onClose={() => {}} editing={{ tripPath, trip, onSaved: vi.fn() }} />);

  fill("March 2027 ($)", "");
  fireEvent.click(screen.getByRole("button", { name: "Save Changes" }));

  expect(screen.getByText("Enter a dollar amount of 0 or more for every month.")).toBeInTheDocument();
  expect(screen.getByLabelText("March 2027 ($)")).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByLabelText("February 2027 ($)")).not.toHaveAttribute("aria-invalid");
  expect(invoke).not.toHaveBeenCalled();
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
