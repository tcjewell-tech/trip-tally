import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "./App";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue("Rust backend ready"),
}));

test("renders the Workshop Ready screen with all three button tiers", async () => {
  render(<App />);

  expect(
    screen.getByRole("heading", { name: "TripTally — Workshop Ready" }),
  ).toBeInTheDocument();
  for (const tier of ["Primary", "Secondary", "Ghost"]) {
    expect(screen.getByRole("button", { name: tier })).toBeInTheDocument();
  }
  expect(await screen.findByText("Rust backend ready")).toBeInTheDocument();
});
