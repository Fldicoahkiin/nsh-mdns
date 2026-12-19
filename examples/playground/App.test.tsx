import { expect, test } from "nsh/test";
import { Mdns } from "nsh-mdns";

test("a service type that is none is refused with ERR_NSH_MDNS_INVALID_TYPE", async () => {
  let caught: { code?: string; serviceType?: string } | undefined;
  try {
    await Mdns.browse("http");
  } catch (error) {
    caught = error as { code?: string; serviceType?: string };
  }
  expect(caught?.code).toBe("ERR_NSH_MDNS_INVALID_TYPE");
  expect(caught?.serviceType).toBe("http");
});

test("a browse resolves to the services that answered within its timeout", async () => {
  const started = Date.now();
  const found = await Mdns.browse("_nshmdnsnone._tcp", { timeoutMs: 400 });
  expect(Array.isArray(found)).toBe(true);
  expect(found.length).toBe(0);
  expect(Date.now() - started).toBeLessThan(5000);
});
