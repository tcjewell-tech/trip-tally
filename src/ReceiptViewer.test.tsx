import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ReceiptViewer } from "./ReceiptViewer";
import { backend, makeReceipt } from "./test-setup";

const tripPath = "X:\\Trips\\Winter Course";
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

test("a photo gets zoom and rotate controls", async () => {
  backend({ read_receipt_bytes: new ArrayBuffer(4) });
  render(<ReceiptViewer tripPath={tripPath} receipt={makeReceipt("taxi.JPG", "Pending")} />);

  const image = await screen.findByRole("img", { name: "Receipt taxi.JPG" });
  expect(invoke).toHaveBeenCalledWith("read_receipt_bytes", {
    tripPath,
    relativePath: "raw/taxi.JPG",
  });
  expect(image).toHaveAttribute("src", "blob:test-receipt");
  const box = image.parentElement!;
  expect(box.style.width).toBe("100%");

  click("Zoom In");
  expect(box.style.width).toBe("125%");
  click("Zoom Out");
  click("Zoom Out");
  expect(box.style.width).toBe("80%");
  click("Fit");
  expect(box.style.width).toBe("100%");

  click("Rotate 90°");
  expect(image.style.transform).toContain("rotate(90deg)");
});

test("a PDF is embedded and can be opened in the system viewer", async () => {
  backend({ read_receipt_bytes: new ArrayBuffer(4), open_receipt: null });
  render(<ReceiptViewer tripPath={tripPath} receipt={makeReceipt("folio.pdf", "Pending")} />);

  expect(await screen.findByTitle("folio.pdf preview")).toHaveAttribute("src", "blob:test-receipt");
  expect(screen.queryByRole("button", { name: "Zoom In" })).not.toBeInTheDocument();

  click("Open in System Viewer");
  expect(invoke).toHaveBeenCalledWith("open_receipt", {
    tripPath,
    relativePath: "raw/folio.pdf",
  });
});

test("a HEIC photo is not read, and points to the system viewer", () => {
  render(<ReceiptViewer tripPath={tripPath} receipt={makeReceipt("phone.heic", "Pending")} />);

  expect(screen.getByText(/cannot be shown here/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Open in System Viewer" })).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalled();
});

test("a file Rust refuses to read shows the reason", async () => {
  vi.mocked(invoke).mockRejectedValue({
    kind: "Invalid",
    message: "That receipt file is missing from the raw folder.",
  });
  render(<ReceiptViewer tripPath={tripPath} receipt={makeReceipt("gone.png", "Pending")} />);

  expect(await screen.findByRole("alert")).toHaveTextContent("missing from the raw folder");
});

test("the receipt's status is stamped large beside its name, in a glyph and words", () => {
  render(<ReceiptViewer tripPath={tripPath} receipt={makeReceipt("phone.heic", "NeedsReview")} />);

  const stamp = screen.getByText("Needs Review");
  expect(stamp).toHaveClass("badge-needs-review", "stamp-lg");
  expect(stamp).toHaveTextContent("⚠");
  // In the header beside the name, never over the receipt itself.
  expect(stamp.parentElement).toBe(screen.getByRole("heading", { name: "phone.heic" }).parentElement);
});
