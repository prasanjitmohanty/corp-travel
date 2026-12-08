import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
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

  const config = JSON.parse(execFileSync(
    "docker",
    ["compose", "config", "--format", "json"],
    { encoding: "utf8" },
  ));
  const consoleEnvironment = config.services["redpanda-console"].environment;
  assert.equal(consoleEnvironment.CONFIG_FILEPATH, undefined);
  assert.equal(consoleEnvironment.KAFKA_BROKERS, "redpanda:9092");
  assert.ok(config.services["redpanda-console"].healthcheck);

  for (const service of Object.values(config.services)) {
    for (const port of service.ports ?? []) {
      assert.equal(port.host_ip, "127.0.0.1");
    }
  }

  const externalKafkaPort =
    process.env.REDPANDA_EXTERNAL_KAFKA_PORT ?? "19092";
  const redpandaCommand = config.services.redpanda.command.join(" ");
  assert.ok(redpandaCommand.includes("OUTSIDE://0.0.0.0:19092"));
  assert.ok(redpandaCommand.includes(`OUTSIDE://localhost:${externalKafkaPort}`));
  const redpandaPorts = config.services.redpanda.ports.map((port) => port.published);
  assert.ok(redpandaPorts.includes(externalKafkaPort));
  assert.ok(!redpandaPorts.includes("9092"));
});

test("workspace tasks are available through Turborepo", () => {
  execFileSync("npm", ["exec", "--", "turbo", "--version"], {
    encoding: "utf8",
  });

  const packageJson = JSON.parse(fs.readFileSync("package.json", "utf8"));
  assert.match(packageJson.packageManager, /^npm@\d+\.\d+\.\d+$/);
  assert.equal(packageJson.scripts["turbo:test"], undefined);
  assert.match(packageJson.scripts["turbo:check"], /turbo run/);
  assert.ok(packageJson.workspaces.includes("packages/rust-workspace"));
  assert.doesNotMatch(fs.readFileSync("README.md", "utf8"), /npm run turbo:test/);

  execFileSync("npm", ["run", "turbo:typecheck", "--", "--dry=json"], {
    encoding: "utf8",
  });
});
