import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { LineItemEditor } from "./LineItemEditor";
import { centsToDollars, dollarsToCents } from "./money";
import { backend, makeReceipt } from "./test-setup";
import type { LineItem, ReceiptItem } from "./types";

const lineItem = (id: string, extra: Partial<LineItem> = {}): LineItem => ({
  id,
  date: "2026-01-12",
  category: "Lodging",
  description: "Room",
  base_cents: 12900,
  tax_cents: 0,
  total_cents: 12900,
  payment_method: "GTCC",
  notes: null,
  ...extra,
});

const folio = makeReceipt("folio.pdf", "NeedsReview", {
  merchant: "Test Inn",
  receipt_date: "2026-01-14",
  overall_confidence: "Medium",
  card_last4: "1234",
  default_payment_method: "GTCC",
  line_items: [
    lineItem("a"),
    lineItem("b", { category: "LodgingTax", description: "Occupancy tax", base_cents: 1677 }),
    lineItem("c", { category: "LDW_CDW", description: "Waiver", notes: "Second digit unclear." }),
  ],
});

const tripPath = "X:\\Trips\\Winter Course";

function renderEditor(receipt: ReceiptItem, stuck = false) {
  const handlers = { onSaved: vi.fn(), onParse: vi.fn(), onReset: vi.fn(), onError: vi.fn() };
  backend({ save_receipt_edits: "saved-trip" });
  render(
    <LineItemEditor
      tripPath={tripPath}
      receipt={receipt}
      tripDefault="Personal"
      parsing={false}
      stuck={stuck}
      {...handlers}
    />,
  );
  return handlers;
}

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
/** The receipt the editor last sent to Rust. */
const savedReceipt = () =>
  (vi.mocked(invoke).mock.lastCall![1] as { updatedReceipt: ReceiptItem }).updatedReceipt;

test("dollar amounts convert to whole cents and back without rounding", () => {
  expect(dollarsToCents("129.50")).toBe(12950);
  expect(dollarsToCents("12.5")).toBe(1250);
  expect(dollarsToCents(" $1,234.56 ")).toBe(123456);
  expect(dollarsToCents("0.07")).toBe(7);
  expect(dollarsToCents(".5")).toBe(50);
  expect(dollarsToCents("-20")).toBe(-2000);
  // 1.15 * 100 is 114.99999999999999 as a fraction; the digits say 115.
  expect(dollarsToCents("1.15")).toBe(115);
  for (const bad of ["", "-", "abc", "1.234", "1.2.3", "12e3"]) {
    expect(dollarsToCents(bad), bad).toBeNull();
  }
  expect(centsToDollars(12950)).toBe("129.50");
  expect(centsToDollars(7)).toBe("0.07");
  expect(centsToDollars(-2005)).toBe("-20.05");
});

