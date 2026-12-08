import "@agency/test-support/setup";

import { join } from "node:path";
import { mkdirSync, readlinkSync, symlinkSync, writeFileSync } from "node:fs";
import { describe, expect, test } from "bun:test";

import { codexHomesFor, codexResidentHome, codexUserHome, prepareCodexHome } from "@agency/agent/codex-local";
import { scratchDir } from "@agency/test-support/scratch";

// Each login of Codex's keeps a home of its own, and the home agency's program runs under stands beside the
// others rather than over them, so two accounts never share one home's settings and links
// (docs/cache-fallback.md, 「A provider that holds logins」).
describe("the two Codex homes of one login", () => {
  test("a run naming no login keeps the machine's own two homes", () => {
    const homes = codexHomesFor();

    expect(homes.resident).toBe(codexResidentHome());
    expect(homes.user).toBe(codexUserHome());
    expect(codexHomesFor("")).toEqual(homes);
  });

  test("each login gets a resident home of its own under the one agency keeps", () => {
    const one = codexHomesFor("/logins/codex-01");
    const two = codexHomesFor("/logins/codex-02");

    expect(one.user).toBe("/logins/codex-01");
    expect(two.user).toBe("/logins/codex-02");
    expect(one.resident).not.toBe(two.resident);
    expect(one.resident.startsWith(`${codexResidentHome()}/`)).toBe(true);
    expect(two.resident.startsWith(`${codexResidentHome()}/`)).toBe(true);
    expect(one.resident).toBe(codexHomesFor("/logins/codex-01").resident);
  });

  test("two logins whose homes end alike keep homes apart all the same", () => {
    const one = codexHomesFor("/one/home");
    const two = codexHomesFor("/two/home");

    expect(one.resident).not.toBe(two.resident);
  });

  test("a link left pointing at another login's home is laid again for this one", () => {
    const root = scratchDir("bmo-codex-homes");
    const resident = join(root, "resident");
    const first = join(root, "first");
    const second = join(root, "second");

    for (const home of [first, second]) {
      mkdirSync(join(home, "sessions"), { recursive: true });
      writeFileSync(join(home, "auth.json"), "{}");
    }

    mkdirSync(resident, { recursive: true });
    symlinkSync(join(first, "auth.json"), join(resident, "auth.json"));

    prepareCodexHome(root, resident, second);

    expect(readlinkSync(join(resident, "auth.json"))).toBe(join(second, "auth.json"));
    expect(readlinkSync(join(resident, "sessions"))).toBe(join(second, "sessions"));
  });
});
