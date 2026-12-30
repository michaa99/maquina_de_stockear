import { describe, expect, it } from "vitest";
import { formatFileSize } from "./settingsFormat";

describe("settingsFormat", () => {
  it("formats byte sizes in human readable Spanish units", () => {
    expect(formatFileSize(0)).toBe("0 B");
    expect(formatFileSize(512)).toBe("512 B");
    expect(formatFileSize(2048)).toBe("2,0 KB");
    expect(formatFileSize(3 * 1024 * 1024)).toBe("3,0 MB");
  });
});
