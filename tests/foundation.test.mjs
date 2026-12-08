import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import test from "node:test";

test("local foundation exposes Postgres, Redis, and Redpanda services", () => {
  const services = execFileSync(
    "docker",
    ["compose", "config", "--services"],
    { encoding: "utf8" },
  ).trim().split(/\s+/);

  assert.deepEqual(
    services.sort(),
    ["postgres", "redpanda", "redpanda-console", "redis"].sort(),
  );
});

test("workspace tasks are available through Turborepo", () => {
  execFileSync("npm", ["exec", "--", "turbo", "--version"], {
    encoding: "utf8",
  });
});
