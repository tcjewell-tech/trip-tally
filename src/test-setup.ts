import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";

// There is no Tauri runtime in tests: backend commands, backend events, and
// file drops all go through these mocks.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
vi.mock("@tauri-apps/api/webview", () => {
  const onDragDropEvent = vi.fn(async () => () => {});
  return { getCurrentWebview: () => ({ onDragDropEvent }) };
});

/** Answers each backend command from a table. An unlisted command fails the test. */
export function backend(answers: Record<string, unknown>) {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (!(command in answers)) throw new Error(`unexpected command ${command}`);
    return answers[command];
  });
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