test("the editor shows the receipt header and each line with its computed total", () => {
  renderEditor(folio);

  expect(screen.getByLabelText("Merchant")).toHaveValue("Test Inn");
  expect(screen.getByLabelText("Receipt Date")).toHaveValue("2026-01-14");
  expect(screen.getByLabelText("Default Payment Method")).toHaveValue("GTCC");
  expect(screen.getByLabelText("Line 2 DTS category")).toHaveValue("LodgingTax");
  expect(screen.getByLabelText("Line 2 base")).toHaveValue("16.77");
  expect(screen.getByLabelText("Line 2 total")).toHaveTextContent("16.77");
  expect(screen.getByRole("option", { name: "LDW/CDW", selected: true })).toBeInTheDocument();
  expect(screen.getByText(/Line 3: Second digit unclear\./)).toBeInTheDocument();
  expect(screen.getByText(/Claude's confidence: Medium · card ending 1234/)).toBeInTheDocument();
  expect(screen.getByRole("columnheader", { name: "DTS Category" })).toBeInTheDocument();
});

test("each cell names its own column header, so a screen reader reads the right one", () => {
  renderEditor(folio);
  const header = (name: string) => screen.getByRole("columnheader", { name }).id;

  // A line item takes two rows under two rows of headers. Left to the browser, a cell that
  // spans columns is read with every header above it: "Description, DTS Category, Base, Tax".
  for (const [label, column] of [
    ["Line 2 date", "Date"],
    ["Line 2 description", "Description"],
    ["Line 2 total", "Total ($)"],
    ["Line 2 DTS category", "DTS Category"],
    ["Line 2 base", "Base ($)"],
    ["Line 2 tax", "Tax ($)"],
    ["Line 2 card", "Card"],
    ["Delete line 2", "Delete"],
  ]) {
    expect(header(column), column).not.toBe("");
    expect(screen.getByLabelText(label).closest("td"), label).toHaveAttribute("headers", header(column));
  }
});

test("adding, editing and deleting line items saves whole cents as a draft", async () => {
  const { onSaved } = renderEditor(folio);

  click("Delete line 2");
  type("Line 1 base", "135.5");
  type("Line 1 tax", "17.61");
  expect(screen.getByLabelText("Line 1 total")).toHaveTextContent("153.11");
  click("+ Add Line Item");
  type("Line 3 DTS category", "Parking");
  type("Line 3 description", " Garage ");
  type("Line 3 base", "24");
  type("Line 3 card", "Personal");
  type("Merchant", "Test Inn Downtown");
  click("Save Draft");

  await waitFor(() => expect(onSaved).toHaveBeenCalledWith("saved-trip"));
  expect(invoke).toHaveBeenCalledWith("save_receipt_edits", {
    tripPath,
    receiptId: folio.id,
    updatedReceipt: expect.anything(),
  });
  const saved = savedReceipt();
  expect(saved.status).toBe("NeedsReview");
  expect(saved.merchant).toBe("Test Inn Downtown");
  expect(saved.relative_path).toBe("raw/folio.pdf");
  expect(saved.line_items.map((l) => l.description)).toEqual(["Room", "Waiver", "Garage"]);
  expect(saved.line_items[0]).toMatchObject({ base_cents: 13550, tax_cents: 1761, total_cents: 15311 });
  // The new line starts from the receipt's date and default card; a blank tax is zero.
  expect(saved.line_items[2]).toMatchObject({
    date: "2026-01-14",
    category: "Parking",
    base_cents: 2400,
    tax_cents: 0,
    total_cents: 2400,
    payment_method: "Personal",
  });
  expect(saved.line_items[2].id).not.toBe("");
});

test("Mark Verified saves the receipt as Verified", async () => {
  const { onSaved } = renderEditor(folio);

  click("Mark Verified");

  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  expect(savedReceipt().status).toBe("Verified");
  expect(savedReceipt().line_items).toHaveLength(3);
});

test("an override note set in the Compliance Flags panel does not wipe unsaved edits", () => {
  const waiver = lineItem("w", { category: "LDW_CDW" });
  const car = makeReceipt("car.pdf", "NeedsReview", { line_items: [waiver] });
  const noted = {
    ...car,
    line_items: [{ ...waiver, override_note: "Required by the rental counter." }],
  };
  const editor = (receipt: ReceiptItem) => (
    <LineItemEditor
      tripPath={tripPath}
      receipt={receipt}
      tripDefault="Personal"
      parsing={false}
      stuck={false}
      onSaved={vi.fn()}
      onParse={vi.fn()}
      onReset={vi.fn()}
      onError={vi.fn()}
    />
  );
  const { rerender } = render(editor(car));
  type("Line 1 base", "20");

  // Rust stored a note on the line. Nothing the editor shows has changed.
  rerender(editor(noted));

  expect(screen.getByLabelText("Line 1 base")).toHaveValue("20");
});

test("an amount that is not a number blocks the save and is pointed out", () => {
  renderEditor(folio);
  type("Line 1 base", "12 dollars");

  click("Mark Verified");

  expect(screen.getByRole("alert")).toHaveTextContent("Fix the highlighted amounts first");
  expect(screen.getByLabelText("Line 1 base")).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByLabelText("Line 1 total")).toHaveTextContent("—");
  expect(invoke).not.toHaveBeenCalled();
});

test("a failed parse shows why, offers Retry Parse, and still allows manual entry", async () => {
  const failed = makeReceipt("blurry.jpg", "NeedsReview", {
    extraction_error: "No Anthropic API key was found.",
  });
  const { onParse, onSaved } = renderEditor(failed);

  const banner = screen.getByRole("alert");
  expect(banner).toHaveTextContent("No Anthropic API key was found.");
  expect(banner).toHaveTextContent("You can still enter the line items by hand.");
  expect(screen.getByText("No line items yet.")).toBeInTheDocument();
  click("Retry Parse");
  expect(onParse).toHaveBeenCalledTimes(1);

  click("+ Add Line Item");
  type("Line 1 date", "2026-01-13");
  type("Line 1 DTS category", "Meal");
  type("Line 1 description", "Dinner");
  type("Line 1 base", "21.65");
  click("Mark Verified");

  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  expect(savedReceipt().line_items).toEqual([
    expect.objectContaining({
      date: "2026-01-13",
      category: "Meal",
      description: "Dinner",
      base_cents: 2165,
      total_cents: 2165,
      // No card on the receipt, so the trip's default applies.
      payment_method: "Personal",
    }),
  ]);
});

test("a receipt left mid-parse says so and offers Retry Parse and Reset Stuck Parse", () => {
  // Left as Parsing by a closed app, with the error of an earlier try still on it.
  const cutOff = makeReceipt("hotel.pdf", "Parsing", {
    extraction_error: "Could not reach Anthropic.",
  });
  const { onParse, onReset } = renderEditor(cutOff, true);

  // One banner and one Retry Parse: the older error does not add a second.
  const banner = screen.getByRole("alert");
  expect(banner).toHaveTextContent("stopped before Claude answered");
  expect(banner).toHaveTextContent("Nothing was lost");
  expect(screen.getAllByRole("button", { name: "Retry Parse" })).toHaveLength(1);

  click("Retry Parse");
  expect(onParse).toHaveBeenCalledTimes(1);
  click("Reset Stuck Parse");
  expect(onReset).toHaveBeenCalledTimes(1);
});

test("Retry Parse on a stuck receipt asks before replacing line items saved earlier", () => {
  // A Re-Parse was cut off: the three lines from before are still saved.
  const { onParse } = renderEditor({ ...folio, status: "Parsing" }, true);

  click("Retry Parse");

  expect(onParse).not.toHaveBeenCalled();
  expect(screen.getByText(/replaces the 3 saved line items/)).toBeInTheDocument();
  click("Replace");
  expect(onParse).toHaveBeenCalledTimes(1);
});

test("a Parsing receipt that is not reported as stuck has no recovery buttons", () => {
  renderEditor(makeReceipt("hotel.pdf", "Parsing"));

  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Reset Stuck Parse" })).not.toBeInTheDocument();
});

test("two lines that share an id are edited and deleted one at a time", async () => {
  // A hand-edited or merged trip.json can repeat a line id.
  const twins = makeReceipt("folio.pdf", "NeedsReview", {
    line_items: [
      lineItem("dup", { description: "First" }),
      lineItem("dup", { description: "Second" }),
      lineItem("dup", { description: "Third" }),
    ],
  });
  const { onSaved } = renderEditor(twins);

  type("Line 2 description", "Second, edited");

  expect(screen.getByLabelText("Line 1 description")).toHaveValue("First");
  expect(screen.getByLabelText("Line 3 description")).toHaveValue("Third");

  click("Delete line 1");

  expect(screen.getByLabelText("Line 1 description")).toHaveValue("Second, edited");
  expect(screen.getByLabelText("Line 2 description")).toHaveValue("Third");
  expect(screen.queryByLabelText("Line 3 description")).not.toBeInTheDocument();

  click("Save Draft");
  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  // The ids go back as they were stored; Rust is the one that makes them unique.
  expect(savedReceipt().line_items.map((l) => [l.id, l.description])).toEqual([
    ["dup", "Second, edited"],
    ["dup", "Third"],
  ]);
});

test("Re-Parse asks before replacing saved line items", () => {
  const { onParse } = renderEditor(folio);

  click("Re-Parse");

  expect(onParse).not.toHaveBeenCalled();
  expect(screen.getByRole("alert")).toHaveTextContent("replaces the 3 saved line items");
  click("Keep");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  click("Re-Parse");
  click("Replace");
  expect(onParse).toHaveBeenCalledTimes(1);
});
