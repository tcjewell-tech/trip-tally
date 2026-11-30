import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { NewTripModal } from "./NewTripModal";
import { backend } from "./test-setup";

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
