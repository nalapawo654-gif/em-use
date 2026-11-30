import { execFile } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);

test("macOS Antigravity Accessibility layouts, quota rows and navigation", {
  skip: process.platform !== "darwin",
}, async (t) => {
  const directory = await mkdtemp(join(tmpdir(), "emuse-antigravity-ax-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const executable = join(directory, "fixture");
  const fixture = fileURLToPath(new URL("../tests/native/antigravity-ax.m", import.meta.url));
  await run("xcrun", [
    "clang", "-fobjc-arc", "-Wall", "-Wextra", "-Werror",
    "-framework", "AppKit", "-framework", "ApplicationServices", fixture, "-o", executable,
  ]);
  await run(executable);
});
