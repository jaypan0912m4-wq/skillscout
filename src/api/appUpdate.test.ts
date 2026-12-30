import { afterEach, describe, expect, it, vi } from "vitest";
import { createAppUpdateApi } from "./appUpdate";

function stubTauriRuntime() {
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
}

describe("createAppUpdateApi", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("returns a friendly runtime error outside Tauri", async () => {
    await expect(createAppUpdateApi().checkForAppUpdate()).rejects.toThrow(
      "App update checks requires the Tauri desktop runtime",
    );
  });

  it("refuses in-app updates in this fork", async () => {
    stubTauriRuntime();
    await expect(createAppUpdateApi().checkForAppUpdate()).rejects.toThrow(
      "In-app updates are disabled in this SkillScout fork",
    );
  });
});
